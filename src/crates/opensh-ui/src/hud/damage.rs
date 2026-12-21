//! The damage page: the crew screen's (`Page barracks`) cutaway overlays as
//! `data/Menu/cfg/game/damage_<n>.cfg` places them per boat type (`notes/content/rules/damage-page.md`):
//! compartment states (`[IDk]`), the small repair silhouette (`[ICONk]`, a click sends the
//! damage-control team there), flooding (`[FLk]`, filled from the bottom), damaged
//! equipment (`[SUBS<slot>]`), the countdown positions (`[CLK_DAMk]`, `[CLK_FLk]`) and the
//! icons beside them (`[ICON_DAMk]`, `[ICON_FLk]`).
//!
//! The layout carries one template item per overlay (ids `0x27A5_00nn` compartments,
//! `0x27A6_00nn` repair icons, `0x27A7_00nn` flooding, `0x27A8_00nn` equipment, `nn` = crew
//! compartment id + 1 or slot + 1, laid out for one boat); the cfg's picture, crop and
//! position replace the template's for the boat in play. The icons beside the clocks are
//! the page's own pictures (`0x6700_0369 + k` repair, `0x6700_0379 + k` flooding, each
//! one cell of `icons.tga`); the cfg gives only their places.

use std::collections::HashMap;

use opensh_formats::ini::{Comments, Ini, Section};
use opensh_formats::menu::ItemId;

use super::Hot;
use super::model::{DamageClock, DamageModel, HudModel};
use crate::Ui;
use crate::state::UiState;
use crate::tree::{NodeIndex, Rect};

/// Number of damage cfgs read (`damage_0` .. `damage_3`: Type II, VII, IX, XXI in stock).
pub const BOAT_TYPES: usize = 4;
/// The cfgs' canvas height (positions are y-up from its bottom edge). A mod's crew page
/// on a taller canvas (OAE's and GWX's 1920 × 1080 pages) keeps them y-up, as
/// [`crate::tree::UiTree::set_canvas`] moves its items: [`DamagePage`] shifts them down by
/// the difference.
const CANVAS_HEIGHT: f32 = crate::tree::Canvas::STOCK.height;
/// Item id bases of the templates.
const COMPARTMENT_BASE: u32 = 0x27A5_0000;
const ICON_BASE: u32 = 0x27A6_0000;
const FLOOD_BASE: u32 = 0x27A7_0000;
const SYSTEM_BASE: u32 = 0x27A8_0000;
/// The cutaway the overlays sit on.
const CUTAWAY: u32 = 0x27A1_0001;
/// The small boat silhouette under the repair icons (value = boat type).
const SILHOUETTE: u32 = 0x0000_0329;
/// The team panel's target text (`assigned to` .. this).
const TEAM_TARGET: u32 = 0x0000_0328;
/// The team panel's hammer (`ciocan.tga`, `Display=5`: turned about its centre).
const HAMMER: u32 = 0x0000_0325;
/// The icon beside crew compartment `k + 1`'s repair clock: item `REPAIR_ICON + k` (the
/// layout's first cell of `icons.tga`; the place `[ICON_DAMk]`).
const REPAIR_ICON: u32 = 0x0000_0369;
/// The icon beside crew compartment `k + 1`'s flooding clock: item `FLOOD_ICON + k` (the
/// layout's second cell of `icons.tga`; the place `[ICON_FLk]`).
const FLOOD_ICON: u32 = 0x0000_0379;
/// Compartments with clocks and clock icons: crew ids 1..=8 (radio room to stern torpedo
/// room; the cfgs' `k` 0..7).
const CLOCK_ROOMS: std::ops::RangeInclusive<u8> = 1..=8;
/// The hammer's swing while the team works (*ours*: neither the data nor an observation
/// gives one): degrees either side and seconds per stroke.
const HAMMER_SWING: (f32, f64) = (30.0, 0.8);
/// Location names by crew compartment id (strings 636..646, `Watch Tower` .. `Flak Gun`).
pub const LOCATION_STRING: u32 = 636;
/// The name of equipment slot `n`: string `451 + n`.
const SYSTEM_NAME_STRING: u32 = 451;
/// "No repair team available".
pub const NO_TEAM_STRING: u32 = 504;

/// The cfg path of a boat type.
pub fn cfg_path(boat_type: usize) -> String {
    format!("data/Menu/cfg/game/damage_{boat_type}.cfg")
}

/// One picture of a sprite: a texture path and its crop (`u, v, w, h` fractions).
#[derive(Debug, Clone, PartialEq)]
pub struct Picture {
    pub path: String,
    pub crop: [f32; 4],
}

/// A placed multi-state sprite of the damage cfg.
#[derive(Debug, Clone, PartialEq)]
pub struct Sprite {
    /// Canvas rectangle (top-down, 1024 × 768).
    pub rect: Rect,
    /// Its pictures (11 states for compartments and icons: see [`state_index`]).
    pub pictures: Vec<Picture>,
}

/// An equipment sprite: one per variant (`Nb`, `NameIdx<n>`: the variant's menu string).
#[derive(Debug, Clone, PartialEq)]
pub struct SystemSprite {
    pub variants: Vec<(Option<u32>, Sprite)>,
}

impl SystemSprite {
    /// The variant of the fitted set (its menu string `NameIdx`), else the first.
    pub fn variant(&self, fitted: Option<u32>) -> Option<&(Option<u32>, Sprite)> {
        fitted
            .and_then(|f| self.variants.iter().find(|(n, _)| *n == Some(f)))
            .or_else(|| self.variants.first())
    }
}

/// One boat type's damage cfg.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct DamageLayout {
    /// `[IDk]`, by crew compartment id `k`.
    pub compartments: HashMap<u8, Sprite>,
    /// `[ICONk]`, by crew compartment id `k`.
    pub icons: HashMap<u8, Sprite>,
    /// `[FLk]`, by crew compartment id `k + 1`.
    pub flooding: HashMap<u8, Sprite>,
    /// `[SUBS<slot>]`.
    pub systems: HashMap<u16, SystemSprite>,
    /// `[CLK_DAMk]`, by crew compartment id `k + 1`.
    pub repair_clocks: HashMap<u8, Rect>,
    /// `[CLK_FLk]`, by crew compartment id `k + 1`.
    pub flood_clocks: HashMap<u8, Rect>,
    /// `[ICON_DAMk]` (beside the repair clock), by crew compartment id `k + 1`.
    pub repair_icons: HashMap<u8, Rect>,
    /// `[ICON_FLk]` (beside the flooding clock), by crew compartment id `k + 1`.
    pub flood_icons: HashMap<u8, Rect>,
}

/// `x, y, w, h` (y-up from the canvas bottom, the rect's top edge) to a top-down rect.
fn rect_of(s: &str) -> Option<Rect> {
    let v: Vec<f32> = s
        .split(',')
        .map(|p| p.trim().parse::<f32>())
        .collect::<Result<_, _>>()
        .ok()?;
    let (x, y) = (*v.first()?, *v.get(1)?);
    let (w, h) = (
        v.get(2).copied().unwrap_or(0.0),
        v.get(3).copied().unwrap_or(0.0),
    );
    Some(Rect::new(x, CANVAS_HEIGHT - y, w, h))
}

fn crop_of(s: &str) -> Option<[f32; 4]> {
    let v: Vec<f32> = s
        .split(',')
        .map(|p| p.trim().parse::<f32>())
        .collect::<Result<_, _>>()
        .ok()?;
    (v.len() >= 4).then(|| [v[0], v[1], v[2], v[3]])
}

/// A sprite from keys with prefix `p` (`""` or the variant number): `Pos<p>`,
/// `Materials<p>`, `Mat<p> i`, `Crop<p> i` (falling back to `Crop i`: one variant of the
/// stock Type VII radar writes it so, a data slip).
fn sprite(sec: &Section, p: &str) -> Option<Sprite> {
    let rect = rect_of(sec.get(&format!("Pos{p}"))?)?;
    let n = sec
        .get(&format!("Materials{p}"))
        .and_then(|v| v.trim().parse::<usize>().ok())
        .unwrap_or(0);
    let pictures = (0..n)
        .filter_map(|i| {
            let path = sec.get(&format!("Mat{p} {i}"))?.trim().to_string();
            let crop = sec
                .get(&format!("Crop{p} {i}"))
                .or_else(|| sec.get(&format!("Crop {i}")))
                .and_then(crop_of)
                .unwrap_or([0.0, 0.0, 1.0, 1.0]);
            Some(Picture { path, crop })
        })
        .collect();
    Some(Sprite { rect, pictures })
}

impl DamageLayout {
    /// Reads a damage cfg (cp1252 bytes).
    pub fn parse_bytes(bytes: &[u8]) -> DamageLayout {
        Self::from_ini(&Ini::parse(bytes, Comments::Inline))
    }

    /// Reads a damage cfg's text.
    pub fn parse(text: &str) -> DamageLayout {
        Self::from_ini(&Ini::parse_str(text, Comments::Inline))
    }

    fn from_ini(ini: &Ini) -> DamageLayout {
        let mut out = DamageLayout::default();
        let num = |name: &str, prefix: &str| -> Option<u32> {
            name.strip_prefix(prefix)?.trim().parse().ok()
        };
        for sec in &ini.sections {
            let name = sec.name.trim().to_ascii_uppercase();
            let pos = || sec.get("Pos").and_then(rect_of);
            if let Some(k) = num(&name, "CLK_DAM") {
                if let Some(r) = pos() {
                    out.repair_clocks.insert(k as u8 + 1, r);
                }
            } else if let Some(k) = num(&name, "CLK_FL") {
                if let Some(r) = pos() {
                    out.flood_clocks.insert(k as u8 + 1, r);
                }
            } else if let Some(k) = num(&name, "ICON_DAM") {
                if let Some(r) = pos() {
                    out.repair_icons.insert(k as u8 + 1, r);
                }
            } else if let Some(k) = num(&name, "ICON_FL") {
                if let Some(r) = pos() {
                    out.flood_icons.insert(k as u8 + 1, r);
                }
            } else if name.starts_with("ICON_") {
                // Another icon place: none known.
            } else if let Some(k) = num(&name, "ICON") {
                if let Some(s) = sprite(sec, "") {
                    out.icons.insert(k as u8, s);
                }
            } else if let Some(k) = num(&name, "ID") {
                if let Some(s) = sprite(sec, "") {
                    out.compartments.insert(k as u8, s);
                }
            } else if let Some(k) = num(&name, "FL") {
                if let Some(s) = sprite(sec, "") {
                    out.flooding.insert(k as u8 + 1, s);
                }
            } else if let Some(slot) = num(&name, "SUBS") {
                let nb = sec.get("Nb").and_then(|v| v.trim().parse::<usize>().ok());
                let variants = match nb {
                    Some(nb) => (0..nb)
                        .filter_map(|i| {
                            let s = sprite(sec, &i.to_string())?;
                            let idx = sec
                                .get(&format!("NameIdx{i}"))
                                .and_then(|v| v.trim().parse().ok());
                            Some((idx, s))
                        })
                        .collect(),
                    None => sprite(sec, "").map(|s| vec![(None, s)]).unwrap_or_default(),
                };
                if !variants.is_empty() {
                    out.systems.insert(slot as u16, SystemSprite { variants });
                }
            }
        }
        out
    }
}

/// The picture index of a compartment or repair icon: 0/1 undamaged hovered/selected (no
/// picture when plain), then yellow, orange and red each plain, hovered, selected
/// (Likely, from the sheets' rows). `None`: not drawn.
pub fn state_index(level: u8, hovered: bool, selected: bool) -> Option<usize> {
    let mode = if selected {
        2
    } else if hovered {
        1
    } else {
        0
    };
    match level.min(3) {
        0 => (mode > 0).then(|| mode - 1),
        l => Some(2 + 3 * (usize::from(l) - 1) + mode),
    }
}

/// The clock icons to show: `(crew compartment id, flooding, cfg place)` for each room
/// whose repair clock (`clock_time`) or flooding clock (`flood_time`) runs and whose
/// cfg places the icon.
pub fn clock_icons(m: &DamageModel, layout: &DamageLayout) -> Vec<(u8, bool, Rect)> {
    let mut out = Vec::new();
    for c in m
        .compartments
        .iter()
        .filter(|c| CLOCK_ROOMS.contains(&c.id))
    {
        for (flooding, time, places) in [
            (false, c.clock_time, &layout.repair_icons),
            (true, c.flood_time, &layout.flood_icons),
        ] {
            if let (Some(_), Some(&r)) = (time, places.get(&c.id)) {
                out.push((c.id, flooding, r));
            }
        }
    }
    out
}

/// `mm:ss`, or `h:mm:ss` from an hour on.
pub fn clock_text(seconds: f32) -> String {
    let s = seconds.max(0.0).round() as u64;
    if s >= 3600 {
        format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60)
    } else {
        format!("{:02}:{:02}", s / 60, s % 60)
    }
}

/// A flooding recovery time: `m:ss sec` (minutes unbounded).
pub fn recovery_text(seconds: f32) -> String {
    let s = seconds.max(0.0).round() as u64;
    format!("{}:{:02} sec", s / 60, s % 60)
}

/// A repair estimate's text: `hh:mm` of whole hours, rounded up (at least one hour) when
/// the data set shows estimates in hours (`DamageModel::estimate_hours`), else
/// [`clock_text`].
pub fn estimate_text(seconds: f32, hours: bool) -> String {
    if hours {
        let h = (seconds.max(0.0) / 3600.0).ceil().max(1.0) as u64;
        format!("{h:02}:00")
    } else {
        clock_text(seconds)
    }
}

/// The bound damage page.
#[derive(Debug, Default)]
pub(crate) struct DamagePage {
    page: Option<NodeIndex>,
    /// The cfgs by boat type (missing files stay empty).
    layouts: Vec<DamageLayout>,
    /// Template items by crew compartment id (0..10).
    compartments: HashMap<u8, ItemId>,
    icons: HashMap<u8, ItemId>,
    /// Flooding templates by crew compartment id (1..8).
    flooding: HashMap<u8, ItemId>,
    /// Equipment templates by slot.
    systems: HashMap<u16, ItemId>,
    /// The clock icons by crew compartment id (1..8): repair, flooding.
    repair_icons: HashMap<u8, ItemId>,
    flood_icons: HashMap<u8, ItemId>,
    silhouette: Option<ItemId>,
    team_target: Option<ItemId>,
    hammer: Option<ItemId>,
    /// How far the page's canvas is taller than the cfgs' (0 on stock's 768-high page).
    dy: f32,
}

impl DamagePage {
    /// Every picture path of boat type `boat_type`'s damage cfg (for preloading).
    pub fn picture_paths(&self, boat_type: usize) -> Vec<&str> {
        let Some(l) = self.layouts.get(boat_type) else {
            return Vec::new();
        };
        let sprites = l
            .compartments
            .values()
            .chain(l.icons.values())
            .chain(l.flooding.values())
            .chain(
                l.systems
                    .values()
                    .flat_map(|s| s.variants.iter().map(|v| &v.1)),
            );
        sprites
            .flat_map(|s| s.pictures.iter().map(|p| p.path.as_str()))
            .collect()
    }

    /// Binds the templates of `page` (`Page barracks`) and reads the damage cfgs.
    pub fn bind(ui: &Ui, page: NodeIndex, hot: &mut HashMap<ItemId, Hot>) -> DamagePage {
        let tree = &ui.tree;
        let exists = |id: u32| tree.node(ItemId(id)).map(|_| ItemId(id));
        let mut d = DamagePage {
            page: Some(page),
            ..Default::default()
        };
        for k in 0..=10u8 {
            let low = u32::from(k) + 1;
            if let Some(id) = exists(COMPARTMENT_BASE | low) {
                d.compartments.insert(k, id);
                hot.insert(id, Hot::DamageSelect(k));
            }
            if let Some(id) = exists(ICON_BASE | low) {
                d.icons.insert(k, id);
                hot.insert(id, Hot::RepairTeam(k));
            }
            if let Some(id) = exists(FLOOD_BASE | low) {
                d.flooding.insert(k, id);
            }
        }
        for slot in 0..64u16 {
            if let Some(id) = exists(SYSTEM_BASE | (u32::from(slot) + 1)) {
                d.systems.insert(slot, id);
            }
        }
        d.dy = tree.canvas(page).height - CANVAS_HEIGHT;
        let pid = tree.layout.items[page].id.0 & 0xFF00_0000;
        d.silhouette = exists(pid | SILHOUETTE);
        d.team_target = exists(pid | TEAM_TARGET);
        d.hammer = exists(pid | HAMMER);
        for k in CLOCK_ROOMS {
            let low = u32::from(k) - 1;
            if let Some(id) = exists(pid | (REPAIR_ICON + low)) {
                d.repair_icons.insert(k, id);
            }
            if let Some(id) = exists(pid | (FLOOD_ICON + low)) {
                d.flood_icons.insert(k, id);
            }
        }
        d.layouts = (0..BOAT_TYPES)
            .map(|t| {
                ui.vfs
                    .read(&cfg_path(t))
                    .map(|b| DamageLayout::parse_bytes(&b))
                    .unwrap_or_default()
            })
            .collect();
        d
    }

    /// A cfg rectangle on the page's canvas (the cfgs' positions are y-up from the bottom
    /// edge of whichever canvas the page uses).
    fn on_page(&self, r: Rect) -> Rect {
        Rect::new(r.x, r.y + self.dy, r.w, r.h)
    }

    fn all_items(&self) -> impl Iterator<Item = ItemId> + '_ {
        self.compartments
            .values()
            .chain(self.icons.values())
            .chain(self.flooding.values())
            .chain(self.systems.values())
            .chain(self.repair_icons.values())
            .chain(self.flood_icons.values())
            .chain(&self.hammer)
            .copied()
    }

    /// Swings the team panel's hammer at time `t` (seconds; [`super::Hud::tick`]'s clock).
    pub fn swing(&self, state: &mut UiState, t: f64) {
        if let Some(h) = self.hammer {
            let (degrees, period) = HAMMER_SWING;
            let phase = (t / period).fract() as f32 * std::f32::consts::TAU;
            state.set_angle(h, degrees * phase.sin());
        }
    }

    pub fn update(
        &self,
        ui: &Ui,
        state: &mut UiState,
        model: &HudModel,
        desc: Option<(ItemId, Rect)>,
        selected: Option<u8>,
    ) {
        if let Some((d, _)) = desc {
            state.set_text_tab(d, None);
            state.set_text_tab_second(d, None);
        }
        let Some(m) = model.damage.as_ref() else {
            for id in self.all_items() {
                state.set_visible(id, false);
            }
            return;
        };
        let Some(layout) = self.layouts.get(m.boat_type) else {
            return;
        };
        let place = |state: &mut UiState, id: ItemId, s: &Sprite, pic: Option<usize>| {
            let p = pic.and_then(|i| s.pictures.get(i));
            state.set_visible(id, p.is_some());
            if let Some(p) = p {
                state.set_canvas_rect(id, Some(self.on_page(s.rect)));
                state.set_image(id, Some(p.path.clone()));
                state.set_image_crop(id, Some(p.crop));
            }
        };
        let hovered = state.hovered;
        for (map, sprites) in [
            (&self.compartments, &layout.compartments),
            (&self.icons, &layout.icons),
        ] {
            for (&k, &id) in map {
                let Some(s) = sprites.get(&k) else {
                    state.set_visible(id, false);
                    continue;
                };
                let c = m.compartments.iter().find(|c| c.id == k);
                let level = c.map_or(0, |c| if c.destroyed { 3 } else { c.level });
                // The repair icons show where the team works (selected) and the pointer
                // (hovered); the big overlays only the damage and the team.
                let hover = hovered == Some(id) || hovered == self.icons.get(&k).copied();
                let pic = state_index(level, hover, m.team == Some(k));
                place(state, id, s, pic);
            }
        }
        // Flooding: the overlay's lower part, as high as the water.
        self.show_flooding(state, m, layout);
        self.show_clock_icons(state, m, layout);
        // Equipment that does not work as it should.
        for (&slot, &id) in &self.systems {
            let sys = m.systems.iter().find(|s| s.slot == slot && s.status > 0);
            let sprite = sys.and_then(|sys| layout.systems.get(&slot)?.variant(sys.fitted));
            match sprite {
                Some((_, s)) => place(state, id, s, Some(0)),
                None => state.set_visible(id, false),
            }
        }
        if let Some(s) = self.silhouette {
            state.set_value(s, m.boat_type);
        }
        // The description area: the selected location and its damaged parts.
        if let (Some((d, r)), Some(k)) = (desc, selected) {
            let rows = description_rows(m, k, &|n| ui.menu_string(n));
            state.set_visible(d, true);
            state.set_canvas_rect(d, Some(r));
            state.set_text(d, description_text(&rows));
            state.set_text_tab(d, Some(r.w * COLUMN_SHARE));
            state.set_text_tab_second(d, Some(r.w * COLUMN_SHARE * 2.0));
        }
        // The hammer only while the team works somewhere (the original shows none on an
        // undamaged boat nor with the team left to itself: the observer's crew screens,
        // 2026-12-15, and the repair runs of 2026-12-12, "assigned to" empty throughout).
        if let Some(h) = self.hammer {
            state.set_visible(h, m.team_available && m.team.is_some());
        }
        self.show_team(ui, state, m);
    }

    /// Flooding: the overlay's lower part, as high as the water.
    fn show_flooding(&self, state: &mut UiState, m: &DamageModel, layout: &DamageLayout) {
        for (&k, &id) in &self.flooding {
            let f = m
                .compartments
                .iter()
                .find(|c| c.id == k)
                .map_or(0.0, |c| c.flooding.clamp(0.0, 1.0));
            let Some((s, p)) = layout
                .flooding
                .get(&k)
                .and_then(|s| Some((s, s.pictures.first()?)))
                .filter(|_| f > 0.005)
            else {
                state.set_visible(id, false);
                continue;
            };
            let r = self.on_page(s.rect);
            let rect = Rect::new(r.x, r.y + r.h * (1.0 - f), r.w, r.h * f);
            let c = p.crop;
            state.set_visible(id, true);
            state.set_canvas_rect(id, Some(rect));
            state.set_image(id, Some(p.path.clone()));
            state.set_image_crop(id, Some([c[0], c[1] + c[3] * (1.0 - f), c[2], c[3] * f]));
        }
    }

    /// The icons beside the clocks: each at its cfg place while its clock runs (the
    /// layout's own picture).
    fn show_clock_icons(&self, state: &mut UiState, m: &DamageModel, layout: &DamageLayout) {
        for &id in self.repair_icons.values().chain(self.flood_icons.values()) {
            state.set_visible(id, false);
        }
        for (k, flooding, r) in clock_icons(m, layout) {
            let items = if flooding {
                &self.flood_icons
            } else {
                &self.repair_icons
            };
            if let Some(&id) = items.get(&k) {
                state.set_visible(id, true);
                state.set_canvas_rect(id, Some(self.on_page(r)));
            }
        }
    }

    /// The team panel's text: who is assigned where, or why nobody is.
    fn show_team(&self, ui: &Ui, state: &mut UiState, m: &DamageModel) {
        if let Some(t) = self.team_target {
            // Without a team: said only once there is damage (observed: only "assigned
            // to" on an undamaged boat at the start).
            let damaged = m.compartments.iter().any(|c| c.level > 0 || c.destroyed)
                || m.systems.iter().any(|s| s.status > 0);
            let text = if !m.team_available {
                if damaged {
                    ui.menu_string(NO_TEAM_STRING)
                } else {
                    String::new()
                }
            } else {
                match m.team {
                    Some(k) => {
                        let name = ui.menu_string(LOCATION_STRING + u32::from(k));
                        let time = m
                            .compartments
                            .iter()
                            .find(|c| c.id == k)
                            .and_then(|c| c.repair_time)
                            .map(|t| format!(" ({})", estimate_text(t, m.estimate_hours)))
                            .unwrap_or_default();
                        format!("{name}{time}")
                    }
                    None => String::new(),
                }
            };
            state.set_text(t, text);
        }
    }

    /// The countdowns for the game to draw (screen rects of the last placement).
    pub fn clocks(
        &self,
        ui: &Ui,
        model: &HudModel,
        viewport: crate::placement::Viewport,
        placed: &[crate::state::Placed],
    ) -> Vec<DamageClock> {
        let (Some(m), Some(page)) = (model.damage.as_ref(), self.page) else {
            return Vec::new();
        };
        let Some(layout) = self.layouts.get(m.boat_type) else {
            return Vec::new();
        };
        let tree = &ui.tree;
        // The cutaway as last drawn gives the canvas → screen mapping (pages laid out in
        // pieces place it with its piece); before a draw, the page's placement.
        let drawn = tree.node(ItemId(CUTAWAY)).and_then(|n| {
            let c = tree.nodes[n].rect?;
            let p = placed.iter().rev().find(|p| p.node == n)?;
            Some((c, p.rect, p.scale))
        });
        let to_screen: Box<dyn Fn(&Rect) -> Rect> = match drawn {
            Some((c, s, k)) => Box::new(move |r: &Rect| {
                Rect::new(
                    s.x + (r.x - c.x) * k,
                    s.y + (r.y - c.y) * k,
                    r.w * k,
                    r.h * k,
                )
            }),
            None => {
                let placement =
                    crate::placement::PagePlacement::new(tree, page, viewport, &HashMap::new());
                let anchor = placement.anchor_of(tree, page);
                Box::new(move |r: &Rect| placement.to_screen(r, anchor))
            }
        };
        let mut out = Vec::new();
        // Only the rooms inside the hull (radio room to stern torpedo room) have clocks.
        for c in m
            .compartments
            .iter()
            .filter(|c| CLOCK_ROOMS.contains(&c.id))
        {
            for (flooding, time, rects) in [
                (false, c.clock_time, &layout.repair_clocks),
                (true, c.flood_time, &layout.flood_clocks),
            ] {
                if let (Some(t), Some(r)) = (time, rects.get(&c.id)) {
                    out.push(DamageClock {
                        rect: to_screen(&self.on_page(*r)),
                        text: if flooding {
                            clock_text(t)
                        } else {
                            estimate_text(t, m.estimate_hours)
                        },
                        flooding,
                    });
                }
            }
        }
        out
    }
}

/// Menu strings of the description area: the column headers and the state names.
const HEADER_COMPARTMENT: u32 = 44;
const HEADER_STATUS: u32 = 42;
const HEADER_TIME: u32 = 43;
/// The damage levels of a location, "Normal" (550) .. "Critical" (555).
const LEVEL_STRING: u32 = 550;
/// Critical, the last level.
const CRITICAL: u8 = 5;
/// The states of a part, "Functional" (556) .. "Destroyed" (559).
const STATUS_STRING: u32 = 556;
/// "Destroyed" (also a location's state when it is).
const DESTROYED_STRING: u32 = 559;
/// "Flooding Recovery".
const RECOVERY_STRING: u32 = 720;
/// The text of a state printed in red (the HUD's red, as the hull ring's low colour).
const RED: &str = "`C0xD2281EFF`";
/// Back to the item's own colour.
const PLAIN: &str = "`C0x0`";
/// The tab stop of the columns as a share of the panel's width.
const COLUMN_SHARE: f32 = 0.4;

/// One line of the description area: a location or one of its damaged parts.
#[derive(Debug, Clone, PartialEq)]
pub struct DescriptionRow {
    pub name: String,
    pub status: String,
    /// Time left to repair (`None`: no crew to do it, or nothing to repair).
    pub time: Option<String>,
    /// "Critical" or "Destroyed": printed in red.
    pub red: bool,
}

/// The description area's lines for location `k`: the header, the location, each of its
/// damaged parts and, while it takes water, the flooding recovery line. Texts through
/// `text` (menu strings).
#[derive(Debug, Clone, PartialEq)]
pub struct Description {
    pub header: [String; 3],
    pub rows: Vec<DescriptionRow>,
    /// "Flooding Recovery" and the crew's time to clear the water (`None`: no time known).
    pub recovery: Option<(String, Option<String>)>,
}

/// Builds [`Description`] of location `k` from the damage model.
pub fn description_rows(m: &DamageModel, k: u8, text: &dyn Fn(u32) -> String) -> Description {
    let comp = m.compartments.iter().find(|c| c.id == k);
    // A crew works only where the boat has a team.
    let time = |seconds: Option<f32>| {
        seconds
            .filter(|_| m.team_available)
            .map(|t| estimate_text(t, m.estimate_hours))
    };
    let mut rows = Vec::new();
    let (state, destroyed) = comp.map_or((0, false), |c| {
        let s = match (c.state, c.level) {
            (0, 1) => 2,
            (0, 2) => 4,
            (0, 3) => CRITICAL,
            (s, _) => s,
        };
        (s.min(CRITICAL), c.destroyed)
    });
    rows.push(DescriptionRow {
        name: text(LOCATION_STRING + u32::from(k)),
        status: text(if destroyed {
            DESTROYED_STRING
        } else {
            LEVEL_STRING + u32::from(state)
        }),
        time: if destroyed {
            None
        } else {
            time(comp.and_then(|c| c.repair_time))
        },
        red: destroyed || state == CRITICAL,
    });
    for s in m.systems.iter().filter(|s| s.location == k && s.status > 0) {
        let status = u32::from(s.status.min(3));
        rows.push(DescriptionRow {
            name: text(SYSTEM_NAME_STRING + u32::from(s.slot)),
            status: text(STATUS_STRING + status),
            time: if status == 3 {
                None
            } else {
                time(s.repair_time)
            },
            red: status == 3,
        });
    }
    let recovery = comp
        .filter(|c| c.flooding > 0.005 || c.flood_time.is_some())
        .map(|c| (text(RECOVERY_STRING), c.recovery_time.map(recovery_text)));
    Description {
        header: [
            text(HEADER_COMPARTMENT),
            text(HEADER_STATUS),
            text(HEADER_TIME),
        ],
        rows,
        recovery,
    }
}

/// The description area's text: lines joined by `|`, columns by tabs, red states tagged.
pub fn description_text(d: &Description) -> String {
    let mut lines = vec![d.header.join("\t"), String::new()];
    for r in &d.rows {
        let status = if r.red {
            format!("{RED}{}{PLAIN}", r.status)
        } else {
            r.status.clone()
        };
        let time = r.time.as_deref().unwrap_or("");
        lines.push(format!("{}\t{status}\t{time}", r.name));
    }
    if let Some((label, time)) = &d.recovery {
        // A space between the tabs keeps them two runs (one run is one column).
        lines.push(format!("{label}\t \t{}", time.as_deref().unwrap_or("")));
    }
    lines.join("|")
}

/// Fills a [`DamageModel`]'s compartment levels from damage shares (0..1) with the
/// page's colour steps (the sim's `DamageLevel::tint`); for games and tests.
pub fn tint_of(share: f32) -> u8 {
    match share {
        s if s < 0.01 => 0,
        s if s < 0.3 => 1,
        s if s < 0.75 => 2,
        _ => 3,
    }
}

#[cfg(test)]
mod tests;
