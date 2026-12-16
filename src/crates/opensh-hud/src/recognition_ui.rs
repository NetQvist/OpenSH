//! The recognition manual (manual p. 17, 39; observed: `notes/observed/ui/stations.md`,
//! "Recognition manual panel"): one page per ship class with its side silhouette and data
//! (length / beam, tonnage / speed, draught / mast). Identifying a ship ("tick" on its page)
//! writes its mast height onto the notepad for the stadimeter.
//!
//! Pages: the Sea units with a silhouette, in the order of `opensh_ui::recognition::load_book`
//! (merchants first, then by `UnitType` and class id); props without one (buoys, icebergs,
//! barriers) get no page and are no contacts either (`ShipParams::contact`). Class figures
//! from `ShipParams`; the silhouette is the unit folder's `<folder>_sil.tga`, decoded through
//! `opensh_assets::TextureLibrary` when a page is first shown. Display names and
//! nationalities are not available to the game yet (the pages show the class id).

use opensh_gamesound::messages::{Messages, id};
use opensh_player::text_ids as tx;
use std::collections::HashMap;
use std::sync::Arc;

use opensh_assets::{TextureAsset, TextureLibrary};
use opensh_render::overlay::{GLYPH, OverlayCanvas};
use opensh_sim::data::{self, UnitCatalog};
use opensh_sim::state::ClassParams;
use opensh_vfs::Vfs;

use crate::tdc_panel::{AttackAction, Button, draw_button};
use opensh_core::units::MS_TO_KNOTS;

const PAPER: [u8; 4] = [222, 212, 186, 235];
const INK: [u8; 4] = [40, 32, 24, 255];
const FRAME: [u8; 4] = [92, 58, 34, 245];

/// One page: a ship class.
#[derive(Debug, Clone, PartialEq)]
pub struct ShipPage {
    /// Class id (as missions and snapshots name it).
    pub class: String,
    /// Merchant or civilian (`UnitType` 100–105).
    pub merchant: bool,
    /// Length overall (m).
    pub length: f64,
    /// Beam (m).
    pub beam: f64,
    /// Draught (m).
    pub draught: f64,
    /// Mast height above the waterline (m): the data's `Mast`, else an estimate.
    pub mast: f64,
    /// The mast height is the estimate (0.15 × length + 8 m, 8–45 m; the damage model's).
    pub mast_estimated: bool,
    /// Displacement in tonnes.
    pub tonnage: f64,
    /// Top speed (m/s).
    pub max_speed: f64,
    /// Virtual path of the silhouette image.
    pub silhouette: String,
    /// Path the texture lookup starts from (the unit cfg).
    pub source: String,
}

/// The recognition manual: pages, the open page and decoded silhouettes.
#[derive(Debug, Default)]
pub struct RecognitionBook {
    pages: Vec<ShipPage>,
    /// The book is shown.
    pub open: bool,
    /// Current page index.
    pub page: usize,
    silhouettes: HashMap<usize, Option<Arc<TextureAsset>>>,
    textures: TextureLibrary,
}

/// Estimated mast height for a class without one (same rule as the damage model's height).
pub fn estimated_mast(length: f64) -> f64 {
    (0.15 * length + 8.0).clamp(8.0, 45.0)
}

impl RecognitionBook {
    /// Builds the pages of the data's recognition manual: the classes and order of
    /// `opensh_ui::recognition::load_book` (Sea units with a silhouette; buoys, icebergs and
    /// other props have none), figures from the class data (classes that fail to load are
    /// skipped with a debug log); the class names in the text language `lang`.
    pub fn load(vfs: &Vfs, lang: &str) -> Self {
        let start = std::time::Instant::now();
        let catalog = UnitCatalog::build(vfs);
        let pages: Vec<ShipPage> = opensh_ui::recognition::load_book(vfs, lang)
            .iter()
            .filter_map(|b| catalog.find(&b.class))
            .filter(|e| e.in_recognition_manual(vfs))
            .filter_map(|e| {
                let class = data::load_entry(vfs, e)
                    .map_err(|err| tracing::debug!("recognition: {}: {err}", e.class_name))
                    .ok()?;
                let ClassParams::Ship(p) = class.params else {
                    return None;
                };
                if p.unit_type < 0 {
                    return None;
                }
                Some(ShipPage {
                    class: e.class_name.clone(),
                    merchant: p.is_merchant(),
                    length: p.hull.length,
                    beam: p.hull.beam,
                    draught: p.hull.draught,
                    mast: p.mast.unwrap_or_else(|| estimated_mast(p.hull.length)),
                    mast_estimated: p.mast.is_none(),
                    tonnage: p.mass / 1000.0,
                    max_speed: p.max_speed(),
                    silhouette: e.silhouette(),
                    source: e.cfg.clone(),
                })
            })
            .collect();
        tracing::info!(
            "recognition manual: {} pages in {:.0?}",
            pages.len(),
            start.elapsed()
        );
        Self::from_pages(pages)
    }

    /// A book with the given pages (tests).
    pub fn from_pages(pages: Vec<ShipPage>) -> Self {
        Self {
            pages,
            ..Self::default()
        }
    }

    /// Number of pages.
    pub fn len(&self) -> usize {
        self.pages.len()
    }

    /// No pages (no data).
    pub fn is_empty(&self) -> bool {
        self.pages.is_empty()
    }

    /// A page.
    pub fn get(&self, index: usize) -> Option<&ShipPage> {
        self.pages.get(index)
    }

    /// The open page.
    pub fn current(&self) -> Option<&ShipPage> {
        self.pages.get(self.page)
    }

    /// The page of a class id (case-insensitive).
    pub fn find(&self, class: &str) -> Option<usize> {
        self.pages
            .iter()
            .position(|p| p.class.eq_ignore_ascii_case(class))
    }

    /// Turns `delta` pages (wraps).
    pub fn turn(&mut self, delta: i32) {
        let n = self.pages.len() as i64;
        if n > 0 {
            self.page = (self.page as i64 + i64::from(delta)).rem_euclid(n) as usize;
        }
    }

    /// Decodes the open page's silhouette if not done yet (call before drawing).
    pub fn prepare(&mut self, vfs: &Vfs) {
        if !self.open || self.silhouettes.contains_key(&self.page) {
            return;
        }
        let Some(p) = self.pages.get(self.page) else {
            return;
        };
        let name = p.silhouette.rsplit('/').next().unwrap_or("").to_string();
        let image = self.textures.resolve(vfs, &name, &p.source, None);
        self.silhouettes.insert(self.page, image);
    }

    fn silhouette(&self, index: usize) -> Option<&TextureAsset> {
        self.silhouettes.get(&index)?.as_deref()
    }
}

/// Draws the open book in the rectangle (`x`, `y`, `w`, `h`), returns its buttons.
pub fn draw_book(
    c: &mut OverlayCanvas,
    m: &Messages,
    book: &RecognitionBook,
    identified: Option<usize>,
    rect: (i32, i32, i32, i32),
    scale: u32,
) -> Vec<Button> {
    let (x, y, w, h) = rect;
    let mut buttons = Vec::new();
    c.fill_rect(x - 4, y - 4, (w + 8) as u32, (h + 8) as u32, FRAME);
    c.fill_rect(x, y, w as u32, h as u32, PAPER);
    let g = (GLYPH * scale) as i32;
    let line = g + 4 * scale as i32;
    let pad = 6 * scale as i32;
    let Some(page) = book.current() else {
        c.text(x + pad, y + pad, m.text(tx::NO_SHIP_DATA), INK, scale);
        return buttons;
    };
    let ticked = identified == Some(book.page);
    let title = format!(
        "{}{}   ({} {}/{})",
        page.class,
        if ticked { m.text(tx::IDENTIFIED) } else { "" },
        m.text(if page.merchant {
            id::MERCHANT
        } else {
            id::WARSHIP
        }),
        book.page + 1,
        book.len()
    );
    c.text(x + pad, y + pad, &title, INK, scale);
    // Buttons down the right edge: close, previous, next, identify (observed layout).
    let bw = 4 * g;
    let bx = x + w - bw - pad;
    for (i, (label, action)) in [
        ("X", AttackAction::BookOpen(false)),
        ("<", AttackAction::BookTurn(-1)),
        (">", AttackAction::BookTurn(1)),
        (m.text(tx::IDENTIFY), AttackAction::Identify),
    ]
    .into_iter()
    .enumerate()
    {
        let by = y + pad + i as i32 * (g + 8 * scale as i32);
        buttons.push(draw_button(c, bx, by, label, action, scale));
    }
    // Silhouette box with a height grid every 5 m.
    let data_lines = 3;
    let sil_x = x + pad;
    let sil_y = y + pad + line + 2;
    let sil_w = bx - sil_x - pad;
    let sil_h = h - (sil_y - y) - data_lines * line - 2 * pad;
    if sil_w > 16 && sil_h > 16 {
        c.fill_rect(
            sil_x,
            sil_y,
            sil_w as u32,
            sil_h as u32,
            [240, 234, 214, 255],
        );
        if let Some(img) = book.silhouette(book.page) {
            blit_fit(c, img, (sil_x, sil_y, sil_w, sil_h));
        } else {
            c.text(
                sil_x + pad,
                sil_y + pad,
                m.text(tx::NO_SILHOUETTE),
                INK,
                scale,
            );
        }
    }
    let ty = y + h - pad - data_lines * line + 4;
    let kn = page.max_speed * MS_TO_KNOTS;
    let t = |id: u32| m.text(id);
    let rows = [
        format!(
            "{} {:.1} m    {} {:.1} m",
            t(tx::LENGTH),
            page.length,
            t(tx::BEAM),
            page.beam
        ),
        format!(
            "{} {:.0} t   {} {kn:.0} kn",
            t(tx::TONNAGE),
            page.tonnage,
            t(tx::SPEED)
        ),
        format!(
            "{} {:.1} m   {} {:.1} m{}",
            t(tx::DRAFT),
            page.draught,
            t(tx::MAST),
            page.mast,
            if page.mast_estimated {
                t(tx::ESTIMATED)
            } else {
                ""
            }
        ),
    ];
    for (i, r) in rows.iter().enumerate() {
        c.text(x + pad, ty + i as i32 * line, r, INK, scale);
    }
    buttons
}

/// Draws `img` scaled uniformly into the rectangle, centred (the stock silhouette art is a
/// whole page: side view on a height grid plus views at 0°, 20° and 45°).
fn blit_fit(c: &mut OverlayCanvas, img: &TextureAsset, rect: (i32, i32, i32, i32)) {
    let (x, y, w, h) = rect;
    if img.width == 0 || img.height == 0 {
        return;
    }
    let k = (f64::from(w) / f64::from(img.width)).min(f64::from(h) / f64::from(img.height));
    let dw = (f64::from(img.width) * k) as i32;
    let dh = (f64::from(img.height) * k) as i32;
    let ox = x + (w - dw) / 2;
    let oy = y + (h - dh) / 2;
    for py in 0..dh {
        let sy = ((f64::from(py) + 0.5) / k) as u32;
        for px in 0..dw {
            let sx = ((f64::from(px) + 0.5) / k) as u32;
            let i = ((sy.min(img.height - 1) * img.width + sx.min(img.width - 1)) * 4) as usize;
            let p = &img.rgba[i..i + 4];
            if p[3] == 0 {
                continue;
            }
            c.blend(ox + px, oy + py, [p[0], p[1], p[2], p[3]]);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn page(class: &str, merchant: bool) -> ShipPage {
        ShipPage {
            class: class.into(),
            merchant,
            length: 140.0,
            beam: 19.0,
            draught: 7.8,
            mast: 23.2,
            mast_estimated: false,
            tonnage: 6200.0,
            max_speed: 8.0,
            silhouette: String::new(),
            source: String::new(),
        }
    }

    #[test]
    fn pages_turn_and_find() {
        let mut b = RecognitionBook::from_pages(vec![page("KLS", true), page("DD", false)]);
        assert_eq!(b.find("kls"), Some(0));
        b.turn(-1);
        assert_eq!(b.page, 1);
        b.turn(3);
        assert_eq!(b.page, 0);
        assert_eq!(estimated_mast(100.0), 23.0);
        let mut c = OverlayCanvas::new(400, 200);
        b.open = true;
        let m = Messages::default();
        let buttons = draw_book(&mut c, &m, &b, Some(0), (10, 10, 380, 180), 1);
        assert_eq!(buttons.len(), 4);
    }
}
