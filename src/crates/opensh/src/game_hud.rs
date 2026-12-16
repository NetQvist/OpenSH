//! The original's HUD and station pages in the game (`documentation/game/hud.md`, "HUD"): the
//! `opensh_ui::hud` binding filled from the simulation snapshot each frame ([`model`]),
//! drawn on the GPU over the 3D view ([`GameHud`]), and the player's clicks turned into
//! game actions ([`ops`]). The 3D optics view shows through the page's opening
//! ([`aim_camera`]); the maps and the crew screen are drawn under the pages.

use std::path::PathBuf;

use anyhow::{Context, Result};
use glam::Quat;
use opensh_render::mipmap::MipLevel;
use opensh_render::{Camera, Renderer, RgbaImage, UiCommand, UiFrame, UiRect, UiTextureHandle};
use opensh_sim::sensors::periscope::Scope;
use opensh_sim::snapshot::PlayerView;
use opensh_sim::tdc::Pistol;
use opensh_sim::{EngineOrder, Snapshot, TdcCommand, UnitKind};
use opensh_ui::Ui;
use opensh_ui::draw::DrawList;
use opensh_ui::gpu::{GpuUi, textures_of};
use opensh_ui::hud::find::same_name;
use opensh_ui::hud::{
    AttackCommand, AttackModel, CompartmentModel, CrewModel, DamageCommand, DamageCompartmentModel,
    DamageModel, DamageSystemModel, Hud, HudCommand, HudModel, LogLine, MapView, Officer,
    OrdersModel, PageCommand, PatternModel, RecognitionModel, SharedList, StadimeterModel, Station,
    TargetCard, TdcModel, TdcSetting, Telegraph, TubeLamp, TubeModel, ViewArea, WeaponsModel,
    WeaponsTube,
};
use opensh_ui::placement::Viewport;
use opensh_ui::recognition::BookPage;
use opensh_ui::screens::Input;
use opensh_ui::tree::{CanvasPolicy, Rect};
use opensh_vfs::Vfs;

use crate::campaign::career::PatrolRequest;
use crate::controls::{Action, FireControl, FireSpec};
use crate::session::{MS_TO_KNOTS, MissionInfo};
use crate::tdc_panel::{AttackAction, AttackContext, AttackUi, TargetPick};
use crate::view::{View, ViewMode};
use opensh_gamesound::events::{EventLog, SupplyReport};
use opensh_sim::orders::HARD_RUDDER_DEG;

mod log_lines;
pub use log_lines::LogLines;

mod crew_image;
mod model;
mod ops;
mod stations;
pub use crew_image::*;
pub use model::*;
pub use ops::*;
pub use stations::*;

/// Log lines handed to the HUD (it shows the newest and scrolls back through these).
const LOG_LINES: usize = 40;
/// Sun elevation below which the optics and maps use the night lighting (degrees; civil
/// dusk, our choice).
pub const NIGHT_SUN_ELEVATION: f64 = -6.0;
/// Side of the generated circular mask texture (pixels).
const MASK_SIZE: u32 = 512;

/// Everything the HUD shows besides the snapshot.
#[derive(Debug, Clone, Copy)]
pub struct HudContext<'a> {
    /// Newest snapshot.
    pub snapshot: &'a Snapshot,
    /// Mission info (clock).
    pub info: &'a MissionInfo,
    /// The station shown.
    pub station: Station,
    /// Requested time compression.
    pub compression: u32,
    /// Achieved compression (simulated seconds per wall second).
    pub effective: f64,
    /// Paused.
    pub paused: bool,
    /// The camera (optic zoom).
    pub view: &'a View,
    /// Torpedo settings (the selected tube without a TDC).
    pub fire: &'a FireControl,
    /// Attack stations (identified ship, recognition manual).
    pub attack: &'a AttackUi,
    /// Message log (reports' wording, visibility).
    pub log: &'a EventLog,
    /// The message log's lines as the HUD shows them ([`LogLines`]).
    pub log_lines: &'a SharedList<LogLine>,
    /// Night lighting.
    pub night: bool,
    /// Chronometer stopwatch (seconds).
    pub chronometer: f32,
    /// Mission orders, if the mission has a briefing.
    pub orders: Option<&'a OrdersModel>,
    /// The original recognition manual's pages (`opensh_ui::recognition::load_book`).
    pub book: &'a [BookPage],
    /// The captain's log entries the player wrote.
    pub captains_log: &'a SharedList<String>,
    /// Radio messages, newest last.
    pub radio: &'a SharedList<LogLine>,
    /// The player's gun stations (the gun pages).
    pub guns: &'a [opensh_sim::guns::StationView],
    /// The attack map's scale bar (layout pixels, metres; `MapState::attack_scale_bar`).
    pub attack_scale: Option<(f64, f64)>,
    /// The TDC's target on the attack map (screen x, y, course in degrees;
    /// `MapState::attack_target_on_screen`).
    pub attack_target: Option<(f64, f64, f64)>,
}

/// What shows under the HUD pages.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Under {
    /// The 3D view, as is (command room, bridge, 2D pages with their own art).
    Scene,
    /// The 3D view only through the optic's opening.
    Optic(ViewArea),
    /// The image set with [`GameHud::set_under`] (maps, crew screen) over the 3D view.
    Image,
}

/// The HUD of a game: the loaded interface, the binding and its GPU textures.
#[derive(Debug)]
pub struct GameHud {
    /// The interface (layout, textures, fonts, strings).
    pub ui: Ui,
    /// The HUD binding.
    pub hud: Hud,
    /// The original recognition manual's pages.
    pub book: Vec<BookPage>,
    /// The text language it was loaded in (a HUD kept for the next mission is reused only
    /// in the same language).
    pub lang: String,
    gpu: GpuUi,
    mask: Option<UiTextureHandle>,
    under: Option<(UiTextureHandle, u32, u32)>,
    /// The pixels last written into `under`'s texture: a redraw uploads only the row bands
    /// that differ from them ([`changed_rows`]).
    under_shadow: Vec<u8>,
    commands: Vec<UiCommand>,
    /// The event camera's window and icons over the HUD ([`Self::set_event_cam`]).
    event_cam: Option<EventCamHud>,
    /// The periscope eyepiece's lens water (set each frame by the game).
    pub eyepiece: crate::eyepiece::Eyepiece,
    /// The message log's lines, kept between frames ([`HudContext::log_lines`]).
    pub log_lines: LogLines,
}

/// The event camera as the HUD shows it ([`GameHud::set_event_cam`]).
#[derive(Debug, Clone)]
pub struct EventCamHud {
    /// The window (border and close button) with the picture: the renderer's secondary
    /// view texture and its size; `None` while the window is closed.
    pub window: Option<(crate::event_cam::WindowLayout, UiTextureHandle, (u32, u32))>,
    /// The torpedo icons.
    pub icons: Vec<opensh_ui::draw::DrawCmd>,
}

impl GameHud {
    /// Loads the interface of `roots` in the text language `lang` and binds the HUD.
    pub fn load(roots: &[PathBuf], lang: &str) -> Result<GameHud> {
        let vfs = Vfs::shared(roots.to_vec()).context("opening data roots for the HUD")?;
        let book = opensh_ui::recognition::load_book(&vfs, lang);
        let ui = Ui::load(vfs, lang, CanvasPolicy::Auto).context("loading the interface")?;
        let hud = Hud::new(&ui);
        Ok(GameHud {
            ui,
            hud,
            book,
            lang: lang.to_string(),
            gpu: GpuUi::default(),
            mask: None,
            under: None,
            under_shadow: Vec::new(),
            commands: Vec::new(),
            event_cam: None,
            eyepiece: Default::default(),
            log_lines: LogLines::default(),
        })
    }

    /// The textures not loaded yet that the HUD shows at `stations`: the pages' bitmaps
    /// and font atlases, the damage sprites of boat type `boat_type` ([`boat_type`]), the
    /// event camera's window and torpedo icons. Decode them anywhere
    /// ([`opensh_ui::assets::decode_textures`], a worker thread behind the loading screen)
    /// and hand them to [`Self::finish_preload`] (`documentation/ui/gpu-backend.md`, "Preloading"). A
    /// HUD kept from an earlier mission has most of them already.
    pub fn preload_paths(&self, stations: &[Station], boat_type: usize) -> Vec<String> {
        let mut keys = self.hud.preload_paths(&self.ui, stations, boat_type);
        if let Some(page) = self.ui.tree.find_page(crate::event_cam::PAGE) {
            for k in self.ui.preload_paths(&[page], [crate::event_cam::ICON]) {
                if !keys.contains(&k) {
                    keys.push(k);
                }
            }
        }
        keys
    }

    /// Adds the textures decoded for `keys` ([`Self::preload_paths`]), loads the fonts and
    /// puts every interface texture on the GPU, with the optics' mask: a first switch to
    /// a station then loads and uploads nothing. Returns the number of textures added.
    pub fn finish_preload(
        &mut self,
        renderer: &mut Renderer,
        keys: Vec<String>,
        decoded: Vec<Result<opensh_ui::assets::Texture, String>>,
    ) -> usize {
        let added = self.add_preloaded(keys, decoded);
        while !self.upload_step(renderer, std::time::Duration::MAX) {}
        added
    }

    /// The first half of [`Self::finish_preload`]: adds the decoded textures and loads the
    /// fonts; [`Self::upload_step`] then puts them on the GPU. Returns the number added.
    pub fn add_preloaded(
        &mut self,
        keys: Vec<String>,
        decoded: Vec<Result<opensh_ui::assets::Texture, String>>,
    ) -> usize {
        self.ui.add_preloaded(keys, decoded)
    }

    /// Adds textures decoded for `keys` elsewhere (a part of [`Self::preload_paths`]'s,
    /// in their order) without the fonts ([`Self::add_preloaded`] loads them). Returns the
    /// number added.
    pub fn add_decoded(
        &mut self,
        keys: Vec<String>,
        decoded: Vec<Result<opensh_ui::assets::Texture, String>>,
    ) -> usize {
        self.ui.textures.add_decoded(keys, decoded)
    }

    /// Uploads the interface's textures not on the GPU yet for about `budget` (at least
    /// one), so the loading screen keeps drawing; once all were tried, adds the optics'
    /// mask. Each uploaded texture's pixels are freed. True when done.
    pub fn upload_step(&mut self, renderer: &mut Renderer, budget: std::time::Duration) -> bool {
        if !self.upload_some(renderer, budget) {
            return false;
        }
        if self.mask.is_none() {
            self.mask = renderer
                .add_ui_texture(&[circle_mask(MASK_SIZE)])
                .inspect_err(|e| tracing::warn!("hud: optic mask: {e}"))
                .ok();
        }
        true
    }

    /// Uploads the interface's textures not on the GPU yet for about `budget` (at least
    /// one) and frees the pixels of those on the GPU; true when every texture was tried
    /// (one that fails stays off the GPU).
    pub fn upload_some(&mut self, renderer: &mut Renderer, budget: std::time::Duration) -> bool {
        let start = std::time::Instant::now();
        let gpu = &self.gpu;
        let ids: Vec<opensh_ui::assets::TextureId> = (0..self.ui.textures.len())
            .map(|i| opensh_ui::assets::TextureId(i as u32))
            .filter(|&id| !gpu.is_uploaded(id))
            .collect();
        let (count, mut tried) = (ids.len(), 0);
        self.gpu.upload_ids(
            renderer,
            &self.ui.textures,
            ids.into_iter().take_while(|_| {
                let go = tried == 0 || start.elapsed() < budget;
                tried += usize::from(go);
                go
            }),
        );
        // The pixels on the GPU are not needed again (`documentation/ui/gpu-backend.md`).
        let gpu = &self.gpu;
        self.ui.textures.release_pixels(|id| gpu.is_uploaded(id));
        tried == count
    }

    /// Whether every texture of the HUD's interface is on the GPU (after [`Self::finish_preload`]
    /// a station switch uploads nothing).
    pub fn all_uploaded(&self) -> bool {
        (0..self.ui.textures.len())
            .all(|i| self.gpu.is_uploaded(opensh_ui::assets::TextureId(i as u32)))
    }

    /// Fills the HUD from `model` (kept by the HUD, not copied) and draws it at `width` ×
    /// `height` (hit tests use this draw). The station's pages are left out where OpenSH
    /// draws its own screen.
    pub fn frame(&mut self, model: HudModel, width: u32, height: u32) -> DrawList {
        let (station, crew, damage) = (model.station, model.crew.is_some(), model.damage.is_some());
        self.hud.update(&self.ui, model);
        let viewport = Viewport::new(width, height);
        if replaces_pages(station, crew) {
            let own = opensh_ui::hud::stations::page_names(station);
            return self.hud.draw_except(&mut self.ui, viewport, own);
        }
        let mut list = self.hud.draw(&mut self.ui, viewport);
        if damage {
            self.draw_damage_clocks(&mut list, viewport);
        }
        list
    }

    /// The damage page's countdowns (`Hud::damage_clocks`, after the draw that placed the
    /// page): `mm:ss` in the layout's first font, fitted to the clock's place (flooding in
    /// light blue, repairs in amber; *our colours*: the layout has no text items there).
    fn draw_damage_clocks(&mut self, list: &mut DrawList, viewport: Viewport) {
        let clocks = self.hud.damage_clocks(&self.ui, viewport);
        if clocks.is_empty() {
            return;
        }
        let ui = &mut self.ui;
        let ids: Vec<u32> = ui.tree.layout.items.iter().filter_map(|i| i.font).collect();
        let font = ids.into_iter().find_map(|id| {
            ui.fonts
                .load(&ui.vfs, &ui.tree.layout, &mut ui.textures, id)
                .cloned()
        });
        let Some(font) = font else {
            return;
        };
        for c in clocks {
            let scale = (c.rect.h / font.line_height.max(1.0)).clamp(0.5, 3.0);
            let tint = if c.flooding {
                [150, 200, 255, 255]
            } else {
                [255, 200, 90, 255]
            };
            // Centred both ways (`TextFlags` bits 0 and 2).
            let style = opensh_ui::draw::TextStyle::new(1 | 4, scale, tint);
            opensh_ui::draw::layout_text(&font, &c.text, c.rect, &style, &mut list.cmds);
        }
    }

    /// Advances the slide-out panels by `dt` wall seconds.
    pub fn tick(&mut self, dt: f32) {
        self.hud.tick(dt);
    }

    /// The map station's chart area and tool buttons of the last draw.
    pub fn map_view(&self) -> Option<MapView> {
        self.hud.map_view(&self.ui)
    }

    /// The optic opening of the last frame.
    pub fn view_area(&self) -> Option<ViewArea> {
        self.hud.view_area(&self.ui)
    }

    /// Feeds one input; whether the HUD used it, the player's commands and the 2D pages'
    /// commands.
    pub fn input(&mut self, input: &Input) -> (bool, Vec<HudCommand>, Vec<PageCommand>) {
        let used = self.hud.handle(&self.ui, input);
        (
            used,
            self.hud.take_commands(),
            self.hud.take_page_commands(),
        )
    }

    /// The TDC page's pattern-dial orders and the damage page's orders since the last
    /// call.
    pub fn take_extra(&mut self) -> (Vec<AttackCommand>, Vec<DamageCommand>) {
        (
            self.hud.take_attack_commands(),
            self.hud.take_damage_commands(),
        )
    }

    /// Sets (or clears) the image drawn under the HUD for [`Under::Image`]. An image of the
    /// size already shown is written into the same texture (no new texture or bind group;
    /// the 2D layer re-records with it); another size replaces the texture.
    pub fn set_under(&mut self, renderer: &mut Renderer, image: Option<&RgbaImage>) {
        let Some(img) = image else {
            if let Some((old, ..)) = self.under.take() {
                renderer.remove_ui_texture(old);
            }
            self.under_shadow = Vec::new();
            return;
        };
        let size = (img.width, img.height);
        // The same size: only the row bands that changed since the last upload (the map's
        // chart stays, its marks move; a full-screen upload took 4 ms at 1080p).
        if let Some((h, w, hh)) = self.under
            && (w, hh) == size
            && self.under_shadow.len() == img.pixels.len()
        {
            let row_bytes = img.width as usize * 4;
            let mut ok = true;
            for rows in changed_rows(&self.under_shadow, &img.pixels, row_bytes, UNDER_BAND) {
                ok &= renderer.write_ui_texture_rows(h, size, &img.pixels, rows.clone());
                let bytes = rows.start as usize * row_bytes..rows.end as usize * row_bytes;
                self.under_shadow[bytes.clone()].copy_from_slice(&img.pixels[bytes]);
            }
            if ok {
                return;
            }
        }
        if let Some((old, ..)) = self.under.take() {
            renderer.remove_ui_texture(old);
        }
        let level = MipLevel {
            width: img.width,
            height: img.height,
            pixels: img.pixels.clone(),
        };
        match renderer.add_ui_texture(std::slice::from_ref(&level)) {
            Ok(h) => {
                self.under = Some((h, img.width, img.height));
                self.under_shadow = level.pixels;
            }
            Err(e) => {
                self.under_shadow = Vec::new();
                tracing::warn!("hud: map/crew image upload failed: {e}");
            }
        }
    }

    /// The event camera's window drawn from the layout for a `width`×`height` screen.
    pub fn event_cam_window(
        &mut self,
        width: u32,
        height: u32,
    ) -> Option<crate::event_cam::WindowLayout> {
        crate::event_cam::WindowLayout::draw(&mut self.ui, width, height)
    }

    /// Torpedo icons (one per entry, true for a steam torpedo) for a screen `height`
    /// lines high.
    pub fn event_cam_icons(
        &mut self,
        steam: &[bool],
        height: u32,
    ) -> Vec<opensh_ui::draw::DrawCmd> {
        crate::event_cam::icons(&mut self.ui, steam, height)
    }

    /// Sets (or clears) the event camera shown over the HUD by [`Self::present`].
    pub fn set_event_cam(&mut self, cam: Option<EventCamHud>) {
        self.event_cam = cam;
    }

    /// The event camera's close button, if its window shows.
    pub fn event_cam_close(&self) -> Option<Rect> {
        self.event_cam
            .as_ref()
            .and_then(|c| c.window.as_ref())
            .and_then(|w| w.0.close)
    }

    /// Sets the HUD as the renderer's interface layer over `under`.
    pub fn present(
        &mut self,
        renderer: &mut Renderer,
        list: &DrawList,
        under: Under,
        width: u32,
        height: u32,
    ) -> Result<()> {
        // Only what this frame draws goes to the GPU (turning items too: the GPU turns
        // them); the HUD is drawn on the GPU only, so the uploaded images need no CPU copy.
        let mut used: Vec<_> = textures_of(&list.cmds).collect();
        if let Some(cam) = &self.event_cam {
            if let Some((layout, ..)) = &cam.window {
                used.extend(textures_of(&layout.list.cmds));
            }
            used.extend(textures_of(&cam.icons));
        }
        if self.gpu.upload_ids(renderer, &self.ui.textures, used) > 0 {
            let gpu = &self.gpu;
            self.ui.textures.release_pixels(|id| gpu.is_uploaded(id));
        }
        // Mip chains for what this frame draws smaller than its size.
        self.gpu.add_mips(renderer, &self.ui.textures, &list.cmds);
        if let Some(cam) = &self.event_cam {
            if let Some((layout, ..)) = &cam.window {
                self.gpu
                    .add_mips(renderer, &self.ui.textures, &layout.list.cmds);
            }
            self.gpu.add_mips(renderer, &self.ui.textures, &cam.icons);
        }
        let mut out = std::mem::take(&mut self.commands);
        out.clear();
        let (w, h) = (width as f32, height as f32);
        match under {
            Under::Scene => {}
            Under::Image => {
                if let Some((t, iw, ih)) = self.under {
                    out.push(UiCommand::Image {
                        texture: t,
                        src: UiRect::new(0.0, 0.0, iw as f32, ih as f32),
                        dst: UiRect::new(0.0, 0.0, w, h),
                        tint: [255; 4],
                        clip: None,
                    });
                }
            }
            Under::Optic(area) => {
                // Black around the opening (the pages may leave the sides open).
                let r = area.rect;
                let (x0, y0) = (r.x.clamp(0.0, w), r.y.clamp(0.0, h));
                let (x1, y1) = ((r.x + r.w).clamp(0.0, w), (r.y + r.h).clamp(0.0, h));
                let black = [0, 0, 0, 255];
                for dst in [
                    UiRect::new(0.0, 0.0, w, y0),
                    UiRect::new(0.0, y1, w, h - y1),
                    UiRect::new(0.0, y0, x0, y1 - y0),
                    UiRect::new(x1, y0, w - x1, y1 - y0),
                ] {
                    if dst.w > 0.0 && dst.h > 0.0 {
                        out.push(UiCommand::Fill { dst, color: black });
                    }
                }
                // Lens water, under the page (its cover and reticle on top).
                let lens = UiRect::new(r.x, r.y, r.w, r.h);
                out.extend(self.eyepiece.commands(renderer, lens));
                if area.circular {
                    if self.mask.is_none() {
                        self.mask = renderer
                            .add_ui_texture(&[circle_mask(MASK_SIZE)])
                            .inspect_err(|e| tracing::warn!("hud: optic mask: {e}"))
                            .ok();
                    }
                    if let Some(m) = self.mask {
                        let d = r.w.min(r.h);
                        out.push(UiCommand::Image {
                            texture: m,
                            src: UiRect::new(0.0, 0.0, MASK_SIZE as f32, MASK_SIZE as f32),
                            dst: UiRect::new(r.x + (r.w - d) / 2.0, r.y + (r.h - d) / 2.0, d, d),
                            tint: [255; 4],
                            clip: None,
                        });
                    }
                }
            }
        }
        out.extend(self.gpu.commands(list));
        // The event camera over the HUD: the picture, then its border and button.
        if let Some(cam) = &self.event_cam {
            if let Some((layout, picture, (pw, ph))) = &cam.window {
                let r = layout.picture;
                out.push(UiCommand::Image {
                    texture: *picture,
                    src: UiRect::new(0.0, 0.0, *pw as f32, *ph as f32),
                    dst: UiRect::new(r.x, r.y, r.w, r.h),
                    tint: [255; 4],
                    clip: None,
                });
                out.extend(self.gpu.commands(&layout.list));
            }
            if !cam.icons.is_empty() && !crate::event_cam::layout_shows_icons(&self.ui, list) {
                out.extend(self.gpu.commands(&DrawList {
                    cmds: cam.icons.clone(),
                    placed: Vec::new(),
                }));
            }
        }
        let result = renderer.set_ui(Some(&UiFrame {
            width,
            height,
            commands: &out,
        }));
        self.commands = out;
        result.context("setting the HUD layer")
    }

    /// Bytes of the interface textures on the GPU (the levels there).
    pub fn texture_bytes(&self) -> usize {
        self.gpu.bytes()
    }

    /// The interface textures on the GPU: path, width, height and bytes of the levels there
    /// (memory reports, `crate::memory::log_hud_textures`).
    pub fn texture_list(&self) -> Vec<(String, u32, u32, usize)> {
        let textures = &self.ui.textures;
        (0..textures.len() as u32)
            .map(opensh_ui::assets::TextureId)
            .filter(|&id| self.gpu.is_uploaded(id))
            .filter_map(|id| {
                let t = textures.get(id)?;
                let bytes = self.gpu.texture_bytes(id, textures);
                Some((t.path.clone(), t.width(), t.height(), bytes))
            })
            .collect()
    }

    /// Frees the GPU images of the map and the mask (the interface textures stay with the
    /// renderer for the next mission) and resets the HUD's state for the next mission.
    pub fn release(&mut self, renderer: &mut Renderer) {
        self.set_under(renderer, None);
        if let Some(m) = self.mask.take() {
            renderer.remove_ui_texture(m);
        }
        self.eyepiece.release(renderer);
        // The next mission gets the HUD as loaded: no page, dialog, scroll position, dial
        // or slide of this one (the interface's textures and fonts stay loaded).
        self.hud = Hud::new(&self.ui);
        self.commands.clear();
        self.event_cam = None;
    }
}

/// A salvo preset as the knob's face shows it: the tubes in the data's order, in Roman
/// numerals ("I, III, II, IV"); empty for an empty position.
fn salvo_label(p: &opensh_sim::weapons::SalvoPreset) -> String {
    const ROMAN: [&str; 16] = [
        "I", "II", "III", "IV", "V", "VI", "VII", "VIII", "IX", "X", "XI", "XII", "XIII", "XIV",
        "XV", "XVI",
    ];
    p.tubes()
        .iter()
        .map(|&t| ROMAN[usize::from(t).min(15)])
        .collect::<Vec<_>>()
        .join(", ")
}

/// Rows per band compared and uploaded by [`GameHud::set_under`].
const UNDER_BAND: usize = 16;

/// The row ranges of an image (`row_bytes` per row) where `new` differs from `old`, in
/// bands of `band` rows, neighbouring changed bands merged: the rows to upload again.
fn changed_rows(
    old: &[u8],
    new: &[u8],
    row_bytes: usize,
    band: usize,
) -> Vec<std::ops::Range<u32>> {
    let mut out: Vec<std::ops::Range<u32>> = Vec::new();
    if row_bytes == 0 || band == 0 {
        return out;
    }
    let step = row_bytes * band;
    for (k, (a, b)) in old.chunks(step).zip(new.chunks(step)).enumerate() {
        if a == b {
            continue;
        }
        let start = (k * band) as u32;
        let end = start + (b.len() / row_bytes) as u32;
        match out.last_mut() {
            Some(last) if last.end == start => last.end = end,
            _ => out.push(start..end),
        }
    }
    out
}

#[cfg(test)]
mod tests;
