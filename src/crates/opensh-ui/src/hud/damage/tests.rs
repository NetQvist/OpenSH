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
    // `[ICON_DAM0]` is the radio room's repair-clock icon, not a silhouette icon.
    assert_eq!(l.repair_icons[&1], Rect::new(600.0, 148.0, 20.0, 32.0));
    assert!(l.flood_icons.is_empty());
}

#[test]
fn a_clock_icon_shows_only_while_its_clock_runs() {
    let l = DamageLayout::parse(
        "[ICON_DAM0]\nPos=593,539,20,32\n[ICON_FL0]\nPos=615,539,20,32\n\
         [ICON_DAM4]\nPos=740,539,20,32\n[ICON_FL4]\nPos=808,539,20,32\n",
    );
    let room = |id: u8, clock: Option<f32>, flood: Option<f32>| {
        crate::hud::model::DamageCompartmentModel {
            id,
            level: 1,
            clock_time: clock,
            flood_time: flood,
            ..Default::default()
        }
    };
    let mut m = DamageModel {
        compartments: vec![
            // The radio room: repairing, dry.
            room(1, Some(600.0), None),
            // The bow torpedo room: damaged below its clock's limit, flooding.
            room(5, None, Some(90.0)),
            // The bridge has no clock places.
            room(0, Some(60.0), Some(60.0)),
        ],
        ..Default::default()
    };
    assert_eq!(
        clock_icons(&m, &l),
        vec![
            (1, false, Rect::new(593.0, 229.0, 20.0, 32.0)),
            (5, true, Rect::new(808.0, 229.0, 20.0, 32.0)),
        ]
    );
    // The clocks stop: no icon.
    for c in &mut m.compartments {
        c.clock_time = None;
        c.flood_time = None;
    }
    assert!(clock_icons(&m, &l).is_empty());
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
