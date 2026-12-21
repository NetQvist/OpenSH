//! Map screens on the real data (`#[ignore]`, `OPENSH_DATA`; relative roots are resolved
//! against `src/`): the slice scenario stepped with the navigator following a plotted course,
//! a TDC attack with a torpedo running, the chart near a coast, and the German Bight as the
//! original's navigation map was observed (grid labels, tools, course plotting). Writes
//! JPGs (map with the HUD over it, as in the window) to `tools/local/game/`,
//! `tools/local/game/map/` and `tools/local/game/map2/` for looking at.
//!
//! Run: `cd src && OPENSH_DATA=../assets/stock cargo test -p opensh --release --test
//! real_map -- --ignored --nocapture`.

use std::path::PathBuf;
use std::time::Instant;

use glam::DVec2;
use opensh::controls::FireControl;
use opensh::headless::save_image;
use opensh::map::tools::{Drawing, Fix, Tool};
use opensh::map::view::MapFrame;
use opensh::map::{MapOutput, MapScreen, MapState, compose, hud_size};
use opensh::session::{Session, load_scenario, open_vfs};
use opensh::view::View;
use opensh_core::coords::GeoPos;
use opensh_gamesound::events::EventLog;
use opensh_gamesound::messages::Messages;
use opensh_hud::overlay_hud::{self as hud, HudInput};
use opensh_sim::tdc::TdcCommand;
use opensh_sim::{Command, Order, Snapshot, TICKS_PER_SECOND, step};
use opensh_testkit::stock_root;
use opensh_vfs::Vfs;

const SIZE: (u32, u32) = (1280, 720);

fn out_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../tools/local/game")
}

fn setup() -> Option<(Vfs, Session, MapState)> {
    setup_scenario("slice")
}

fn setup_scenario(name: &str) -> Option<(Vfs, Session, MapState)> {
    let Some(root) = stock_root() else {
        eprintln!("OPENSH_DATA not set; skipped");
        return None;
    };
    let vfs = open_vfs(&[root]).unwrap();
    let mut session = Session::new(load_scenario(&vfs, None, name, 1).unwrap()).unwrap();
    hold_fire(&mut session);
    let messages = Messages::load(&vfs, "en");
    session.log = EventLog::new(messages.clone(), Default::default());
    let start = Instant::now();
    let map = MapState::new(&session.info, Some(&vfs), messages);
    println!(
        "map state (terrain index, overview) in {:.2?}",
        start.elapsed()
    );
    Some((vfs, session, map))
}

/// Orders every AI unit's guns to hold fire. The mod packs arm the slice's merchant (on
/// stock it has no gun): from about 30 s it shells the surfaced boat at 3 km and wrecks the
/// engines, so the boat would crawl and these map tests would test the gunnery instead.
fn hold_fire(session: &mut Session) {
    use opensh_sim::guns::{FireMode, GunCommand, GunStation};
    let player = session.state.player();
    let orders: Vec<Order> = session
        .state
        .ids()
        .filter(|&id| Some(id) != player)
        .flat_map(|unit| {
            [GunStation::Deck, GunStation::Flak].map(|station| Order {
                unit,
                command: Command::Guns(GunCommand::Mode {
                    station,
                    mode: FireMode::Hold,
                }),
            })
        })
        .collect();
    step(&mut session.state, &orders, &mut Vec::new());
}

/// Steps `seconds` of simulation, giving the map's orders once per second and `extra`
/// orders at the start.
fn run(session: &mut Session, map: &mut MapState, seconds: u32, mut extra: Vec<Command>) {
    let mut events = Vec::new();
    for _ in 0..seconds {
        let snap = Snapshot::capture(&session.state);
        let out = map.update(&snap);
        apply(session, &snap, out.reports);
        let player = snap.player.as_ref().unwrap().id;
        let orders: Vec<Order> = out
            .commands
            .into_iter()
            .chain(extra.drain(..))
            .map(|command| Order {
                unit: player,
                command,
            })
            .collect();
        for i in 0..TICKS_PER_SECOND {
            events.clear();
            step(
                &mut session.state,
                if i == 0 { &orders } else { &[] },
                &mut events,
            );
            let snap = Snapshot::capture(&session.state);
            session.log.observe(&snap);
            session.log.extend(&events, Some(&snap));
        }
    }
}

fn apply(session: &mut Session, snap: &Snapshot, reports: Vec<String>) {
    for r in reports {
        session.log.push(snap.tick, r);
    }
}

/// Draws the open map with the HUD over it and writes it.
fn shoot(session: &Session, map: &mut MapState, name: &str) -> opensh_render::RgbaImage {
    let snap = Snapshot::capture(&session.state);
    shoot_snap(session, map, &snap, name, SIZE)
}

/// Draws the open map for `snap` at `size` with the HUD over it and writes it.
fn shoot_snap(
    session: &Session,
    map: &mut MapState,
    snap: &Snapshot,
    name: &str,
    size: (u32, u32),
) -> opensh_render::RgbaImage {
    let snap = snap.clone();
    let start = Instant::now();
    let (image, complete) = map
        .draw(&snap, &session.info, size.0, size.1, None)
        .unwrap();
    let took = start.elapsed();
    assert!(complete);
    let fire = FireControl::default();
    let view = View::default();
    let hud = hud::draw(
        &HudInput {
            snapshot: Some(&snap),
            info: &session.info,
            compression: 1,
            effective: 1.0,
            paused: false,
            fire: &fire,
            view: &view,
            view_bearing: 0.0,
            log: &session.log,
        },
        false,
        hud_size(size.0, size.1).0,
        hud_size(size.0, size.1).1,
    );
    let path = out_dir().join(name);
    let shot = compose(image, &hud);
    save_image(&path, &shot).unwrap();
    println!("{name}: drawn in {took:.2?}, wrote {}", path.display());
    shot
}

#[test]
#[ignore = "needs OPENSH_DATA"]
fn real_map_navigation_course() {
    let Some((_vfs, mut session, mut map)) = setup() else {
        return;
    };
    run(&mut session, &mut map, 1, vec![]);
    map.open(MapScreen::Navigation);
    // About 8 m per screen pixel on every data set (the levels are per layout pixel).
    let layout_width = map.settings().nav.resolution.0;
    map.set_nav_zoom(8.0 * layout_width / size().x);
    map.tools.select(Tool::Course);
    // A dog-leg course: north-east, then east, then south-east (plane metres).
    for wp in [(1500.0, 2500.0), (4000.0, 3000.0), (6000.0, 1500.0)] {
        let screen = map.nav.to_screen(DVec2::new(wp.0, wp.1), size());
        map.mouse_down(winit::event::MouseButton::Left, screen);
        let out = map.mouse_up(winit::event::MouseButton::Left, screen);
        let snap = Snapshot::capture(&session.state);
        apply(&mut session, &snap, out.reports);
    }
    // Laying waypoints does not steer yet; the right click ends the plotting: "Following
    // plotted course!" and, the boat lying stopped, ahead standard (as observed).
    assert!(!map.course.following && map.course.plotting);
    let at = map.nav.to_screen(DVec2::new(6000.0, 1500.0), size());
    let out = map.mouse_down(winit::event::MouseButton::Right, at);
    println!("plot ended: {:?}", out.reports);
    assert!(map.course.following && !map.course.plotting);
    assert!(
        out.reports.iter().any(|r| r.contains("Following")),
        "{out:?}"
    );
    assert_eq!(
        map.tools.tool,
        Tool::Pan,
        "the right click put the tool down"
    );
    let snap = Snapshot::capture(&session.state);
    apply(&mut session, &snap, out.reports);
    run(
        &mut session,
        &mut map,
        600,
        vec![Command::Telegraph(opensh_sim::EngineOrder::Full)],
    );
    let own = map.own_position().unwrap();
    println!(
        "after 600 s: boat at ({:.0}, {:.0}), next waypoint {}",
        own.x, own.y, map.course.next
    );
    assert!(map.course.next >= 1, "the first waypoint was reached");
    // Drawings: a line, a circle and a timed-speed measurement of the merchant.
    map.drawings
        .push(Drawing::Ruler(own, DVec2::new(-1500.0, 2900.0)));
    map.drawings
        .push(Drawing::Circle(own, own + DVec2::new(1000.0, 0.0)));
    map.drawings.push(Drawing::Mark(Fix {
        pos: DVec2::new(0.0, 0.0),
        time: 0.0,
    }));
    map.drawings.push(Drawing::Mark(Fix {
        pos: DVec2::new(3000.0, -1000.0),
        time: 300.0,
    }));
    map.tools.select(Tool::Pan);
    map.nav.centre = DVec2::new(2500.0, 1800.0);
    // A drag starting on a waypoint with no tool in hand pans the chart; the waypoint
    // keeps its place (observed).
    let before = map.course.waypoints[2];
    let centre = map.nav.centre;
    let at = map.nav.to_screen(before, size());
    map.mouse_down(winit::event::MouseButton::Left, at);
    map.mouse_move(at + DVec2::new(0.0, 30.0));
    map.mouse_up(winit::event::MouseButton::Left, at + DVec2::new(0.0, 30.0));
    assert_eq!(map.course.waypoints[2], before, "the waypoint did not move");
    assert!(map.nav.centre.y > centre.y, "the chart panned");
    map.nav.centre = DVec2::new(2500.0, 1800.0);
    // The patrol area: the grid square under the boat.
    let frame = MapFrame::new(session.info.origin_lat_lon);
    map.goal = opensh_campaign::grid::GridSquare::at(frame.geo(own), 2);
    println!("goal {:?}", map.goal.as_ref().map(|g| g.name.clone()));
    shoot(&session, &mut map, "map/nav_course_10.jpg");
    for zoom in [100.0, 500.0, 2000.0, 10000.0] {
        map.set_nav_zoom(zoom);
        map.nav.centre = own;
        shoot(&session, &mut map, &format!("map/nav_zoom_{zoom}.jpg"));
    }
}

#[test]
#[ignore = "needs OPENSH_DATA"]
fn real_map_attack_tdc() {
    let Some((_vfs, mut session, mut map)) = setup() else {
        return;
    };
    // Sight the merchant, lock the TDC on it, tick the card (the crew's estimate), fire one
    // torpedo through the TDC.
    run(&mut session, &mut map, 60, vec![]);
    let snap = Snapshot::capture(&session.state);
    let merchant = snap.contacts.first().expect("merchant sighted").target;
    run(
        &mut session,
        &mut map,
        30,
        vec![
            Command::Tdc(TdcCommand::Lock(Some(merchant))),
            Command::Tdc(TdcCommand::Estimate(merchant)),
        ],
    );
    let snap = Snapshot::capture(&session.state);
    let tdc = snap.player.as_ref().unwrap().tdc.unwrap();
    println!(
        "TDC: brg {:.1} rng {:.0} speed {:.2} solution {:?}",
        tdc.tdc.bearing.to_degrees(),
        tdc.tdc.range,
        tdc.tdc.target_speed,
        tdc.solution
    );
    // Fire tube 1, then select tube 2 so the TDC shows its solution again.
    run(
        &mut session,
        &mut map,
        1,
        vec![Command::Tdc(TdcCommand::Fire)],
    );
    run(
        &mut session,
        &mut map,
        39,
        vec![Command::Tdc(TdcCommand::Tube(1))],
    );
    map.open(MapScreen::Attack);
    map.attack_zoom = 4.0;
    // The plotting aids (off by default) show the TDC's solution for this picture.
    map.attack_aids = true;
    // The tools as a player would use them: a timed speed from two fixes of the merchant
    // 60 s apart, the protractor's AOB, a line from the boat to the merchant.
    let snap = Snapshot::capture(&session.state);
    let own = map.own_position().unwrap();
    let c = snap.contacts.first().unwrap();
    let target = own + DVec2::new(c.bearing.sin(), c.bearing.cos()) * c.range;
    let heading = snap.unit(merchant).unwrap().heading;
    let ahead = target + DVec2::new(heading.sin(), heading.cos()) * 600.0;
    let earlier = target - DVec2::new(heading.sin(), heading.cos()) * 247.0;
    map.drawings.push(Drawing::Speed(
        Fix {
            pos: earlier,
            time: snap.tick.seconds() - 60.0,
        },
        Fix {
            pos: target,
            time: snap.tick.seconds(),
        },
    ));
    map.drawings.push(Drawing::Protractor(target, ahead, own));
    map.drawings.push(Drawing::Ruler(own, target));
    map.last_measurement = map.drawings.last().and_then(Drawing::measurement);
    // Show boat and target together.
    map.attack_offset = (target - own) * 0.5;
    shoot(&session, &mut map, "map_attack_tdc.jpg");
    // The measurement goes to the TDC as bearing and range orders.
    let out: MapOutput = map
        .key(winit::keyboard::KeyCode::KeyS, true, false)
        .unwrap();
    assert_eq!(out.commands.len(), 2, "{out:?}");
}

#[test]
#[ignore = "needs OPENSH_DATA"]
fn real_map_chart_coast() {
    let Some((_vfs, session, mut map)) = setup() else {
        return;
    };
    map.open(MapScreen::Navigation);
    let frame = MapFrame::new(session.info.origin_lat_lon);
    // Brest approaches at three scales: bilinear mask with vector coasts, nearest mask with
    // outline, overview raster.
    let mut previous: Option<opensh_render::RgbaImage> = None;
    for (zoom, name) in [
        (50.0, "map/chart_brest_50.jpg"),
        (500.0, "map/chart_brest_500.jpg"),
        (4000.0, "map/chart_atlantic_4000.jpg"),
        (20000.0, "map/chart_atlantic_20000.jpg"),
    ] {
        map.set_nav_zoom(zoom);
        map.nav.centre = frame.plane(GeoPos::new(-4.6, 48.35, 0.0));
        let shot = shoot(&session, &mut map, name);
        // Land and sea both drawn: no single colour covers nine tenths of the chart.
        let mut counts = std::collections::HashMap::new();
        for p in shot.pixels.chunks_exact(4) {
            *counts.entry(p).or_insert(0usize) += 1;
        }
        let commonest = counts.values().copied().max().unwrap_or(0);
        let total = shot.pixels.len() / 4;
        assert!(
            commonest * 10 < total * 9,
            "{name}: one colour covers {commonest} of {total} pixels"
        );
        // Each scale draws a different chart.
        assert!(
            previous.as_ref() != Some(&shot),
            "{name} same as the scale before"
        );
        previous = Some(shot);
    }
}

/// The attack map zoomed all the way out with the wheel stops at the data's last
/// `[Map1] ZoomLevels` entry (stock 20, OAE 20000, GWX 50 m per layout pixel), and over
/// the Brest approaches it shows the land: no single colour covers nine tenths of it.
#[test]
#[ignore = "needs OPENSH_DATA"]
fn real_map_attack_zoomed_out() {
    let Some((_vfs, session, mut map)) = setup() else {
        return;
    };
    map.open(MapScreen::Attack);
    let snap = Snapshot::capture(&session.state);
    let _ = map.update(&snap);
    let _ = map.draw(&snap, &session.info, SIZE.0, SIZE.1, None);
    for _ in 0..80 {
        map.wheel(-1.0);
    }
    let last = map
        .settings()
        .attack
        .zoom_levels
        .iter()
        .copied()
        .fold(0.0, f64::max);
    assert!(
        (map.attack_zoom - last).abs() < last * 1e-6,
        "zoomed out to {} m per layout pixel, the data's last level is {last}",
        map.attack_zoom
    );
    let frame = MapFrame::new(session.info.origin_lat_lon);
    let own = map.own_position().unwrap();
    map.attack_offset = frame.plane(GeoPos::new(-4.6, 48.35, 0.0)) - own;
    let shot = shoot(&session, &mut map, "map/attack_zoomed_out.jpg");
    if last >= 2000.0 {
        let mut counts = std::collections::HashMap::new();
        for p in shot.pixels.chunks_exact(4) {
            *counts.entry(p).or_insert(0usize) += 1;
        }
        let commonest = counts.values().copied().max().unwrap_or(0);
        let total = shot.pixels.len() / 4;
        assert!(
            commonest * 10 < total * 9,
            "one colour covers {commonest} of {total} pixels: no land"
        );
    }
}

/// The German Bight: the boat at 7.325 E 54.096 N, the chart at 1024 ×
/// 768 with the boat at (512, 328). Checks the grid's labels at their places and the
/// tools, and writes our shots for the side-by-sides (`tools/local/game/map2/`).
#[test]
#[ignore = "needs OPENSH_DATA"]
fn real_map_observed_bight() {
    use opensh::map::grid::{GridDetail, LabelKind, naval_grid};
    use winit::event::MouseButton::{Left, Right};
    let Some((_vfs, mut session, mut map)) = setup() else {
        return;
    };
    if map.settings().nav.resolution.0 != 1024.0 {
        eprintln!("the observation's 1024-wide layout is the stock one; skipped");
        return;
    }
    run(&mut session, &mut map, 1, vec![]);
    let frame = MapFrame::new(session.info.origin_lat_lon);
    let screen = DVec2::new(1024.0, 768.0);
    let boat = frame.plane(GeoPos::new(7.325, 54.096, 0.0));
    // The boat moved to the Bight, lying stopped.
    let mut snap = Snapshot::capture(&session.state);
    let id = snap.player.as_ref().unwrap().id;
    let u = snap.unit_mut(id).unwrap();
    u.position = glam::DVec3::new(boat.x, u.position.y, -boat.y);
    u.speed = 0.0;
    u.heading = std::f64::consts::FRAC_PI_2;
    snap.player.as_mut().unwrap().telegraph = opensh_sim::EngineOrder::Stop;
    map.update(&snap);
    map.open(MapScreen::Navigation);
    let place = |map: &mut MapState, zoom: f64| {
        map.set_nav_zoom(zoom);
        // One screen pixel per layout pixel at 1024 wide (the draw keeps it so).
        map.nav.mpp = zoom;
        // The boat at (512, 328) of the 1024 × 768 screen.
        map.nav.centre = boat - DVec2::new(0.0, (384.0 - 328.0) * map.nav.mpp);
    };
    let krieg = map.settings().nav.krieg_zoom;
    // The observed labels (screen centre of the text) at the 125 km scale.
    let observed_125: &[(&str, f64, f64)] = &[
        ("AN66", 138.0, 94.0),
        ("AN93", 498.0, 94.0),
        ("AN94", 858.0, 94.0),
        ("AN69", 138.0, 310.0),
        ("AN95", 498.0, 310.0),
        ("AN96", 858.0, 310.0),
        ("AN83", 138.0, 526.0),
        ("AN97", 498.0, 526.0),
        ("AN98", 858.0, 526.0),
    ];
    // ... and the digits at the 500 km scale (`KriegZoom` and up: letters once).
    let observed_500: &[(&str, f64, f64)] = &[
        ("53", 146.0, 211.0),
        ("61", 235.0, 211.0),
        ("91", 505.0, 211.0),
        ("95", 505.0, 319.0),
        ("98", 596.0, 373.0),
        ("09", 596.0, 427.0),
        ("41", 40.0, 49.0),
        ("31", 364.0, 49.0),
    ];
    for (zoom, observed) in [(500.0, observed_125), (2000.0, observed_500)] {
        place(&mut map, zoom);
        let detail = GridDetail::at(zoom, krieg);
        let (sw, ne) = map.nav.bounds(screen);
        let (_, labels) = naval_grid(&frame, (frame.geo(sw), frame.geo(ne)), detail);
        for &(name, x, y) in observed {
            let l = labels
                .iter()
                .find(|l| l.text == name && l.kind == LabelKind::Cell)
                .unwrap_or_else(|| panic!("{name} labelled at zoom {zoom}"));
            let s = map.nav.to_screen(l.at, screen);
            let off = (s - DVec2::new(x, y)).length();
            println!(
                "zoom {zoom}: {name} at ({:.0}, {:.0}), observed ({x}, {y})",
                s.x, s.y
            );
            assert!(off < 16.0, "{name} {off:.1} px from where it was observed");
        }
        if zoom >= krieg {
            assert!(
                labels
                    .iter()
                    .any(|l| l.text == "AN" && l.kind == LabelKind::Square)
            );
        }
    }
    // The chart's layout rectangle at 1024 x 768 (the stock `Resolution` 1024 x 656 from the
    // top left: the boat at its centre (512, 328) as observed; the page frame hides the
    // edges), the page's own tool drawer standing in for the strip.
    map.set_page(Some(&opensh_ui::hud::MapView {
        chart: opensh_ui::tree::Rect {
            x: 0.0,
            y: 0.0,
            w: 1024.0,
            h: 656.0,
        },
        tools: vec![("Zoom in".to_string(), None)],
        night_filter: None,
    }));
    let dir = "navmap3";
    std::fs::create_dir_all(out_dir().join(dir)).unwrap();
    let shot = |map: &mut MapState, snap: &Snapshot, name: &str| {
        let start = Instant::now();
        let (image, complete) = map.draw(snap, &session.info, 1024, 768, None).unwrap();
        assert!(complete);
        let path = out_dir().join(dir).join(format!("ours_{name}.jpg"));
        save_image(&path, &image).unwrap();
        println!("{name}: drawn in {:.2?}", start.elapsed());
    };
    for (zoom, name) in [
        (40000.0, "z0"),
        (10000.0, "z1"),
        (2000.0, "z2"),
        (500.0, "z3"),
        (100.0, "z4"),
        (20.0, "z5"),
        (5.0, "z6"),
    ] {
        place(&mut map, zoom);
        shot(&mut map, &snap, name);
    }
    let at = |dx: f64, dy: f64| DVec2::new(512.0 + dx, 328.0 + dy);
    let abs = |x: f64, y: f64| DVec2::new(x, y);
    // Ruler (50 km scale): a drag from the boat; after the release the far end keeps
    // following the cursor (observed) and the drawing is not finished.
    place(&mut map, 200.0);
    map.tool_named("Ruler").unwrap();
    map.mouse_down(Left, at(0.0, 0.0));
    map.mouse_move(abs(600.0, 270.0));
    map.mouse_up(Left, abs(700.0, 218.0));
    assert!(map.drawings.is_empty(), "the ruler is still being drawn");
    assert_eq!(map.tools.pending.len(), 1);
    map.mouse_move(abs(710.0, 222.0));
    shot(&mut map, &snap, "t1");
    // A click ends it; the line stays.
    map.mouse_down(Left, abs(710.0, 222.0));
    map.mouse_up(Left, abs(710.0, 222.0));
    assert!(matches!(map.drawings.last(), Some(Drawing::Ruler(..))));
    // Dividers (13 km scale): a drag from the centre.
    place(&mut map, 50.0);
    map.clear_map();
    map.tool_named("Compass").unwrap();
    map.mouse_down(Left, abs(300.0, 449.0));
    map.mouse_move(abs(340.0, 425.0));
    map.mouse_up(Left, abs(381.0, 401.0));
    assert!(matches!(map.drawings.last(), Some(Drawing::Circle(..))));
    shot(&mut map, &snap, "t2");
    // Protractor (5000 M): three clicks.
    place(&mut map, 20.0);
    map.clear_map();
    map.tool_named("Protractor").unwrap();
    for (x, y) in [(450.0, 198.0), (300.0, 199.0), (402.0, 100.0)] {
        map.mouse_down(Left, abs(x, y));
        map.mouse_up(Left, abs(x, y));
    }
    assert!(matches!(map.drawings.last(), Some(Drawing::Protractor(..))));
    shot(&mut map, &snap, "t3");
    // Markers: a click, and a drag that leaves the mark where it ends (no panning); the
    // eraser takes a mark with a click on it, not with a drag over it.
    place(&mut map, 500.0);
    map.clear_map();
    map.tool_named("Marker").unwrap();
    let centre_before = map.nav.centre;
    for (x, y) in [(150.0, 83.0), (150.0, 140.0)] {
        map.mouse_down(Left, abs(x, y));
        map.mouse_up(Left, abs(x, y));
    }
    map.mouse_down(Left, abs(150.0, 180.0));
    map.mouse_move(abs(150.0, 200.0));
    map.mouse_up(Left, abs(150.0, 208.0));
    assert_eq!(map.drawings.len(), 3);
    assert_eq!(map.nav.centre, centre_before, "a tool in hand never pans");
    assert!(
        matches!(map.drawings[2], Drawing::Mark(f) if (map.nav.to_screen(f.pos, screen) - abs(150.0, 208.0)).length() < 2.0),
        "the dragged mark stands where the drag ended"
    );
    shot(&mut map, &snap, "t4");
    map.tool_named("Eraser").unwrap();
    map.mouse_down(Left, abs(150.0, 100.0));
    map.mouse_move(abs(150.0, 140.0));
    map.mouse_up(Left, abs(150.0, 170.0));
    assert_eq!(
        map.drawings.len(),
        3,
        "a drag across a mark removes nothing"
    );
    map.mouse_down(Left, abs(150.0, 140.0));
    map.mouse_up(Left, abs(150.0, 140.0));
    assert_eq!(map.drawings.len(), 2, "a click on a mark removes it");
    map.tool_named("Clear map").unwrap();
    assert!(map.drawings.is_empty());
    // Plotting a course (250 M scale), the last waypoint still being laid.
    map.clear_map();
    place(&mut map, 1.0);
    map.tool_named("Plot course").unwrap();
    for (x, y) in [
        (512.0, 322.0),
        (612.0, 244.0),
        (762.0, 244.0),
        (860.0, 342.0),
    ] {
        map.mouse_down(Left, abs(x, y));
        map.mouse_up(Left, abs(x, y));
    }
    shot(&mut map, &snap, "w1");
    let out = map.mouse_down(Right, abs(860.0, 342.0));
    assert!(
        out.reports.iter().any(|r| r.contains("Following")),
        "{out:?}"
    );
    assert!(
        out.commands
            .contains(&Command::Telegraph(opensh_sim::EngineOrder::Standard)),
        "stopped: ahead standard ordered, {out:?}"
    );
    // A plain drag from a waypoint pans; the waypoint keeps its place.
    let wp = map.course.waypoints[1];
    let s = map.nav.to_screen(wp, screen);
    map.mouse_down(Left, s);
    map.mouse_move(s + DVec2::new(40.0, 25.0));
    map.mouse_up(Left, s + DVec2::new(40.0, 25.0));
    assert_eq!(map.course.waypoints[1], wp);
    place(&mut map, 1.0);
    shot(&mut map, &snap, "w2");
}

fn size() -> DVec2 {
    DVec2::new(f64::from(SIZE.0), f64::from(SIZE.1))
}

/// A clicked escort on the navigation map shows circles of her sensors' data ranges
/// (`tools/local/game/gaps/map_sensor_circles.jpg`).
#[test]
#[ignore = "needs OPENSH_DATA"]
fn real_map_sensor_circles_of_a_clicked_escort() {
    let Some((_vfs, mut session, mut map)) = setup_scenario("escort") else {
        return;
    };
    let mut escort = None;
    for _ in 0..120 {
        run(&mut session, &mut map, 1, vec![]);
        let snap = Snapshot::capture(&session.state);
        escort = snap.contacts.iter().find_map(|c| {
            let u = snap.unit(c.target)?;
            (u.category == opensh_sim::ShipCategory::Warship && u.alive).then_some(u.id)
        });
        if escort.is_some() {
            break;
        }
    }
    let id = escort.expect("the boat's crew holds the escort");
    let snap = Snapshot::capture(&session.state);
    let unit = snap.unit(id).unwrap();
    let ranges = unit.sensor_ranges;
    println!("escort {} ranges {ranges:?}", unit.name);
    assert!(ranges.visual > 0.0, "the escort's eyes have a data range");
    let _ = map.update(&snap);
    map.open(MapScreen::Navigation);
    map.set_nav_zoom(30.0 * map.settings().nav.resolution.0 / size().x);
    let pos = map.contact_position(id).expect("a known contact");
    map.nav.centre = pos;
    let screen = map.nav.to_screen(pos, size());
    map.mouse_down(winit::event::MouseButton::Left, screen);
    map.mouse_up(winit::event::MouseButton::Left, screen);
    let rings = map.selected_rings();
    println!("rings {rings:?}");
    assert!(!rings.is_empty());
    assert!(
        rings.iter().any(|r| (r.range - ranges.visual).abs() < 1e-9),
        "the eye's circle has the data's range"
    );
    shoot(&session, &mut map, "gaps/map_sensor_circles.jpg");
}

/// Each set's chart inks as the game hands them to the map: stock the chart's own, no
/// degree labels; GWX the stock tool inks with its red equator, blue meridian and labels;
/// OAE its own dark red, brown and blue tool inks and the same chart lines.
#[test]
#[ignore = "needs OPENSH_DATA and a pack"]
fn real_map_colours() {
    use opensh::profile::{GameProfile, SetRules};
    use opensh_app::profile::{self, ProfileId, ProfileSettings};
    let seen = opensh_testkit::par_sets(|label, vfs| {
        let found = profile::detect(vfs);
        let chosen = GameProfile {
            settings: ProfileSettings::built_in(found.id),
            profile: found,
            mod_options: Default::default(),
            mod_applied: Vec::new(),
        };
        let ink = SetRules::of(vfs, &chosen).map_tools.colours;
        println!("[{label}] {:?}: {ink:?}", chosen.profile.id);
        (chosen.profile.id, ink)
    });
    let stock_ink = opensh::map::MapColours::default();
    for (id, ink) in seen {
        match id {
            ProfileId::Stock => assert_eq!(ink, stock_ink),
            ProfileId::Oae | ProfileId::Gwx => {
                let tools = if id == ProfileId::Oae {
                    [[128, 20, 19, 255], [64, 58, 52, 255], [12, 0, 117, 255]]
                } else {
                    [stock_ink.tool, stock_ink.drawn, stock_ink.course]
                };
                assert_eq!([ink.tool, ink.drawn, ink.course], tools, "{id:?}");
                assert_eq!(ink.equator, [255, 0, 0, 255], "{id:?}");
                assert_eq!(ink.meridian, [0, 0, 255, 255], "{id:?}");
                assert_eq!(ink.degree_labels, Some(ink.course), "{id:?}");
                assert_eq!(ink.degree_inset, 12, "{id:?}");
            }
            ProfileId::Unknown => panic!("a set without a profile"),
        }
    }
}
