//! Key bindings from the data: one table (command -> keys) read from the data set's keyboard
//! command file (`Cfg/Commands_<lang>.cfg`, `notes/content/rules/commands.md`), so each set's
//! and each pack's own keys apply.
//!
//! The game's key handler is written against the stock default keys. [`KeyMap::resolve`]
//! turns a pressed chord into what the handler expects: the chord of the command the set
//! (or the user's override file) bound the pressed key to. A command OpenSH does not
//! implement is ignored (its key passes through unchanged); a key the set has moved away
//! from an implemented command does nothing. A few pack commands with no stock key (radar
//! sweeps, snorkel up/down) resolve to orders directly.
//!
//! OpenSH's own commands (no set has a key for them): the chief engineer's supply reports
//! `Report_fuel_level` (Ctrl+Shift+F), `Report_co2_level` (Ctrl+Shift+O) and
//! `Report_compressed_air_level` (Ctrl+Shift+A), the questions of his report dials
//! ([`OWN_COMMANDS`]); their default chords are free in all three sets' files.
//!
//! Overrides: `keys.ini` in the folder of the settings file (`OPENSH_CONFIG`), one line
//! `Command=Key, Key, ...` (command names as in the data, any case; keys like `F5`,
//! `Shift+F9`, `Ctrl+PageUp`, `A`, `Numpad4`; an empty list unbinds the command). A listed
//! command's keys replace the set's. `;` starts a comment.

use std::collections::HashMap;
use std::path::Path;

use winit::keyboard::KeyCode as K;

use crate::controls::Action;
use opensh_gamesound::events::SupplyReport;

/// A key with its modifiers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Chord {
    /// The key.
    pub code: K,
    /// Shift held.
    pub shift: bool,
    /// Ctrl held.
    pub ctrl: bool,
}

const fn chord(code: K, shift: bool, ctrl: bool) -> Chord {
    Chord { code, shift, ctrl }
}

/// What a chord does after the table.
#[derive(Debug, Clone, PartialEq)]
pub enum Resolved {
    /// Handle this chord instead (the handler's own key for the command).
    Key(Chord),
    /// Give these orders.
    Orders(Vec<Action>),
    /// Do nothing (the set moved this key's command elsewhere).
    Drop,
    /// Ask the chief engineer for a supply report (OpenSH's own commands).
    Report(SupplyReport),
}

/// OpenSH's own commands: name, what they do and their default chord (Ctrl+Shift with a
/// letter no set binds with both modifiers).
const OWN_COMMANDS: [(&str, SupplyReport, K); 3] = [
    ("report_fuel_level", SupplyReport::Fuel, K::KeyF),
    ("report_co2_level", SupplyReport::Oxygen, K::KeyO),
    (
        "report_compressed_air_level",
        SupplyReport::CompressedAir,
        K::KeyA,
    ),
];

/// The handler's key (the stock default) of every command OpenSH implements.
fn canonical(name: &str) -> Option<Chord> {
    let (code, shift, ctrl) = match name {
        "help" => (K::F1, false, false),
        "pause_game" => (K::Backspace, false, false),
        "time_compr_reduce" => (K::NumpadSubtract, false, false),
        "time_compr_increase" => (K::NumpadAdd, false, false),
        "interior_fore_camera" => (K::F2, false, false),
        "command_room_free_camera" => (K::F2, true, false),
        "periscope_camera" => (K::F3, false, false),
        "conning_deck_camera" => (K::F4, false, false),
        "navigation_2d_map" => (K::F5, false, false),
        "attack_2d_map" => (K::F6, false, false),
        "crew_control" => (K::F7, false, false),
        "mission_order" => (K::F8, false, false),
        "interior_radio_camera" => (K::F9, false, false),
        "deckgun_camera" => (K::F10, false, false),
        "cycle_flak_cam" => (K::F11, false, false),
        "user_free_camera" => (K::F12, false, false),
        "uzo_camera" => (K::KeyU, false, false),
        "binocular_camera" => (K::KeyB, false, false),
        "obs_periscope_camera" => (K::KeyO, false, false),
        "flakgun_camera" => (K::KeyF, false, false),
        "a01gun_camera" => (K::KeyT, false, false),
        "a02gun_camera" => (K::KeyG, false, false),
        "toggle_radio_messages" => (K::KeyM, false, false),
        "toggle_captain_log" => (K::KeyK, false, false),
        "recognition_manual" => (K::KeyN, false, false),
        "weapons_mng" => (K::KeyI, false, false),
        "toggle_lock_target" => (K::KeyL, false, false),
        "camera_on_prev_unit" => (K::Comma, false, false),
        "camera_on_next_unit" => (K::Period, false, false),
        "close_event_cam" => (K::Slash, false, false),
        "cam_zoom_cycle" => (K::Tab, false, false),
        "rise_periscope" => (K::PageUp, false, false),
        "lower_periscope" => (K::PageDown, false, false),
        "rise_whole_periscope" => (K::PageUp, false, true),
        "lower_whole_periscope" => (K::PageDown, false, true),
        "open_sel_torpedo_tube" => (K::KeyQ, false, false),
        "close_sel_torpedo_tube" => (K::KeyW, false, false),
        "cycle_torp_tube" => (K::KeyY, false, false),
        "cycle_fore_torp_tube" => (K::KeyY, true, false),
        "cycle_aft_torp_tube" => (K::KeyY, false, true),
        "fire_torpedo" => (K::Enter, false, false),
        "all_stop" => (K::Backquote, false, false),
        "ahead_slow" => (K::Digit1, false, false),
        "ahead_one_third" => (K::Digit2, false, false),
        "ahead_standard" => (K::Digit3, false, false),
        "ahead_full" => (K::Digit4, false, false),
        "ahead_flank" => (K::Digit5, false, false),
        "back_slow" => (K::Digit6, false, false),
        "back_standard" => (K::Digit7, false, false),
        "back_full" => (K::Digit8, false, false),
        "back_emergency" => (K::Digit9, false, false),
        "rudder_hard_to_port" => (K::BracketLeft, false, false),
        "rudder_hard_to_starboard" => (K::BracketRight, false, false),
        "rudder_amidship" => (K::Quote, false, false),
        "dive" => (K::KeyD, false, false),
        "surface" => (K::KeyS, false, false),
        "periscope_depth" => (K::KeyP, false, false),
        "order_maintain_depth" => (K::KeyA, false, false),
        "crash_dive" => (K::KeyC, false, false),
        "emergency_surface" => (K::KeyE, false, false),
        "deploy_decoys" => (K::KeyJ, false, true),
        "toggle_silent_running" => (K::KeyZ, false, false),
        "toggle_snorkel" => (K::KeyX, false, false),
        "lock_guns_target" => (K::Space, false, false),
        _ => return None,
    };
    Some(chord(code, shift, ctrl))
}

/// Pack commands with no handler key: the orders they give.
fn orders(name: &str) -> Option<Vec<Action>> {
    Some(match name {
        "radar_turn_off" => vec![Action::Radar(Some(false))],
        "radar_one_sweep" => vec![Action::Radar(Some(true))],
        "radar_continuous_sweep" => vec![Action::Radar(Some(true)), Action::RadarFocus(false)],
        "rise_snorkel" => vec![Action::Snorkel(Some(true))],
        "lower_snorkel" => vec![Action::Snorkel(Some(false))],
        _ => return None,
    })
}

/// Keys that keep working when a set moves their command: they also serve screens and
/// dialogs.
const ALWAYS_PASS: [K; 2] = [K::Enter, K::Space];

/// The key table.
#[derive(Debug, Default, Clone)]
pub struct KeyMap {
    bound: HashMap<Chord, Resolved>,
}

/// The windows virtual-key code of the data's files as a key.
fn vk_key(vk: u32) -> Option<K> {
    Some(match vk {
        0x08 => K::Backspace,
        0x09 => K::Tab,
        0x0D => K::Enter,
        0x20 => K::Space,
        0x21 => K::PageUp,
        0x22 => K::PageDown,
        0x23 => K::End,
        0x24 => K::Home,
        0x25 => K::ArrowLeft,
        0x26 => K::ArrowUp,
        0x27 => K::ArrowRight,
        0x28 => K::ArrowDown,
        0x2D => K::Insert,
        0x2E => K::Delete,
        0x30..=0x39 => DIGITS[(vk - 0x30) as usize],
        0x41..=0x5A => LETTERS[(vk - 0x41) as usize],
        0x60..=0x69 => NUMPAD[(vk - 0x60) as usize],
        0x6A => K::NumpadMultiply,
        0x6B => K::NumpadAdd,
        0x6D => K::NumpadSubtract,
        0x70..=0x7B => FKEYS[(vk - 0x70) as usize],
        0x91 => K::ScrollLock,
        0xBA => K::Semicolon,
        0xBB => K::Equal,
        0xBC => K::Comma,
        0xBD => K::Minus,
        0xBE => K::Period,
        0xBF => K::Slash,
        0xC0 => K::Backquote,
        0xDB => K::BracketLeft,
        0xDC => K::Backslash,
        0xDD => K::BracketRight,
        0xDE => K::Quote,
        _ => return None,
    })
}

const DIGITS: [K; 10] = [
    K::Digit0,
    K::Digit1,
    K::Digit2,
    K::Digit3,
    K::Digit4,
    K::Digit5,
    K::Digit6,
    K::Digit7,
    K::Digit8,
    K::Digit9,
];
const NUMPAD: [K; 10] = [
    K::Numpad0,
    K::Numpad1,
    K::Numpad2,
    K::Numpad3,
    K::Numpad4,
    K::Numpad5,
    K::Numpad6,
    K::Numpad7,
    K::Numpad8,
    K::Numpad9,
];
const FKEYS: [K; 12] = [
    K::F1,
    K::F2,
    K::F3,
    K::F4,
    K::F5,
    K::F6,
    K::F7,
    K::F8,
    K::F9,
    K::F10,
    K::F11,
    K::F12,
];
const LETTERS: [K; 26] = [
    K::KeyA,
    K::KeyB,
    K::KeyC,
    K::KeyD,
    K::KeyE,
    K::KeyF,
    K::KeyG,
    K::KeyH,
    K::KeyI,
    K::KeyJ,
    K::KeyK,
    K::KeyL,
    K::KeyM,
    K::KeyN,
    K::KeyO,
    K::KeyP,
    K::KeyQ,
    K::KeyR,
    K::KeyS,
    K::KeyT,
    K::KeyU,
    K::KeyV,
    K::KeyW,
    K::KeyX,
    K::KeyY,
    K::KeyZ,
];

/// A key's name in the overrides file (`F5`, `A`, `7`, `PageUp`, `Numpad4`, ...).
fn name_key(name: &str) -> Option<K> {
    let n = name.trim().to_ascii_lowercase();
    if let Some(i) = n.strip_prefix('f').and_then(|d| d.parse::<usize>().ok()) {
        return (1..=12).contains(&i).then(|| FKEYS[i - 1]);
    }
    if let Some(d) = n.strip_prefix("numpad") {
        return match d {
            "add" | "+" => Some(K::NumpadAdd),
            "subtract" | "-" => Some(K::NumpadSubtract),
            "multiply" | "*" => Some(K::NumpadMultiply),
            "enter" => Some(K::NumpadEnter),
            _ => d.parse::<usize>().ok().and_then(|i| NUMPAD.get(i)).copied(),
        };
    }
    let bytes = n.as_bytes();
    if bytes.len() == 1 {
        match bytes[0] {
            b'a'..=b'z' => return Some(LETTERS[(bytes[0] - b'a') as usize]),
            b'0'..=b'9' => return Some(DIGITS[(bytes[0] - b'0') as usize]),
            _ => {}
        }
    }
    Some(match n.as_str() {
        "enter" | "return" => K::Enter,
        "space" => K::Space,
        "tab" => K::Tab,
        "backspace" => K::Backspace,
        "insert" => K::Insert,
        "delete" => K::Delete,
        "home" => K::Home,
        "end" => K::End,
        "pageup" => K::PageUp,
        "pagedown" => K::PageDown,
        "up" => K::ArrowUp,
        "down" => K::ArrowDown,
        "left" => K::ArrowLeft,
        "right" => K::ArrowRight,
        "comma" | "," => K::Comma,
        "period" | "." => K::Period,
        "slash" | "/" => K::Slash,
        "semicolon" | ";" => K::Semicolon,
        "quote" | "'" => K::Quote,
        "bracketleft" | "[" => K::BracketLeft,
        "bracketright" | "]" => K::BracketRight,
        "backquote" | "`" => K::Backquote,
        "minus" | "-" => K::Minus,
        "equal" | "=" => K::Equal,
        "backslash" | "\\" => K::Backslash,
        "scrolllock" => K::ScrollLock,
        "printscreen" => K::PrintScreen,
        _ => return None,
    })
}

/// A chord in the overrides file: `Ctrl+Shift+F5`.
fn parse_chord(text: &str) -> Option<Chord> {
    let (mut shift, mut ctrl) = (false, false);
    let mut rest = text.trim();
    loop {
        let lower = rest.to_ascii_lowercase();
        if let Some(r) = lower.strip_prefix("shift+") {
            shift = true;
            rest = &rest[rest.len() - r.len()..];
        } else if let Some(r) = lower.strip_prefix("ctrl+") {
            ctrl = true;
            rest = &rest[rest.len() - r.len()..];
        } else {
            break;
        }
    }
    Some(chord(name_key(rest)?, shift, ctrl))
}

/// One command's bindings from the data's file: `(lower-case name, chords)`; keys the engine
/// has no name for are left out.
fn parse_commands(text: &str) -> Vec<(String, Vec<Chord>)> {
    let mut out: Vec<(String, Vec<Chord>)> = Vec::new();
    let mut in_cmd = false;
    for line in text.lines() {
        let line = line.trim();
        if line.starts_with('[') {
            in_cmd = line.to_ascii_lowercase().starts_with("[cmd");
            if in_cmd {
                out.push((String::new(), Vec::new()));
            }
            continue;
        }
        let (Some(cur), Some((k, v))) = (out.last_mut().filter(|_| in_cmd), line.split_once('='))
        else {
            continue;
        };
        let k = k.trim().to_ascii_lowercase();
        if k == "name" {
            cur.0 = v
                .split(';')
                .next()
                .unwrap_or("")
                .trim()
                .to_ascii_lowercase();
        } else if k.starts_with("key") && k[3..].bytes().all(|b| b.is_ascii_digit()) {
            let mut parts = v.splitn(3, ',');
            let code = parts.next().unwrap_or("").trim();
            let flags = parts.next().unwrap_or("");
            let vk = code
                .strip_prefix("0x")
                .or_else(|| code.strip_prefix("0X"))
                .map_or_else(|| code.parse().ok(), |h| u32::from_str_radix(h, 16).ok());
            if let Some(code) = vk.and_then(vk_key) {
                cur.1
                    .push(chord(code, flags.contains('s'), flags.contains('c')));
            }
        }
    }
    out.retain(|(n, _)| !n.is_empty());
    out
}

impl KeyMap {
    /// The table of a command file's text and the override file's text (`None`: none).
    pub fn build(commands: &str, overrides: Option<&str>) -> Self {
        let mut table = parse_commands(commands);
        // OpenSH's own commands on their default chords unless a file binds them.
        for (name, _, key) in OWN_COMMANDS {
            if !table.iter().any(|(n, _)| n == name) {
                table.push((name.to_string(), vec![chord(key, true, true)]));
            }
        }
        if let Some(text) = overrides {
            for line in text.lines() {
                let line = line.split(';').next().unwrap_or("");
                let Some((name, keys)) = line.split_once('=') else {
                    continue;
                };
                let name = name.trim().to_ascii_lowercase();
                if name.is_empty() {
                    continue;
                }
                let chords: Vec<Chord> = keys.split(',').filter_map(parse_chord).collect();
                table.retain(|(n, _)| *n != name);
                table.push((name, chords));
            }
        }
        let mut bound = HashMap::new();
        let mut moved: Vec<Chord> = Vec::new();
        for (name, chords) in &table {
            let own = OWN_COMMANDS.iter().find(|(n, _, _)| n == name);
            let resolved = match (canonical(name), orders(name), own) {
                (Some(c), _, _) => Resolved::Key(c),
                (None, Some(o), _) => Resolved::Orders(o),
                (None, None, Some((_, r, _))) => Resolved::Report(*r),
                _ => continue,
            };
            if let Resolved::Key(c) = resolved
                && !chords.is_empty()
                && !chords.contains(&c)
            {
                moved.push(c);
            }
            if let Resolved::Key(c) = resolved
                && chords.is_empty()
            {
                moved.push(c);
            }
            for &ch in chords {
                // The set's own commands win over OpenSH's on the same chord.
                if matches!(resolved, Resolved::Report(_)) && bound.contains_key(&ch) {
                    continue;
                }
                bound.insert(ch, resolved.clone());
            }
        }
        for c in moved {
            if !ALWAYS_PASS.contains(&c.code) {
                bound.entry(c).or_insert(Resolved::Drop);
            }
        }
        Self { bound }
    }

    /// The table of a data set's keyboard file (`lang`'s, else English) and the user's
    /// override file in the folder of the settings file.
    pub fn load(vfs: &opensh_vfs::Vfs, lang: &str, settings_file: Option<&Path>) -> Self {
        let read = |l: &str| vfs.read(&format!("data/Cfg/Commands_{l}.cfg")).ok();
        let Some(bytes) = read(&lang.to_ascii_lowercase()).or_else(|| read("en")) else {
            tracing::warn!("no keyboard command file; the default keys");
            return Self::default();
        };
        let text = opensh_formats::text::decode_cp1252(&bytes);
        let overrides = settings_file
            .and_then(Path::parent)
            .map(|d| d.join("keys.ini"))
            .and_then(|p| std::fs::read(p).ok())
            .map(|b| String::from_utf8_lossy(&b).into_owned());
        let map = Self::build(&text, overrides.as_deref());
        tracing::info!("key table: {} keys bound", map.bound.len());
        map
    }

    /// What a pressed chord does.
    pub fn resolve(&self, code: K, shift: bool, ctrl: bool) -> Resolved {
        match self.bound.get(&chord(code, shift, ctrl)) {
            Some(r) => r.clone(),
            None => Resolved::Key(chord(code, shift, ctrl)),
        }
    }

    /// Chords the table claims (for tests).
    pub fn len(&self) -> usize {
        self.bound.len()
    }

    /// Whether nothing is bound.
    pub fn is_empty(&self) -> bool {
        self.bound.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SET: &str = "[Cmd1]\nName=Fire_torpedo\nKey0=0x0D,c,\"Ctl+Enter\"\n\
[Cmd2]\nName=Radar_turn_off\nKey0=0x52,Cc,\"x\"\n[Cmd3]\nName=Dive\nKey0=0x44,C,\"D\"\n\
[Cmd4]\nName=Surface\nKey0=0x44,C,\"D\"\n[Cmd5]\nName=Unknown_thing\nKey0=0x51,,\"Q\"\n";

    #[test]
    fn the_sets_keys_apply_and_overrides_win() {
        let m = KeyMap::build(SET, None);
        assert_eq!(
            m.resolve(K::Enter, false, true),
            Resolved::Key(chord(K::Enter, false, false))
        );
        // Enter stays usable for screens; Q (unknown command) passes.
        assert_eq!(
            m.resolve(K::Enter, false, false),
            Resolved::Key(chord(K::Enter, false, false))
        );
        assert_eq!(
            m.resolve(K::KeyQ, false, false),
            Resolved::Key(chord(K::KeyQ, false, false))
        );
        assert_eq!(
            m.resolve(K::KeyR, false, true),
            Resolved::Orders(vec![Action::Radar(Some(false))])
        );
        let o = KeyMap::build(SET, Some("dive=Shift+F5, k ; remap\n"));
        assert_eq!(
            o.resolve(K::F5, true, false),
            Resolved::Key(chord(K::KeyD, false, false))
        );
        // The set's own Surface binding on D wins over the moved Dive.
        assert_eq!(
            o.resolve(K::KeyD, false, false),
            Resolved::Key(chord(K::KeyS, false, false))
        );
    }

    #[test]
    fn supply_report_keys_ask_the_chief() {
        let m = KeyMap::build(SET, None);
        assert_eq!(
            m.resolve(K::KeyF, true, true),
            Resolved::Report(SupplyReport::Fuel)
        );
        assert_eq!(
            m.resolve(K::KeyO, true, true),
            Resolved::Report(SupplyReport::Oxygen)
        );
        assert_eq!(
            m.resolve(K::KeyA, true, true),
            Resolved::Report(SupplyReport::CompressedAir)
        );
        // Plain F stays the set's (or the handler's) key.
        assert_eq!(
            m.resolve(K::KeyF, false, false),
            Resolved::Key(chord(K::KeyF, false, false))
        );
        // The user's file moves one.
        let o = KeyMap::build(SET, Some("Report_fuel_level=F7\n"));
        assert_eq!(
            o.resolve(K::F7, false, false),
            Resolved::Report(SupplyReport::Fuel)
        );
        assert_eq!(
            o.resolve(K::KeyF, true, true),
            Resolved::Key(chord(K::KeyF, true, true))
        );
    }
}
