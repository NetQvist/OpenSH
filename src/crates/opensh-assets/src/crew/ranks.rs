//! Rank patches: `Ranks.ini` next to the body (`notes/content/presentation/interior-and-crew.md`,
//! "Ranks.ini") cuts sprites out of the rank atlas (`TgaFile`, `Rank_Deco_ND.tga`) into a
//! destination texture that the body's `Rank_Deco` material shows.
//!
//! Per `[RANK n]`: `SDim` (source cell size) and `SCrop0..k` (cell offsets) in atlas
//! fractions, `DDim`/`DCrop` (size and offset in the destination, fractions) and an optional
//! `Rot` (quarter turns counter-clockwise). Ranks 0–6 are decorations, 7 / 8 / 9 the
//! officer, petty-officer and seaman insignia (cell = the man's `Grad` within his kind:
//! grades 6–8, 3–5, 0–2), 10 the qualifications (cell = `Qualification0`).
//!
//! The body's patch faces map into the destination (their UVs fall in the `DCrop` slots).
//! The destination's size is not stored. *Likely*: a 16 : 1 strip, so that the square
//! source cells (32 × 32 pixels) fill the 1/16-wide slots and the rotated shoulder boards
//! (16 × 64 → 64 × 16) fill the officer's 1/8 × 1/2 slot exactly; OpenSH composes it at
//! 32 pixels high (the atlas's cell height). Pixels no sprite covers are transparent.

use opensh_formats::ini::{Comments, Ini, Section};
use opensh_vfs::Vfs;

use super::CrewLook;
use crate::TextureAsset;

/// Height of the composed destination (pixels; *our choice*: the atlas's cell height).
pub const DEST_HEIGHT: u32 = 32;
/// Width : height of the destination (*Likely*, see the module documentation).
pub const DEST_ASPECT: u32 = 16;

/// One `[RANK n]` block.
#[derive(Debug, Clone, PartialEq)]
pub struct RankEntry {
    /// `DDim`: destination size (fractions).
    pub dest_dim: [f32; 2],
    /// `DCrop`: destination offset (fractions).
    pub dest_crop: [f32; 2],
    /// `SDim`: source cell size (fractions of the atlas).
    pub src_dim: [f32; 2],
    /// `SCrop0..`: source cell offsets.
    pub cells: Vec<[f32; 2]>,
    /// `Rot`: quarter turns counter-clockwise.
    pub rot: u8,
}

/// The rank table of a body.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct RankTable {
    /// Entries by rank number.
    pub ranks: Vec<Option<RankEntry>>,
}

/// Rank numbers of the insignia.
pub const OFFICER: usize = 7;
/// Petty officer insignia.
pub const PETTY_OFFICER: usize = 8;
/// Seaman insignia.
pub const SEAMAN: usize = 9;
/// Qualification patches.
pub const QUALIFICATION: usize = 10;

fn pair(s: &Section, key: &str) -> Option<[f32; 2]> {
    let v = s.get(key)?;
    let mut it = v.split(',').map(|x| x.trim().parse::<f32>().ok());
    Some([it.next()??, it.next()??])
}

impl RankTable {
    /// Parses a `Ranks.ini` text.
    pub fn parse(ini: &Ini) -> RankTable {
        let mut ranks: Vec<Option<RankEntry>> = Vec::new();
        for s in &ini.sections {
            let Some(n) = s
                .name
                .trim()
                .strip_prefix("RANK ")
                .and_then(|n| n.trim().parse::<usize>().ok())
            else {
                continue;
            };
            let (Some(dest_dim), Some(dest_crop), Some(src_dim)) =
                (pair(s, "DDim"), pair(s, "DCrop"), pair(s, "SDim"))
            else {
                continue;
            };
            let cells: Vec<[f32; 2]> = (0..16)
                .map_while(|k| pair(s, &format!("SCrop{k}")))
                .collect();
            let rot = s.get_i64("Rot").unwrap_or(0).rem_euclid(4) as u8;
            if n >= ranks.len() {
                ranks.resize(n + 1, None);
            }
            ranks[n] = Some(RankEntry {
                dest_dim,
                dest_crop,
                src_dim,
                cells,
                rot,
            });
        }
        RankTable { ranks }
    }

    /// Reads a `Ranks.ini`; `None` when missing or without entries.
    pub fn load(vfs: &Vfs, path: &str) -> Option<RankTable> {
        let bytes = vfs.read(path).ok()?;
        let t = RankTable::parse(&Ini::parse(&bytes, Comments::Inline));
        t.ranks.iter().any(Option::is_some).then_some(t)
    }

    /// The (rank, cell) sprites of a look in drawing order: his qualification, then the
    /// insignia of his grade. The seaman's insignia and the qualification share one slot
    /// in the data; which one shows there is not stored (*our choice*: the insignia, drawn
    /// last).
    pub fn sprites(look: &CrewLook) -> Vec<(usize, usize)> {
        let g = usize::from(look.grade.min(8));
        let mut out = Vec::new();
        if let Some(q) = look.qualification {
            out.push((QUALIFICATION, usize::from(q)));
        }
        out.push(match g {
            6.. => (OFFICER, g - 6),
            3..=5 => (PETTY_OFFICER, g - 3),
            _ => (SEAMAN, g),
        });
        out
    }

    /// The destination texture of a look, cut from `atlas`.
    pub fn compose(&self, atlas: &TextureAsset, look: &CrewLook) -> TextureAsset {
        let (w, h) = (DEST_HEIGHT * DEST_ASPECT, DEST_HEIGHT);
        let mut rgba = vec![0u8; (w * h * 4) as usize];
        for (rank, cell) in Self::sprites(look) {
            let Some(Some(e)) = self.ranks.get(rank) else {
                continue;
            };
            let Some(src) = e.cells.get(cell).or(e.cells.first()) else {
                continue;
            };
            blit(atlas, e, *src, &mut rgba, w, h);
        }
        TextureAsset {
            name: format!("rank_patch_g{}_q{:?}", look.grade, look.qualification),
            width: w,
            height: h,
            rgba,
            ..TextureAsset::default()
        }
    }
}

/// Copies one source cell into its destination slot (nearest sample, turned by `Rot`).
fn blit(atlas: &TextureAsset, e: &RankEntry, src: [f32; 2], out: &mut [u8], w: u32, h: u32) {
    let (aw, ah) = (atlas.width as f32, atlas.height as f32);
    if aw <= 0.0 || ah <= 0.0 || atlas.rgba.len() < (atlas.width * atlas.height * 4) as usize {
        return;
    }
    let x0 = (e.dest_crop[0] * w as f32).round() as i64;
    let y0 = (e.dest_crop[1] * h as f32).round() as i64;
    let dw = (e.dest_dim[0] * w as f32).round().max(1.0) as i64;
    let dh = (e.dest_dim[1] * h as f32).round().max(1.0) as i64;
    for dy in 0..dh {
        for dx in 0..dw {
            let (x, y) = (x0 + dx, y0 + dy);
            if x < 0 || y < 0 || x >= i64::from(w) || y >= i64::from(h) {
                continue;
            }
            // Destination fraction in the slot, turned back into the source cell.
            let (u, v) = ((dx as f32 + 0.5) / dw as f32, (dy as f32 + 0.5) / dh as f32);
            let (su, sv) = match e.rot {
                // Counter-clockwise quarter turns of the source.
                1 => (1.0 - v, u),
                2 => (1.0 - u, 1.0 - v),
                3 => (v, 1.0 - u),
                _ => (u, v),
            };
            let sx = ((src[0] + su * e.src_dim[0]) * aw).floor() as i64;
            let sy = ((src[1] + sv * e.src_dim[1]) * ah).floor() as i64;
            let sx = sx.clamp(0, i64::from(atlas.width) - 1) as usize;
            let sy = sy.clamp(0, i64::from(atlas.height) - 1) as usize;
            let si = (sy * atlas.width as usize + sx) * 4;
            let di = (y as usize * w as usize + x as usize) * 4;
            out[di..di + 4].copy_from_slice(&atlas.rgba[si..si + 4]);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::crew::FigureSet;

    const TEXT: &str = "[RANKS]\nRanksNo=3\n\
        [RANK 7] ;Officer\nRot=3 ; ccw\nDDim=0.125,0.5\nDCrop=0.5,0.25\nSDim=0.25,0.5\nSCrop0=0,0\nSCrop1=0.25,0\nSCrop2=0.5,0\n\
        [RANK 9] ;Seaman\nDDim=0.0625,1\nDCrop=0.75,0\nSDim=0.25,0.5\nSCrop0=0,0.5\nSCrop1=0.25,0.5\nSCrop2=0.5,0.5\n\
        [RANK 10]\nDDim=0.0625,1\nDCrop=0.75,0\nSDim=0.25,0.5\nSCrop0=0.75,0.5 ;Tower\n";

    fn look(grade: u8, qualification: Option<u8>) -> CrewLook {
        CrewLook {
            set: FigureSet::Sailor,
            head: 0,
            body: 0,
            skin: 0,
            helmet: false,
            grade,
            qualification,
        }
    }

    /// A 4 × 2 atlas: each pixel's red = its index.
    fn atlas() -> TextureAsset {
        TextureAsset {
            name: "a".into(),
            width: 4,
            height: 2,
            rgba: (0..8u8).flat_map(|i| [i * 10, 0, 0, 255]).collect(),
            ..TextureAsset::default()
        }
    }

    #[test]
    fn parses_entries_and_picks_cells_by_grade() {
        let t = RankTable::parse(&Ini::parse_str(TEXT, Comments::Inline));
        let officer = t.ranks[OFFICER].as_ref().unwrap();
        assert_eq!(officer.rot, 3);
        assert_eq!(officer.cells.len(), 3);
        assert_eq!(
            t.ranks[QUALIFICATION].as_ref().unwrap().cells,
            [[0.75, 0.5]]
        );
        assert!(t.ranks[8].is_none());
        assert_eq!(RankTable::sprites(&look(7, None)), [(OFFICER, 1)]);
        assert_eq!(RankTable::sprites(&look(4, Some(2))), [(10, 2), (8, 1)]);
        assert_eq!(RankTable::sprites(&look(2, None)), [(SEAMAN, 2)]);
    }

    #[test]
    fn composes_cells_into_their_slots() {
        let t = RankTable::parse(&Ini::parse_str(TEXT, Comments::Inline));
        // A seaman of grade 1: atlas cell (0.25, 0.5) = pixel (1, 1), index 5.
        let tex = t.compose(&atlas(), &look(1, None));
        assert_eq!((tex.width, tex.height), (512, 32));
        let px = |x: u32, y: u32| {
            let i = ((y * tex.width + x) * 4) as usize;
            [tex.rgba[i], tex.rgba[i + 3]]
        };
        assert_eq!(px(390, 10), [50, 255]);
        // Outside the slots: transparent.
        assert_eq!(px(10, 10), [0, 0]);
        // An officer's turned cell lands in his slot.
        let tex = t.compose(&atlas(), &look(6, None));
        let i = ((16 * 512 + 290) * 4) as usize;
        assert_eq!(tex.rgba[i + 3], 255);
    }
}
