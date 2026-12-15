//! The land in a frame (`documentation/world.md`, "Using the terrain in a frame"): ground
//! textures of the season ([`terrain_look`]), streamed tiles to renderer tiles
//! ([`tile_desc`], [`apply_events`]) and [`TerrainStream`], the per-frame client of a
//! [`TerrainStreamer`] with an upload cap: tiles that arrive faster than the cap allows wait
//! in a queue, and the draw list shows their nearest uploaded ancestor meanwhile, so the
//! coast never has holes. Used by the viewer's coast view and the game.

use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::Arc;
use std::time::{Duration, Instant};

use anyhow::Result;
use glam::DVec3;
use opensh_render::{
    ColorSpace, Renderer, TerrainFrame, TerrainLook, TerrainTileDesc, TerrainTypeLook, TextureData,
};
use opensh_vfs::Vfs;
use opensh_world::tiles::{LodSettings, TileKey, TileMesh, drop_covered};
use opensh_world::{LandCover, StreamEvents, StreamStats, TerrainDatabase, TerrainStreamer};

/// Tiles that stay this far below sea level are not uploaded while the eye is above the
/// sea (the ocean covers them).
pub const HIDDEN_BELOW: f32 = -40.0;

/// The ground textures of every terrain type for day `mmdd` (`Terrain.cfg`), deduplicated
/// into layers. Unreadable textures fall back to a flat tint.
pub fn terrain_look(vfs: &Vfs, cover: &LandCover, mmdd: u16) -> TerrainLook {
    let mut look = TerrainLook {
        layers: Vec::new(),
        types: Vec::new(),
        detail: None,
        tiles_per_km: cover.texturing.tiles_per_km,
        detail_factor: cover.texturing.detail_factor,
        low_max_height: cover.texturing.low_max_height,
        slope_start: cover.texturing.slope_start,
        slope_end: cover.texturing.slope_end,
    };
    let fallback = TerrainLook::default();
    let mut index: HashMap<String, Option<u32>> = HashMap::new();
    let mut layer = |path: &str, look: &mut TerrainLook| -> Option<u32> {
        let key = opensh_vfs::normalise(path);
        *index.entry(key).or_insert_with(|| {
            let img = vfs
                .read(path)
                .ok()
                .and_then(|b| opensh_formats::tga::decode(&b).ok());
            match img {
                Some(img) => {
                    look.layers.push(TextureData {
                        label: path.to_string(),
                        width: img.width,
                        height: img.height,
                        pixels: img.rgba,
                        color_space: ColorSpace::Srgb,
                    });
                    Some(look.layers.len() as u32 - 1)
                }
                None => {
                    tracing::warn!("terrain texture {path} missing or unreadable");
                    None
                }
            }
        })
    };
    let max = cover.max_type().min(15);
    for t in 0..=max {
        let Some(def) = cover.def_for(t, mmdd) else {
            look.types.push(fallback.types[0]);
            continue;
        };
        let ids = [
            layer(&def.textures[0], &mut look),
            layer(&def.textures[1], &mut look),
            layer(&def.textures[2], &mut look),
        ];
        if look.detail.is_none() {
            look.detail = layer(&def.textures[3], &mut look);
        }
        let mut ty = TerrainTypeLook::default();
        for (slot, id) in ids.iter().enumerate() {
            match id {
                Some(i) => match slot {
                    0 => ty.low = *i,
                    1 => ty.plain = *i,
                    _ => ty.slope = *i,
                },
                None => ty.tints[slot] = fallback.types[0].tints[slot],
            }
        }
        look.types.push(ty);
    }
    if look.layers.is_empty() {
        return fallback;
    }
    look
}

/// Uploads newly built tiles and frees evicted ones (no cap; stills); returns how many were
/// uploaded.
pub fn apply_events(
    renderer: &mut Renderer,
    events: &StreamEvents,
    lod: &LodSettings,
    eye_above_sea: bool,
) -> Result<usize> {
    let mut n = 0;
    for t in &events.loaded {
        if eye_above_sea && t.below(HIDDEN_BELOW) {
            continue;
        }
        renderer.add_terrain_tile(&tile_desc(t, lod))?;
        n += 1;
    }
    for k in &events.evicted {
        renderer.remove_terrain_tile(k.id());
    }
    Ok(n)
}

/// The renderer's view of a built tile.
pub fn tile_desc<'a>(t: &'a TileMesh, lod: &LodSettings) -> TerrainTileDesc<'a> {
    TerrainTileDesc {
        id: t.key.id(),
        origin: t.origin,
        spacing: t.spacing,
        side: t.side,
        heights: &t.heights,
        coarse: &t.coarse,
        normals: &t.normals,
        attributes: &t.attributes,
        types: t.types,
        morph: lod.morph_range(t.key.level),
    }
}

/// How much one frame may upload.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct UploadCap {
    /// Most tiles per frame.
    pub tiles: usize,
    /// Stop uploading once this much time went into it.
    pub budget: Duration,
}

impl UploadCap {
    /// Everything at once (loading, stills).
    pub const UNLIMITED: UploadCap = UploadCap {
        tiles: usize::MAX,
        budget: Duration::MAX,
    };
    /// While playing: about 0.1–0.4 ms per tile, so at most a few ms a frame.
    pub const FRAME: UploadCap = UploadCap {
        tiles: 16,
        budget: Duration::from_millis(3),
    };
}

/// What one [`TerrainStream::update`] did.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct StreamFrame {
    /// Tiles uploaded this frame.
    pub uploaded: usize,
    /// Time spent uploading.
    pub upload: Duration,
    /// Built tiles still waiting for upload.
    pub queued: usize,
    /// Tiles in the draw list.
    pub drawn: usize,
}

/// A [`TerrainStreamer`] (tiles built on worker threads) feeding a renderer with an
/// upload cap per frame. Owns the renderer's terrain tiles while it lives: call
/// [`TerrainStream::release`] before dropping it.
#[derive(Debug)]
pub struct TerrainStream {
    streamer: TerrainStreamer,
    /// Built tiles not uploaded yet, oldest first.
    queue: VecDeque<Arc<TileMesh>>,
    /// Tiles on the GPU.
    uploaded: HashSet<TileKey>,
    /// Resident tiles kept off the GPU because they lie under the sea.
    hidden: HashSet<TileKey>,
    /// The ids drawn this frame.
    ids: Vec<u64>,
    /// The streamer's draw generation `ids` were made for (`None`: make them again).
    ids_for: Option<u64>,
    /// Totals since the start.
    uploads: usize,
    upload_time: Duration,
}

impl TerrainStream {
    /// Starts the streamer with `workers` threads.
    pub fn spawn(
        db: Arc<TerrainDatabase>,
        cover: Option<Arc<LandCover>>,
        lod: LodSettings,
        workers: usize,
    ) -> Self {
        Self {
            streamer: TerrainStreamer::spawn(db, cover, lod, workers),
            queue: VecDeque::new(),
            uploaded: HashSet::new(),
            hidden: HashSet::new(),
            ids: Vec::new(),
            ids_for: None,
            uploads: 0,
            upload_time: Duration::ZERO,
        }
    }

    /// Half the cores, 1–8 (tile building does not depend on the count).
    pub fn default_workers() -> usize {
        std::thread::available_parallelism().map_or(2, |n| (n.get() / 2).clamp(1, 8))
    }

    /// The level-of-detail settings in use.
    pub fn settings(&self) -> &LodSettings {
        self.streamer.settings()
    }

    /// The streamer's counters.
    pub fn stats(&self) -> StreamStats {
        self.streamer.stats()
    }

    /// Tiles on the GPU.
    pub fn uploaded(&self) -> usize {
        self.uploaded.len()
    }

    /// Total uploads and the time they took since the start.
    pub fn upload_totals(&self) -> (usize, Duration) {
        (self.uploads, self.upload_time)
    }

    /// True when every wanted tile is built and nothing waits for upload.
    pub fn settled(&self) -> bool {
        let st = self.streamer.stats();
        st.pending == 0 && self.queue.is_empty()
    }

    /// One frame: selects the tiles for `eye` (world metres), takes the finished tiles,
    /// uploads up to `cap` of the queue and rebuilds the draw list.
    pub fn update(
        &mut self,
        renderer: &mut Renderer,
        eye: DVec3,
        cap: UploadCap,
    ) -> Result<StreamFrame> {
        let events = self.streamer.update(eye);
        self.take(renderer, events);
        self.upload(renderer, eye.y > 0.0, cap)
    }

    /// Blocks until every wanted tile for the last eye is built or `timeout` passes, then
    /// uploads up to `cap` (loading, stills).
    pub fn wait(
        &mut self,
        renderer: &mut Renderer,
        eye: DVec3,
        timeout: Duration,
        cap: UploadCap,
    ) -> Result<StreamFrame> {
        let events = self.streamer.wait(timeout);
        self.take(renderer, events);
        self.upload(renderer, eye.y > 0.0, cap)
    }

    /// Queues the loaded tiles and frees the evicted ones.
    fn take(&mut self, renderer: &mut Renderer, events: StreamEvents) {
        for k in &events.evicted {
            if self.uploaded.remove(k) {
                renderer.remove_terrain_tile(k.id());
            }
            self.hidden.remove(k);
        }
        if !events.evicted.is_empty() {
            self.ids_for = None;
            let gone: HashSet<TileKey> = events.evicted.iter().copied().collect();
            self.queue.retain(|t| !gone.contains(&t.key));
        }
        self.queue.extend(events.loaded);
    }

    /// Uploads queued tiles within `cap` (tiles under the sea are kept back while the eye
    /// is above it, and brought up when it dives) and rebuilds the draw ids.
    fn upload(
        &mut self,
        renderer: &mut Renderer,
        eye_above_sea: bool,
        cap: UploadCap,
    ) -> Result<StreamFrame> {
        if !eye_above_sea && !self.hidden.is_empty() {
            self.ids_for = None;
            let streamer = &self.streamer;
            let mut back: Vec<Arc<TileMesh>> = self
                .hidden
                .drain()
                .filter_map(|k| streamer.tile(&k).cloned())
                .collect();
            back.sort_by_key(|t| t.key);
            self.queue.extend(back);
        }
        let start = Instant::now();
        let lod = *self.streamer.settings();
        let mut n = 0;
        while n < cap.tiles && start.elapsed() < cap.budget {
            let Some(t) = self.queue.pop_front() else {
                break;
            };
            self.ids_for = None;
            if eye_above_sea && t.below(HIDDEN_BELOW) {
                self.hidden.insert(t.key);
                continue;
            }
            renderer.add_terrain_tile(&tile_desc(&t, &lod))?;
            self.uploaded.insert(t.key);
            n += 1;
        }
        let upload = start.elapsed();
        self.uploads += n;
        self.upload_time += upload;
        // The ids follow the draw list, the uploaded and the kept-back tiles: made again
        // only when one of them changed (`ids_for` cleared above) or the list is new.
        let generation = self.streamer.draw_generation();
        if self.ids_for != Some(generation) {
            self.ids = draw_ids(
                self.streamer.draw_list(),
                |k| self.uploaded.contains(k),
                |k| self.hidden.contains(k),
                lod.levels,
            );
            self.ids_for = Some(generation);
        }
        Ok(StreamFrame {
            uploaded: n,
            upload,
            queued: self.queue.len(),
            drawn: self.ids.len(),
        })
    }

    /// Tells the renderer what to draw this frame; `origin` is the world position of the
    /// render frame's origin.
    pub fn set_frame(&self, renderer: &mut Renderer, origin: DVec3) {
        renderer.set_terrain(Some(&TerrainFrame {
            origin,
            tiles: &self.ids,
        }));
    }

    /// Frees every tile this stream uploaded and hides the terrain.
    pub fn release(self, renderer: &mut Renderer) {
        for k in &self.uploaded {
            renderer.remove_terrain_tile(k.id());
        }
        renderer.set_terrain(None);
    }
}

/// The ids to draw for the streamer's `draw` list when only some tiles are uploaded: a
/// tile itself when uploaded, nothing when hidden under the sea, else its nearest uploaded
/// ancestor (an ancestor replaces every listed tile inside it, so nothing overlaps).
/// Sorted, without duplicates.
pub fn draw_ids(
    draw: &[TileKey],
    uploaded: impl Fn(&TileKey) -> bool,
    hidden: impl Fn(&TileKey) -> bool,
    levels: u8,
) -> Vec<u64> {
    let mut chosen: Vec<TileKey> = Vec::with_capacity(draw.len());
    for k in draw {
        if uploaded(k) {
            chosen.push(*k);
            continue;
        }
        if hidden(k) {
            continue;
        }
        let mut a = *k;
        while a.level + 1 < levels {
            a = a.parent();
            if uploaded(&a) {
                chosen.push(a);
                break;
            }
        }
    }
    chosen.sort();
    chosen.dedup();
    let all: HashSet<TileKey> = chosen.iter().copied().collect();
    drop_covered(&mut chosen, &all);
    chosen.iter().map(TileKey::id).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(level: u8, x: i32, z: i32) -> TileKey {
        TileKey { level, x, z }
    }

    #[test]
    fn uploaded_tiles_are_drawn_themselves() {
        let draw = [key(0, 0, 0), key(0, 1, 0)];
        let ids = draw_ids(&draw, |_| true, |_| false, 8);
        let mut want = vec![key(0, 0, 0).id(), key(0, 1, 0).id()];
        want.sort();
        assert_eq!(ids, want);
    }

    #[test]
    fn missing_tiles_fall_back_to_an_uploaded_ancestor_without_overlap() {
        // (0,0,0) is uploaded, its sibling (0,1,0) not: the parent covers both.
        let parent = key(0, 0, 0).parent();
        assert_eq!(parent, key(0, 1, 0).parent());
        let up = [key(0, 0, 0), parent];
        let ids = draw_ids(
            &[key(0, 0, 0), key(0, 1, 0)],
            |k| up.contains(k),
            |_| false,
            8,
        );
        assert_eq!(ids, vec![parent.id()]);
    }

    #[test]
    fn hidden_tiles_and_tiles_without_ancestor_draw_nothing() {
        let ids = draw_ids(&[key(0, 0, 0)], |_| false, |_| true, 8);
        assert!(ids.is_empty());
        let ids = draw_ids(&[key(0, 0, 0)], |_| false, |_| false, 8);
        assert!(ids.is_empty());
    }
}
