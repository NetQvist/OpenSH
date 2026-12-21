use super::*;

const LAYOUT: MineLayout = MineLayout {
    square: SQUARE,
    body_radius: 1.9,
};

const LAYER: &str = "[Mission]\r\nTitle=\r\n\r\n\
[OrdnanceUnit 1]\r\nName=Field A\r\nClass=Minefield\r\nType=500\r\nOrigin=Nowhere\r\nSide=0\r\n\
Long=0\r\nLat=0\r\nHeight=0\r\nDensity=50\r\nHeightIntervalMin=-30\r\nHeightIntervalMax=-10\r\n\r\n\
[OrdnanceUnit 1.Waypoint 2]\r\nSpeed=0\r\nRadius=0.4\r\nLong=2000\r\nLat=0\r\n\r\n\
[OrdnanceUnit 1.Waypoint 1]\r\nSpeed=0\r\nRadius=0.2\r\nLong=0\r\nLat=0\r\n\r\n\
[OrdnanceUnit 2]\r\nName=Net B\r\nClass=AntiSubNet\r\nType=501\r\nSide=1\r\nLong=100\r\nLat=100\r\n\
Height=-4\r\nDensity=0\r\nHeightIntervalMin=-1\r\nHeightIntervalMax=0\r\n\r\n\
[OrdnanceUnit 2.Waypoint 1]\r\nRadius=0\r\nLong=400\r\nLat=100\r\n";

fn origin() -> WorldPos {
    WorldPos::from_mission(0.0, 0.0, 0.0)
}

#[test]
fn ordnance_sections_parse_with_their_waypoints_in_order() {
    let o = parse_ordnance(LAYER.as_bytes());
    assert_eq!(o.len(), 2);
    assert_eq!(o[0].kind(), Some(FieldKind::Mines));
    assert_eq!(o[0].waypoints, vec![(0.0, 0.0, 0.2), (2000.0, 0.0, 0.4)]);
    assert_eq!((o[0].depth_min, o[0].depth_max), (-30.0, -10.0));
    assert_eq!(o[1].kind(), Some(FieldKind::Net));
    assert_eq!(o[1].height, -4.0);
}

#[test]
fn fields_take_their_geometry_and_owner() {
    let o = parse_ordnance(LAYER.as_bytes());
    let mines = Field::from_ordnance(&o[0], origin(), |_| Some(Side::Allies)).unwrap();
    assert_eq!(mines.owner, FieldOwner::Allies);
    assert_eq!(mines.points.len(), 2);
    // `Radius` 0.4 km: half the width.
    assert_eq!(mines.points[1].half_width, 400.0);
    // The stated range: `HeightIntervalMax` (-10) to `HeightIntervalMin` (-30).
    assert_eq!((mines.depth_top, mines.depth_bottom), (10.0, 30.0));
    assert!(!mines.owner.threatens(Side::Allies));
    assert!(mines.owner.threatens(Side::Axis));
    let net = Field::from_ordnance(&o[1], origin(), |_| None).unwrap();
    // The net starts at the entity and runs to its waypoint.
    assert_eq!(net.points.len(), 2);
    assert_eq!(net.owner, FieldOwner::Allies);
    assert!((net.points[0].position - DVec3::new(100.0, 0.0, -100.0)).length() < 1e-6);
    let unknown = Field::from_ordnance(&o[0], origin(), |_| None).unwrap();
    assert!(unknown.owner.threatens(Side::Allies));
}

#[test]
fn mines_are_the_same_every_time_and_fill_the_band() {
    let o = parse_ordnance(LAYER.as_bytes());
    let field = Field::from_ordnance(&o[0], origin(), |_| None).unwrap();
    let none = |_: f64, _: f64| None;
    let mut all = Vec::new();
    mines_near(
        &field,
        0,
        7,
        (DVec2::new(1000.0, 0.0), 5000.0),
        LAYOUT,
        &none,
        &mut all,
    );
    // 50 mines a km² over a band 2 km long, 0.4..0.8 km wide, with round ends
    // (about 1.5 km²): about 76.
    assert!((55..=100).contains(&all.len()), "{} mines", all.len());
    for m in &all {
        assert!((10.0..=30.0).contains(&-m.position.y));
        assert!(m.position.z.abs() <= 400.0 + 1e-9);
        assert!((-400.0..=2400.0).contains(&m.position.x));
    }
    let mut again = Vec::new();
    mines_near(
        &field,
        0,
        7,
        (DVec2::new(1000.0, 0.0), 5000.0),
        LAYOUT,
        &none,
        &mut again,
    );
    assert_eq!(all, again);
    // A small query returns the subset near its centre with the same keys.
    let mut near = Vec::new();
    let c = DVec2::new(all[0].position.x, all[0].position.z);
    mines_near(&field, 0, 7, (c, 50.0), LAYOUT, &none, &mut near);
    assert!(near.iter().any(|m| m.key == all[0].key));
    assert!(near.iter().all(|m| all.contains(m)));
    // A shallow floor lifts the mines onto it.
    let shallow = |_: f64, _: f64| Some(15.0);
    let mut floor = Vec::new();
    mines_near(
        &field,
        0,
        7,
        (DVec2::new(1000.0, 0.0), 5000.0),
        LAYOUT,
        &shallow,
        &mut floor,
    );
    assert!(floor.iter().all(|m| -m.position.y <= 13.1 + 1e-9));
}

#[test]
fn one_point_fields_are_discs() {
    let field = Field {
        kind: FieldKind::Mines,
        points: vec![FieldPoint {
            position: DVec3::ZERO,
            half_width: 300.0,
        }],
        density: 200.0,
        depth_top: 5.0,
        depth_bottom: 6.0,
        ..Field::default()
    };
    let mut all = Vec::new();
    mines_near(
        &field,
        3,
        1,
        (DVec2::ZERO, 1000.0),
        LAYOUT,
        &|_, _| None,
        &mut all,
    );
    assert!(!all.is_empty());
    assert!(
        all.iter()
            .all(|m| m.position.x.hypot(m.position.z) <= 300.0)
    );
}

/// A straight field of `points` points along x from 0 to 2 km, 200 m half width,
/// 2000 mines a km²: its mines over seeds 1..=4.
fn straight_field_mines(points: usize) -> usize {
    let field = Field {
        kind: FieldKind::Mines,
        points: (0..points)
            .map(|k| FieldPoint {
                position: DVec3::new(2000.0 * k as f64 / (points - 1) as f64, 0.0, 0.0),
                half_width: 200.0,
            })
            .collect(),
        density: 2000.0,
        depth_top: 5.0,
        depth_bottom: 6.0,
        ..Field::default()
    };
    (1..=4)
        .map(|seed| {
            let mut all = Vec::new();
            let around = (DVec2::new(1000.0, 0.0), 3000.0);
            mines_near(&field, 0, seed, around, LAYOUT, &|_, _| None, &mut all);
            all.len()
        })
        .sum()
}

#[test]
fn density_is_mines_per_km2_and_overlapping_circles_do_not_double_it() {
    // 2 km × 0.4 km and two half discs of 200 m: 0.926 km², 1851 mines a seed.
    let expected = 4.0 * 2000.0 * (0.8 + std::f64::consts::PI * 0.04);
    let two = straight_field_mines(2) as f64;
    // The same line through a middle waypoint: the two segments' circles overlap
    // there (0.126 km², 250 more mines a seed if counted twice).
    let three = straight_field_mines(3) as f64;
    for n in [two, three] {
        assert!((n / expected - 1.0).abs() < 0.05, "{n} against {expected}");
    }
    assert!((three / two - 1.0).abs() < 0.05, "{three} against {two}");
}

#[test]
fn net_panels_follow_the_line() {
    let o = parse_ordnance(LAYER.as_bytes());
    let net = Field::from_ordnance(&o[1], origin(), |_| None).unwrap();
    let panels = net_panels(&net, 87.0, DVec2::new(250.0, -100.0), 1000.0);
    // 300 m of net: 4 panels, heading east.
    assert_eq!(panels.len(), 4);
    assert!((panels[0].1 - std::f64::consts::FRAC_PI_2).abs() < 1e-9);
    assert_eq!(square_count(0.0, 0.5), 0);
    assert_eq!(
        (square_count(75.0 / 100.0, 0.7), square_count(0.75, 0.8)),
        (1, 0)
    );
    assert_eq!(square_count(2.0, 0.99), 2);
}

/// The field of [`LAYER`] with its depth keys set to `min` and `max` (m).
fn field_set(min: &str, max: &str) -> Field {
    let layer = LAYER
        .replace("HeightIntervalMin=-30", &format!("HeightIntervalMin={min}"))
        .replace("HeightIntervalMax=-10", &format!("HeightIntervalMax={max}"));
    let o = parse_ordnance(layer.as_bytes());
    Field::from_ordnance(&o[0], origin(), |_| None).unwrap()
}

/// All mines of `field` (seed 7) over sea floor `floor`.
fn every_mine(field: &Field, floor: &dyn Fn(f64, f64) -> Option<f64>) -> Vec<Mine> {
    let mut all = Vec::new();
    let around = (DVec2::new(1000.0, 0.0), 5000.0);
    mines_near(field, 0, 7, around, LAYOUT, floor, &mut all);
    all
}

#[test]
fn a_field_set_30_to_15_m_lays_every_mine_between_15_and_30_m() {
    let f = field_set("-30", "-15");
    assert_eq!((f.depth_top, f.depth_bottom), (15.0, 30.0));
    let all = every_mine(&f, &|_, _| None);
    assert!(all.len() > 50, "{} mines", all.len());
    let depths: Vec<f64> = all.iter().map(|m| -m.position.y).collect();
    assert!(
        depths.iter().all(|d| (15.0..=30.0).contains(d)),
        "{depths:?}"
    );
    // The range is filled, not a band around one end: both halves hold mines.
    assert!(depths.iter().any(|d| *d < 22.5) && depths.iter().any(|d| *d > 22.5));
    // A field set -15 to -4 m lies 4 to 15 m down (the keys in either order, nothing above
    // the surface).
    let f = field_set("-15", "-4");
    assert_eq!((f.depth_top, f.depth_bottom), (4.0, 15.0));
    let f = field_set("-4", "-15");
    assert_eq!((f.depth_top, f.depth_bottom), (4.0, 15.0));
    let f = field_set("-10", "3");
    assert_eq!((f.depth_top, f.depth_bottom), (0.0, 10.0));
}

#[test]
fn a_mine_below_the_floor_is_lifted_onto_it() {
    let f = field_set("-30", "-15");
    let open = every_mine(&f, &|_, _| None);
    // A 20 m floor: the mines drawn deeper than 20 m less their body radius rest on it, the
    // others keep their depth, at the same places.
    let floor = 20.0;
    let rest = floor - LAYOUT.body_radius;
    let shallow = every_mine(&f, &|_, _| Some(floor));
    assert_eq!(open.len(), shallow.len());
    let mut lifted = 0;
    for (o, s) in open.iter().zip(&shallow) {
        assert_eq!(o.key, s.key);
        assert_eq!((o.position.x, o.position.z), (s.position.x, s.position.z));
        if -o.position.y > rest {
            assert!((-s.position.y - rest).abs() < 1e-9);
            lifted += 1;
        } else {
            assert_eq!(o.position.y, s.position.y);
        }
    }
    assert!(
        lifted > 0 && lifted < open.len(),
        "{lifted} of {}",
        open.len()
    );
}
