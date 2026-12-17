//! The data's keyboard command files and OpenSH's key overrides as bindings: the keys of
//! each command of a set's `Cfg/Commands_<lang>.cfg` (`notes/content/rules/commands.md`;
//! windows virtual-key codes, the `s` / `c` modifier and `m` / `n` mouse flags), the data
//! profile's pack keys (`[KEYS] Aliases`, `Fixed`), and the `keys.ini` override file beside
//! the settings file (`Command=Key, Key, ...`; keys like `F5`, `Shift+F9`, `Ctrl+PageUp`,
//! `Mouse+Left`, `NoMouse+Left`), read and written.
//!
//! What a command *does* is `opensh_present::keymap`'s, which builds its key table from
//! these.

use std::path::Path;

use opensh_formats::ini::value_part;

use winit::keyboard::KeyCode as K;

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

pub const fn chord(code: K, shift: bool, ctrl: bool) -> Chord {
    Chord { code, shift, ctrl }
}

/// A chord with the data's mouse condition.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Binding {
    /// The chord.
    pub chord: Chord,
    /// `Some(true)`: only while the mouse is captured (flag `m`); `Some(false)`: only
    /// while it is not (`n`); `None`: always.
    pub mouse: Option<bool>,
}

impl Binding {
    pub const fn always(chord: Chord) -> Self {
        Self { chord, mouse: None }
    }
}

/// One command of the table: its name (lower case), the data's string id of its text
/// (`Str`) and its keys.
#[derive(Debug, Clone, PartialEq)]
pub struct Command {
    /// The name, lower case.
    pub name: String,
    /// The data's name as written (for `keys.ini`).
    pub display: String,
    /// The menu string of the command's text, if the data gives one.
    pub text: Option<u32>,
    /// The keys.
    pub keys: Vec<Binding>,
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

/// A key in the overrides file: `Ctrl+Shift+F5`, `Mouse+Left`, `NoMouse+Numpad4`.
pub fn parse_binding(text: &str) -> Option<Binding> {
    let (mut shift, mut ctrl, mut mouse) = (false, false, None);
    let mut rest = text.trim();
    loop {
        let lower = rest.to_ascii_lowercase();
        let (r, what) = if let Some(r) = lower.strip_prefix("shift+") {
            (r, 0)
        } else if let Some(r) = lower.strip_prefix("ctrl+") {
            (r, 1)
        } else if let Some(r) = lower.strip_prefix("mouse+") {
            (r, 2)
        } else if let Some(r) = lower.strip_prefix("nomouse+") {
            (r, 3)
        } else {
            break;
        };
        match what {
            0 => shift = true,
            1 => ctrl = true,
            2 => mouse = Some(true),
            _ => mouse = Some(false),
        }
        rest = &rest[rest.len() - r.len()..];
    }
    Some(Binding {
        chord: chord(name_key(rest)?, shift, ctrl),
        mouse,
    })
}

/// A key's name as the overrides file writes it (`F5`, `A`, `PageUp`, `Numpad4`, ...).
fn key_name(code: K) -> String {
    if let Some(i) = FKEYS.iter().position(|&k| k == code) {
        return format!("F{}", i + 1);
    }
    if let Some(i) = LETTERS.iter().position(|&k| k == code) {
        return char::from(b'A' + i as u8).to_string();
    }
    if let Some(i) = DIGITS.iter().position(|&k| k == code) {
        return i.to_string();
    }
    if let Some(i) = NUMPAD.iter().position(|&k| k == code) {
        return format!("Numpad{i}");
    }
    match code {
        K::NumpadAdd => "NumpadAdd",
        K::NumpadSubtract => "NumpadSubtract",
        K::NumpadMultiply => "NumpadMultiply",
        K::NumpadEnter => "NumpadEnter",
        K::Enter => "Enter",
        K::Space => "Space",
        K::Tab => "Tab",
        K::Backspace => "Backspace",
        K::Insert => "Insert",
        K::Delete => "Delete",
        K::Home => "Home",
        K::End => "End",
        K::PageUp => "PageUp",
        K::PageDown => "PageDown",
        K::ArrowUp => "Up",
        K::ArrowDown => "Down",
        K::ArrowLeft => "Left",
        K::ArrowRight => "Right",
        K::Comma => "Comma",
        K::Period => "Period",
        K::Slash => "Slash",
        K::Semicolon => "Semicolon",
        K::Quote => "Quote",
        K::BracketLeft => "BracketLeft",
        K::BracketRight => "BracketRight",
        K::Backquote => "Backquote",
        K::Minus => "Minus",
        K::Equal => "Equal",
        K::Backslash => "Backslash",
        K::ScrollLock => "ScrollLock",
        K::PrintScreen => "PrintScreen",
        _ => return format!("{code:?}"),
    }
    .to_string()
}

/// A binding as the overrides file writes it ([`parse_binding`] reads it back).
pub fn binding_name(b: Binding) -> String {
    let mut out = String::new();
    match b.mouse {
        Some(true) => out += "Mouse+",
        Some(false) => out += "NoMouse+",
        None => {}
    }
    if b.chord.ctrl {
        out += "Ctrl+";
    }
    if b.chord.shift {
        out += "Shift+";
    }
    out + &key_name(b.chord.code)
}

/// A pressed key as a binding (the controls page's capture), `None` for a key the
/// overrides file has no name for (modifiers alone, Escape, Print Screen).
pub fn pressed(code: K, shift: bool, ctrl: bool) -> Option<Binding> {
    if matches!(code, K::Escape | K::PrintScreen) {
        return None;
    }
    let b = Binding::always(chord(code, shift, ctrl));
    let name = key_name(code);
    name_key(&name).is_some().then_some(b)
}

/// The commands of a keyboard command file's text (names lower case, comments cut): name,
/// text and keys (keys the engine has no name for are
/// left out; the `m` / `n` mouse flags kept).
pub fn file_commands(text: &str) -> Vec<Command> {
    let mut out: Vec<Command> = Vec::new();
    let mut in_cmd = false;
    for line in text.lines() {
        let line = line.trim();
        if line.starts_with('[') {
            in_cmd = line.to_ascii_lowercase().starts_with("[cmd");
            if in_cmd {
                out.push(Command {
                    name: String::new(),
                    display: String::new(),
                    text: None,
                    keys: Vec::new(),
                });
            }
            continue;
        }
        let (Some(cur), Some((k, v))) = (out.last_mut().filter(|_| in_cmd), line.split_once('='))
        else {
            continue;
        };
        let k = k.trim().to_ascii_lowercase();
        let value = value_part(v);
        if k == "name" {
            cur.display = value.to_string();
            cur.name = value.to_ascii_lowercase();
        } else if k == "str" {
            cur.text = value.parse().ok();
        } else if k.starts_with("key") && k[3..].bytes().all(|b| b.is_ascii_digit()) {
            let mut parts = v.splitn(3, ',');
            let code = parts.next().unwrap_or("").trim();
            let flags = parts.next().unwrap_or("");
            let vk = code
                .strip_prefix("0x")
                .or_else(|| code.strip_prefix("0X"))
                .map_or_else(|| code.parse().ok(), |h| u32::from_str_radix(h, 16).ok());
            if let Some(code) = vk.and_then(vk_key) {
                let mouse = if flags.contains('m') {
                    Some(true)
                } else if flags.contains('n') {
                    Some(false)
                } else {
                    None
                };
                cur.keys.push(Binding {
                    chord: chord(code, flags.contains('s'), flags.contains('c')),
                    mouse,
                });
            }
        }
    }
    out.retain(|c| !c.name.is_empty());
    out
}

/// The data file's commands on the mouse wheel (key code `0x05`, "M.wheel"): name (lower
/// case), Shift, Ctrl.
pub fn parse_wheel(text: &str) -> Vec<(String, bool, bool)> {
    let mut out = Vec::new();
    let mut name = String::new();
    for line in text.lines() {
        let line = line.trim();
        if line.starts_with('[') {
            name.clear();
            continue;
        }
        let Some((k, v)) = line.split_once('=') else {
            continue;
        };
        let k = k.trim().to_ascii_lowercase();
        if k == "name" {
            name = value_part(v).to_ascii_lowercase();
        } else if k.starts_with("key") && !name.is_empty() {
            let mut parts = v.splitn(3, ',');
            let code = parts.next().unwrap_or("").trim().to_ascii_lowercase();
            let flags = parts.next().unwrap_or("");
            if code == "0x05" {
                out.push((name.clone(), flags.contains('s'), flags.contains('c')));
            }
        }
    }
    out
}

/// The data file's `GoBack=` lines: command name -> the command its view goes back to
/// (both lower case; the right mouse button's "Return to Previous View").
pub fn parse_go_back(text: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let mut name = String::new();
    for line in text.lines() {
        let line = line.trim();
        if line.starts_with('[') {
            name.clear();
            continue;
        }
        let Some((k, v)) = line.split_once('=') else {
            continue;
        };
        let k = k.trim().to_ascii_lowercase();
        if k == "name" {
            name = value_part(v).to_ascii_lowercase();
        } else if k == "goback" && !name.is_empty() {
            let to = value_part(v).to_ascii_lowercase();
            if !to.is_empty() {
                out.push((name.clone(), to));
            }
        }
    }
    out
}

/// The override lines of a `keys.ini` text: `(lower-case name, name as written, keys)`.
pub fn parse_overrides(text: &str) -> Vec<(String, String, Vec<Binding>)> {
    text.lines()
        .filter_map(|line| {
            let line = value_part(line);
            let (name, keys) = line.split_once('=')?;
            let name = name.trim();
            (!name.is_empty()).then(|| {
                let keys = keys.split(',').filter_map(parse_binding).collect();
                (name.to_ascii_lowercase(), name.to_string(), keys)
            })
        })
        .collect()
}

/// The `keys.ini` text for `changed` commands (name as written, keys) over the `old`
/// file's text: changed commands replace their lines, `None` keys remove a line (back to
/// the set's keys); other lines and comments stay.
pub fn write_overrides(old: &str, changed: &[(String, Option<Vec<Binding>>)]) -> String {
    let mut out = String::new();
    let mut done = vec![false; changed.len()];
    for line in old.lines() {
        let key = value_part(line)
            .split_once('=')
            .map(|(n, _)| n.trim().to_ascii_lowercase());
        let hit = key.and_then(|k| changed.iter().position(|(n, _)| n.eq_ignore_ascii_case(&k)));
        match hit {
            Some(i) => {
                if !done[i]
                    && let Some(keys) = &changed[i].1
                {
                    out += &override_line(&changed[i].0, keys);
                }
                done[i] = true;
            }
            None => {
                out += line;
                out.push('\n');
            }
        }
    }
    if old.trim().is_empty() {
        out = String::from(
            "; OpenSH key overrides (Command=Key, Key; written by the controls page)\n",
        );
    }
    for (i, (name, keys)) in changed.iter().enumerate() {
        if !done[i]
            && let Some(keys) = keys
        {
            out += &override_line(name, keys);
        }
    }
    out
}

fn override_line(name: &str, keys: &[Binding]) -> String {
    let keys: Vec<String> = keys.iter().map(|&b| binding_name(b)).collect();
    format!("{name}={}\n", keys.join(", "))
}

/// The data profile's pack keys ([`aliases`]).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct PackKeys {
    /// `[KEYS] Aliases=PackCommand:Command, ...`: a pack's command that does what a command
    /// OpenSH implements does, `(pack command, command)`.
    pub aliases: Vec<(String, String)>,
    /// `[KEYS] Fixed=Command:Key, ...`: the pack's fixed keys, `(command, key)`; a command
    /// may be listed more than once.
    pub fixed: Vec<(String, Binding)>,
}

/// The data profile's key aliases and fixed keys (`[KEYS]`).
pub fn aliases(profile: &crate::profile::ProfileSettings) -> PackKeys {
    let pairs = |key: &str| -> Vec<(String, String)> {
        profile
            .get_list("KEYS", key)
            .map(|r| r.value)
            .unwrap_or_default()
            .iter()
            .filter_map(|a| {
                let (from, to) = a.split_once(':')?;
                Some((from.trim().to_string(), to.trim().to_string()))
            })
            .collect()
    };
    PackKeys {
        aliases: pairs("Aliases"),
        fixed: pairs("Fixed")
            .into_iter()
            .filter_map(|(name, key)| {
                let b = parse_binding(&key);
                if b.is_none() {
                    tracing::warn!("[KEYS] Fixed: unreadable key {key} for {name}");
                }
                Some((name, b?))
            })
            .collect(),
    }
}

/// The path of the overrides file beside the settings file.
pub fn overrides_path(settings_file: Option<&Path>) -> Option<std::path::PathBuf> {
    settings_file
        .and_then(Path::parent)
        .map(|d| d.join("keys.ini"))
}

/// The text of the overrides file at `path` (invalid UTF-8 replaced); `None` if unreadable.
pub fn read_overrides(path: &Path) -> Option<String> {
    std::fs::read(path)
        .ok()
        .map(|b| String::from_utf8_lossy(&b).into_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bindings_round_trip_and_files_parse() {
        for text in [
            "Ctrl+Shift+F5",
            "Mouse+Left",
            "NoMouse+Numpad4",
            "A",
            "PageUp",
            "7",
        ] {
            let b = parse_binding(text).unwrap();
            assert_eq!(binding_name(b), text);
        }
        let cmds = file_commands(
            "[Cmd1]\nName=Dive ; x\nStr=12\nKey0=0x44,s\n[Cmd2]\nName=Zoom\nKey0=0x05\n",
        );
        assert_eq!(cmds[0].name, "dive");
        assert_eq!(cmds[0].display, "Dive");
        assert_eq!(cmds[0].text, Some(12));
        assert_eq!(
            cmds[0].keys,
            vec![Binding::always(chord(K::KeyD, true, false))]
        );
        assert!(cmds[1].keys.is_empty());
        assert_eq!(
            parse_wheel("[Cmd2]\nName=Zoom\nKey0=0x05,c\n"),
            vec![("zoom".into(), false, true)]
        );
        assert_eq!(
            parse_go_back(
                "[Cmd1]\nName=Hydrophone_View\nGoBack=Interior_radio_camera\n[Cmd2]\nName=X\n"
            ),
            vec![("hydrophone_view".into(), "interior_radio_camera".into())]
        );
        let k = vec![parse_binding("F7").unwrap()];
        let out = write_overrides("; mine\ndive=F5\n", &[("Dive".into(), Some(k))]);
        assert_eq!(out, "; mine\nDive=F7\n");
        assert_eq!(parse_overrides(&out)[0].0, "dive");
        assert!(pressed(K::Escape, false, false).is_none());
    }
}
