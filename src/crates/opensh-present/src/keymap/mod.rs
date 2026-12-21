//! Key bindings from the data: one table (command -> keys) read from the data set's keyboard
//! command file (`Cfg/Commands_<lang>.cfg`, `notes/content/rules/commands.md`), so each set's
//! and each pack's own keys apply.
//!
//! The game's key handler is written against the stock default keys. [`KeyMap::resolve`]
//! turns a pressed chord into what the handler expects: the chord of the command the set
//! (or the user's override file) bound the pressed key to. A command OpenSH does not
//! implement is ignored (its key passes through unchanged); a key the set has moved away
//! from an implemented command does nothing. A few pack commands with no stock key (radar
//! sweeps, snorkel up/down, the whole observation periscope, the TDC's auto update) resolve
//! to orders directly; the hydrophone operator's commands to [`KeyOp::Sonar`]. The packs'
//! officer keys reach OpenSH's own fitting commands (`Raise_radio_aerial`, `Open_hatches`,
//! `Raise_flag`, `Crew_on_deck` and their opposites) through the data profile's aliases.
//!
//! OpenSH's own commands (no set has a key for them): the chief engineer's supply reports
//! `Report_fuel_level` (Ctrl+Shift+F), `Report_co2_level` (Ctrl+Shift+O) and
//! `Report_compressed_air_level` (Ctrl+Shift+A), the questions of his report dials
//! (`OWN_COMMANDS`); their default chords are free in all three sets' files;
//! `Toggle_minimum_compression`, the packs' time compression minimum; and `Quick_save` /
//! `Quick_load` ([`KeyOp::QuickSave`], [`KeyOp::QuickLoad`]), which have no key until the
//! player binds one on the controls page or in `keys.ini` (`UNBOUND_COMMANDS`: no set has a
//! save key).
//!
//! The packs' fixed keys (keys a pack's patched game handles outside its keyboard file):
//! the data profile's `[KEYS] Fixed=Command:Key, ...` puts them in the table as the
//! command's keys where the set's file gives the command none (OAE Shift+M
//! `Request_New_grid` and Shift+N `Toggle_minimum_compression`, GWX Shift+N), so the
//! controls page lists them and `keys.ini` moves them like any other.
//!
//! The file's language follows the settings' keyboard language (`[Languages] Keyboard`,
//! whose default is the data's own `Main.cfg [SETTINGS] KeybLanguage`, else its
//! `TextsLanguage`: [`data_language`]); a set without that language's file uses English.
//!
//! Keys with the data's mouse flags (`m`: only while the mouse is captured, `n`: only while
//! it is not) apply only in that state; OpenSH's mouse is captured while the left button
//! drags the view (ours). The free camera's movement (the data's `Move_*`, `Strafe_*`,
//! `Rot_*` commands) comes from the same table ([`KeyMap::free_move`]).
//!
//! Overrides: `keys.ini` in the folder of the settings file (`OPENSH_CONFIG`), one line
//! `Command=Key, Key, ...` (command names as in the data, any case; keys like `F5`,
//! `Shift+F9`, `Ctrl+PageUp`, `A`, `Numpad4`, `Mouse+Left` (only while the mouse is
//! captured), `NoMouse+Left` (only while it is not); an empty list unbinds the command). A
//! listed command's keys replace the set's. `;` starts a comment. The options' controls page
//! writes it ([`write_overrides`]).
//!
//! | Module | Content |
//! |--------|---------|
//! | `commands` | What each command of the data does: the handler's key, orders or a game operation |
//! | `ops` | The game operations of the table's commands ([`KeyOp`]) |
//! | `movement` | The free camera's and the optics' movement commands, the stock defaults |

use std::collections::HashMap;
use std::path::Path;

use winit::keyboard::KeyCode as K;

pub use opensh_app::keys::{
    Binding, Chord, Command, PackKeys, aliases, binding_name, chord, file_commands, overrides_path,
    parse_binding, parse_go_back, parse_overrides, parse_wheel, pressed, read_overrides,
    write_overrides,
};
use opensh_player::controls::Action;
use opensh_player::view::FreeMove;

mod commands;
mod movement;
mod ops;

pub use commands::{UNHANDLED, command_resolved, implemented};
pub use movement::{OPTIC_FAST, OPTIC_SLOW, OPTIC_TURN_RATE, free_camera_move, is_free_camera_key};
pub use ops::{GunKey, HydrophoneTurn, KeyOp};

use commands::{OWN_COMMANDS, UNBOUND_COMMANDS};
use movement::{Axis, default_optic, free_axis, optic_axis};

/// What a chord does after the table.
#[derive(Debug, Clone, PartialEq)]
pub enum Resolved {
    /// Handle this chord instead (the handler's own key for the command).
    Key(Chord),
    /// Give these orders.
    Orders(Vec<Action>),
    /// Do nothing (the set moved this key's command elsewhere).
    Drop,
    /// A game operation.
    Op(KeyOp),
    /// Give these orders, then handle this chord.
    Then(Vec<Action>, Chord),
    /// A key the screens and dialogs also use (Enter, Space) whose command the set moved
    /// or replaced: an open screen (the stadimeter, the recognition manual, the crew
    /// screen, the contact dialog) takes the chord; otherwise this is done.
    Screen(Chord, Box<Resolved>),
}

/// Keys that keep working when a set moves their command: they also serve screens and
/// dialogs.
const ALWAYS_PASS: [K; 2] = [K::Enter, K::Space];

/// The key table.
#[derive(Debug, Default, Clone)]
pub struct KeyMap {
    /// Chords that always apply.
    bound: HashMap<Chord, Resolved>,
    /// Chords with a mouse condition (`m`: `true`, `n`: `false`); checked first.
    mouse_bound: HashMap<(Chord, bool), Resolved>,
    /// The free camera's movement keys: axis, direction, fast, key.
    free: Vec<(Axis, f64, bool, Binding)>,
    /// The commands OpenSH implements with the set's keys (before the overrides).
    defaults: Vec<Command>,
    /// The same with the user's overrides.
    commands: Vec<Command>,
    /// The optics' turning keys: yaw, pitch, speed factor, key ([`optic_axis`]).
    optic: Vec<(f64, f64, f64, Binding)>,
    /// Commands on the mouse wheel (the data's key code `0x05`, "M.wheel"): name (lower
    /// case), Shift, Ctrl ([`KeyMap::wheel_bound`]).
    wheel: Vec<(String, bool, bool)>,
    /// The data's `GoBack=` lines: command -> the command its view goes back to (lower case).
    back: HashMap<String, String>,
}

/// The keyboard language the data is set to: `data/Cfg/Main.cfg [SETTINGS]`
/// `KeybLanguage`, else `TextsLanguage`, an index into the data's language order
/// (`Localization.cfg`: 0 English, 1 German, 2 French) as a settings code (`en`, `de`,
/// `fr`); `None` when the data says nothing.
pub fn data_language(vfs: &opensh_vfs::Vfs) -> Option<&'static str> {
    let bytes = vfs.read("data/Cfg/Main.cfg").ok()?;
    let ini = opensh_formats::ini::Ini::parse(&bytes, opensh_formats::ini::Comments::LineOnly);
    let index = ["KeybLanguage", "TextsLanguage"]
        .iter()
        .find_map(|k| ini.get("SETTINGS", k)?.trim().parse::<usize>().ok())?;
    opensh_ui::settings::LANGUAGE_CODES.get(index).copied()
}

impl KeyMap {
    /// The command the view of `command` goes back to (the data's `GoBack=`, any case).
    pub fn go_back(&self, command: &str) -> Option<&str> {
        self.back
            .get(&command.to_ascii_lowercase())
            .map(String::as_str)
    }

    /// The table of a command file's text and the override file's text (`None`: none).
    pub fn build(commands: &str, overrides: Option<&str>) -> Self {
        Self::build_with(commands, &PackKeys::default(), overrides)
    }

    /// [`Self::build`] with the data profile's pack keys ([`PackKeys`]: aliases, a pack's
    /// command that does what another command does; fixed keys).
    pub fn build_with(commands: &str, pack: &PackKeys, overrides: Option<&str>) -> Self {
        let aliases = &pack.aliases;
        let mut table = file_commands(commands);
        add_pack_keys(&mut table, pack);
        add_own_commands(&mut table);
        let defaults: Vec<Command> = table
            .iter()
            .filter(|c| implemented(&c.name))
            .cloned()
            .collect();
        if let Some(text) = overrides {
            for (name, display, keys) in parse_overrides(text) {
                match table.iter_mut().find(|c| c.name == name) {
                    Some(c) => c.keys = keys,
                    None => table.push(Command {
                        name,
                        display,
                        text: None,
                        keys,
                    }),
                }
            }
        }
        let alias = |name: &str| {
            aliases
                .iter()
                .find(|(from, _)| from.eq_ignore_ascii_case(name))
                .map(|(_, to)| to.to_ascii_lowercase())
        };
        let mut map = Self {
            wheel: parse_wheel(commands),
            back: parse_go_back(commands).into_iter().collect(),
            defaults,
            commands: table
                .iter()
                .filter(|c| implemented(&c.name))
                .cloned()
                .collect(),
            ..Self::default()
        };
        let mut moved: Vec<Chord> = Vec::new();
        for c in &table {
            let name = alias(&c.name).unwrap_or_else(|| c.name.clone());
            if let Some((axis, sign, fast)) = free_axis(&name) {
                map.free
                    .extend(c.keys.iter().map(|&b| (axis, sign, fast, b)));
                continue;
            }
            if let Some((yaw, pitch, speed)) = optic_axis(&name) {
                map.optic
                    .extend(c.keys.iter().map(|&b| (yaw, pitch, speed, b)));
                continue;
            }
            let Some(resolved) = command_resolved(&name) else {
                continue;
            };
            if let Resolved::Key(k) = resolved
                && !c.keys.iter().any(|b| b.chord == k && b.mouse.is_none())
            {
                moved.push(k);
            }
            for &b in &c.keys {
                // The set's own commands win over OpenSH's on the same chord, and over
                // the officers' root menus (the packs give them chords of other commands).
                let own = matches!(
                    resolved,
                    Resolved::Op(KeyOp::Report(_) | KeyOp::OfficerMenu(_))
                );
                match b.mouse {
                    Some(m) => {
                        let old = map.mouse_bound.get(&(b.chord, m));
                        if !(own && old.is_some()) {
                            let r = merge(old, &resolved);
                            map.mouse_bound.insert((b.chord, m), r);
                        }
                    }
                    None => {
                        let old = map.bound.get(&b.chord);
                        if !(own && old.is_some()) {
                            let r = merge(old, &resolved);
                            map.bound.insert(b.chord, r);
                        }
                    }
                }
            }
        }
        for c in moved {
            map.bound.entry(c).or_insert(Resolved::Drop);
        }
        // Enter and Space also serve the screens: a set that moved or replaced their
        // command leaves them to an open screen first.
        for code in ALWAYS_PASS {
            let c = chord(code, false, false);
            if let Some(r) = map.bound.get(&c).cloned()
                && r != Resolved::Key(c)
            {
                map.bound.insert(c, Resolved::Screen(c, Box::new(r)));
            }
        }
        map
    }

    /// The table of a data set's keyboard file (`lang`'s, else English), the data
    /// profile's aliases and the user's override file in the folder of the settings file.
    pub fn load(
        vfs: &opensh_vfs::Vfs,
        lang: &str,
        aliases: &PackKeys,
        settings_file: Option<&Path>,
    ) -> Self {
        let read = |l: &str| vfs.read(&format!("data/Cfg/Commands_{l}.cfg")).ok();
        let lang = lang.to_ascii_lowercase();
        let bytes = match read(&lang) {
            Some(b) => b,
            None => {
                if lang != "en" {
                    tracing::info!("no keyboard file for language {lang}; the English one");
                }
                match read("en") {
                    Some(b) => b,
                    None => {
                        tracing::warn!("no keyboard command file; the default keys");
                        return Self::default();
                    }
                }
            }
        };
        let text = opensh_formats::text::decode_cp1252(&bytes);
        let overrides = overrides_path(settings_file).and_then(|p| read_overrides(&p));
        let map = Self::build_with(&text, aliases, overrides.as_deref());
        tracing::info!("key table: {} keys bound", map.bound.len());
        map
    }

    /// What a pressed chord does; `captured`: the mouse is captured (the data's `m` / `n`
    /// key flags).
    pub fn resolve(&self, code: K, shift: bool, ctrl: bool, captured: bool) -> Resolved {
        let c = chord(code, shift, ctrl);
        if let Some(r) = self.mouse_bound.get(&(c, captured)) {
            return r.clone();
        }
        match self.bound.get(&c) {
            Some(r) => r.clone(),
            None => Resolved::Key(c),
        }
    }

    /// Whether a key moves the free camera with these modifiers (the data's movement
    /// commands; without a table the stock defaults).
    pub fn free_camera_key(&self, code: K, shift: bool, ctrl: bool, captured: bool) -> bool {
        if self.free.is_empty() {
            return is_free_camera_key(code);
        }
        self.free.iter().any(|(_, _, _, b)| {
            b.chord == chord(code, shift, ctrl) && b.mouse.is_none_or(|m| m == captured)
        })
    }

    /// Whether a key moves the ship camera with these modifiers: the free camera's turn,
    /// tilt and up/down keys (the game's `View::ship_keys`; the forward and strafe keys keep
    /// their usual orders there). Without a table the stock defaults less Up/Down and
    /// numpad 8/2.
    pub fn ship_camera_key(&self, code: K, shift: bool, ctrl: bool, captured: bool) -> bool {
        if self.free.is_empty() {
            return is_free_camera_key(code)
                && !matches!(code, K::ArrowUp | K::ArrowDown | K::Numpad8 | K::Numpad2);
        }
        self.free.iter().any(|&(axis, _, _, b)| {
            matches!(axis, Axis::Turn | Axis::Tilt | Axis::Rise)
                && b.chord == chord(code, shift, ctrl)
                && b.mouse.is_none_or(|m| m == captured)
        })
    }

    /// The free camera's movement from the keys held: each held key with the modifiers
    /// held matches the data's movement commands (`_fast` ones move five times as fast);
    /// without a table the stock defaults.
    pub fn free_move(
        &self,
        held: &std::collections::HashSet<K>,
        shift: bool,
        ctrl: bool,
        captured: bool,
    ) -> FreeMove {
        if self.free.is_empty() {
            return free_camera_move(held, shift, ctrl);
        }
        let mut m = FreeMove {
            forward: 0.0,
            strafe: 0.0,
            rise: 0.0,
            turn: 0.0,
            tilt: 0.0,
            speed: 1.0,
        };
        let mut seen: Vec<(Axis, f64)> = Vec::new();
        for &(axis, sign, fast, b) in &self.free {
            let on = held.contains(&b.chord.code)
                && b.chord.shift == shift
                && b.chord.ctrl == ctrl
                && b.mouse.is_none_or(|x| x == captured);
            if !on || seen.contains(&(axis, sign)) {
                continue;
            }
            seen.push((axis, sign));
            let v = match axis {
                Axis::Forward => &mut m.forward,
                Axis::Strafe => &mut m.strafe,
                Axis::Rise => &mut m.rise,
                Axis::Turn => &mut m.turn,
                Axis::Tilt => &mut m.tilt,
            };
            *v += sign;
            if fast {
                m.speed = 5.0;
            }
        }
        m
    }

    /// Whether a key turns the view at an optic with these modifiers (the data's `To_*`
    /// commands; without them in the table the arrows, plain, Shift and Ctrl).
    pub fn optic_key(&self, code: K, shift: bool, ctrl: bool) -> bool {
        if self.optic.is_empty() {
            return default_optic(code, shift, ctrl).is_some();
        }
        self.optic
            .iter()
            .any(|(_, _, _, b)| b.chord == chord(code, shift, ctrl) && b.mouse.is_none())
    }

    /// The optic's turn from the keys held with the modifiers held: yaw and pitch
    /// (+ right, + up) as multiples of [`OPTIC_TURN_RATE`].
    pub fn optic_turn(
        &self,
        held: &std::collections::HashSet<K>,
        shift: bool,
        ctrl: bool,
    ) -> (f64, f64) {
        let mut seen: Vec<(i8, i8)> = Vec::new();
        let (mut yaw, mut pitch) = (0.0, 0.0);
        let mut add = |y: f64, p: f64, speed: f64| {
            let key = (y as i8, p as i8);
            if !seen.contains(&key) {
                seen.push(key);
                yaw += y * speed;
                pitch += p * speed;
            }
        };
        if self.optic.is_empty() {
            for &code in held {
                if let Some((y, p, s)) = default_optic(code, shift, ctrl) {
                    add(y, p, s);
                }
            }
        } else {
            for &(y, p, s, b) in &self.optic {
                let on = held.contains(&b.chord.code)
                    && b.chord.shift == shift
                    && b.chord.ctrl == ctrl
                    && b.mouse.is_none();
                if on {
                    add(y, p, s);
                }
            }
        }
        (yaw, pitch)
    }

    /// The commands OpenSH implements with their keys now (overrides included).
    pub fn commands(&self) -> &[Command] {
        &self.commands
    }

    /// The rows of the options' controls page: every command OpenSH implements, its keys
    /// now and the data set's.
    pub fn rows(&self) -> Vec<opensh_ui::screens::controls::KeyRow> {
        let names = |keys: &[Binding]| keys.iter().map(|&b| binding_name(b)).collect();
        self.commands
            .iter()
            .map(|c| opensh_ui::screens::controls::KeyRow {
                command: c.display.clone(),
                text: c.text,
                keys: names(&c.keys),
                defaults: self
                    .defaults
                    .iter()
                    .find(|d| d.name == c.name)
                    .map_or_else(Vec::new, |d| names(&d.keys)),
            })
            .collect()
    }

    /// The names (as [`binding_name`] writes them) of the keys now bound to command `name`
    /// (any case); empty when it has none or OpenSH does not implement it.
    pub fn key_names(&self, name: &str) -> Vec<String> {
        self.commands
            .iter()
            .filter(|c| c.name.eq_ignore_ascii_case(name))
            .flat_map(|c| c.keys.iter().map(|&b| binding_name(b)))
            .collect()
    }

    /// The same commands with the data set's own keys.
    pub fn defaults(&self) -> &[Command] {
        &self.defaults
    }

    /// Whether the data binds command `name` (any case) to the mouse wheel with these
    /// modifiers (OAE's `Radar_rotate`, `Sonar_rotate`, `Cam_wheel_zoom`).
    pub fn wheel_bound(&self, name: &str, shift: bool, ctrl: bool) -> bool {
        self.wheel
            .iter()
            .any(|(n, s, c)| n.eq_ignore_ascii_case(name) && *s == shift && *c == ctrl)
    }

    /// Chords the table claims (for tests).
    pub fn len(&self) -> usize {
        self.bound.len() + self.mouse_bound.len()
    }

    /// Whether nothing is bound.
    pub fn is_empty(&self) -> bool {
        self.bound.is_empty() && self.mouse_bound.is_empty()
    }
}

/// The pack's fixed keys, where the set's file gives the command none.
fn add_pack_keys(table: &mut Vec<Command>, pack: &PackKeys) {
    for (name, key) in &pack.fixed {
        let lower = name.to_ascii_lowercase();
        match table.iter_mut().position(|c| c.name == lower) {
            Some(i) if table[i].keys.is_empty() => {
                if !table[i].keys.contains(key) {
                    table[i].keys.push(*key);
                }
            }
            Some(_) => {}
            None => table.push(Command {
                name: lower,
                display: name.clone(),
                text: None,
                keys: vec![*key],
            }),
        }
    }
}

/// OpenSH's own commands on their default chords unless a file binds them; the unbound
/// ones listed without a key (the controls page offers them, `keys.ini` binds them).
fn add_own_commands(table: &mut Vec<Command>) {
    let keyed = OWN_COMMANDS
        .iter()
        .map(|&(name, _, key)| (name, vec![Binding::always(chord(key, true, true))]));
    let unbound = UNBOUND_COMMANDS.iter().map(|&(name, _)| (name, Vec::new()));
    for (name, keys) in keyed.chain(unbound) {
        if !table.iter().any(|c| c.name == name) {
            table.push(Command {
                name: name.to_string(),
                display: own_display(name),
                text: None,
                keys,
            });
        }
    }
}

/// A second command on a chord: a key and orders both happen (the packs' R opens the
/// radar page and starts a sweep); otherwise the later command wins.
fn merge(old: Option<&Resolved>, new: &Resolved) -> Resolved {
    match (old, new) {
        (Some(Resolved::Key(k)), Resolved::Orders(o))
        | (Some(Resolved::Orders(o)), Resolved::Key(k)) => Resolved::Then(o.clone(), *k),
        _ => new.clone(),
    }
}

/// The written name of one of OpenSH's own commands (`Report_fuel_level`).
fn own_display(name: &str) -> String {
    let mut out = name.to_string();
    if let Some(f) = out.get_mut(0..1) {
        f.make_ascii_uppercase();
    }
    out
}

#[cfg(test)]
mod tests;
