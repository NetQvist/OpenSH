//! The damage page: the crew screen's (`Page barracks`) cutaway overlays as
//! `data/Menu/cfg/game/damage_<n>.cfg` places them per boat type (`notes/content/rules/damage-page.md`):
//! compartment states (`[IDk]`), the small repair silhouette (`[ICONk]`, a click sends the
//! damage-control team there), flooding (`[FLk]`, filled from the bottom), damaged
//! equipment (`[SUBS<slot>]`) and the countdown positions (`[CLK_DAMk]`, `[CLK_FLk]`).
//!
//! The layout carries one template item per overlay (ids `0x27A5_00nn` compartments,
//! `0x27A6_00nn` repair icons, `0x27A7_00nn` flooding, `0x27A8_00nn` equipment, `nn` = crew
//! compartment id + 1 or slot + 1, laid out for one boat); the cfg's picture, crop and
//! position replace the template's for the boat in play.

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
/// The cfgs' canvas height (positions are y-up from its bottom edge).
const CANVAS_HEIGHT: f32 = 768.0;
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
            } else if name.starts_with("ICON_") {
                // Icons beside the clocks: their pictures are not known yet.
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
    silhouette: Option<ItemId>,
    team_target: Option<ItemId>,
    hammer: Option<ItemId>,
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
        let pid = tree.layout.items[page].id.0 & 0xFF00_0000;
        d.silhouette = exists(pid | SILHOUETTE);
        d.team_target = exists(pid | TEAM_TARGET);
        d.hammer = exists(pid | HAMMER);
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

    fn all_items(&self) -> impl Iterator<Item = ItemId> + '_ {
        self.compartments
            .values()
            .chain(self.icons.values())
            .chain(self.flooding.values())
            .chain(self.systems.values())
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
                state.set_canvas_rect(id, Some(s.rect));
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
            let r = s.rect;
            let rect = Rect::new(r.x, r.y + r.h * (1.0 - f), r.w, r.h * f);
            let c = p.crop;
            state.set_visible(id, true);
            state.set_canvas_rect(id, Some(rect));
            state.set_image(id, Some(p.path.clone()));
            state.set_image_crop(id, Some([c[0], c[1] + c[3] * (1.0 - f), c[2], c[3] * f]));
        }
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
        for c in m.compartments.iter().filter(|c| (1..=8).contains(&c.id)) {
            for (flooding, time, rects) in [
                (false, c.repair_time, &layout.repair_clocks),
                (true, c.flood_time, &layout.flood_clocks),
            ] {
                if let (Some(t), Some(r)) = (time, rects.get(&c.id)) {
                    out.push(DamageClock {
                        rect: to_screen(r),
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
mod tests {
    use super::*;

    const CFG: &str = "; Submarine\n\n[ID1] \t;Radio\nPos=592,561,43,83\nMaterials=2\n\
Mat 0=data/menu/data/damage/comp-x.tga\nCrop 0=0.1,0.0,0.04,0.08\n\
Mat 1=data/menu/data/damage/comp-x.tga\nCrop 1=0.1,0.08,0.04,0.08\n\n\
[ICON1] ; Mini\nPos=217,609,12,18\nMaterials=1\nMat 0=a.tga\nCrop 0=0,0,1,1\n\n\
[FL0] ; radio room\nPos=592,552,43,57\nMaterials=1\nMat 0=f.tga\nCrop 0=0.0,0.0,0.5,0.8\n\n\
[SUBS6] ;Radar\nNb=2\nNameIdx0=1275\nPos0=621,536,4,4\nMaterials0=1\nMat0 0=s.tga\n\
Crop 0=0.1,0.2,0.3,0.4\n\nNameIdx1=1276\nPos1=843,520,35,15\nMaterials1=1\nMat1 0=s.tga\n\
Crop1 0=0.7,0.1,0.06,0.1\n\n[SUBS5] ;Radio\nPos=625,531,4,4\nMaterials=1\nMat 0=s.tga\n\
Crop 0=0,0,0.1,0.1\n\n[CLK_DAM0] ; radio room\nPos=600,600,20,12\n\n\
[ICON_DAM0] ; radio room\nPos=600,620,20,32\n\n[CLK_FL3]\nPos=300,600,20,12\n";

    #[test]
    fn parses_the_sections() {
        let l = DamageLayout::parse(CFG);
        let id1 = &l.compartments[&1];
        assert_eq!(id1.rect, Rect::new(592.0, 207.0, 43.0, 83.0));
        assert_eq!(id1.pictures.len(), 2);
        assert_eq!(id1.pictures[1].crop, [0.1, 0.08, 0.04, 0.08]);
        assert_eq!(l.icons[&1].rect, Rect::new(217.0, 159.0, 12.0, 18.0));
        // `FL0` is the radio room (crew compartment 1).
        assert_eq!(l.flooding[&1].pictures[0].path, "f.tga");
        let radar = &l.systems[&6];
        assert_eq!(radar.variants.len(), 2);
        assert_eq!(radar.variants[0].0, Some(1275));
        // The slip `Crop 0` for `Crop0 0`.
        assert_eq!(radar.variants[0].1.pictures[0].crop, [0.1, 0.2, 0.3, 0.4]);
        assert_eq!(
            radar.variants[1].1.rect,
            Rect::new(843.0, 248.0, 35.0, 15.0)
        );
        assert_eq!(l.systems[&5].variants[0].0, None);
        // The fitted set's variant (its menu string), else the first.
        assert_eq!(radar.variant(Some(1276)).unwrap().0, Some(1276));
        assert_eq!(radar.variant(Some(1279)).unwrap().0, Some(1275));
        assert_eq!(radar.variant(None).unwrap().0, Some(1275));
        assert_eq!(l.repair_clocks[&1], Rect::new(600.0, 168.0, 20.0, 12.0));
        assert_eq!(l.flood_clocks[&4].x, 300.0);
        assert!(!l.icons.contains_key(&0));
    }

    #[test]
    fn states_and_clocks() {
        assert_eq!(state_index(0, false, false), None);
        assert_eq!(state_index(0, true, false), Some(0));
        assert_eq!(state_index(0, false, true), Some(1));
        assert_eq!(state_index(1, false, false), Some(2));
        assert_eq!(state_index(2, true, false), Some(6));
        assert_eq!(state_index(3, false, true), Some(10));
        assert_eq!(clock_text(75.4), "01:15");
        assert_eq!(clock_text(3725.0), "1:02:05");
        // The packs' estimates: whole hours, rounded up; stock as it is.
        assert_eq!(estimate_text(75.4, false), "01:15");
        assert_eq!(estimate_text(75.4, true), "01:00");
        assert_eq!(estimate_text(3600.0, true), "01:00");
        assert_eq!(estimate_text(3601.0, true), "02:00");
        assert_eq!(estimate_text(5.0 * 3600.0, true), "05:00");
        assert_eq!(tint_of(0.0), 0);
        assert_eq!(tint_of(0.5), 2);
    }

    fn strings(n: u32) -> String {
        format!("s{n}")
    }

    fn model() -> DamageModel {
        DamageModel {
            team_available: true,
            compartments: vec![crate::hud::model::DamageCompartmentModel {
                id: 2,
                level: 2,
                state: 4,
                repair_time: Some(7200.0),
                flooding: 0.3,
                recovery_time: Some(750.0),
                ..Default::default()
            }],
            systems: vec![
                crate::hud::model::DamageSystemModel {
                    slot: 5,
                    status: 3,
                    location: 2,
                    repair_time: Some(100.0),
                    ..Default::default()
                },
                crate::hud::model::DamageSystemModel {
                    slot: 6,
                    status: 1,
                    location: 2,
                    repair_time: Some(100.0),
                    ..Default::default()
                },
                crate::hud::model::DamageSystemModel {
                    slot: 7,
                    status: 1,
                    location: 3,
                    ..Default::default()
                },
            ],
            ..Default::default()
        }
    }

    #[test]
    fn description_lists_the_location_and_its_parts() {
        let d = description_rows(&model(), 2, &strings);
        assert_eq!(d.header, ["s44", "s42", "s43"]);
        // The location, then its two parts (not the one of another location).
        assert_eq!(d.rows.len(), 3);
        assert_eq!(d.rows[0].name, "s638");
        assert_eq!(d.rows[0].status, "s554");
        assert!(!d.rows[0].red);
        assert_eq!(d.rows[1].name, "s456");
        assert_eq!(d.rows[2].status, "s557");
    }

    #[test]
    fn critical_and_destroyed_are_red_and_untimed_when_destroyed() {
        let mut m = model();
        m.compartments[0].state = 5;
        let d = description_rows(&m, 2, &strings);
        assert!(d.rows[0].red && d.rows[1].red && !d.rows[2].red);
        assert_eq!(d.rows[1].status, "s559");
        assert_eq!(d.rows[1].time, None);
        assert!(description_text(&d).contains("`C0xD2281EFF`s555`C0x0`"));
        m.compartments[0].destroyed = true;
        let d = description_rows(&m, 2, &strings);
        assert_eq!(d.rows[0].status, "s559");
        assert_eq!(d.rows[0].time, None);
    }

    #[test]
    fn times_only_with_a_crew() {
        let mut m = model();
        let d = description_rows(&m, 2, &strings);
        assert_eq!(d.rows[0].time.as_deref(), Some("2:00:00"));
        assert!(d.rows[2].time.is_some());
        m.team_available = false;
        let d = description_rows(&m, 2, &strings);
        assert!(d.rows.iter().all(|r| r.time.is_none()));
        m.team_available = true;
        m.compartments[0].repair_time = None;
        assert_eq!(description_rows(&m, 2, &strings).rows[0].time, None);
    }

    #[test]
    fn flooding_line_only_while_taking_water() {
        let mut m = model();
        let d = description_rows(&m, 2, &strings);
        assert_eq!(
            d.recovery,
            Some(("s720".to_string(), Some("12:30 sec".to_string())))
        );
        assert!(description_text(&d).ends_with("s720\t \t12:30 sec"));
        m.compartments[0].flooding = 0.0;
        assert_eq!(description_rows(&m, 2, &strings).recovery, None);
        // A location with no entry is a plain, normal one.
        let d = description_rows(&m, 4, &strings);
        assert_eq!(d.rows.len(), 1);
        assert_eq!(d.rows[0].status, "s550");
    }
}
