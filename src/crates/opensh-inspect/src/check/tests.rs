//! Unit tests of the rules (stand-in lookups, parsed snippets) and the synthetic data set
//! with one faulty file per rule (`synthetic_data_reports_every_rule_in_its_file`).

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use opensh_formats::container::ObjectId;
use opensh_formats::controllers::{
    AnimationBinding, AnimationObject, ControllerBody, Property, PropertyTree, Value,
};
use opensh_formats::ini::{Comments, Ini};
use opensh_formats::scene::Scene;
use opensh_vfs::Vfs;

use super::refs::Lookup;
use super::*;

/// A lookup that knows the names listed (aircraft as `air:<class>`).
struct Known(&'static [&'static str]);

impl Known {
    fn has(&self, name: &str) -> bool {
        self.0.iter().any(|k| k.eq_ignore_ascii_case(name))
    }
}

impl Lookup for Known {
    fn unit_class(&self, _: i64, class: &str) -> bool {
        self.has(class)
    }
    fn aircraft_class(&self, class: &str) -> bool {
        self.has(&format!("air:{class}"))
    }
    fn country(&self, origin: &str) -> bool {
        self.has(origin)
    }
    fn texture(&self, name: &str, _: &str) -> bool {
        self.has(name)
    }
    fn equipment_link(&self, link: &str) -> bool {
        self.has(link)
    }
    fn command(&self, name: &str) -> bool {
        self.has(name)
    }
    fn file(&self, path: &str) -> bool {
        self.has(path)
    }
}

fn ids(findings: &[Finding]) -> Vec<&'static str> {
    findings.iter().map(|f| f.rule.id).collect()
}

fn ini(text: &str) -> Ini {
    Ini::parse_str(text, Comments::Inline)
}

#[test]
fn rule_ids_are_unique_and_named_by_group() {
    let all = rules();
    let unique: BTreeSet<&str> = all.iter().map(|r| r.id).collect();
    assert_eq!(unique.len(), all.len());
    for r in all {
        let prefix = match r.group {
            Group::References => "ref-",
            Group::Ranges => "range-",
            Group::Portability => "port-",
            Group::Packs => "pack-",
            Group::Overrides => "override-",
        };
        assert!(r.id.starts_with(prefix), "{}", r.id);
    }
}

#[test]
fn exit_codes_follow_the_worst_level_and_strict_turns_warnings_into_errors() {
    let info = Finding::new(&portability::ARC_NORTH, "a", "x");
    let warn = Finding::new(&portability::PADDED_FLAG, "b", "y").at(3);
    let err = Finding::new(&refs::MISSION_UNREADABLE, "c", "z");
    assert_eq!(Report::default().exit_code(false), EXIT_CLEAN);
    assert_eq!(Report::new(vec![info.clone()]).exit_code(true), EXIT_CLEAN);
    let warned = Report::new(vec![warn, info.clone()]);
    assert_eq!(warned.exit_code(false), EXIT_WARNINGS);
    assert_eq!(warned.exit_code(true), EXIT_ERRORS);
    assert_eq!(Report::new(vec![info, err]).exit_code(false), EXIT_ERRORS);
    assert_eq!(
        warned.text(false).lines().nth(1),
        Some("warning  b:3  port-padded-flag  y")
    );
    let json = warned.json(true);
    assert_eq!(json["exit"], EXIT_ERRORS);
    assert_eq!(json["findings"][1]["level"], "error");
    assert_eq!(json["counts"]["port-padded-flag"], 1);
}

#[test]
fn padded_flags_need_blanks_before_a_comment() {
    let text = "[S]\r\nA=true\t\t;c\r\nB=true;c\r\nC=yes \r\nD=12 ;n\r\nE=No ;x\r\n";
    let found = portability::padded_flags("f.cfg", text, &ini(text));
    let lines: Vec<_> = found.iter().map(|f| f.line).collect();
    assert_eq!(lines, [Some(2), Some(6)]);
}

#[test]
fn long_lines_are_read_whole_and_reported_from_the_threshold() {
    let short = "x".repeat(portability::LONG_LINE_CHARS - 1);
    let long = "y".repeat(portability::LONG_LINE_CHARS);
    let text = format!("[S]\r\nA={short}\r\nB={long}\r\n");
    // `A=` plus the short value reaches the threshold; the long one passes it.
    let found = portability::long_lines("f.cfg", text.as_bytes());
    assert_eq!(
        found.iter().map(|f| f.line).collect::<Vec<_>>(),
        [Some(2), Some(3)]
    );
    assert!(portability::long_lines("f.cfg", b"[S]\r\nA=1\r\n").is_empty());
    // The shared reader keeps the whole value, and the section goes on after it.
    let parsed = ini(&format!("{text}C=1\r\n"));
    assert_eq!(
        parsed.sections[0].value("B").map(str::len),
        Some(long.len())
    );
    assert_eq!(parsed.sections[0].value("C"), Some("1"));
}

#[test]
fn a_comment_only_before_the_first_section_is_reported() {
    let first =
        portability::comment_before_first_section("e.eqp", ";note\r\n\r\n[Equipment 1]\r\n");
    assert_eq!(first.map(|f| f.line), Some(Some(3)));
    assert!(
        portability::comment_before_first_section("e.eqp", "[Equipment 1]\r\n;x\r\n").is_none()
    );
    assert!(portability::comment_before_first_section("e.eqp", ";only a comment").is_none());
}

#[test]
fn repeated_sections_are_reported_at_the_repeat() {
    let found = portability::repeated_sections("z.cfg", &ini("[A]\nk=1\n[B]\n[a]\nk=2\n"));
    assert_eq!(ids(&found), ["port-repeated-section"]);
    assert_eq!(found[0].line, Some(4));
}

fn tree(class: &str, properties: Vec<(&str, Value)>) -> PropertyTree {
    PropertyTree {
        class: class.into(),
        properties: properties
            .into_iter()
            .map(|(n, v)| Property {
                name: n.into(),
                value: v,
            })
            .collect(),
        diagnostics: Vec::new(),
    }
}

fn props(items: Vec<(&str, Value)>) -> Value {
    Value::Struct(
        items
            .into_iter()
            .map(|(n, v)| Property {
                name: n.into(),
                value: v,
            })
            .collect(),
    )
}

#[test]
fn sensor_sweep_and_arcs() {
    let arcs = Value::Array(vec![
        props(vec![
            ("BearingMin", Value::Float(340.0)),
            ("BearingMax", Value::Float(20.0)),
        ]),
        props(vec![
            ("BearingMin", Value::Float(0.0)),
            ("BearingMax", Value::Float(90.0)),
        ]),
        props(vec![
            ("BearingMin", Value::Float(45.0)),
            ("BearingMax", Value::Float(45.0)),
        ]),
    ]);
    let set = tree(
        "SensorData",
        vec![
            ("SweepPeriod", Value::Float(0.0)),
            ("Revolving", Value::Bool(true)),
            ("Bearing", arcs),
        ],
    );
    assert_eq!(
        ids(&ranges::controller("s.dat", "Set", "SensorData", &set)),
        ["range-sweep-period"]
    );
    assert_eq!(
        ids(&portability::sensor_arcs("s.dat", "Set", &set)),
        ["port-arc-north", "range-empty-arc"]
    );
    let still = tree(
        "SensorData",
        vec![
            ("SweepPeriod", Value::Float(0.0)),
            ("Revolving", Value::Bool(false)),
        ],
    );
    assert!(ranges::controller("s.dat", "Set", "SensorData", &still).is_empty());
}

#[test]
fn guns_particles_engines_and_aircraft() {
    let gun = tree(
        "wpn_Cannon",
        vec![
            ("shell_speed", Value::Float(0.0)),
            (
                "Range",
                props(vec![
                    ("range", Value::Float(9000.0)),
                    ("angle", Value::Float(90.0)),
                ]),
            ),
        ],
    );
    assert_eq!(
        ids(&ranges::controller("g.sim", "Gun", "wpn_Cannon", &gun)),
        ["range-gun-angle", "range-shell-speed"]
    );
    let generator = tree(
        "ParticleGenerator",
        vec![(
            "BitmapParticles",
            Value::Array(vec![
                props(vec![("MaxParticles", Value::Int(5))]),
                props(vec![("MaxParticles", Value::Int(0))]),
            ]),
        )],
    );
    assert_eq!(
        ids(&ranges::controller(
            "p.dat",
            "Fx",
            "ParticleGenerator",
            &generator
        )),
        ["range-max-particles"]
    );
    let ship = |rpm: f32, top: f32| {
        tree(
            "unit_Ship",
            vec![(
                "Propulsion",
                props(vec![
                    ("max_speed", Value::Float(top)),
                    ("eng_rpm", Value::Float(rpm)),
                ]),
            )],
        )
    };
    assert_eq!(
        ids(&ranges::controller(
            "u.sim",
            "U",
            "unit_Ship",
            &ship(0.0, 12.0)
        )),
        ["range-engine-rpm"]
    );
    // A unit that never moves needs no revolutions.
    assert!(ranges::controller("u.sim", "U", "unit_Ship", &ship(0.0, 0.0)).is_empty());
    let plane = tree(
        "unit_Airplane",
        vec![(
            "unit_Ship",
            props(vec![(
                "Propulsion",
                props(vec![("max_speed", Value::Float(0.0))]),
            )]),
        )],
    );
    assert_eq!(
        ids(&ranges::controller("a.sim", "A", "unit_Airplane", &plane)),
        ["range-aircraft-speed"]
    );
}

#[test]
fn map_zoom_levels_fractional_and_not_positive() {
    let found = ranges::map_zoom(
        "m.cfg",
        &ini("[Map1]\nZoomLevels=1,2.5,0,x,20 ; m\n[Other]\nZoomLevels=0\n"),
    );
    assert_eq!(
        ids(&found),
        [
            "range-map-zoom-fraction",
            "range-map-zoom",
            "range-map-zoom"
        ]
    );
}

#[test]
fn zones_ammo_limits_groups_and_units() {
    let mut list = String::from("[Zones List]\n");
    for i in 0..ranges::ZONE_LIMIT {
        list += &format!("{i}=Z{i}\n");
    }
    list += "[Keel]\nHitPoints=0\nFloodingTime=-1\n[Hull]\nHitPoints=10\nFloodingTime=30\n";
    let z = ranges::zones("Zones.cfg", &ini(&list));
    assert_eq!(
        ids(&z),
        [
            "range-zone-count",
            "range-zone-hit-points",
            "range-flooding-time"
        ]
    );
    let a = ranges::ammo_limits(
        "Basic.cfg",
        &ini(
            "[SUBMARINE_AMMOLIMITS1]\nMaxAmmoPerSlot=0\n[SUBMARINE_AMMOLIMITS2]\nMaxAmmoPerSlot=40\n",
        ),
    );
    assert_eq!(ids(&a), ["range-rounds-per-slot"]);
    let rnd = Ini::parse_str(
        "[RndGroup 1]\nDelayMinInterv=0\nColumnsNo=0\n[RndGroup 2]\nDelayMinInterv=60\nColumnsNo=3\n\
         [RndGroup 1.RndUnit 1]\nSide=3\nCrewRating=5\n[RndGroup 1.RndUnit 2]\nSide=1\nCrewRating=2\n",
        Comments::LineOnly,
    );
    assert_eq!(
        ids(&ranges::random_groups("c.mis", &rnd)),
        [
            "range-spawn-interval",
            "range-columns",
            "range-side",
            "range-crew-rating"
        ]
    );
    let aircraft = ranges::aircraft_cfg("p.cfg", &ini("[Unit]\nMaxSpeed=0\n"));
    assert_eq!(aircraft.map(|f| f.rule.id), Some("range-aircraft-speed"));
}

const MISSION: &str = "[Mission]\r\nMissionTitle=T\r\n\
[Unit 1]\r\nName=AVeryLongUnitNameThatHasThirtyTwoC\r\nClass=Ghost\r\nType=2\r\nOrigin=Nowhere\r\n\
Side=7\r\nCrewRating=9\r\nLong=0\r\nLat=0\r\n\
[Unit 2]\r\nName=Fine\r\nClass=Known\r\nType=2\r\nOrigin=Germany\r\nSide=1\r\nLong=0\r\nLat=0\r\n\
[Trigger 1]\r\nTrigName=T1\r\nType=1\r\nTime=5\r\n\
[Event 1]\r\nEventName=E1\r\nTriggersNo=2\r\nTrigger1=T1\r\nTrigger2=t1\r\nType=0\r\nMessage=m\r\n";

#[test]
fn mission_units_and_events() {
    let mis = opensh_sim::mission::mis::parse(MISSION.as_bytes()).unwrap();
    let known = Known(&["Known", "Germany"]);
    // Trigger names match exactly: `t1` is not `T1`.
    assert_eq!(
        ids(&refs::mission("m.mis", &mis, &known)),
        ["ref-mission-class", "ref-country", "ref-trigger-name"]
    );
    assert_eq!(
        ids(&ranges::mission_units("m.mis", &mis)),
        ["range-side", "range-crew-rating"]
    );
    assert_eq!(
        ids(&portability::long_unit_names("m.mis", &mis)),
        ["port-long-name"]
    );
}

#[test]
fn random_units_name_classes_and_countries() {
    let rnd = Ini::parse_str(
        "[RndGroup 1.RndUnit 1]\nType=2\nClass=Ghost\nOrigin=Nowhere\n[RndGroup 1.RndUnit 2]\nType=2\nOrigin=Germany\n",
        Comments::LineOnly,
    );
    let found = refs::random_units("c.mis", &rnd, &Known(&["Germany"]));
    assert_eq!(ids(&found), ["ref-mission-class", "ref-country"]);
    assert_eq!(found[0].line, Some(3));
}

#[test]
fn air_groups_name_aircraft_classes() {
    let text = "[AirGroup 1]\nStartDate=19390101\nEndDate=19451231\nSquadron1Class=Ghost\nSquadron1No=3\n\
                Squadron2Class=Hurricane\nSquadron2No=6\nSquadron3Class=Ghost2\nSquadron3No=0\n";
    let groups = opensh_campaign::air::parse_air_groups(text.as_bytes());
    let found = refs::air_groups("b.cfg", &ini(text), &groups, &Known(&["air:Hurricane"]));
    // An empty squadron is not one the campaign reads.
    assert_eq!(ids(&found), ["ref-air-group-class"]);
    assert_eq!(found[0].line, Some(4));
}

#[test]
fn electronics_entries_need_their_boat_types() {
    let basic = ini(
        "[SUBMARINE1]\nName0=VIIC\n[EQUIP4]\nNb=1\nNameIdx0=1\nNbSub0=3\nSub00=1\nName00=A\nName01=B\n\
         Sub02=4\nName02=C\n[EQUIP5]\nNb=1\nNameIdx0=2\nNbSub0=1\nSub00=1\nName0=W\n",
    );
    let found = refs::radar_boat_types("Basic.cfg", &basic);
    assert_eq!(ids(&found), ["ref-radar-boat-type", "ref-radar-boat-type"]);
    assert_eq!(
        found.iter().map(|f| f.line).collect::<Vec<_>>(),
        [Some(9), Some(10)]
    );
}

#[test]
fn links_files_music_and_commands() {
    let eqp = ini(
        "[Equipment 1]\nNodeName=M01\nLinkName=Gun\n[Equipment 2]\nNodeName=M02\nLinkName=NULL\n\
                   [Equipment 3]\nNodeName=M03\nLinkName=Nothing\n",
    );
    assert_eq!(
        ids(&refs::equipment_links("u.eqp", &eqp, &Known(&["Gun"]))),
        ["ref-equipment-link"]
    );
    let ter = ini(
        "[Map1]\nFile=data\\Terrain\\A.raw\n[Map2]\nFile=data\\Terrain\\Tile_%03d.rl\n[Map3]\nFile=data\\Terrain\\B.raw\n",
    );
    assert_eq!(
        ids(&refs::named_files(
            "data/Terrain/TerMaps.cfg",
            &ter,
            &Known(&["data/Terrain/A.raw"])
        )),
        ["ref-file"]
    );
    let env = ini("[SkyColors]\nSeaType00=Sky.dat\nSeaType80=Gone.dat\n");
    assert_eq!(
        ids(&refs::named_files(
            "data/Env/Env.cfg",
            &env,
            &Known(&["data/Env/Sky.dat"])
        )),
        ["ref-file"]
    );
    let music = opensh_formats::music::MusicConfig::parse(
        b"[STATES]\nStates=2\nState1=CALM\nState2=FIGHT\n[CALM]\nTracks=2\nTrack1=a.ogg\nTrack2=Empty.ogg\n\
          [FIGHT]\nTracks=0\n",
    )
    .unwrap();
    assert_eq!(
        ids(&refs::music(
            "data/Sound/Music/music.cfg",
            &music,
            &Known(&[])
        )),
        ["ref-file", "ref-music-tracks"]
    );
    let dial = |c: &str| tree("Dial", vec![("Command", Value::Str(c.into()))]);
    let known = Known(&["Fire"]);
    assert!(refs::key_command("i.dat", "D", &dial("Fire"), &known).is_none());
    assert!(refs::key_command("i.dat", "D", &dial(""), &known).is_none());
    assert_eq!(
        refs::key_command("i.dat", "D", &dial("Gone"), &known).map(|f| f.rule.id),
        Some("ref-key-command")
    );
    assert!(refs::equipment_table("s.cfg", "S", true).is_none());
    assert!(refs::equipment_table("s.cfg", "S", false).is_some());
}

#[test]
fn record_diff_lists_replaced_added_and_dropped_records() {
    let old = ini("[A]\nx=1\ny=2\n[B]\nz=1\n[C]\nq=1\n");
    let new = ini("[A]\nx=1\ny=3\n[B]\nZ=1\n[D]\nw=1\n");
    let found = overrides::record_diff("f.cfg", (1, 0), &new, &old);
    let messages: Vec<&str> = found.iter().map(|f| f.message.as_str()).collect();
    assert_eq!(
        messages,
        [
            "layer 1 replaces [A] of layer 0 (keys y)",
            "layer 1 adds [D]",
            "layer 1 drops [C] of layer 0"
        ]
    );
}

// --- Container builders (record framing: `notes/formats/dat/overview.md`) ---

const SIGNATURE: u32 = 0x716D_0DA4;
const MARKER: u32 = 0;
const MATERIAL: u32 = 2;
const NODE: u32 = 4;
const DATA: u32 = 6;
const NAME: u32 = 8;
const CONTROLLER: u32 = 10;
/// Type-10 subtype of the property-tree controllers.
const TREE_SUB: u32 = 0xFFFF_FFFF;

fn push(out: &mut Vec<u8>, kind: u32, sub: u32, payload: &[u8]) {
    out.extend_from_slice(&kind.to_le_bytes());
    out.extend_from_slice(&sub.to_le_bytes());
    out.extend_from_slice(&(payload.len() as u32).to_le_bytes());
    out.extend_from_slice(payload);
}

/// `u32 len` + content.
fn item(content: &[u8]) -> Vec<u8> {
    let mut v = (content.len() as u32).to_le_bytes().to_vec();
    v.extend_from_slice(content);
    v
}

fn prop(name: &str, value: &[u8]) -> Vec<u8> {
    let mut c = name.as_bytes().to_vec();
    c.push(0);
    c.extend_from_slice(value);
    item(&c)
}

/// A type-6 body (after the 16 common bytes) of `class` with these properties.
fn body(class: &str, props: &[Vec<u8>]) -> Vec<u8> {
    let mut inner = class.as_bytes().to_vec();
    inner.push(0);
    for p in props {
        inner.extend_from_slice(p);
    }
    item(&item(&inner))
}

fn f32b(v: f32) -> Vec<u8> {
    v.to_le_bytes().to_vec()
}

fn i32b(v: i32) -> Vec<u8> {
    v.to_le_bytes().to_vec()
}

/// A container file under construction.
struct File(Vec<u8>);

impl File {
    fn new() -> Self {
        let mut v = Vec::new();
        push(&mut v, SIGNATURE, 2, &[]);
        push(&mut v, MARKER, 0, &[]);
        File(v)
    }

    fn name(&mut self, obj: u64, name: &str) {
        let mut p = obj.to_le_bytes().to_vec();
        p.extend_from_slice(name.as_bytes());
        p.push(0);
        push(&mut self.0, NAME, 0, &p);
    }

    fn node(&mut self, node: u64, parent: u64, name: &str, materials: &[u64]) {
        let mut p = node.to_le_bytes().to_vec();
        p.extend_from_slice(&parent.to_le_bytes());
        p.extend_from_slice(&0u64.to_le_bytes());
        p.extend_from_slice(&[0, 1]);
        for c in [0.0f32, 0.0, 0.0, 0.0, 0.0, 0.0] {
            p.extend_from_slice(&c.to_le_bytes());
        }
        p.extend_from_slice(&(materials.len() as u32).to_le_bytes());
        if materials.is_empty() {
            p.extend_from_slice(&0u64.to_le_bytes());
        }
        for m in materials {
            p.extend_from_slice(&m.to_le_bytes());
        }
        p.extend_from_slice(&0u32.to_le_bytes());
        push(&mut self.0, NODE, 100, &p);
        self.name(node, name);
    }

    fn material(&mut self, id: u64, name: &str, texture: &str) {
        let mut p = id.to_le_bytes().to_vec();
        p.extend_from_slice(&[255, 95, 95, 95, 0, 0xE5, 0xE5, 0xE5, 38, 25, 0, 0]);
        for v in [0x8002u32, 4, 0xABCD, 0] {
            p.extend_from_slice(&v.to_le_bytes());
        }
        p.extend_from_slice(texture.as_bytes());
        p.push(0);
        push(&mut self.0, MATERIAL, 0, &p);
        self.name(id, name);
    }

    /// A controller `id` of `class` on `target` with one data record per body.
    fn controller(&mut self, id: u64, target: u64, class: &str, bodies: &[Vec<u8>]) {
        let mut h = id.to_le_bytes().to_vec();
        h.extend_from_slice(&target.to_le_bytes());
        h.push(0);
        h.extend_from_slice(class.as_bytes());
        h.push(0);
        push(&mut self.0, CONTROLLER, TREE_SUB, &h);
        for b in bodies {
            let mut d = id.to_le_bytes().to_vec();
            d.extend_from_slice(&[0; 8]);
            d.extend_from_slice(b);
            push(&mut self.0, DATA, 0, &d);
        }
    }

    fn bytes(mut self) -> Vec<u8> {
        push(&mut self.0, MARKER, 1, &[]);
        self.0
    }
}

#[test]
fn malformed_records_report_what_is_recovered() {
    let sensor = |class: &str, sweep: Vec<u8>| {
        body(
            class,
            &[prop("SweepPeriod", &sweep), prop("Revolving", &[0])],
        )
    };
    let mut bad_inner = sensor("SensorData", f32b(5.0));
    bad_inner[4] ^= 0x40;
    let mut f = File::new();
    f.node(1, 0, "Root", &[]);
    f.controller(10, 1, "", &[sensor("SensorData", f32b(5.0))]);
    f.controller(11, 1, "SensorData", &[sensor("SensorDatum", f32b(5.0))]);
    f.controller(12, 1, "SensorData", &[sensor("SensorData", vec![1, 2])]);
    f.controller(
        13,
        1,
        "SensorData",
        &[
            sensor("SensorData", f32b(5.0)),
            sensor("SensorData", f32b(6.0)),
        ],
    );
    f.controller(14, 1, "Mystery", &[vec![9, 9, 9]]);
    f.controller(15, 1, "AnimationObject", &[vec![1, 2, 3]]);
    f.controller(16, 1, "SensorData", &[bad_inner]);
    let scene = Scene::parse(&f.bytes()).unwrap();
    let mut found: Vec<&str> = Vec::new();
    for c in &scene.controllers {
        let decoded = opensh_formats::controllers::decode(c);
        found.extend(ids(&packs::controller("l.dat", "Root", c, &decoded)));
    }
    assert_eq!(
        found,
        [
            "pack-unnamed",
            "pack-class-header",
            "pack-value-shape",
            "pack-extra-records",
            "pack-unframed",
            "pack-unreadable",
            "pack-length"
        ]
    );
}

#[test]
fn textures_and_clips_of_a_model() {
    let mut f = File::new();
    f.material(0x20, "Hull", "hull.tga");
    f.material(0x21, "Deck", "gone.tga");
    f.node(1, 0, "Gun", &[0x20, 0x21]);
    f.node(2, 1, "Barrel", &[]);
    f.controller(
        10,
        1,
        "ExtAnimCtl",
        &[body("ExtAnimCtl", &[prop("AnimName", b"Recoil\0")])],
    );
    f.controller(11, 1, "AnimationObject", &[]);
    let scene = Scene::parse(&f.bytes()).unwrap();
    assert_eq!(
        ids(&refs::textures("u.dat", &scene, &Known(&["hull.tga"]))),
        ["ref-texture"]
    );
    let clip = |node: &str| {
        Ok(ControllerBody::AnimationObject(AnimationObject {
            unknown0: 0,
            name: "recoil".into(),
            bindings: vec![AnimationBinding {
                track: ObjectId(99),
                node: node.into(),
            }],
        }))
    };
    let driver = || opensh_formats::controllers::decode(&scene.controllers[0]);
    let missing = [driver(), clip("Muzzle")];
    assert_eq!(
        ids(&refs::animation_nodes("u.dat", &scene, &missing)),
        ["ref-animation-nodes"]
    );
    let bound = [driver(), clip("<Barrel>")];
    assert!(refs::animation_nodes("u.dat", &scene, &bound).is_empty());
}

// --- The synthetic data set (data-robustness test 13) ---

/// A fresh folder under the system's temporary folder, removed on drop.
struct TempDir(PathBuf);

impl TempDir {
    fn new(tag: &str) -> Self {
        let dir = std::env::temp_dir().join(format!(
            "opensh-check-{tag}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |d| d.as_nanos())
        ));
        std::fs::create_dir_all(&dir).unwrap();
        TempDir(dir)
    }

    fn write(&self, rel: &str, bytes: &[u8]) {
        let p = self.0.join(rel);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, bytes).unwrap();
    }

    fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// The base layer: one file per rule, each with its fault.
fn write_base(d: &TempDir) {
    let mut zones = String::from("[Zones List]\r\n");
    for i in 0..ranges::ZONE_LIMIT {
        zones += &format!("{i}=Z{i}\r\n");
    }
    zones += "[Keel]\r\nHitPoints=0\r\nFloodingTime=0\r\n";
    d.write("data/Zones.cfg", zones.as_bytes());
    d.write(
        "data/Cfg/Flags.cfg",
        b"[Sensors]\r\nvisual uses crew efficiency=true\t\t;c\r\n",
    );
    d.write("data/Cfg/Repeat.cfg", b"[A]\r\nx=1\r\n[A]\r\ny=2\r\n");
    d.write(
        "data/Cfg/Long.cfg",
        format!("[A]\r\nk={}\r\n", "x".repeat(portability::LONG_LINE_CHARS)).as_bytes(),
    );
    d.write("data/Cfg/Basic.cfg", b"[SUBMARINE1]\r\nName0=VIIC\r\n");
    d.write(
        "data/Cfg/Commands_en.cfg",
        b"[Cmd1]\r\nName=Known_command\r\n",
    );
    d.write(
        "data/Menu/cfg/Maps.cfg",
        b"[Map1]\r\nZoomLevels=1.5,0,20\r\n",
    );
    d.write(
        "data/Terrain/TerMaps.cfg",
        b"[Map1]\r\nZoomLevels=1000\r\nFile=data\\Terrain\\Maps\\Gone.raw\r\n",
    );
    d.write(
        "data/Env/Env.cfg",
        b"[Environment]\r\nSeaTypesNo=1\r\n[SkyColors]\r\nSeaType00=Gone.dat\r\n",
    );
    d.write(
        "data/Sound/Music/music.cfg",
        b"[STATES]\r\nStates=2\r\nState1=CALM\r\nState2=FIGHT\r\n[CALM]\r\nTracks=1\r\nTrack1=gone.ogg\r\n[FIGHT]\r\nTracks=0\r\n",
    );
    d.write(
        "data/Roster/Germany/Sea/NShip.cfg",
        b"[UnitClass]\r\nClassName=NShip\r\n",
    );
    d.write("data/Sea/NShip/NShip.cfg", b"[Unit]\r\nClassName=NShip\r\n");
    d.write(
        "data/Sea/NArmed/NArmed.cfg",
        b"[Unit]\r\nClassName=NArmed\r\n",
    );
    d.write(
        "data/Sea/NArmed/NArmed.eqp",
        b";guns\r\n[Equipment 1]\r\nNodeName=M01\r\nLinkName=NoSuchGun\r\n",
    );
    d.write(
        "data/Air/NPlane/NPlane.cfg",
        b"[Unit]\r\nClassName=NPlane\r\nMaxSpeed=0\r\n",
    );
    d.write(
        "data/Land/NBase/NBase.cfg",
        b"[Unit]\r\nClassName=NBase\r\n[AirGroup 1]\r\nStartDate=19390101\r\nEndDate=19451231\r\n\
          Squadron1Class=NPlane\r\nSquadron1No=4\r\nSquadron2Class=Ghost\r\nSquadron2No=2\r\n",
    );
    d.write(
        "data/SingleMissions/M1/M1.mis",
        MISSION.replace("Known", "NShip").as_bytes(),
    );
    d.write(
        "data/Campaigns/Campaign/Campaign_RND.mis",
        b"[Mission]\r\nMissionTitle=C\r\n[RndGroup 1]\r\nGroupName=G\r\nDelayMinInterv=0\r\nColumnsNo=0\r\n\
          [RndGroup 1.RndUnit 1]\r\nType=2\r\nClass=Ghost\r\nOrigin=Germany\r\nSide=4\r\nCrewRating=3\r\n",
    );
    d.write(
        "data/SingleMissions/Bad/Bad.mis",
        b"[Unit 1]\r\nClass=NShip\r\n",
    );
    d.write("data/Library/Things.dat", &library_file());
    d.write("data/Sea/NShip/NShip.sim", &ship_sim());
}

/// A library file with one controller of each faulty kind.
fn library_file() -> Vec<u8> {
    let mut f = File::new();
    f.material(0x20, "Paint", "gone.tga");
    f.node(1, 0, "Radar", &[0x20]);
    let arc = [
        item(
            &[
                prop("BearingMin", &f32b(340.0)),
                prop("BearingMax", &f32b(20.0)),
            ]
            .concat(),
        ),
        item(
            &[
                prop("BearingMin", &f32b(45.0)),
                prop("BearingMax", &f32b(45.0)),
            ]
            .concat(),
        ),
    ]
    .concat();
    f.controller(
        10,
        1,
        "SensorData",
        &[body(
            "SensorData",
            &[
                prop("SweepPeriod", &f32b(0.0)),
                prop("Revolving", &[1]),
                prop("Bearing", &arc),
            ],
        )],
    );
    f.node(2, 0, "Gun", &[]);
    let range = [prop("range", &f32b(9000.0)), prop("angle", &f32b(95.0))].concat();
    f.controller(
        11,
        2,
        "wpn_Cannon",
        &[body(
            "wpn_Cannon",
            &[prop("shell_speed", &f32b(0.0)), prop("Range", &range)],
        )],
    );
    f.node(3, 0, "Smoke", &[]);
    let stream = item(&prop("MaxParticles", &i32b(-1)));
    f.controller(
        12,
        3,
        "ParticleGenerator",
        &[body(
            "ParticleGenerator",
            &[prop("BitmapParticles", &stream)],
        )],
    );
    f.node(4, 0, "Dial", &[]);
    let mut command = b"Gone_command".to_vec();
    command.resize(64, 0);
    f.controller(13, 4, "Dial", &[body("Dial", &[prop("Command", &command)])]);
    // Controls write a command's `_` as a blank.
    let mut known = b"known Command".to_vec();
    known.resize(64, 0);
    f.controller(23, 4, "Dial", &[body("Dial", &[prop("Command", &known)])]);
    f.controller(
        14,
        1,
        "",
        &[body("SensorData", &[prop("SweepPeriod", &f32b(5.0))])],
    );
    f.controller(
        15,
        1,
        "SensorData",
        &[body("SensorDatum", &[prop("SweepPeriod", &f32b(5.0))])],
    );
    f.controller(
        16,
        1,
        "SensorData",
        &[body("SensorData", &[prop("SweepPeriod", &[1, 2])])],
    );
    let one = body("SensorData", &[prop("SweepPeriod", &f32b(5.0))]);
    f.controller(17, 1, "SensorData", &[one.clone(), one.clone()]);
    let mut inner = one;
    inner[4] ^= 0x40;
    f.controller(18, 1, "SensorData", &[inner]);
    f.controller(19, 1, "Mystery", &[vec![9, 9, 9]]);
    f.controller(20, 1, "AnimationObject", &[vec![1, 2, 3]]);
    f.node(5, 0, "Hatch", &[]);
    f.controller(
        21,
        5,
        "ExtAnimCtl",
        &[body("ExtAnimCtl", &[prop("AnimName", b"Swing\0")])],
    );
    f.controller(
        22,
        5,
        "AnimationObject",
        &[animation_object("Swing", "Nowhere")],
    );
    push(&mut f.0, 0x6600, 0, &[0; 24]);
    f.bytes()
}

/// An `AnimationObject` body (`notes/formats/anm.md`): `u32 unknown`, the clip name, then
/// per track its id and driven node name.
fn animation_object(name: &str, node: &str) -> Vec<u8> {
    let mut b = 0u32.to_le_bytes().to_vec();
    b.extend_from_slice(name.as_bytes());
    b.push(0);
    b.extend_from_slice(&99u64.to_le_bytes());
    b.extend_from_slice(node.as_bytes());
    b.push(0);
    b
}

/// A ship's simulation record whose engine has no revolutions.
fn ship_sim() -> Vec<u8> {
    let mut f = File::new();
    f.node(1, 0, "NShip", &[]);
    let propulsion = [prop("max_speed", &f32b(12.0)), prop("eng_rpm", &f32b(0.0))].concat();
    f.controller(
        10,
        1,
        "unit_Ship",
        &[body("unit_Ship", &[prop("Propulsion", &propulsion)])],
    );
    f.bytes()
}

#[test]
fn synthetic_data_reports_every_rule_in_its_file() {
    let base = TempDir::new("base");
    write_base(&base);
    let layer = TempDir::new("layer");
    layer.write(
        "data/Cfg/Basic.cfg",
        b"[SUBMARINE1]\r\nName0=VIIC\r\n[SUBMARINE_AMMOLIMITS1]\r\nMaxAmmoPerSlot=0\r\n\
          [EQUIP4]\r\nNb=1\r\nNameIdx0=1\r\nNbSub0=2\r\nSub00=1\r\nName00=SetA\r\nName01=SetB\r\n",
    );
    let vfs = Vfs::new([base.path(), layer.path()]).unwrap();
    let report = run(&vfs);
    let mut by_rule: BTreeMap<&str, BTreeSet<String>> = BTreeMap::new();
    for f in &report.findings {
        by_rule.entry(f.rule.id).or_default().insert(f.path.clone());
    }
    let expected: &[(&str, &str)] = &[
        ("ref-air-group-class", "data/Land/NBase/NBase.cfg"),
        ("ref-equipment-table", "data/Sea/NShip/NShip.cfg"),
        ("ref-radar-boat-type", "data/Cfg/Basic.cfg"),
        ("ref-mission-class", "data/SingleMissions/M1/M1.mis"),
        (
            "ref-mission-class",
            "data/Campaigns/Campaign/Campaign_RND.mis",
        ),
        ("ref-mission-unreadable", "data/SingleMissions/Bad/Bad.mis"),
        ("ref-trigger-name", "data/SingleMissions/M1/M1.mis"),
        ("ref-texture", "data/Library/Things.dat"),
        ("ref-equipment-link", "data/Sea/NArmed/NArmed.eqp"),
        ("ref-music-tracks", "data/Sound/Music/music.cfg"),
        ("ref-file", "data/Sound/Music/music.cfg"),
        ("ref-file", "data/Terrain/TerMaps.cfg"),
        ("ref-file", "data/Env/Env.cfg"),
        ("ref-country", "data/SingleMissions/M1/M1.mis"),
        ("ref-key-command", "data/Library/Things.dat"),
        ("ref-animation-nodes", "data/Library/Things.dat"),
        ("range-zone-hit-points", "data/Zones.cfg"),
        ("range-flooding-time", "data/Zones.cfg"),
        ("range-zone-count", "data/Zones.cfg"),
        ("range-sweep-period", "data/Library/Things.dat"),
        (
            "range-spawn-interval",
            "data/Campaigns/Campaign/Campaign_RND.mis",
        ),
        ("range-columns", "data/Campaigns/Campaign/Campaign_RND.mis"),
        ("range-gun-angle", "data/Library/Things.dat"),
        ("range-shell-speed", "data/Library/Things.dat"),
        ("range-rounds-per-slot", "data/Cfg/Basic.cfg"),
        ("range-aircraft-speed", "data/Air/NPlane/NPlane.cfg"),
        ("range-engine-rpm", "data/Sea/NShip/NShip.sim"),
        ("range-map-zoom-fraction", "data/Menu/cfg/Maps.cfg"),
        ("range-map-zoom", "data/Menu/cfg/Maps.cfg"),
        ("range-max-particles", "data/Library/Things.dat"),
        ("range-side", "data/SingleMissions/M1/M1.mis"),
        ("range-side", "data/Campaigns/Campaign/Campaign_RND.mis"),
        ("range-crew-rating", "data/SingleMissions/M1/M1.mis"),
        ("range-empty-arc", "data/Library/Things.dat"),
        ("port-padded-flag", "data/Cfg/Flags.cfg"),
        ("port-long-line", "data/Cfg/Long.cfg"),
        ("port-comment-first", "data/Sea/NArmed/NArmed.eqp"),
        ("port-arc-north", "data/Library/Things.dat"),
        ("port-repeated-section", "data/Cfg/Repeat.cfg"),
        ("port-long-name", "data/SingleMissions/M1/M1.mis"),
        ("pack-length", "data/Library/Things.dat"),
        ("pack-class-header", "data/Library/Things.dat"),
        ("pack-unnamed", "data/Library/Things.dat"),
        ("pack-value-shape", "data/Library/Things.dat"),
        ("pack-extra-records", "data/Library/Things.dat"),
        ("pack-unframed", "data/Library/Things.dat"),
        ("pack-stray-record", "data/Library/Things.dat"),
        ("pack-unreadable", "data/Library/Things.dat"),
        ("override-file", "data/Cfg/Basic.cfg"),
        ("override-record", "data/Cfg/Basic.cfg"),
    ];
    for (rule, path) in expected {
        assert!(
            by_rule.get(rule).is_some_and(|p| p.contains(*path)),
            "{rule} not reported in {path}:\n{}",
            report.text(false)
        );
    }
    let covered: BTreeSet<&str> = expected.iter().map(|(r, _)| *r).collect();
    let all: BTreeSet<&str> = rules().iter().map(|r| r.id).collect();
    assert_eq!(covered, all, "every rule has a fixture");
    // Valid names stay quiet: the known class, country, aircraft and command.
    assert!(!report.text(false).contains("`NPlane` is no aircraft"));
    assert!(!report.text(false).contains("Origin `Germany`"));
    assert!(!report.text(false).contains("known Command"));
    assert!(!report.text(false).contains("SeaTypesNo"));
    assert_eq!(report.exit_code(false), EXIT_ERRORS);
}

#[test]
fn records_of_no_known_type_are_reported_once_each() {
    let mut f = File::new();
    f.node(1, 0, "Root", &[]);
    push(&mut f.0, 0x6600, 0, &[0; 8]);
    let bytes = f.bytes();
    let container = opensh_formats::container::Container::parse(&bytes).unwrap();
    let found = packs::stray_records("l.dat", &container);
    assert_eq!(ids(&found), ["pack-stray-record"]);
    assert!(found[0].message.contains("0x6600"));
    // The scene reader skips it.
    assert!(Scene::parse(&bytes).is_ok());
}
