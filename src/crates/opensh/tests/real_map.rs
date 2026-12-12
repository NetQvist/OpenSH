//! Map screens on the real data (`#[ignore]`, `OPENSH_DATA`; relative roots are resolved
//! against `src/`): the slice scenario stepped with the navigator following a plotted course,
//! a TDC attack with a torpedo running, and the chart near a coast. Writes JPGs (map with
//! the HUD over it, as in the window) to `tools/local/game/` and `tools/local/game/map/`
//! for looking at.
//!
//! Run: `cd src && OPENSH_DATA=../assets/stock cargo test -p opensh --release --test
//! real_map -- --ignored --nocapture`.

use std::path::PathBuf;
use std::time::Instant;

use glam::DVec2;
use opensh::controls::FireControl;
use opensh::events::EventLog;
use opensh::headless::save_image;
use opensh::hud::{self, HudInput};
use opensh::map::{MapOutput, MapScreen, MapState, compose, hud_size};
use opensh::map_tools::{Drawing, Fix, Tool};
use opensh::map_view::MapFrame;
use opensh::messages::Messages;
use opensh::session::{Session, load_scenario, open_vfs};
use opensh::view::View;
use opensh_core::coords::GeoPos;
use opensh_sim::tdc::TdcCommand;
use opensh_sim::{Command, Order, Snapshot, TICKS_PER_SECOND, step};
use opensh_vfs::Vfs;

const SIZE: (u32, u32) = (1280, 720);

fn data_root() -> Option<PathBuf> {
    let root = PathBuf::from(std::env::var_os("OPENSH_DATA")?);
    Some(if root.is_relative() {
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../..")
            .join(root)
    } else {
        root
    })
}

fn out_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../tools/local/game")
}

fn setup() -> Option<(Vfs, Session, MapState)> {
    let Some(root) = data_root() else {
        eprintln!("OPENSH_DATA not set; skipped");
        return None;
    };
    let vfs = open_vfs(&[root]).unwrap();
    let mut session = Session::new(load_scenario(&vfs, None, "slice", 1).unwrap()).unwrap();
    let messages = Messages::load(&vfs);
    session.log = EventLog::new(messages.clone());
    let start = Instant::now();
    let map = MapState::new(&session.info, Some(&vfs), messages);
    println!(
        "map state (terrain index, overview) in {:.2?}",
        start.elapsed()
    );
    Some((vfs, session, map))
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
fn shoot(session: &Session, map: &mut MapState, name: &str) {
    let snap = Snapshot::capture(&session.state);
    let start = Instant::now();
    let (image, complete) = map
        .draw(&snap, &session.info, SIZE.0, SIZE.1, None)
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
        hud_size(SIZE.0, SIZE.1).0,
        hud_size(SIZE.0, SIZE.1).1,
    );
    let path = out_dir().join(name);
    save_image(&path, &compose(image, &hud)).unwrap();
    println!("{name}: drawn in {took:.2?}, wrote {}", path.display());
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
    assert!(map.course.following);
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
    // A waypoint dragged to a new place by the mouse.
    let before = map.course.waypoints[2];
    let at = map.nav.to_screen(before, size());
    map.mouse_down(winit::event::MouseButton::Left, at);
    map.mouse_move(at + DVec2::new(0.0, 30.0));
    map.mouse_up(winit::event::MouseButton::Left, at + DVec2::new(0.0, 30.0));
    assert!(
        map.course.waypoints[2].y < before.y,
        "the waypoint moved south"
    );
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
    // Sight the merchant, lock the TDC on it, fire one torpedo through the TDC.
    run(&mut session, &mut map, 60, vec![]);
    let snap = Snapshot::capture(&session.state);
    let merchant = snap.contacts.first().expect("merchant sighted").target;
    run(
        &mut session,
        &mut map,
        30,
        vec![Command::Tdc(TdcCommand::Lock(Some(merchant)))],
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
    map.attack_mpp = 4.0;
    // The tools as a player would use them: a timed speed from two fixes of the merchant
    // 60 s apart, the protractor's AOB, a line from the boat to the merchant.
    let snap = Snapshot::capture(&session.state);
    let own = map.own_position().unwrap();
    let c = snap.contacts.first().unwrap();
    let target = own + DVec2::new(c.bearing.sin(), c.bearing.cos()) * c.range;
    let heading = snap.units[merchant.index()].heading;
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
    for (zoom, name) in [
        (50.0, "map/chart_brest_50.jpg"),
        (500.0, "map/chart_brest_500.jpg"),
        (4000.0, "map/chart_atlantic_4000.jpg"),
        (20000.0, "map/chart_atlantic_20000.jpg"),
    ] {
        map.set_nav_zoom(zoom);
        map.nav.centre = frame.plane(GeoPos::new(-4.6, 48.35, 0.0));
        shoot(&session, &mut map, name);
    }
}

fn size() -> DVec2 {
    DVec2::new(f64::from(SIZE.0), f64::from(SIZE.1))
}
