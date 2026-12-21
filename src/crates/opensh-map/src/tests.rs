//! Unit tests of the maps without data.

use glam::DVec2;
use opensh_sim::tdc::TdcCommand;
use opensh_sim::{Command, Snapshot, Tick, UnitId, UnitKind};
use winit::event::MouseButton;
use winit::keyboard::KeyCode;

use super::chart::relief_tints;
use super::drawings::ruler_dots;
use super::palette::{ATTACK_OWN, DEEP_TINT, HILL_TINT, LAND_TINT, PAPER, SEA_TINT};
use super::text::scale_labels;
use super::tools::Tool;
use super::*;
use opensh_core::astro::UtcDateTime;
use opensh_player::messages::Messages;
use opensh_sim::mission_info::MissionInfo;
use opensh_sim::snapshot::{PlayerView, UnitView};
use opensh_sim::{EngineOrder, Side};

fn info() -> MissionInfo {
    MissionInfo {
        start: UtcDateTime::new(1941, 6, 1, 12, 0, 0.0).unwrap(),
        origin_lat_lon: (50.0, -20.0),
        clock_offset_h: 0,
    }
}

fn unit(id: u32, kind: UnitKind, pos: glam::DVec3, heading: f64) -> UnitView {
    UnitView {
        id: UnitId(id),
        kind,
        side: Side::Allies,
        name: format!("u{id}").into(),
        class: "".into(),
        model: "".into(),
        position: pos,
        heading,
        pitch: 0.0,
        roll: 0.0,
        speed: 4.0,
        alive: true,
        integrity: 1.0,
        ..UnitView::default()
    }
}

fn snapshot(tick: u64) -> Snapshot {
    let t = tick as f64 / 20.0;
    // From an empty state, so fields added to the snapshot later keep their defaults.
    let mut snap = Snapshot::capture(&opensh_sim::SimState::new(1));
    snap.tick = Tick(tick);
    snap.units = vec![
        unit(
            0,
            UnitKind::Submarine,
            glam::DVec3::new(0.0, 0.0, -4.0 * t),
            0.0,
        ),
        unit(
            1,
            UnitKind::Ship,
            glam::DVec3::new(2000.0, 0.0, -3000.0),
            4.7,
        ),
    ];
    snap.player = Some(PlayerView {
        telegraph: EngineOrder::Standard,
        ..PlayerView::default()
    });
    snap.contacts = vec![opensh_sim::sensors::ContactView {
        target: UnitId(1),
        bearing: 2000f64.atan2(3000.0),
        range: 2000f64.hypot(3000.0),
    }];
    snap
}

#[test]
fn plotted_course_is_followed_with_course_orders() {
    let mut m = MapState::new(&info(), None, Messages::showing_ids());
    m.update(&snapshot(0));
    m.open(MapScreen::Navigation);
    m.tools.select(Tool::Course);
    let out = m.click(MapScreen::Navigation, DVec2::new(1000.0, 1000.0));
    assert_eq!(out, MapOutput::default(), "laying does not report yet");
    assert!(m.update(&snapshot(10)).commands.is_empty(), "nor steer");
    // The right click ends the plotting.
    let out = m.mouse_down(MouseButton::Right, DVec2::new(10.0, 10.0));
    assert_eq!(out.reports, vec!["NA: #4722".to_string()]);
    assert_eq!(m.tools.tool, Tool::Pan);
    let out = m.update(&snapshot(20));
    assert!(
        matches!(out.commands.as_slice(), [Command::Course(b)] if (b.to_degrees() - 45.0).abs() < 1.0)
    );
    // A repeated snapshot does nothing.
    assert_eq!(m.update(&snapshot(20)), MapOutput::default());
}

#[test]
fn both_maps_draw_without_data() {
    let mut m = MapState::new(&info(), None, Messages::showing_ids());
    let snap = snapshot(40);
    m.update(&snap);
    assert!(m.draw(&snap, &info(), 320, 200, None).is_none(), "closed");
    for screen in [MapScreen::Navigation, MapScreen::Attack] {
        m.open(screen);
        m.tools.select(Tool::Ruler);
        m.click(screen, DVec2::ZERO);
        m.cursor = Some(DVec2::new(10.0, 10.0));
        let (img, complete) = m.draw(&snap, &info(), 640, 400, None).unwrap();
        assert!(complete);
        assert_eq!((img.width, img.height), (640, 400));
    }
}

#[test]
fn the_maps_report_the_3d_view_covered() {
    let mut m = MapState::new(&info(), None, Messages::showing_ids());
    let snap = snapshot(40);
    m.update(&snap);
    let (w, h) = (320, 200);
    assert!(!m.covers_view(w, h), "closed");
    for screen in [MapScreen::Navigation, MapScreen::Attack] {
        m.open(screen);
        let (img, _) = m.render(&snap, &info(), w, h, None).unwrap();
        // Opaque everywhere: the 3D view does not show through.
        assert!(
            img.pixels.chunks_exact(4).all(|p| p[3] == 255),
            "{screen:?}"
        );
        assert!(m.covers_view(w, h), "{screen:?}");
        // Not yet drawn at another size (a resize): the view is drawn.
        assert!(!m.covers_view(w + 1, h), "{screen:?}");
    }
    m.close();
    assert!(!m.covers_view(w, h), "closed");
}

#[test]
fn a_drag_moves_the_chart_marks_and_redraws_them_when_it_ends() {
    let mut m = MapState::new(&info(), None, Messages::showing_ids());
    let snap = snapshot(40);
    m.update(&snap);
    m.open(MapScreen::Navigation);
    let (w, h) = (640, 400);
    assert!(m.draw(&snap, &info(), w, h, None).unwrap().1);
    let drawn = m.marks.as_ref().map(|k| k.drawn).unwrap();
    let start = DVec2::new(300.0, 200.0);
    let end = start + DVec2::new(40.0, 25.0);
    m.mouse_down(MouseButton::Left, start);
    m.mouse_move(start + DVec2::new(20.0, 10.0));
    m.mouse_move(end);
    let (_, complete) = m.draw(&snap, &info(), w, h, None).unwrap();
    assert!(!complete, "the moved layer stands in: draw again soon");
    assert_eq!(
        m.marks.as_ref().map(|k| k.drawn),
        Some(drawn),
        "not redrawn"
    );
    m.mouse_up(MouseButton::Left, end);
    let (img, complete) = m.draw(&snap, &info(), w, h, None).unwrap();
    assert!(complete);
    assert!(m.marks.as_ref().is_some_and(|k| k.drawn > drawn), "redrawn");
    // The settled chart is the one drawn afresh at that camera.
    let mut fresh = MapState::new(&info(), None, Messages::showing_ids());
    fresh.update(&snap);
    fresh.open(MapScreen::Navigation);
    fresh.nav = m.nav;
    fresh.cursor = m.cursor;
    let (again, _) = fresh.draw(&snap, &info(), w, h, None).unwrap();
    assert!(img == again, "the settled chart matches a fresh one");
}

#[test]
fn ruler_dots_every_scale_bar_length() {
    // Observed: a 452.8 km line at the 125 km scale has dots at 125, 250 and 375 km; a
    // 43.5 km line at the same scale has none.
    assert_eq!(
        ruler_dots(452_800.0, 125_000.0),
        vec![125_000.0, 250_000.0, 375_000.0]
    );
    assert!(ruler_dots(43_500.0, 125_000.0).is_empty());
    assert_eq!(
        ruler_dots(18_100.0, 5_000.0),
        vec![5_000.0, 10_000.0, 15_000.0]
    );
    // None right at the end.
    assert_eq!(ruler_dots(250_000.0, 125_000.0), vec![125_000.0]);
    assert!(ruler_dots(1000.0, 0.0).is_empty());
}

#[test]
fn tool_labels_take_their_decimals() {
    use super::drawings::km_text;
    assert_eq!(km_text(43_500.0, 1), "43.5");
    assert_eq!(km_text(43_512.0, 3), "43.512");
    assert_eq!(km_text(0.0, 2), "0.00");
    assert_eq!(ToolStyle::default().decimals, [1, 1, 1, 1, 0]);
    assert!(ToolStyle::default().ruler_marks);
}

/// The ruler drawn with a style: without marks it is the bare line with its two labels,
/// and more digits write longer labels.
#[test]
fn the_ruler_follows_its_style() {
    use super::draw::Canvas;
    use super::drawings::{Ink, ruler};
    let draw = |style: ToolStyle, step: f64| {
        let mut c = Canvas::new(400, 60, [255, 255, 255, 255]);
        let ink = Ink {
            font: None,
            scale: 1.0,
            line: [0, 0, 0, 255],
            text: [0, 0, 0, 255],
            style,
        };
        // 30 km drawn over 300 px, a mark every 10 km.
        let (a, b) = (DVec2::ZERO, DVec2::new(30_000.0, 0.0));
        let (sa, sb) = (DVec2::new(60.0, 40.0), DVec2::new(360.0, 40.0));
        ruler(&mut c, ink, sa, sb, a, b, step);
        c.into_image()
    };
    let plain = ToolStyle::default();
    let unmarked = ToolStyle {
        ruler_marks: false,
        ..plain
    };
    assert_ne!(draw(plain, 10_000.0), draw(plain, 0.0), "marks drawn");
    assert_eq!(draw(unmarked, 10_000.0), draw(plain, 0.0), "no marks");
    let longer = ToolStyle {
        decimals: [1, 1, 3, 1, 0],
        ..unmarked
    };
    assert_ne!(
        draw(longer, 0.0),
        draw(unmarked, 0.0),
        "the length's digits"
    );
}

#[test]
fn scale_bar_labels_follow_the_observed_rule() {
    let labels = |zoom: f64| {
        let (l, unit) = scale_labels(zoom * 250.0 / 5.0);
        format!("{} {unit}", l.join(" "))
    };
    assert_eq!(labels(500.0), "0 25 50 75 100 125 KM");
    assert_eq!(labels(50.0), "0 3 5 8 10 13 KM");
    assert_eq!(labels(40.0), "0 2 4 6 8 10 KM");
    assert_eq!(labels(20.0), "0 1000 2000 3000 4000 5000 M");
    assert_eq!(labels(5.0), "0 250 500 750 1000 1250 M");
    assert_eq!(labels(1.0), "0 50 100 150 200 250 M");
    assert_eq!(labels(40000.0), "0 2000 4000 6000 8000 10000 KM");
}

#[test]
fn relief_shades_the_sea_by_depth_and_the_land_by_height() {
    let (shallow, low) = relief_tints(46);
    let (deep, _) = relief_tints(0);
    let (_, high) = relief_tints(200);
    assert_eq!(shallow, SEA_TINT);
    assert_eq!(low, LAND_TINT);
    assert_eq!(deep, DEEP_TINT);
    assert_eq!(high, HILL_TINT);
}

#[test]
fn keys_open_switch_and_close() {
    let mut m = MapState::new(&info(), None, Messages::showing_ids());
    assert!(
        m.key(KeyCode::Tab, false, false).is_none(),
        "closed: not ours"
    );
    m.key(KeyCode::F5, false, false);
    assert_eq!(m.screen, Some(MapScreen::Navigation));
    m.key(KeyCode::F6, false, false);
    assert_eq!(m.screen, Some(MapScreen::Attack));
    let before = m.attack_zoom;
    m.key(KeyCode::Tab, false, false);
    assert!(m.attack_zoom < before);
    m.key(KeyCode::KeyL, true, false);
    assert_eq!(m.tools.tool, Tool::Ruler);
    m.key(KeyCode::Escape, false, false);
    assert_eq!(m.tools.tool, Tool::Pan);
    m.key(KeyCode::Escape, false, false);
    assert!(!m.is_open());
}

#[test]
fn arrow_keys_and_the_screen_edge_scroll_the_view() {
    let mut m = MapState::new(&info(), None, Messages::showing_ids());
    m.open(MapScreen::Attack);
    let before = m.attack_offset;
    m.key(KeyCode::ArrowRight, false, false);
    assert!(m.attack_offset.x > before.x, "the view moves right");
    m.key(KeyCode::ArrowUp, false, false);
    assert!(m.attack_offset.y > before.y, "the view moves up (north)");
    // The pointer rests at the left edge: the view goes left.
    let at = m.attack_offset;
    m.cursor = Some(DVec2::new(0.0, 300.0));
    m.edge_scroll();
    std::thread::sleep(std::time::Duration::from_millis(20));
    assert!(m.edge_scroll());
    assert!(m.attack_offset.x < at.x);
}

fn radio_report(at: opensh_core::coords::GeoPos) -> crate::contacts::RadioReport {
    use opensh_campaign::world::{ContactKind, ContactSize};
    crate::contacts::RadioReport {
        at,
        heard_at: 0.0,
        important: false,
        ships: 9,
        group: 7,
        side: opensh_sim::Side::Neutral,
        kind: ContactKind::Convoy,
        size: ContactSize::Medium,
        course_deg: 92.0,
        speed_kn: 7.0,
        clock: (4, 5),
    }
}

/// A click on a radio contact picks it: when it was reported, what it is, where it goes and
/// how fast, in the data's words. A later report of the group keeps the pick, a click on
/// open water drops it.
#[test]
fn a_click_on_a_radio_contact_shows_what_was_reported() {
    let table = opensh_formats::menu::StringTable::parse(
        b"[STRINGS]\n2100=When: \n2101=What: \n2102=Where to: \n2103=How fast: \n\
        2114=east\n2127=slow\n4257=many ships\n",
    );
    let messages = Messages::from_table(table);
    let mut m = MapState::new(&info(), None, messages.clone());
    m.update(&snapshot(0));
    let place = DVec2::new(20_000.0, -5_000.0);
    let at = m.frame.geo(place);
    m.set_radio_reports(&[radio_report(at)]);
    let lines = m.radio_contacts()[0].lines(&messages, m.contacts.settings());
    assert_eq!(
        lines,
        [
            "When: 04:05",
            "What: many ships",
            "Where to: east",
            "How fast: slow"
        ]
    );
    assert_eq!(m.radio_contact_at(place + DVec2::X * 100.0, 500.0), Some(7));
    assert_eq!(m.radio_contact_at(place + DVec2::X * 900.0, 500.0), None);
    m.time = 1e9;
    assert_eq!(m.radio_contact_at(place, 500.0), None, "decayed");
}

#[test]
fn radio_contacts_fade_evenly_over_their_decay_time_within_the_display_range() {
    use crate::contacts::RadioContact;
    let s = opensh_campaign::world::RadioContacts::default();
    let r = RadioContact {
        pos: DVec2::new(10_000.0, 0.0),
        heard_at: 100.0,
        important: false,
        ships: 3,
        ..RadioContact::placed(&radio_report(Default::default()), DVec2::ZERO)
    };
    let decay = s.opportunity_decay_min * 60.0;
    assert_eq!(r.alpha(100.0, &s), 1.0);
    assert!((r.alpha(100.0 + decay / 2.0, &s) - 0.5).abs() < 1e-9);
    assert_eq!(r.alpha(100.0 + decay, &s), 0.0);
    assert!(r.in_range(DVec2::ZERO, &s));
    assert!(!r.in_range(DVec2::new(s.opportunity_range_m * 2.0, 0.0), &s));
}

/// A report handed over by latitude and longitude lands on the map's plane where it was
/// reported and is drawn there while it stands.
#[test]
fn a_radio_report_reaches_the_navigation_map() {
    use crate::contacts::RadioReport;
    let mut m = MapState::new(&info(), None, Messages::showing_ids());
    m.update(&snapshot(0));
    let at = m.frame.geo(DVec2::new(20_000.0, -5_000.0));
    m.set_radio_reports(&[RadioReport {
        important: true,
        ships: 4,
        ..radio_report(at)
    }]);
    let r = m.radio_contacts();
    assert_eq!(r.len(), 1);
    assert!(
        (r[0].pos - DVec2::new(20_000.0, -5_000.0)).length() < 1.0,
        "{:?}",
        r[0].pos
    );
    assert!(r[0].important && r[0].ships == 4);
    let settings = m.contacts.settings();
    assert!(r[0].alpha(m.time, settings) > 0.99);
    assert!(r[0].in_range(DVec2::ZERO, settings));
}

#[test]
fn measurements_go_to_the_tdc() {
    let mut m = MapState::new(&info(), None, Messages::showing_ids());
    m.update(&snapshot(0));
    m.open(MapScreen::Attack);
    m.tools.select(Tool::Ruler);
    m.click(MapScreen::Attack, DVec2::ZERO);
    m.click(MapScreen::Attack, DVec2::new(0.0, 1500.0));
    let out = m.key(KeyCode::KeyS, true, false).unwrap();
    assert_eq!(
        out.commands,
        vec![
            Command::Tdc(TdcCommand::Bearing(0.0)),
            Command::Tdc(TdcCommand::Range(1500.0))
        ]
    );
}

#[test]
fn a_bare_pointer_move_redraws_only_what_follows_the_pointer() {
    let mut m = MapState::new(&info(), None, Messages::showing_ids());
    m.update(&snapshot(0));
    m.open(MapScreen::Navigation);
    // OpenSH's info panel shows the pointer's position.
    assert!(m.mouse_move(DVec2::new(100.0, 100.0)));
    assert!(!m.mouse_move(DVec2::new(100.0, 100.0)), "not moved");
    // The original page's tools: no panel, no tool in hand, nothing at the pointer.
    m.original_tools = true;
    assert!(!m.mouse_move(DVec2::new(120.0, 110.0)));
    // A drawing in progress follows the pointer.
    m.tools.select(Tool::Ruler);
    m.click(MapScreen::Navigation, DVec2::ZERO);
    assert!(m.mouse_move(DVec2::new(130.0, 110.0)));
    m.tools.cancel();
    m.tools.select(Tool::Pan);
    // A drag pans the chart.
    m.mouse_down(MouseButton::Left, DVec2::new(130.0, 110.0));
    assert!(m.mouse_move(DVec2::new(160.0, 130.0)));
}

#[test]
fn the_map_opens_with_the_boat_at_the_chart_centre() {
    // As the headless still does it: opened and given the page before the boat and the
    // screen's size are known. Observed: the boat at (512, 328), the middle of the
    // 1000 × 600 chart inside the frame (x 12..1011, y 28..627) at 1024 × 768.
    let mut m = MapState::new(&info(), None, Messages::showing_ids());
    let snap = snapshot(40);
    m.open(MapScreen::Navigation);
    m.set_page(Some(&opensh_ui::hud::MapView {
        chart: opensh_ui::tree::Rect::new(0.0, 0.0, 1024.0, 656.0),
        tools: vec![("Zoom in".into(), None)],
        night_filter: None,
    }));
    m.update(&snap);
    let (img, _) = m.draw(&snap, &info(), 1024, 768, None).unwrap();
    let own = m.own_position().unwrap();
    let at = m.nav.to_screen(own, DVec2::new(1024.0, 768.0));
    assert!((at - DVec2::new(512.0, 328.0)).length() < 0.5, "{at}");
    assert_eq!(m.chart_inner_now(), [12.0, 28.0, 1000.0, 600.0]);
    // The frame's outer line on the chart's edge, the inner one 3 px in; the paper
    // outside.
    let px = |x: u32, y: u32| {
        let i = ((y * img.width + x) * 4) as usize;
        [img.pixels[i], img.pixels[i + 1], img.pixels[i + 2]]
    };
    for (x, y) in [
        (12, 300),
        (15, 300),
        (1011, 300),
        (1008, 300),
        (300, 28),
        (300, 627),
    ] {
        assert_eq!(px(x, y), [0, 0, 0], "frame at ({x}, {y})");
    }
    assert_ne!(px(13, 300), [0, 0, 0]);
}

#[test]
fn a_mission_course_is_laid_but_not_followed() {
    let mut m = MapState::new(&info(), None, Messages::showing_ids());
    m.seed_course(&[glam::DVec3::new(102_000.0, 0.0, 0.0)]);
    assert_eq!(m.course.waypoints, vec![DVec2::new(102_000.0, 0.0)]);
    assert!(!m.course.following && !m.course.plotting);
    // A course already laid (a saved game's) is kept.
    m.seed_course(&[glam::DVec3::new(5.0, 0.0, 0.0)]);
    assert_eq!(m.course.waypoints.len(), 1);
    assert!(m.update(&snapshot(0)).commands.is_empty(), "not followed");
}

#[test]
fn attack_map_draws_the_original_look_by_default() {
    let mut m = MapState::new(&info(), None, Messages::showing_ids());
    for k in 0..=10u64 {
        m.update(&snapshot(k * 200));
    }
    m.open(MapScreen::Attack);
    let (w, h) = (1024, 768);
    let (img, _) = m.draw(&snapshot(2000), &info(), w, h, None).unwrap();
    let px = |x: u32, y: u32| {
        let i = ((y * w + x) * 4) as usize;
        [img.pixels[i], img.pixels[i + 1], img.pixels[i + 2]]
    };
    // The paper's tint without the paper art; no track behind the boat; the torpedo's
    // course a green line ahead of it (north on the map) and the boat's dark hull at the
    // centre.
    assert_eq!(px(5, 5), [PAPER[0], PAPER[1], PAPER[2]]);
    let (cx, cy) = (w / 2, h / 2);
    assert_eq!(px(cx, cy), [ATTACK_OWN[0], ATTACK_OWN[1], ATTACK_OWN[2]]);
    let green = |x: u32, y: u32| {
        let p = px(x, y);
        p[1] > p[0] + 20 && p != [PAPER[0], PAPER[1], PAPER[2]]
    };
    assert!(
        (cy + 40..cy + 120).all(|y| !green(cx, y)),
        "no track behind the boat"
    );
    let own = m.own.unwrap().pos;
    m.set_attack_plot(Some(opensh_sim::tdc::plot::AttackPlot {
        own_position: own,
        own_heading: 0.0,
        own_speed: 4.0,
        bearing_line: (own, own),
        target: None,
        shots: vec![opensh_sim::tdc::plot::ShotPlot {
            tube: 0,
            offset: 0.0,
            solution: None,
            valid: true,
            path: vec![own, own + DVec2::new(0.0, 300.0)],
        }],
        running: Vec::new(),
    }));
    let (img, _) = m.draw(&snapshot(2000), &info(), w, h, None).unwrap();
    let px = |x: u32, y: u32| {
        let i = ((y * w + x) * 4) as usize;
        [img.pixels[i], img.pixels[i + 1], img.pixels[i + 2]]
    };
    assert!(
        (cy - 100..cy - 40).all(|y| {
            let p = px(cx, y);
            p[1] > p[0] + 20 && p != [PAPER[0], PAPER[1], PAPER[2]]
        }),
        "the torpedo's course is drawn ahead of the boat"
    );
    // No range rings: the paper is plain away from the boat and its track.
    assert_eq!(px(cx + 200, cy), [PAPER[0], PAPER[1], PAPER[2]]);
    // 100 m over the 50 px bar at the start (zoom 2 m per layout pixel).
    assert_eq!(m.attack_scale_bar(), (50.0, 100.0));
}

#[test]
fn compass_card_labels_turn_along_the_ring() {
    use std::f64::consts::{FRAC_PI_2, FRAC_PI_4};
    // Screen directions (y down) of the turned-about card: S top, W right, N bottom, E left.
    let at = |deg: f64| {
        let a = deg.to_radians();
        DVec2::new(a.sin(), -a.cos())
    };
    let angle = |deg: f64| super::overlays::card_label_angle(at(deg));
    let close = |a: f64, b: f64| (a - b).abs() < 1e-9;
    assert!(close(angle(0.0), 0.0), "S upright");
    assert!(close(angle(45.0), FRAC_PI_4), "SW");
    assert!(close(angle(90.0), FRAC_PI_2), "W on its side, top outward");
    assert!(close(angle(135.0), -FRAC_PI_4), "NW");
    assert!(close(angle(180.0), 0.0), "N upright");
    assert!(close(angle(225.0), FRAC_PI_4), "NE");
    assert!(
        close(angle(270.0), -FRAC_PI_2),
        "E on its side, top outward"
    );
    assert!(close(angle(315.0), -FRAC_PI_4), "SE");
}

/// A plot-tool click at plane position `p` on the navigation map, as a press and release.
fn click_at(m: &mut MapState, p: DVec2) {
    let s = m.nav.to_screen(p, m.size);
    m.mouse_down(MouseButton::Left, s);
    m.mouse_up(MouseButton::Left, s);
}

fn plotting_map() -> MapState {
    let mut m = MapState::new(&info(), None, Messages::showing_ids());
    m.update(&snapshot(0));
    m.open(MapScreen::Navigation);
    m.size = DVec2::new(1024.0, 768.0);
    m.nav.mpp = 10.0;
    m.tools.select(Tool::Course);
    for x in [2000.0, 4000.0, 6000.0] {
        click_at(&mut m, DVec2::new(x, 3000.0));
    }
    m
}

#[test]
fn a_clicked_waypoint_is_selected_and_del_removes_it() {
    let mut m = plotting_map();
    assert_eq!((m.course.waypoints.len(), m.course.selected), (3, None));
    click_at(&mut m, DVec2::new(4000.0, 3000.0));
    assert_eq!(m.course.selected, Some(1));
    assert_eq!(m.course.waypoints.len(), 3, "the click only selects");
    assert!(m.key(KeyCode::Delete, false, false).is_some());
    assert_eq!(m.course.waypoints.len(), 2);
    assert_eq!(m.course.selected, None);
    // Del with nothing selected removes nothing.
    m.key(KeyCode::Delete, false, false);
    assert_eq!(m.course.waypoints.len(), 2);
}

#[test]
fn shift_del_clears_the_route() {
    let mut m = plotting_map();
    m.key(KeyCode::Delete, false, true);
    assert!(m.course.waypoints.is_empty() && !m.course.plotting);
    // Without the plot tool in hand it leaves the route alone.
    let mut m = plotting_map();
    m.select_tool(Tool::Pan);
    m.key(KeyCode::Delete, false, true);
    assert_eq!(m.course.waypoints.len(), 3);
}

#[test]
fn a_click_after_the_selection_truncates_and_ctrl_click_inserts() {
    let mut m = plotting_map();
    click_at(&mut m, DVec2::new(2000.0, 3000.0));
    assert_eq!(m.course.selected, Some(0));
    click_at(&mut m, DVec2::new(2000.0, 5000.0));
    assert_eq!(m.course.waypoints.len(), 2, "the rest was discarded");
    assert_eq!(m.course.selected, Some(1));

    let mut m = plotting_map();
    click_at(&mut m, DVec2::new(2000.0, 3000.0));
    m.set_ctrl(true);
    click_at(&mut m, DVec2::new(3000.0, 5000.0));
    assert_eq!(m.course.waypoints.len(), 4, "inserted, the rest kept");
    assert_eq!(m.course.waypoints[1], DVec2::new(3000.0, 5000.0));
    assert_eq!(m.course.waypoints[3], DVec2::new(6000.0, 3000.0));
}

#[test]
fn a_click_on_the_boat_selects_her_start_and_lays_nothing() {
    let mut m = plotting_map();
    let own = m.own_position().unwrap();
    click_at(&mut m, own);
    assert!(m.course.start_selected);
    assert_eq!((m.course.waypoints.len(), m.course.selected), (3, None));
    m.key(KeyCode::Delete, false, false);
    assert_eq!(m.course.waypoints.len(), 3, "the start is never deleted");
    // A plain click now starts a fresh course from the boat.
    click_at(&mut m, DVec2::new(1000.0, 4000.0));
    assert_eq!(m.course.waypoints, vec![DVec2::new(1000.0, 4000.0)]);
    // Ctrl+click puts the point first and keeps the rest.
    let mut m = plotting_map();
    click_at(&mut m, own);
    m.set_ctrl(true);
    click_at(&mut m, DVec2::new(1000.0, 4000.0));
    assert_eq!(m.course.waypoints.len(), 4);
    assert_eq!(m.course.waypoints[0], DVec2::new(1000.0, 4000.0));
    // The right click still finishes the plot.
    m.set_ctrl(false);
    let out = m.mouse_down(MouseButton::Right, DVec2::new(10.0, 10.0));
    assert_eq!(out.reports, vec!["NA: #4722".to_string()]);
}

#[test]
fn a_dragged_waypoint_is_selected_and_moves() {
    let mut m = plotting_map();
    let s = m.nav.to_screen(DVec2::new(4000.0, 3000.0), m.size);
    m.mouse_down(MouseButton::Left, s);
    m.mouse_move(s + DVec2::new(30.0, 0.0));
    m.mouse_up(MouseButton::Left, s + DVec2::new(30.0, 0.0));
    assert_eq!(m.course.selected, Some(1));
    assert!(m.course.waypoints[1].x > 4000.0);
    assert_eq!(m.course.waypoints.len(), 3);
}

#[test]
fn a_clicked_ship_shows_circles_of_the_data_sensor_ranges() {
    use crate::sensor_rings::{SensorKind, SensorRing};
    use opensh_sim::sensors::{ALL_ROUND, SensorRanges};
    let deg = f64::to_radians;
    let ranges = SensorRanges {
        visual: 8000.0,
        hydrophone: 6000.0,
        sonar: 0.0,
        radar: 12000.0,
        hydrophone_arc: (0.0, deg(135.0)),
        ..SensorRanges::default()
    };
    let mut snap = snapshot(0);
    snap.units[1].sensor_ranges = ranges;
    let mut m = MapState::new(&info(), None, Messages::showing_ids());
    m.update(&snap);
    m.open(MapScreen::Navigation);
    m.size = DVec2::new(1024.0, 768.0);
    m.nav.mpp = 10.0;
    assert!(m.selected_rings().is_empty(), "nothing picked yet");
    click_at(&mut m, DVec2::new(2000.0, 3000.0));
    assert_eq!(m.selected, Some(UnitId(1)));
    let ring = |kind, range, arc| SensorRing { kind, range, arc };
    assert_eq!(
        m.selected_rings(),
        [ring(SensorKind::Visual, 8000.0, ALL_ROUND)],
        "only the eyes while she is not identified as her true class"
    );
    m.set_identification(UnitId(1), true);
    assert_eq!(
        m.selected_rings(),
        [
            ring(SensorKind::Visual, 8000.0, ALL_ROUND),
            ring(SensorKind::Hydrophone, 6000.0, (0.0, deg(135.0))),
            ring(SensorKind::Radar, 12000.0, ALL_ROUND),
        ],
        "one shape per sensor the ship has, at the data's range"
    );
    // A full circle, one arc over the bow, one over the stern, two side arcs.
    let arcs = |lo: f64, hi: f64| ring(SensorKind::Sonar, 1.0, (deg(lo), deg(hi))).arcs();
    assert_eq!(arcs(0.0, 180.0), vec![(0.0, std::f64::consts::TAU)]);
    assert_eq!(arcs(0.0, 90.0), vec![(-deg(90.0), deg(90.0))]);
    assert_eq!(arcs(30.0, 180.0), vec![(deg(30.0), deg(330.0))]);
    assert_eq!(
        arcs(30.0, 150.0),
        vec![(deg(30.0), deg(150.0)), (-deg(150.0), -deg(30.0))]
    );
    // A click elsewhere puts the pick, and with it the circles, down.
    click_at(&mut m, DVec2::new(-4000.0, 0.0));
    assert!(m.selected_rings().is_empty());
}
