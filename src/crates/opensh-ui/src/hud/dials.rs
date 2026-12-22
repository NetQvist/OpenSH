//! The instruments of `cfg/Dials.cfg` bound to their needles: what each dial shows
//! ([`DialKind`]), the model's values on the needles, and drags and the wheel on the dials
//! turned into orders.

use opensh_formats::menu::ItemId;

use super::find;
use super::{AttackCommand, Hud, HudCommand, HudModel, TdcSetting, Telegraph};
use crate::Ui;
use crate::dials::DialDef;
use crate::draw::{DrawCmd, DrawList, TextStyle, layout_text};
use crate::state::UiState;
use crate::tree::{NodeIndex, Rect};

/// Metres per second in a knot. The speed dial's `RealVal=0,10.3` is in m/s: its face
/// reads 0–20 knots over the same sweep (Likely, rendered face).
const MS_PER_KNOT: f32 = opensh_core::units::KNOT_F32;

/// What a dial shows (`Type` in `cfg/Dials.cfg`; names from the file's comments).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DialKind {
    /// 0 `DIAL_DEPTH` (fine 0–25 m and coarse 0–260 m).
    Depth,
    /// 1 `DIAL_SPEED` (value in m/s, face in knots).
    Speed,
    /// 4 `DIAL_THROTTLE` (engine telegraph).
    Throttle,
    /// 5 `DIAL_RUDDER`.
    Rudder,
    /// 12 `DIAL_GYROCOMPASS` (the card turns with the heading: `Dynamic`).
    Compass,
    /// 13 / 14 chronometer seconds / minutes.
    ChronoSec,
    /// 14.
    ChronoMin,
    /// 15 salvo switch.
    SalvoMode,
    /// 16 torpedo running depth.
    TorpDepth,
    /// 17 torpedo speed scale (knots).
    TorpSpeed,
    /// 18 torpedo speed setting (slow, medium, fast).
    TorpSpeedSetting,
    /// 19 pistol (impact, magnetic).
    Pistol,
    /// 24 target bearing.
    Bearing,
    /// 25 bearing units.
    BearingUnits,
    /// 26 target range.
    Range,
    /// 27 angle on bow (TDC).
    AngleOnBow,
    /// 28 target speed.
    TargetSpeed,
    /// 29 gyro angle.
    Gyro,
    /// 30 gyro angle units.
    GyroUnits,
    /// 31 single tube selection (tube 1..8).
    Tube,
    /// 32 salvo selection: the boat's salvo preset (knob position 1..8, the unit `.cfg`
    /// `[Salvo]` rows).
    SalvoTube,
    /// 33 spread angle.
    Spread,
    /// 34 fuel.
    Fuel,
    /// 35 compressed air.
    Air,
    /// 36 batteries.
    Battery,
    /// 39 CO₂.
    Co2,
    /// 40 / 41 estimated torpedo run, seconds / minutes.
    RunSec,
    /// 41.
    RunMin,
    /// 42 the notepad's angle on bow (periscope, UZO).
    NotepadAob,
    /// 20 `DIAL_TORP_STR_RUN`: pattern straight run (metres).
    StraightRun,
    /// 21 `DIAL_TORP_2ND_GYROANGLE`: second gyro angle (degrees).
    SecondGyro,
    /// 22 `DIAL_TORP_LEG`: pattern leg (metres).
    PatternLeg,
    /// 23 `DIAL_TORP_PATTERN_ANGLE`: pattern angle (degrees).
    PatternAngle,
    /// 56 the TDC's input switch (the packs' `Toggle_TDC_autoupdate` dial on the TDC,
    /// periscope and UZO pages; `RealVal=0,1`, OAE's comment "0-auto or 1-manuel").
    InputSwitch,
    /// 2 port shaft revolutions per minute, signed (negative astern; GWX's
    /// `PORTENGINERPM`, `RealVal=600,-600`).
    ShaftRpmPort,
    /// 3 starboard shaft revolutions per minute, signed (GWX's `STARBENGINERPM`,
    /// `RealVal=-600,600`).
    ShaftRpmStarboard,
    /// 8 `DIAL_CLOCK_HOUR`: the HUD clock's hour, hours + minutes / 60 (OAE's and GWX's
    /// clock, `RealVal=0,24` over two turns).
    ClockHour,
    /// 9 `DIAL_CLOCK_MINUTE`: the HUD clock's minute, minutes + seconds / 60. The seconds
    /// hand is a type-9 record too: its `DialVal=0,21600` over the same `RealVal=0,60`
    /// turns it once a minute.
    ClockMinute,
    /// 37 `FORE_BATTERIES`: the fore battery's charge 0..1 (GWX).
    BatteryFore,
    /// 38 `AFT_BATTERIES`: the aft battery's charge 0..1 (GWX).
    BatteryAft,
    /// 48–53 the outer door of tube `n` (type 48 + n, tube order as
    /// [`HudModel::tubes`]): 0 shut ..= 1 open (GWX's `Tube I..VI door Indicator`).
    TubeDoor(u8),
    /// A type no data set's dials use, and type 43: OAE's `TDC_autoupdate` knob, marked
    /// unused in its own file (its type-56 switch does the work). Not driven.
    Other,
}

impl DialKind {
    /// The TDC page's target-data dials (bearing, range, angle on bow, target speed): the
    /// player turns them only with the input switch on manual (manual p. 19: the TDC
    /// normally takes its data from the optics; the switch lets the player set it here).
    pub fn is_target_data(self) -> bool {
        matches!(
            self,
            DialKind::Bearing | DialKind::Range | DialKind::AngleOnBow | DialKind::TargetSpeed
        )
    }

    /// The dial types bound to [`DialKind::Other`] on purpose although a data set uses
    /// them: 43, OAE's unused TDC knob.
    pub const DROPPED: &'static [i64] = &[43];

    /// The kind of a dial `Type` (by the type alone, never the record's name).
    pub fn of(kind: i64) -> DialKind {
        match kind {
            0 => DialKind::Depth,
            1 => DialKind::Speed,
            2 => DialKind::ShaftRpmPort,
            3 => DialKind::ShaftRpmStarboard,
            4 => DialKind::Throttle,
            5 => DialKind::Rudder,
            8 => DialKind::ClockHour,
            9 => DialKind::ClockMinute,
            12 => DialKind::Compass,
            13 => DialKind::ChronoSec,
            14 => DialKind::ChronoMin,
            15 => DialKind::SalvoMode,
            16 => DialKind::TorpDepth,
            17 => DialKind::TorpSpeed,
            18 => DialKind::TorpSpeedSetting,
            19 => DialKind::Pistol,
            20 => DialKind::StraightRun,
            21 => DialKind::SecondGyro,
            22 => DialKind::PatternLeg,
            23 => DialKind::PatternAngle,
            24 => DialKind::Bearing,
            25 => DialKind::BearingUnits,
            26 => DialKind::Range,
            27 => DialKind::AngleOnBow,
            28 => DialKind::TargetSpeed,
            29 => DialKind::Gyro,
            30 => DialKind::GyroUnits,
            31 => DialKind::Tube,
            32 => DialKind::SalvoTube,
            33 => DialKind::Spread,
            34 => DialKind::Fuel,
            35 => DialKind::Air,
            36 => DialKind::Battery,
            37 => DialKind::BatteryFore,
            38 => DialKind::BatteryAft,
            39 => DialKind::Co2,
            40 => DialKind::RunSec,
            41 => DialKind::RunMin,
            42 => DialKind::NotepadAob,
            48..=53 => DialKind::TubeDoor((kind - 48) as u8),
            56 => DialKind::InputSwitch,
            _ => DialKind::Other,
        }
    }
}

/// Telegraph → throttle dial value. The face (`RealVal=0,10` over 45°..345° clockwise)
/// has ten 30° segments: four red astern segments on the right (60°..150°), `Stopp` at
/// the bottom (180°), five black ahead segments up the left side (210°..330°); a step is
/// a segment's centre, value `i + 0.5` (Likely: dividers measured at 45° + 30° k on the
/// rendered face; flank at the upper left as observed). The four astern steps take the
/// four red segments, emergency astern (`Äußerste Kraft`) the outermost.
pub fn telegraph_value(t: Telegraph) -> f32 {
    match t {
        Telegraph::EmergencyAstern => 0.5,
        Telegraph::FullAstern => 1.5,
        Telegraph::HalfAstern => 2.5,
        Telegraph::SlowAstern => 3.5,
        Telegraph::Stop => 4.5,
        Telegraph::Slow => 5.5,
        Telegraph::OneThird => 6.5,
        Telegraph::Standard => 7.5,
        Telegraph::Full => 8.5,
        Telegraph::Flank => 9.5,
    }
}

/// The telegraph step nearest a throttle dial value.
pub fn telegraph_at(value: f32) -> Telegraph {
    Telegraph::ALL
        .into_iter()
        .min_by(|a, b| {
            (telegraph_value(*a) - value)
                .abs()
                .total_cmp(&(telegraph_value(*b) - value).abs())
        })
        .unwrap_or(Telegraph::Stop)
}

/// A dial of `cfg/Dials.cfg` whose needle exists in the layout.
#[derive(Debug, Clone)]
pub(super) struct BoundDial {
    pub def: DialDef,
    pub kind: DialKind,
    /// The needle's group (the instrument).
    pub group: Option<NodeIndex>,
    /// The canvas rectangle of the needle in the layout (linear needles).
    needle_rect: Option<Rect>,
    /// The group's rectangle (linear needles are placed in it).
    group_rect: Option<Rect>,
    /// A salvo knob that is the page's only tube knob: its face for single shots.
    single_face: Option<Face>,
}

/// A dial face's picture (a path and its crop).
#[derive(Debug, Clone, PartialEq)]
struct Face {
    path: String,
    crop: Option<[f32; 4]>,
    /// The tube numerals to draw on a blank face, tube I first (none on a printed one).
    marks: Vec<FaceMark>,
}

/// A numeral of a blank dial face, as its layout text item has it.
#[derive(Debug, Clone, PartialEq)]
struct FaceMark {
    font: u32,
    string: u32,
    flags: u32,
    colour: [u8; 4],
    /// Its rectangle as shares of the face's.
    at: Rect,
}

/// The attack map's single-tube knob: page and group names.
const TDC_PAGE: &str = "Page TDC";
const SINGLE_KNOB: &str = "Tubes single sel";

/// The face of the attack map's single-tube knob with its numerals (GWX's blank ring), for
/// an optics knob whose own face is painted into the panel. `None` when that knob has no
/// picture or no numerals.
fn attack_map_face(ui: &Ui) -> Option<Face> {
    let tree = &ui.tree;
    let page = tree.find_page(TDC_PAGE)?;
    // Beside the salvo knob: GWX has a second single knob among its FaT/LuT settings.
    let beside = tree.nodes[find::node(tree, page, "Tubes salvo sel")?].parent?;
    let group = find::node(tree, beside, SINGLE_KNOB)?;
    let dial = find::node(tree, group, "Dial")?;
    let of = tree.nodes[dial].rect.filter(|r| r.w > 0.0 && r.h > 0.0)?;
    let picture = tree.layout.items[dial].materials.iter().flatten().next()?;
    let marks: Vec<FaceMark> = (1..=8)
        .map_while(|n| {
            let node = find::node(tree, group, &format!("Sel {n}"))?;
            let item = &tree.layout.items[node];
            let r = tree.nodes[node].rect.filter(|r| r.w > 0.0 && r.h > 0.0)?;
            Some(FaceMark {
                font: item.font?,
                string: item.text?,
                flags: item.text_flags.unwrap_or(0),
                colour: item.color.map_or([255; 4], |c| c.to_bytes()),
                at: Rect::new(
                    (r.x - of.x) / of.w,
                    (r.y - of.y) / of.h,
                    r.w / of.w,
                    r.h / of.h,
                ),
            })
        })
        .collect();
    (!marks.is_empty()).then(|| Face {
        path: picture.path.clone(),
        crop: picture.crop,
        marks,
    })
}

/// The single-shot face of the salvo knob `def` in `group`: the picture `Single…` the data
/// has beside the knob's own `Salvo…` (OAE's optics pages: `Salvo.tga`, `Single.tga`, the
/// same knob positions); for a knob without a picture of its own (GWX's optics panel has the
/// salvo face painted in) the attack map's ([`attack_map_face`]). `None` where the page has a `Tubes single sel` knob beside it (the
/// TDC pages) or the data has no such picture.
fn single_face(ui: &Ui, def: &DialDef, group: Option<NodeIndex>) -> Option<Face> {
    let tree = &ui.tree;
    let parent = tree.nodes[group?].parent?;
    if find::node(tree, parent, SINGLE_KNOB).is_some() {
        return None;
    }
    let own = &tree.layout.items[tree.node(def.dial)?].materials;
    let Some(face) = own.iter().flatten().next() else {
        return attack_map_face(ui);
    };
    let cut = face.path.rfind(['/', '\\']).map_or(0, |i| i + 1);
    let (dir, file) = face.path.split_at(cut);
    let salvo = file.get(..5).filter(|s| s.eq_ignore_ascii_case("salvo"))?;
    let path = format!("{dir}Single{}", &file[salvo.len()..]);
    ui.vfs.exists(&path).then_some(Face {
        path,
        crop: face.crop,
        marks: Vec::new(),
    })
}

impl BoundDial {
    /// What the dial shows and sets now: a salvo knob with a single-shot face
    /// ([`single_face`]) is the single-tube knob while the TDC is on single shots.
    fn kind_now(&self, m: &HudModel) -> DialKind {
        if self.single_face.is_some() && !m.tdc.as_ref().is_some_and(|t| t.salvo) {
            DialKind::Tube
        } else {
            self.kind
        }
    }

    /// A dial without a layout (tests).
    #[cfg(test)]
    pub(super) fn bare(def: DialDef) -> BoundDial {
        BoundDial {
            kind: DialKind::of(def.kind),
            def,
            group: None,
            needle_rect: None,
            group_rect: None,
            single_face: None,
        }
    }
}

/// An ongoing drag on a dial.
#[derive(Debug, Clone, Copy)]
pub(super) struct Drag {
    pub dial: usize,
    /// Value at the press (relative dials).
    pub start_value: f32,
    pub start_angle: f32,
    pub value: f32,
    /// Value last sent (commands while dragging).
    pub sent: Option<f32>,
    /// Value the dial last made a sound at.
    pub sounded: f32,
}

/// The dials of `cfg/Dials.cfg` whose needles the layout has.
pub(super) fn bind(ui: &Ui) -> Vec<BoundDial> {
    let tree = &ui.tree;
    let dials: Vec<BoundDial> = crate::dials::load(&ui.vfs)
        .into_iter()
        .filter_map(|def| {
            let needle = tree.node(def.needle)?;
            let group = tree.nodes[needle].parent;
            let kind = DialKind::of(def.kind);
            // The packs pair each switch with a "holder" of the same type and needle but
            // another command (`radar_toggle_sweep_focus`): only the switch is bound.
            if kind == DialKind::InputSwitch
                && !def.command.eq_ignore_ascii_case("toggle_tdc_autoupdate")
            {
                return None;
            }
            Some(BoundDial {
                kind,
                group,
                needle_rect: tree.nodes[needle].rect,
                group_rect: group.and_then(|g| tree.nodes[g].rect),
                single_face: (kind == DialKind::SalvoTube)
                    .then(|| single_face(ui, &def, group))
                    .flatten(),
                def,
            })
        })
        .collect();
    let has = |k: &[DialKind]| dials.iter().any(|d| k.contains(&d.kind));
    if has(&[DialKind::BatteryFore, DialKind::BatteryAft]) {
        tracing::info!("hud: the fore and aft battery dials both show the boat's one battery");
    }
    if has(&[DialKind::ShaftRpmPort, DialKind::ShaftRpmStarboard]) {
        tracing::info!("hud: the port and starboard shaft dials both show the boat's one plant");
    }
    dials
}

impl Hud {
    /// Draws the tube numerals of the blank single-shot faces ([`Face::marks`], the boat's
    /// tubes only) right over the face, under the needle.
    pub(super) fn dial_face_marks(&self, ui: &mut Ui, list: &mut DrawList) {
        for d in &self.dials {
            let Some(face) = d.single_face.as_ref().filter(|f| !f.marks.is_empty()) else {
                continue;
            };
            if d.kind_now(&self.model) != DialKind::Tube {
                continue;
            }
            let Some(node) = ui.tree.node(d.def.dial) else {
                continue;
            };
            let Some(p) = list.placed.iter().rev().find(|p| p.node == node) else {
                continue;
            };
            let (r, scale) = (p.rect, p.scale);
            let Some(at) = list
                .cmds
                .iter()
                .rposition(|c| matches!(c, DrawCmd::Image { dst, .. } if *dst == r))
            else {
                continue;
            };
            let mut marks = Vec::new();
            for m in face.marks.iter().take(self.model.tubes.len()) {
                let text = ui.menu_string(m.string);
                let font = ui
                    .fonts
                    .load(&ui.vfs, &ui.tree.layout, &mut ui.textures, m.font);
                if let Some(font) = font {
                    let rect = Rect::new(
                        r.x + m.at.x * r.w,
                        r.y + m.at.y * r.h,
                        m.at.w * r.w,
                        m.at.h * r.h,
                    );
                    let style = TextStyle::new(m.flags, scale, m.colour);
                    layout_text(font, &text, rect, &style, &mut marks);
                }
            }
            list.cmds.splice(at + 1..at + 1, marks);
        }
    }

    /// The draggable dial (one with a command) whose dial face is at a point.
    pub(super) fn dial_at(&self, ui: &Ui, x: f32, y: f32) -> Option<usize> {
        self.placed.iter().rev().find_map(|p| {
            if !p.rect.contains(x, y) {
                return None;
            }
            let id = ui.tree.layout.items[p.node].id;
            let manual = self.manual_input();
            self.dials.iter().position(|d| {
                !d.def.command.is_empty()
                    && d.kind != DialKind::Other
                    && (manual || !d.kind.is_target_data())
                    && (d.def.dial == id || d.def.needle == id)
            })
        })
    }

    /// The TDC's input switch is on manual: the target-data dials can be turned.
    pub(super) fn manual_input(&self) -> bool {
        self.model.tdc.as_ref().is_some_and(|t| !t.auto_update)
    }

    /// Pointer direction from a dial's centre (degrees clockwise from up).
    pub(super) fn pointer_angle(&self, ui: &Ui, dial: usize, x: f32, y: f32) -> Option<f32> {
        let d = &self.dials[dial];
        let centre = |id: ItemId| {
            self.item_rect(ui, id)
                .map(|r| (r.x + r.w * 0.5, r.y + r.h * 0.5))
        };
        let (cx, cy) = centre(d.def.needle).or_else(|| centre(d.def.dial))?;
        Some((x - cx).atan2(cy - y).to_degrees())
    }

    /// The value a dial shows now (start of a relative drag).
    pub(super) fn dial_current(&self, dial: usize) -> f32 {
        dial_values(&self.dials[dial], &self.model)
            .1
            .or(dial_values(&self.dials[dial], &self.model).0)
            .unwrap_or(self.dials[dial].def.values.0)
    }

    /// The wheel over a TDC dial nudges its value (a line = 1 degree, 0.5 kn or m, 3% of
    /// the range), sent at once; false for the other dials.
    pub(super) fn wheel_dial(&mut self, dial: usize, lines: i32) -> bool {
        let d = &self.dials[dial];
        let up = -lines as f32;
        let (lo, hi) = (
            d.def.values.0.min(d.def.values.1),
            d.def.values.0.max(d.def.values.1),
        );
        let now = self.dial_current(dial);
        let next = match d.kind {
            DialKind::Bearing | DialKind::AngleOnBow | DialKind::NotepadAob => now + up,
            DialKind::TargetSpeed | DialKind::TorpDepth | DialKind::Spread => now + 0.5 * up,
            DialKind::Range => (now * 1.03f32.powf(up) / 10.0).round() * 10.0,
            _ => return false,
        };
        let v = if d.kind == DialKind::Bearing {
            next
        } else {
            next.clamp(lo, hi)
        };
        self.dial_command(dial, v);
        true
    }

    pub(super) fn dial_value_at(&self, ui: &Ui, drag: &Drag, x: f32, y: f32) -> f32 {
        let d = &self.dials[drag.dial];
        let Some(a) = self.pointer_angle(ui, drag.dial, x, y) else {
            return drag.value;
        };
        let (a0, a1) = d.def.sweep();
        let (v0, v1) = d.def.values;
        if d.kind == DialKind::Compass {
            // The card turns with the heading: the pointer gives a relative bearing.
            return (self.model.heading + a).rem_euclid(360.0);
        }
        if d.def.relative && (a1 - a0).abs() > f32::EPSILON {
            let turn = angle_diff(a, drag.start_angle);
            let v = to_face(d, drag.start_value) + turn * (v1 - v0) / (a1 - a0);
            return from_face(d, v.clamp(v0.min(v1), v0.max(v1)));
        }
        from_face(d, d.def.value(a))
    }

    pub(super) fn drag_moved(&mut self) {
        let Some(mut drag) = self.drag else { return };
        let d = &self.dials[drag.dial];
        // The dial's own click sound each time it passes a step (`SndStep`, `SndList`).
        if let Some(name) = d.def.sound.turned(drag.sounded, drag.value) {
            self.sounds
                .push(crate::sound::UiSound::Dial(name.to_string()));
        }
        drag.sounded = drag.value;
        self.drag = Some(drag);
        let d = &self.dials[drag.dial];
        if let Some(new) = d.def.new_needle {
            let angle = if d.kind == DialKind::Compass {
                angle_diff(drag.value, self.model.heading)
            } else {
                d.def.angle(to_face(d, drag.value))
            };
            self.state.set_angle(new, angle);
            self.state.set_visible(new, true);
        }
        if d.def.drag && drag.sent != Some(drag.value) {
            drag.sent = Some(drag.value);
            self.drag = Some(drag);
            self.dial_command(drag.dial, drag.value);
        }
    }

    /// A press on a boat dial (a command, no `CmdOnDrag`: heading, rudder, depth, ...)
    /// sends its order at once; a later drag only moves the ordered needle and the last
    /// value goes out on release.
    pub(super) fn press_send(&mut self) {
        let Some(mut drag) = self.drag else { return };
        if self.dials[drag.dial].def.acts_on_press() && drag.sent.is_none() {
            drag.sent = Some(drag.value);
            self.drag = Some(drag);
            self.dial_command(drag.dial, drag.value);
        }
    }

    pub(super) fn dial_command(&mut self, dial: usize, v: f32) {
        let d = &self.dials[dial];
        let pattern = match d.kind {
            DialKind::StraightRun => Some(AttackCommand::StraightRun(v.max(0.0))),
            DialKind::SecondGyro => Some(AttackCommand::SecondGyro(v)),
            DialKind::PatternLeg => Some(AttackCommand::PatternLeg(v.max(0.0))),
            DialKind::PatternAngle => Some(AttackCommand::PatternAngle(v)),
            _ => None,
        };
        if let Some(c) = pattern {
            self.attack_commands.push(c);
            return;
        }
        let c = match d.kind_now(&self.model) {
            DialKind::Throttle => HudCommand::Telegraph(telegraph_at(v)),
            DialKind::Speed => HudCommand::Speed(v / MS_PER_KNOT),
            // `RealVal=35,-35`: positive values are to port.
            DialKind::Rudder => HudCommand::Rudder(-v),
            DialKind::Compass => HudCommand::Course(v),
            DialKind::Depth => HudCommand::Depth(v.max(0.0)),
            DialKind::TorpDepth => HudCommand::Tdc(TdcSetting::TorpedoDepth(v)),
            DialKind::TorpSpeedSetting => {
                HudCommand::Tdc(TdcSetting::TorpedoSpeed(v.round().clamp(0.0, 2.0) as u8))
            }
            DialKind::Pistol => HudCommand::Tdc(TdcSetting::Magnetic(v >= 0.5)),
            DialKind::SalvoMode => HudCommand::Tdc(TdcSetting::Salvo(v >= 0.5)),
            DialKind::Bearing => HudCommand::Tdc(TdcSetting::Bearing(v.rem_euclid(360.0))),
            DialKind::Range => HudCommand::Tdc(TdcSetting::Range(v)),
            DialKind::AngleOnBow | DialKind::NotepadAob => {
                HudCommand::Tdc(TdcSetting::AngleOnBow(v))
            }
            DialKind::TargetSpeed => HudCommand::Tdc(TdcSetting::TargetSpeed(v)),
            DialKind::Tube => {
                HudCommand::Tdc(TdcSetting::Tube((v.round().max(1.0) - 1.0).min(7.0) as u8))
            }
            DialKind::SalvoTube => {
                HudCommand::Tdc(TdcSetting::SalvoPreset(v.round().clamp(1.0, 8.0) as u8))
            }
            DialKind::Spread => HudCommand::Tdc(TdcSetting::Spread(v)),
            DialKind::InputSwitch => HudCommand::Tdc(TdcSetting::AutoUpdate(v < 0.5)),
            _ => return,
        };
        self.commands.push(c);
    }

    /// The needles of the dials of a kind that were drawn last (tests, scripted drags).
    pub fn dial_needles(&self, ui: &Ui, kind: DialKind) -> Vec<ItemId> {
        self.dials
            .iter()
            .filter(|d| {
                d.kind_now(&self.model) == kind && self.item_rect(ui, d.def.needle).is_some()
            })
            .map(|d| d.def.needle)
            .collect()
    }

    /// The dial definition behind a needle.
    pub fn dial_def(&self, needle: ItemId) -> Option<&DialDef> {
        self.dials
            .iter()
            .find(|d| d.def.needle == needle)
            .map(|d| &d.def)
    }
}

/// The deepest keel reading (m) of a boat lying surfaced (a surfaced Type VIIC
/// reads 4 to 7 m on the depth gauge).
const SURFACED_READING: f32 = 7.0;

/// Signed difference `a - b` wrapped to -180..180.
pub(super) fn angle_diff(a: f32, b: f32) -> f32 {
    (a - b + 180.0).rem_euclid(360.0) - 180.0
}

/// The clock hour hand's value: hours + minutes / 60 (+ seconds / 3600) of the HUD clock
/// (`clock`, seconds since midnight), 0..24.
fn clock_hours(clock: f64) -> f32 {
    (clock.rem_euclid(86_400.0) / 3600.0) as f32
}

/// The clock minute (and seconds) hands' value: minutes + seconds / 60, 0..60.
fn clock_minutes(clock: f64) -> f32 {
    (clock.rem_euclid(3600.0) / 60.0) as f32
}

/// The stopwatch's minute hands' value at `seconds`, 0..60 round the small face: that face
/// counts twelve minutes a turn (its figures 0, 3, 6 and 9), five of the value's units each.
fn chrono_minutes(seconds: f32) -> f32 {
    (seconds / 12.0).rem_euclid(60.0)
}

/// (current, ordered) values of a dial from the model; `None` hides the needle.
fn dial_values(d: &BoundDial, m: &HudModel) -> (Option<f32>, Option<f32>) {
    let tdc = m.tdc.as_ref();
    match d.kind_now(m) {
        // Surfaced with the surface ordered: one needle (a surfaced boat's gauge
        // shows only the black needle at its 4-7 m reading, no ordered needle at 0).
        DialKind::Depth => (
            Some(m.depth.max(0.0)),
            (m.ordered_depth > 0.5 || m.depth > SURFACED_READING)
                .then_some(m.ordered_depth.max(0.0)),
        ),
        DialKind::Speed => (
            Some(m.speed.abs() * MS_PER_KNOT),
            m.ordered_speed.map(|s| s.abs() * MS_PER_KNOT),
        ),
        // The answering needle (`CrtVal`) at the engine room's answer, the order handle
        // (`NewVal`) at the order.
        DialKind::Throttle => (
            Some(telegraph_value(m.answered_telegraph)),
            Some(telegraph_value(m.telegraph)),
        ),
        // The dial's values are port-positive (`notes/formats/menu-ini/README.md`, Rudder).
        DialKind::Rudder => (Some(-m.rudder), m.ordered_rudder.map(|r| -r)),
        DialKind::Compass => (Some(m.heading), m.ordered_course),
        DialKind::ClockHour => (Some(clock_hours(m.clock)), None),
        DialKind::ClockMinute => (Some(clock_minutes(m.clock)), None),
        DialKind::ShaftRpmPort => (m.shaft_rpm.map(|s| s[0]), None),
        DialKind::ShaftRpmStarboard => (m.shaft_rpm.map(|s| s[1]), None),
        DialKind::BatteryFore => (m.battery_banks.map(|b| b[0]), None),
        DialKind::BatteryAft => (m.battery_banks.map(|b| b[1]), None),
        // A tube the boat does not have hides its indicator.
        DialKind::TubeDoor(n) => (m.tube_doors.get(usize::from(n)).copied(), None),
        DialKind::ChronoSec => (Some(m.chronometer.rem_euclid(60.0)), None),
        DialKind::ChronoMin => (Some(chrono_minutes(m.chronometer)), None),
        DialKind::RunSec => (
            tdc.and_then(|t| t.run_time).map(|s| s.rem_euclid(60.0)),
            None,
        ),
        DialKind::RunMin => (tdc.and_then(|t| t.run_time).map(chrono_minutes), None),
        DialKind::SalvoMode => (tdc.map(|t| f32::from(u8::from(t.salvo))), None),
        DialKind::TorpDepth => (tdc.map(|t| t.torpedo_depth), None),
        DialKind::TorpSpeed => (tdc.map(|t| t.torpedo_speed), None),
        DialKind::TorpSpeedSetting => (tdc.map(|t| f32::from(t.torpedo_speed_setting)), None),
        DialKind::Pistol => (tdc.map(|t| f32::from(u8::from(t.magnetic))), None),
        DialKind::Bearing => (tdc.map(|t| t.bearing.rem_euclid(360.0)), None),
        DialKind::BearingUnits => (tdc.map(|t| t.bearing.rem_euclid(10.0)), None),
        DialKind::Range => (tdc.map(|t| t.range), None),
        DialKind::AngleOnBow | DialKind::NotepadAob => (tdc.map(|t| t.angle_on_bow), None),
        DialKind::TargetSpeed => (tdc.map(|t| t.target_speed), None),
        DialKind::Gyro => (tdc.map(|t| t.gyro_angle.rem_euclid(360.0)), None),
        DialKind::GyroUnits => (tdc.map(|t| t.gyro_angle.rem_euclid(10.0)), None),
        DialKind::Tube => (Some(m.selected_tube as f32 + 1.0), None),
        DialKind::SalvoTube => (tdc.map(|t| f32::from(t.salvo_preset.unwrap_or(1))), None),
        DialKind::Spread => (tdc.map(|t| t.spread), None),
        DialKind::InputSwitch => (tdc.map(|t| if t.auto_update { 0.0 } else { 1.0 }), None),
        DialKind::Fuel => (m.fuel, None),
        // A share of the capacity on the dial's own scale (`RealVal`, kg/cm²: stock and
        // OAE 0–200, GWX 0–205).
        DialKind::Air => (
            m.compressed_air
                .map(|s| s * d.def.values.0.max(d.def.values.1)),
            None,
        ),
        DialKind::Battery => (m.battery, None),
        DialKind::Co2 => (m.co2, None),
        DialKind::StraightRun => (
            m.attack
                .as_ref()
                .map(|a| a.pattern.straight_run.unwrap_or(a.pattern.auto_run)),
            None,
        ),
        DialKind::SecondGyro => (m.attack.as_ref().map(|a| a.pattern.second_gyro), None),
        DialKind::PatternLeg => (m.attack.as_ref().map(|a| a.pattern.leg), None),
        DialKind::PatternAngle => (m.attack.as_ref().map(|a| a.pattern.angle), None),
        DialKind::Other => (None, None),
    }
}

/// A dial value → the value its face shows linearly. `Logarithmic=f` dials (the TDC range,
/// 300–10 000 m, f = 30) bend the share `t` of the way through the value range to
/// `ln(t f + 1) / ln(f + 1)` before it is laid over the sweep; a factor of zero or less
/// leaves the dial linear.
#[allow(clippy::float_cmp)] // exact: a degenerate value range has identical bounds
fn to_face(d: &BoundDial, v: f32) -> f32 {
    let (v0, v1) = d.def.values;
    let f = d.def.logarithmic.unwrap_or(0.0);
    if f <= 0.0 || v1 == v0 {
        return v;
    }
    let t = ((v - v0) / (v1 - v0)).clamp(0.0, 1.0);
    let bent = (t * f + 1.0).ln() / (f + 1.0).ln();
    v0 + (v1 - v0) * bent
}

/// Inverse of [`to_face`]: `((f + 1)^u - 1) / f` for the share `u` of the sweep.
#[allow(clippy::float_cmp)] // exact: a degenerate value range has identical bounds
fn from_face(d: &BoundDial, f: f32) -> f32 {
    let (v0, v1) = d.def.values;
    let k = d.def.logarithmic.unwrap_or(0.0);
    if k <= 0.0 || v1 == v0 {
        return f;
    }
    let u = ((f - v0) / (v1 - v0)).clamp(0.0, 1.0);
    v0 + (v1 - v0) * (((k + 1.0).powf(u) - 1.0) / k)
}

/// Turns (or, for linear dials, moves) a dial's needles to the model's values.
pub(super) fn set_dial(st: &mut UiState, d: &BoundDial, m: &HudModel) {
    let (cur, new) = dial_values(d, m);
    if d.kind == DialKind::Other {
        return;
    }
    if let Some(face) = &d.single_face {
        let single = d.kind_now(m) == DialKind::Tube;
        st.set_image(d.def.dial, single.then(|| face.path.clone()));
        st.set_image_crop(d.def.dial, face.crop.filter(|_| single));
        // An item without a picture may be fully transparent (GWX's).
        let shown = single && !face.marks.is_empty();
        st.set_tint(d.def.dial, shown.then_some([255; 4]));
    }
    let angle = |v: f32| {
        if d.kind == DialKind::Compass {
            // `Dynamic`: the card turns so that the heading is at the top; the course
            // pointer stands at the ordered course on the card (Likely).
            angle_diff(-v, 0.0)
        } else {
            d.def.angle(to_face(d, v))
        }
    };
    match cur {
        Some(v) if d.def.circular => {
            st.set_visible(d.def.needle, true);
            st.set_angle(d.def.needle, angle(v));
        }
        Some(v) => {
            // A linear needle: `DialVal` gives its bottom edge below the group's top.
            st.set_visible(d.def.needle, true);
            if let (Some(n), Some(g)) = (d.needle_rect, d.group_rect) {
                let bottom = g.y + d.def.angle(to_face(d, v));
                st.set_canvas_rect(d.def.needle, Some(Rect::new(n.x, bottom - n.h, n.w, n.h)));
            }
        }
        None => st.set_visible(d.def.needle, false),
    }
    if let Some(n) = d.def.new_needle {
        match new {
            Some(v) => {
                st.set_visible(n, true);
                let a = if d.kind == DialKind::Compass {
                    angle_diff(v, m.heading)
                } else {
                    angle(v)
                };
                st.set_angle(n, a);
            }
            None => st.set_visible(n, false),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn telegraph_round_trip() {
        for t in Telegraph::ALL {
            assert_eq!(telegraph_at(telegraph_value(t)), t);
        }
        assert_eq!(telegraph_at(0.0), Telegraph::EmergencyAstern);
        assert_eq!(telegraph_at(1.2), Telegraph::FullAstern);
        assert_eq!(telegraph_at(10.0), Telegraph::Flank);
    }

    #[test]
    fn logarithmic_range_face() {
        let def = crate::dials::DialDef {
            name: "Sol_Range".into(),
            kind: 26,
            command: "Set_TDC_target_range".into(),
            dial: ItemId(1),
            needle: ItemId(2),
            new_needle: None,
            angles: (0.0, 330.0),
            values: (300.0, 10_000.0),
            drag: true,
            relative: true,
            circular: true,
            logarithmic: Some(30.0),
            sound: Default::default(),
        };
        let d = BoundDial {
            def,
            kind: DialKind::Range,
            group: None,
            needle_rect: None,
            group_rect: None,
            single_face: None,
        };
        // 1000 m is 7.2 % through the range: ln(0.0722 * 30 + 1) / ln(31) = 0.3357.
        let t = (to_face(&d, 1000.0) - 300.0) / 9700.0;
        assert!((t - 0.3357).abs() < 1e-3, "{t}");
        for v in [300.0, 1000.0, 2500.0, 10_000.0] {
            assert!((from_face(&d, to_face(&d, v)) - v).abs() < 0.5, "{v}");
        }
        let linear = BoundDial {
            def: crate::dials::DialDef {
                logarithmic: None,
                ..d.def.clone()
            },
            ..d
        };
        assert_eq!(to_face(&linear, 1000.0), 1000.0);
        assert_eq!(DialKind::of(20), DialKind::StraightRun);
        assert_eq!(DialKind::of(23), DialKind::PatternAngle);
        assert_eq!(DialKind::of(31), DialKind::Tube);
        assert_eq!(DialKind::of(32), DialKind::SalvoTube);
    }

    /// A bare dial of `kind` over `values` (no layout).
    fn bare(kind: i64, values: (f32, f32), angles: (f32, f32)) -> BoundDial {
        BoundDial::bare(crate::dials::DialDef {
            name: String::new(),
            kind,
            command: String::new(),
            dial: ItemId(1),
            needle: ItemId(2),
            new_needle: None,
            angles,
            values,
            drag: false,
            relative: false,
            circular: true,
            logarithmic: None,
            sound: Default::default(),
        })
    }

    #[test]
    fn clock_hands_follow_the_hud_clock() {
        let m = HudModel {
            clock: 13.0 * 3600.0 + 30.0 * 60.0 + 15.0,
            ..HudModel::default()
        };
        let hours = bare(8, (0.0, 24.0), (0.0, 720.0));
        let minutes = bare(9, (0.0, 60.0), (0.0, 360.0));
        let seconds = bare(9, (0.0, 60.0), (0.0, 21_600.0));
        assert_eq!(hours.kind, DialKind::ClockHour);
        assert_eq!(seconds.kind, DialKind::ClockMinute);
        let h = dial_values(&hours, &m).0.unwrap();
        let min = dial_values(&minutes, &m).0.unwrap();
        assert!((h - 13.504).abs() < 1e-3, "{h}");
        assert!((min - 30.25).abs() < 1e-4, "{min}");
        // The seconds hand: 15 s past the minute is a quarter turn past whole turns.
        let a = seconds.def.angle(dial_values(&seconds, &m).0.unwrap());
        assert!((a.rem_euclid(360.0) - 90.0).abs() < 0.05, "{a}");
        // The hour hand turns twice a day: 13:30:15 stands just past the half hour.
        let a = hours.def.angle(h);
        assert!((a.rem_euclid(360.0) - 45.125).abs() < 0.05, "{a}");
    }

    #[test]
    fn the_stopwatch_minute_hands_turn_once_in_twelve_minutes() {
        let at = |seconds: f32| {
            let m = HudModel {
                chronometer: seconds,
                ..HudModel::default()
            };
            let hand = bare(14, (0.0, 60.0), (0.0, 360.0));
            assert_eq!(hand.kind, DialKind::ChronoMin);
            hand.def.angle(dial_values(&hand, &m).0.unwrap())
        };
        // Three minutes: on the small face's 3.
        assert!((at(180.0) - 90.0).abs() < 1e-3);
        assert!((at(9.0 * 60.0) - 270.0).abs() < 1e-3);
        assert!((at(15.0 * 60.0) - 90.0).abs() < 1e-3);
    }

    #[test]
    fn shaft_battery_and_door_dials_take_their_own_values() {
        let m = HudModel {
            shaft_rpm: Some([95.5, -40.0]),
            battery_banks: Some([0.8, 0.3]),
            tube_doors: vec![0.0, 0.0, 1.0, 0.25],
            ..HudModel::default()
        };
        let value = |kind: i64| dial_values(&bare(kind, (0.0, 1.0), (0.0, 90.0)), &m).0;
        assert_eq!(DialKind::of(2), DialKind::ShaftRpmPort);
        assert_eq!(value(2), Some(95.5));
        assert_eq!(value(3), Some(-40.0));
        assert_eq!(value(37), Some(0.8));
        assert_eq!(value(38), Some(0.3));
        // Tube 3 (type 50) open, tube 4 a quarter open, tubes 5 and 6 absent: hidden.
        assert_eq!(DialKind::of(50), DialKind::TubeDoor(2));
        assert_eq!(value(48), Some(0.0));
        assert_eq!(value(50), Some(1.0));
        assert_eq!(value(51), Some(0.25));
        assert_eq!(value(52), None);
        assert_eq!(value(53), None);
        // Without the instruments' values the needles hide.
        let none = HudModel::default();
        assert_eq!(
            dial_values(&bare(2, (0.0, 1.0), (0.0, 90.0)), &none).0,
            None
        );
        assert_eq!(
            dial_values(&bare(37, (0.0, 1.0), (0.0, 90.0)), &none).0,
            None
        );
    }

    #[test]
    fn every_type_the_sets_use_is_driven_but_the_dropped_knob() {
        // The types of the three sets' dial files.
        let used = (0..=5)
            .chain(8..=9)
            .chain(12..=43)
            .chain(48..=53)
            .chain([56]);
        for t in used {
            let driven = DialKind::of(t) != DialKind::Other;
            assert_eq!(driven, !DialKind::DROPPED.contains(&t), "type {t}");
        }
        assert_eq!(DialKind::of(6), DialKind::Other);
    }

    #[test]
    fn angles() {
        assert_eq!(angle_diff(10.0, 350.0), 20.0);
        assert_eq!(angle_diff(350.0, 10.0), -20.0);
    }
}
