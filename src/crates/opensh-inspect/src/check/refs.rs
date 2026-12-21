//! Broken references: names the data uses that resolve to nothing
//! (`documentation/game/data-checker.md`, "References").
//!
//! The rules ask a [`Lookup`] whether a name resolves; the checker's own lookup asks the
//! data's catalogues and resolvers ([`super::walk`]), the unit tests a stand-in.

use std::collections::BTreeSet;

use opensh_assets::anim::{binding_key, variant_key_matches};
use opensh_campaign::air::AirGroupList;
use opensh_formats::FormatError;
use opensh_formats::controllers::{ControllerBody, PropertyTree, Value};
use opensh_formats::ini::{Ini, Section, value_part};
use opensh_formats::music::MusicConfig;
use opensh_formats::scene::Scene;
use opensh_sim::mission::MisFile;
use opensh_sim::sensors::library::Category;

use super::{Finding, Group, Level, Rule};

/// Answers whether the names the data uses resolve, as OpenSH resolves them.
pub trait Lookup: Sync {
    /// A unit class of mission `Type` `type_code` (ship, submarine, aircraft or land unit).
    fn unit_class(&self, type_code: i64, class: &str) -> bool;
    /// An aircraft class.
    fn aircraft_class(&self, class: &str) -> bool;
    /// A country (`Origin`) with a roster folder.
    fn country(&self, origin: &str) -> bool;
    /// A material texture of the model `dat_path` (not embedded in it).
    fn texture(&self, name: &str, dat_path: &str) -> bool;
    /// An equipment link (`LinkName`): a library object or a `data/...` model.
    fn equipment_link(&self, link: &str) -> bool;
    /// A key command (`[Cmd N] Name` of a command file).
    fn command(&self, name: &str) -> bool;
    /// A virtual path.
    fn file(&self, path: &str) -> bool;
}

macro_rules! rule {
    ($name:ident, $id:literal, $level:ident, $summary:literal) => {
        #[doc = concat!("`", $id, "`.")]
        pub static $name: Rule = Rule {
            id: $id,
            level: Level::$level,
            group: Group::References,
            summary: $summary,
        };
    };
}

rule!(
    AIR_GROUP_CLASS,
    "ref-air-group-class",
    Error,
    "an air group squadron naming no aircraft class"
);
rule!(
    EQUIPMENT_TABLE,
    "ref-equipment-table",
    Warning,
    "a ship or boat without an equipment file"
);
rule!(
    RADAR_BOAT_TYPE,
    "ref-radar-boat-type",
    Warning,
    "an electronics entry without its boat type, or a boat type no section defines"
);
rule!(
    MISSION_CLASS,
    "ref-mission-class",
    Warning,
    "a mission or campaign unit whose class is missing"
);
rule!(
    MISSION_UNREADABLE,
    "ref-mission-unreadable",
    Error,
    "a mission file OpenSH cannot read"
);
rule!(
    TRIGGER_NAME,
    "ref-trigger-name",
    Warning,
    "an event naming a trigger the mission does not define (the event never runs)"
);
rule!(
    TEXTURE,
    "ref-texture",
    Warning,
    "a material texture that resolves to nothing"
);
rule!(
    EQUIPMENT_LINK,
    "ref-equipment-link",
    Warning,
    "an equipment model (LinkName) that resolves to nothing"
);
rule!(
    MUSIC_TRACKS,
    "ref-music-tracks",
    Info,
    "a music situation without tracks"
);
rule!(
    FILE,
    "ref-file",
    Warning,
    "a file the data names (music track, terrain map, sky colour table) that no layer supplies"
);
rule!(
    COUNTRY,
    "ref-country",
    Warning,
    "a unit country (Origin) with no roster folder"
);
rule!(
    KEY_COMMAND,
    "ref-key-command",
    Warning,
    "a dial or clickable object naming a key command no command file defines"
);
rule!(
    ANIMATION_NODES,
    "ref-animation-nodes",
    Warning,
    "an animation whose tracks match no node of its model"
);

/// The group's rules.
pub static RULES: &[&Rule] = &[
    &AIR_GROUP_CLASS,
    &EQUIPMENT_TABLE,
    &RADAR_BOAT_TYPE,
    &MISSION_CLASS,
    &MISSION_UNREADABLE,
    &TRIGGER_NAME,
    &TEXTURE,
    &EQUIPMENT_LINK,
    &MUSIC_TRACKS,
    &FILE,
    &COUNTRY,
    &KEY_COMMAND,
    &ANIMATION_NODES,
];

/// Where a value equal to `value` (case-insensitive) is written in the sections whose
/// name starts with `prefix`: (section name, line).
fn find_value<'a>(ini: &'a Ini, prefix: &str, value: &str) -> Option<(&'a str, usize)> {
    ini.sections
        .iter()
        .filter(|s| s.name.to_ascii_lowercase().starts_with(prefix))
        .find_map(|s| {
            s.entries
                .iter()
                .find(|e| value_part(&e.value).eq_ignore_ascii_case(value))
                .map(|e| (s.name.as_str(), e.line))
        })
}

/// `ref-air-group-class`: the squadrons of a base's or carrier's `[AirGroup N]` lists
/// (`groups`, as the campaign reads them from `ini`) whose class is no aircraft class.
pub fn air_groups(
    path: &str,
    ini: &Ini,
    groups: &[AirGroupList],
    lookup: &dyn Lookup,
) -> Vec<Finding> {
    let mut seen = BTreeSet::new();
    let mut out = Vec::new();
    for sq in groups.iter().flat_map(|g| &g.squadrons) {
        if lookup.aircraft_class(&sq.class) || !seen.insert(sq.class.to_ascii_lowercase()) {
            continue;
        }
        let place = find_value(ini, "airgroup", &sq.class);
        let mut f = Finding::new(
            &AIR_GROUP_CLASS,
            path,
            format!(
                "{}squadron class `{}` is no aircraft class of the data; OpenSH launches none \
                 of it",
                place.map_or(String::new(), |(s, _)| format!("[{s}] ")),
                sq.class
            ),
        );
        if let Some((_, line)) = place {
            f = f.at(line);
        }
        out.push(f);
    }
    out
}

/// `ref-equipment-table`: a ship or submarine class (`class`, cfg `cfg`) without an
/// equipment file.
pub fn equipment_table(cfg: &str, class: &str, has_eqp: bool) -> Option<Finding> {
    (!has_eqp).then(|| {
        Finding::new(
            &EQUIPMENT_TABLE,
            cfg,
            format!("class `{class}` has no equipment file; OpenSH mounts nothing on it"),
        )
    })
}

/// `ref-radar-boat-type`: the electronics tables of `Basic.cfg` (`[EQUIP4..6]`): a set name
/// `Name<k><j>` without its boat type `Sub<k><j>`, and a boat type with no
/// `[SUBMARINE<n>]` section.
pub fn radar_boat_types(path: &str, basic: &Ini) -> Vec<Finding> {
    let mut out = Vec::new();
    for cat in Category::ALL {
        let Some(s) = basic.section(cat.section()) else {
            continue;
        };
        let nb = s.num("Nb").unwrap_or(0.0).clamp(0.0, 16.0) as usize;
        for k in 0..nb {
            for j in 0..16 {
                let (name_key, sub_key) = (format!("Name{k}{j}"), format!("Sub{k}{j}"));
                match (s.value(&name_key), s.num(&sub_key)) {
                    (Some(set), None) => out.push(entry_finding(
                        path,
                        s,
                        &name_key,
                        format!(
                            "[{}] {name_key}={set} has no {sub_key} (boat type); OpenSH fits it \
                             to no boat, a boat type the item does not list gets the item's \
                             first set",
                            s.name
                        ),
                    )),
                    (_, Some(ty))
                        if basic.section(&format!("SUBMARINE{}", ty as i64)).is_none() =>
                    {
                        out.push(entry_finding(
                            path,
                            s,
                            &sub_key,
                            format!(
                                "[{}] {sub_key}={ty} names a boat type no [SUBMARINE{}] section \
                                 defines; no boat gets that set",
                                s.name, ty as i64
                            ),
                        ));
                    }
                    _ => {}
                }
            }
        }
    }
    out
}

/// A finding at the line of `key` in `s`.
fn entry_finding(path: &str, s: &Section, key: &str, message: String) -> Finding {
    let f = Finding::new(&RADAR_BOAT_TYPE, path, message);
    match s
        .entries
        .iter()
        .rev()
        .find(|e| e.key.eq_ignore_ascii_case(key))
    {
        Some(e) => f.at(e.line),
        None => f,
    }
}

/// A mission file OpenSH cannot read.
pub fn mission_unreadable(path: &str, reason: &str) -> Finding {
    Finding::new(
        &MISSION_UNREADABLE,
        path,
        format!("{reason}; OpenSH loads nothing of it"),
    )
}

/// A mission's units (classes and countries) and events (trigger names).
pub fn mission(path: &str, mis: &MisFile, lookup: &dyn Lookup) -> Vec<Finding> {
    let mut out = Vec::new();
    for u in mis.all_units() {
        if !lookup.unit_class(u.type_code, &u.class) {
            out.push(Finding::new(
                &MISSION_CLASS,
                path,
                format!(
                    "[{}] unit `{}`: class `{}` is in no unit folder; OpenSH leaves the unit out",
                    u.section, u.name, u.class
                ),
            ));
        }
        if !u.origin.trim().is_empty() && !lookup.country(&u.origin) {
            out.push(country_finding(path, &u.section, &u.origin));
        }
    }
    for e in &mis.events {
        for t in &e.triggers {
            if !mis.triggers.iter().any(|d| d.name == *t) {
                out.push(Finding::new(
                    &TRIGGER_NAME,
                    path,
                    format!(
                        "event `{}` waits for trigger `{t}`, which the mission does not define; \
                         OpenSH never runs the event",
                        e.name
                    ),
                ));
            }
        }
    }
    out
}

fn country_finding(path: &str, section: &str, origin: &str) -> Finding {
    Finding::new(
        &COUNTRY,
        path,
        format!("[{section}] Origin `{origin}` has no roster folder (data/Roster/{origin})"),
    )
}

/// A campaign layer's random units (`[RndGroup N.RndUnit M]`): named classes and countries.
pub fn random_units(path: &str, ini: &Ini, lookup: &dyn Lookup) -> Vec<Finding> {
    let mut out = Vec::new();
    for s in ini.sections.iter().filter(|s| {
        let lower = s.name.to_ascii_lowercase();
        lower.starts_with("rndgroup") && lower.contains("rndunit")
    }) {
        let line = |key: &str| {
            s.entries
                .iter()
                .rev()
                .find(|e| e.key.eq_ignore_ascii_case(key))
                .map(|e| e.line)
        };
        let type_code = s.int_or("Type", -1);
        if let Some(class) = s.value("Class")
            && !lookup.unit_class(type_code, class)
        {
            let f = Finding::new(
                &MISSION_CLASS,
                path,
                format!(
                    "[{}] class `{class}` is in no unit folder; OpenSH spawns no copy of it",
                    s.name
                ),
            );
            out.push(match line("Class") {
                Some(l) => f.at(l),
                None => f,
            });
        }
        if let Some(origin) = s.value("Origin")
            && !lookup.country(origin)
        {
            let f = country_finding(path, &s.name, origin);
            out.push(match line("Origin") {
                Some(l) => f.at(l),
                None => f,
            });
        }
    }
    out
}

/// `ref-texture`: textures of a model's materials (and their extra maps) that are neither
/// embedded in the file nor found where OpenSH looks.
pub fn textures(path: &str, scene: &Scene, lookup: &dyn Lookup) -> Vec<Finding> {
    let embedded: BTreeSet<String> = scene
        .materials
        .iter()
        .filter_map(|m| m.texture.as_ref())
        .chain(scene.texture_maps.iter().map(|t| &t.texture))
        .filter(|t| t.embedded.as_ref().is_some_and(|b| !b.is_empty()))
        .map(|t| t.name.to_lowercase())
        .collect();
    let mut checked = BTreeSet::new();
    let mut out = Vec::new();
    let named = scene
        .materials
        .iter()
        .filter_map(|m| Some((m.id, m.texture.as_ref()?)))
        .chain(scene.texture_maps.iter().map(|t| (t.material, &t.texture)));
    for (material, t) in named {
        let name = t.name.trim();
        let key = name.to_lowercase();
        if name.is_empty() || embedded.contains(&key) || !checked.insert(key) {
            continue;
        }
        if !lookup.texture(name, path) {
            out.push(Finding::new(
                &TEXTURE,
                path,
                format!(
                    "material `{}`: texture `{name}` is embedded nowhere and in no folder \
                     OpenSH searches; drawn without it",
                    scene.name(material).unwrap_or("?")
                ),
            ));
        }
    }
    out
}

/// `ref-equipment-link`: an equipment file's `LinkName`s that resolve to nothing.
pub fn equipment_links(path: &str, ini: &Ini, lookup: &dyn Lookup) -> Vec<Finding> {
    let mut out = Vec::new();
    for s in &ini.sections {
        let Some(e) = s
            .entries
            .iter()
            .rev()
            .find(|e| e.key.eq_ignore_ascii_case("LinkName"))
        else {
            continue;
        };
        let link = e.value.trim();
        if link.is_empty() || link.eq_ignore_ascii_case("NULL") {
            continue;
        }
        if !lookup.equipment_link(link) {
            out.push(
                Finding::new(
                    &EQUIPMENT_LINK,
                    path,
                    format!(
                        "[{}] LinkName={link} is no library object or model; OpenSH mounts \
                         nothing there",
                        s.name
                    ),
                )
                .at(e.line),
            );
        }
    }
    out
}

/// The music configuration: situations without tracks (`ref-music-tracks`) and track files
/// that no layer supplies (`ref-file`).
pub fn music(path: &str, cfg: &MusicConfig, lookup: &dyn Lookup) -> Vec<Finding> {
    let dir = path.rsplit_once('/').map_or("", |(d, _)| d);
    let mut out = Vec::new();
    for s in &cfg.states {
        if s.tracks.is_empty() {
            out.push(Finding::new(
                &MUSIC_TRACKS,
                path,
                format!(
                    "situation `{}` names no tracks; OpenSH keeps the music already playing",
                    s.name
                ),
            ));
        }
        for t in &s.tracks {
            let file = format!("{dir}/{}", t.replace('\\', "/"));
            // `Empty` tracks are placeholders for silence, never played.
            let stem = opensh_vfs::without_extension(file.rsplit('/').next().unwrap_or(""));
            if !stem.eq_ignore_ascii_case("empty") && !lookup.file(&file) {
                out.push(Finding::new(
                    &FILE,
                    path,
                    format!(
                        "situation `{}`: track `{t}` is in no layer; OpenSH skips it",
                        s.name
                    ),
                ));
            }
        }
    }
    out
}

/// `ref-file`: the files `TerMaps.cfg` (`[Map<n>] File`) and `Env.cfg` (`SeaType<n>` colour
/// tables, beside it) name.
pub fn named_files(path: &str, ini: &Ini, lookup: &dyn Lookup) -> Vec<Finding> {
    let dir = path.rsplit_once('/').map_or("", |(d, _)| d);
    let mut out = Vec::new();
    for s in &ini.sections {
        for e in &s.entries {
            let key = e.key.to_ascii_lowercase();
            let value = value_part(&e.value).replace('\\', "/");
            let file = if key == "file" && !value.contains('%') {
                value
            } else if key
                .strip_prefix("seatype")
                .is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
            {
                format!("{dir}/{value}")
            } else {
                continue;
            };
            if !value_part(&e.value).is_empty() && !lookup.file(&file) {
                out.push(
                    Finding::new(
                        &FILE,
                        path,
                        format!("[{}] {}: `{file}` is in no layer", s.name, e.key),
                    )
                    .at(e.line),
                );
            }
        }
    }
    out
}

/// `ref-key-command`: a dial's or clickable object's (`Dial`, `Focusable3DObj`) `Command`
/// that no command file defines.
pub fn key_command(
    path: &str,
    node: &str,
    tree: &PropertyTree,
    lookup: &dyn Lookup,
) -> Option<Finding> {
    if !matches!(tree.class.as_str(), "Dial" | "Focusable3DObj") {
        return None;
    }
    let command = tree.get("Command").and_then(Value::as_str)?.trim();
    (!command.is_empty() && !lookup.command(command)).then(|| {
        Finding::new(
            &KEY_COMMAND,
            path,
            format!(
                "`{node}`: command `{command}` is in no command file; the control does nothing"
            ),
        )
    })
}

/// `ref-animation-nodes`: a clip that an `ExtAnimCtl` of the same file names and that
/// drives no node below the controller's node (`bodies`: the decoded controllers, in
/// `scene.controllers` order).
pub fn animation_nodes(
    path: &str,
    scene: &Scene,
    bodies: &[Result<ControllerBody, FormatError>],
) -> Vec<Finding> {
    let clips: Vec<&opensh_formats::controllers::AnimationObject> = bodies
        .iter()
        .filter_map(|b| match b {
            Ok(ControllerBody::AnimationObject(a)) => Some(a),
            _ => None,
        })
        .collect();
    let mut out = Vec::new();
    for (c, body) in scene.controllers.iter().zip(bodies) {
        if c.class != opensh_assets::anim::DRIVER_CLASS {
            continue;
        }
        let Some(name) = body
            .as_ref()
            .ok()
            .and_then(ControllerBody::tree)
            .and_then(|t| t.get("AnimName"))
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|n| !n.is_empty())
        else {
            continue;
        };
        let Some(clip) = clips
            .iter()
            .find(|a| a.name.trim().eq_ignore_ascii_case(name))
        else {
            continue;
        };
        let mut below: Vec<&str> = Vec::new();
        let mut stack = vec![c.target];
        while let Some(id) = stack.pop() {
            if let Some(n) = scene.name(id) {
                below.push(binding_key(n));
            }
            stack.extend(scene.children(id).map(|n| n.id));
        }
        let drives = clip.bindings.iter().any(|b| {
            let key = binding_key(&b.node);
            below
                .iter()
                .any(|n| n.eq_ignore_ascii_case(key) || variant_key_matches(key, n))
        });
        if !drives && !clip.bindings.is_empty() {
            out.push(Finding::new(
                &ANIMATION_NODES,
                path,
                format!(
                    "clip `{name}` on `{}`: none of its {} tracks matches a node below it; the \
                     part stays still",
                    scene.name(c.target).unwrap_or("?"),
                    clip.bindings.len()
                ),
            ));
        }
    }
    out
}
