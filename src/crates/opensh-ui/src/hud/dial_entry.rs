//! Typed values on the TDC dials (*our choice*: the original has no entry for them, and
//! its layouts have no edit box on the attack pages; its dials only turn). A double-click
//! on a TDC dial opens a box over the dial, drawn like the layout's edit boxes (their
//! `Back_1.tga` backing, the layout's font), holding the value the dial shows; typing
//! replaces it, Backspace takes a character back, Enter sets the dial, Escape or a press
//! elsewhere cancels. Units are the dial's own: degrees (bearing, angle on bow, spread,
//! gyro and pattern angles), metres (range, depth, straight run, leg), knots (target
//! speed). An angle on bow may carry its side: `30S` / `S30` starboard, `30P` port, or a
//! sign (positive = starboard). Drags and the wheel work as before.

use super::crew_page::DOUBLE_CLICK_SECONDS;
use super::{DialKind, Hud};
use crate::Ui;
use crate::draw::{DrawCmd, TextStyle, layout_text};
use crate::screens::Input;
use crate::state::Key;
use crate::tree::Rect;

/// The backing of the layout's edit boxes.
const EDIT_BACKING: &str = "data/Menu/Data/Back_1.tga";
/// Most characters typed into the box.
const MAX_CHARS: usize = 8;
/// The text's colour (the layout's edit boxes draw white text).
const TEXT_COLOUR: [u8; 4] = [255, 255, 255, 255];

/// A typed value being entered on a dial.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct DialEntry {
    /// The dial (index into the bound dials).
    pub dial: usize,
    /// The text so far.
    pub text: String,
    /// The text is the dial's value as opened: the first character typed replaces it.
    pub fresh: bool,
}

/// Whether a dial of this kind takes a typed value.
pub fn typeable(kind: DialKind) -> bool {
    matches!(
        kind,
        DialKind::Bearing
            | DialKind::Range
            | DialKind::AngleOnBow
            | DialKind::NotepadAob
            | DialKind::TargetSpeed
            | DialKind::TorpDepth
            | DialKind::Spread
            | DialKind::StraightRun
            | DialKind::SecondGyro
            | DialKind::PatternLeg
            | DialKind::PatternAngle
    )
}

/// Whether a dial of this kind takes a typed value opened by its data command's key (the
/// key table's value commands, `crate::hud::Hud::open_dial_entry_for`): the TDC's dials
/// and the boat's own: depth (metres), speed (knots), rudder (degrees, `15P` / `15S` or a
/// sign, positive = starboard), course (degrees), the telegraph (the dial's 0..10 scale).
pub fn typeable_by_command(kind: DialKind) -> bool {
    typeable(kind)
        || matches!(
            kind,
            DialKind::Depth
                | DialKind::Speed
                | DialKind::Rudder
                | DialKind::Compass
                | DialKind::Throttle
        )
}

/// The value typed for a dial of `kind` (its units); `None` when it is no number.
pub fn parse(kind: DialKind, text: &str) -> Option<f32> {
    let t = text.trim().replace(',', ".").to_ascii_uppercase();
    let aob = matches!(
        kind,
        DialKind::AngleOnBow | DialKind::NotepadAob | DialKind::Rudder
    );
    let (side, number) = match (aob, t.strip_prefix(['S', 'P']), t.strip_suffix(['S', 'P'])) {
        (true, Some(rest), _) => (Some(t.starts_with('P')), rest.trim()),
        (true, None, Some(rest)) => (Some(t.ends_with('P')), rest.trim()),
        _ => (None, t.as_str()),
    };
    let v: f32 = number.parse().ok().filter(|v: &f32| v.is_finite())?;
    Some(match side {
        Some(true) => -v.abs(),
        Some(false) => v.abs(),
        None => v,
    })
}

/// The dial's value as the box first shows it (whole units; knots and degrees of spread
/// to a tenth).
fn shown(kind: DialKind, v: f32) -> String {
    match kind {
        DialKind::Speed => shown(DialKind::TargetSpeed, v / opensh_core::units::KNOT_F32),
        DialKind::Rudder => format!("{}", (-v).round() as i64),
        DialKind::Compass => format!("{}", v.rem_euclid(360.0).round() as i64 % 360),
        DialKind::TargetSpeed | DialKind::Spread => {
            let s = format!("{v:.1}");
            s.strip_suffix(".0").map_or(s.clone(), str::to_string)
        }
        _ => format!("{}", v.round() as i64),
    }
}

impl Hud {
    /// A TDC dial's typed value is being entered (keys go to the HUD meanwhile).
    pub fn dial_entry_open(&self) -> bool {
        self.dial_entry.is_some()
    }

    /// The text of the open entry (tests, scripted input).
    pub fn dial_entry_text(&self) -> Option<&str> {
        self.dial_entry.as_ref().map(|e| e.text.as_str())
    }

    /// A press on dial `dial`: the second press on the same TDC dial within
    /// [`DOUBLE_CLICK_SECONDS`] opens its entry (true: the press is taken).
    pub(super) fn dial_press(&mut self, dial: usize) -> bool {
        let double = self
            .dial_click
            .is_some_and(|(d, at)| d == dial && self.clock - at <= DOUBLE_CLICK_SECONDS);
        if double && typeable(self.dials[dial].kind) {
            self.dial_click = None;
            self.open_dial_entry(dial);
            return true;
        }
        self.dial_click = Some((dial, self.clock));
        false
    }

    /// Opens the entry on a dial with the value it shows.
    pub(super) fn open_dial_entry(&mut self, dial: usize) {
        let kind = self.dials[dial].kind;
        let text = shown(kind, self.dial_current(dial));
        self.dial_entry = Some(DialEntry {
            dial,
            text,
            fresh: true,
        });
    }

    /// A key or typed text while the entry is open; always taken.
    pub(super) fn dial_entry_input(&mut self, input: &Input) -> bool {
        let Some(e) = self.dial_entry.as_mut() else {
            return false;
        };
        match input {
            Input::Text(t) => {
                if std::mem::take(&mut e.fresh) {
                    e.text.clear();
                }
                for c in t.chars() {
                    if (c.is_ascii_digit()
                        || matches!(c, '.' | ',' | '-' | '+' | 'p' | 'P' | 's' | 'S'))
                        && e.text.chars().count() < MAX_CHARS
                    {
                        e.text.push(c);
                    }
                }
            }
            Input::Key(Key::Backspace) => {
                e.fresh = false;
                e.text.pop();
            }
            Input::Key(Key::Escape) => self.dial_entry = None,
            Input::Key(Key::Enter) => self.commit_dial_entry(),
            _ => {}
        }
        true
    }

    /// Sets the dial to the typed value (clamped to its range; a bearing wraps) and closes
    /// the entry; a text that is no number just closes it.
    fn commit_dial_entry(&mut self) {
        let Some(e) = self.dial_entry.take() else {
            return;
        };
        let d = &self.dials[e.dial];
        let Some(v) = parse(d.kind, &e.text) else {
            return;
        };
        let (lo, hi) = (
            d.def.values.0.min(d.def.values.1),
            d.def.values.0.max(d.def.values.1),
        );
        let v = match d.kind {
            DialKind::Bearing | DialKind::Compass => v.rem_euclid(360.0),
            // Knots typed, the dial's metres per second.
            DialKind::Speed => (v * opensh_core::units::KNOT_F32).clamp(lo, hi),
            // Starboard typed positive, the dial's port.
            DialKind::Rudder => (-v).clamp(lo, hi),
            // Any depth the boat's depth dials reach (the shallow dial's range is 25 m).
            DialKind::Depth => {
                let deepest = self
                    .dials
                    .iter()
                    .filter(|d| d.kind == DialKind::Depth)
                    .map(|d| d.def.values.0.max(d.def.values.1))
                    .fold(hi, f32::max);
                v.clamp(0.0, deepest)
            }
            _ => v.clamp(lo, hi),
        };
        self.dial_command(e.dial, v);
    }

    /// Opens the typed entry on the dial drawn now whose data command (`Dials.cfg` `Cmd`,
    /// its first word) is `command` (any case), as the key table's value commands
    /// (`Set_course`, `Set_depth`, ...) ask; false when no such dial is shown.
    pub fn open_dial_entry_for(&mut self, ui: &Ui, command: &str) -> bool {
        let found = (0..self.dials.len()).find(|&i| {
            let d = &self.dials[i];
            let cmd = d.def.command.split(',').next().unwrap_or("").trim();
            cmd.eq_ignore_ascii_case(command)
                && typeable_by_command(d.kind)
                && (self.manual_input() || !d.kind.is_target_data())
                && (self.item_rect(ui, d.def.needle).is_some()
                    || self.item_rect(ui, d.def.dial).is_some())
        });
        match found {
            Some(i) => {
                self.open_dial_entry(i);
                true
            }
            None => false,
        }
    }

    /// Draws the open entry over its dial: the edit-box backing and the text with a caret.
    pub(super) fn dial_entry_overlay(&self, ui: &mut Ui, out: &mut Vec<DrawCmd>) {
        let Some(e) = self.dial_entry.as_ref() else {
            return;
        };
        let d = &self.dials[e.dial];
        let Some(r) = self
            .item_rect(ui, d.def.dial)
            .or_else(|| self.item_rect(ui, d.def.needle))
        else {
            return;
        };
        // A box a third of the dial's height across its middle (at least the text's).
        let h = (r.h / 4.0).max(18.0);
        let w = (r.w * 0.6).max(h * 3.0);
        let dst = Rect::new(r.x + (r.w - w) * 0.5, r.y + (r.h - h) * 0.5, w, h);
        match ui.textures.load(&ui.vfs, EDIT_BACKING) {
            Some(texture) => {
                let (tw, th) = ui.textures.get(texture).map_or((1.0, 1.0), |t| {
                    (t.levels[0].width as f32, t.levels[0].height as f32)
                });
                out.push(DrawCmd::Image {
                    texture,
                    src: Rect::new(0.0, 0.0, tw, th),
                    dst,
                    tint: [255, 255, 255, 255],
                    clip: None,
                });
            }
            None => out.push(DrawCmd::Fill {
                dst,
                color: [20, 20, 20, 230],
            }),
        }
        let Some(font) = ui.tree.layout.fonts.first().map(|f| f.id).and_then(|id| {
            ui.fonts
                .load(&ui.vfs, &ui.tree.layout, &mut ui.textures, id)
                .cloned()
        }) else {
            return;
        };
        let text = format!("{}_", e.text);
        let scale = (h / 24.0).clamp(0.5, 2.0);
        layout_text(
            &font,
            &text,
            dst,
            &TextStyle::new(0x1 | crate::draw::TEXT_NO_CLIP, scale, TEXT_COLOUR),
            out,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::assets::{FontStore, TextureStore};
    use crate::hud::{HudCommand, TdcSetting};
    use crate::tree::{CanvasPolicy, UiTree};
    use opensh_formats::menu::{ItemId, MenuLayout, StringTable};
    use opensh_vfs::Vfs;

    fn range_dial() -> crate::dials::DialDef {
        crate::dials::DialDef {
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
        }
    }

    /// A double-click opens the range dial's entry with its value; typing replaces it,
    /// Enter sets the dial (clamped to its range); Escape cancels.
    #[test]
    fn a_typed_value_sets_the_dial() {
        let ui = Ui {
            vfs: Vfs::default(),
            tree: UiTree::new(MenuLayout::parse(b""), CanvasPolicy::Auto),
            strings: StringTable::parse(b""),
            own: StringTable::default(),
            textures: TextureStore::default(),
            fonts: FontStore::default(),
            help: Default::default(),
        };
        let mut hud = Hud::new(&ui);
        hud.dials
            .push(super::super::dials::BoundDial::bare(range_dial()));
        let dial = hud.dials.len() - 1;
        assert!(!hud.dial_press(dial));
        hud.tick(1.0);
        // Too slow for a double-click.
        assert!(!hud.dial_press(dial));
        hud.tick(0.2);
        assert!(hud.dial_press(dial));
        assert!(hud.dial_entry_open());
        assert_eq!(hud.dial_entry_text(), Some("300"));
        for t in ["1", "5x", "00"] {
            assert!(hud.handle(&ui, &Input::Text(t.into())));
        }
        assert_eq!(hud.dial_entry_text(), Some("1500"));
        assert!(hud.handle(&ui, &Input::Key(Key::Enter)));
        assert!(!hud.dial_entry_open());
        assert_eq!(
            hud.take_commands(),
            [HudCommand::Tdc(TdcSetting::Range(1500.0))]
        );
        // Out of range: clamped; Escape sends nothing.
        hud.open_dial_entry(dial);
        hud.handle(&ui, &Input::Text("99999".into()));
        hud.handle(&ui, &Input::Key(Key::Enter));
        assert_eq!(
            hud.take_commands(),
            [HudCommand::Tdc(TdcSetting::Range(10_000.0))]
        );
        hud.open_dial_entry(dial);
        hud.handle(&ui, &Input::Text("800".into()));
        hud.handle(&ui, &Input::Key(Key::Escape));
        assert!(!hud.dial_entry_open());
        assert!(hud.take_commands().is_empty());
    }

    /// The boat's dials take a typed value in the player's units: knots for the speed
    /// dial (its values are m/s), starboard-positive rudder (its values are port-positive),
    /// a course past 180°.
    #[test]
    fn the_boats_dials_take_typed_values() {
        let ui = Ui {
            vfs: Vfs::default(),
            tree: UiTree::new(MenuLayout::parse(b""), CanvasPolicy::Auto),
            strings: StringTable::parse(b""),
            own: StringTable::default(),
            textures: TextureStore::default(),
            fonts: FontStore::default(),
            help: Default::default(),
        };
        let mut hud = Hud::new(&ui);
        let dial = |kind: i64, command: &str, values: (f32, f32)| crate::dials::DialDef {
            name: command.into(),
            kind,
            command: format!("{command},Crew"),
            values,
            ..range_dial()
        };
        for d in [
            dial(1, "Set_speed", (0.0, 10.3)),
            dial(5, "Set_rudder", (35.0, -35.0)),
            dial(12, "Set_course", (-180.0, 180.0)),
        ] {
            hud.dials.push(super::super::dials::BoundDial::bare(d));
        }
        let n = hud.dials.len();
        for (dial, typed, want) in [
            (n - 3, "10", HudCommand::Speed(10.0)),
            (n - 2, "15S", HudCommand::Rudder(15.0)),
            (n - 2, "p10", HudCommand::Rudder(-10.0)),
            (n - 1, "270", HudCommand::Course(270.0)),
        ] {
            assert!(typeable_by_command(hud.dials[dial].kind));
            hud.open_dial_entry(dial);
            hud.handle(&ui, &Input::Text(typed.into()));
            hud.handle(&ui, &Input::Key(Key::Enter));
            let got = hud.take_commands();
            match (&got[..], &want) {
                ([HudCommand::Speed(a)], HudCommand::Speed(b))
                | ([HudCommand::Rudder(a)], HudCommand::Rudder(b))
                | ([HudCommand::Course(a)], HudCommand::Course(b)) => {
                    assert!((a - b).abs() < 1e-3, "{typed}: {got:?}")
                }
                _ => panic!("{typed}: {got:?}"),
            }
        }
        // Not drawn: no dial to open by its command.
        assert!(!hud.open_dial_entry_for(&ui, "set_course"));
    }

    #[test]
    fn typed_values_parse_in_the_dials_units() {
        assert_eq!(parse(DialKind::Range, " 1200 "), Some(1200.0));
        assert_eq!(parse(DialKind::TargetSpeed, "7,5"), Some(7.5));
        assert_eq!(parse(DialKind::AngleOnBow, "30S"), Some(30.0));
        assert_eq!(parse(DialKind::AngleOnBow, "p45"), Some(-45.0));
        assert_eq!(parse(DialKind::NotepadAob, "-20"), Some(-20.0));
        assert_eq!(parse(DialKind::Bearing, "S30"), None);
        assert_eq!(parse(DialKind::Range, ""), None);
        assert_eq!(parse(DialKind::Range, "abc"), None);
        assert_eq!(shown(DialKind::TargetSpeed, 8.0), "8");
        assert_eq!(shown(DialKind::TargetSpeed, 7.46), "7.5");
        assert_eq!(shown(DialKind::Range, 1234.4), "1234");
        assert!(typeable(DialKind::Range) && !typeable(DialKind::Throttle));
    }
}
