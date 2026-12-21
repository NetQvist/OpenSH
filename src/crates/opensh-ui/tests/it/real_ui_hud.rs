//! The in-game HUD and station pages on real data: three example states
//! (surfaced cruising, periscope attack, deep under attack) drawn on every station, with
//! screenshots in `tools/local/ui-hud/<set>-<state>-<station>.png` (repository root), and
//! scripted clicks and drags on the dials and buttons. Ignored by default; run with
//! `cargo test -p opensh-ui --release --test real_ui_hud -- --ignored --nocapture`.

use crate::common::data;

use opensh_ui::hud::{
    CompartmentModel, CrewModel, DialKind, Hud, HudCommand, HudModel, LogLine, Officer,
    PageCommand, RecognitionModel, SharedList, StadimeterModel, Station, TdcModel, Telegraph,
    TubeLamp, TubeModel,
};
use opensh_ui::placement::Viewport;
use opensh_ui::screens::Input;
use opensh_ui::tree::{CanvasPolicy, Rect};
use opensh_ui::{Ui, raster};

const W: u32 = 1920;
const H: u32 = 1080;

fn log(lines: &[(&str, &str)]) -> SharedList<LogLine> {
    lines
        .iter()
        .enumerate()
        .map(|(i, (role, text))| LogLine {
            time: (13, 40 + i as u8),
            role: role.to_string(),
            text: text.to_string(),
            ..LogLine::default()
        })
        .collect()
}

fn tubes(bow: usize, stern: usize, loading: &[usize], empty: &[usize]) -> Vec<TubeModel> {
    (0..bow + stern)
        .map(|i| TubeModel {
            stern: i >= bow,
            lamp: if loading.contains(&i) {
                TubeLamp::Loading
            } else if empty.contains(&i) {
                TubeLamp::Empty
            } else {
                TubeLamp::Ready
            },
            torpedo: (!empty.contains(&i)).then(|| "G7a_TI".to_string()),
            torpedo_type: (!empty.contains(&i)).then_some(0),
        })
        .collect()
}

/// Surfaced, cruising at standard speed on a new course.
fn cruising() -> HudModel {
    HudModel {
        station: Station::CommandRoom,
        clock: 13.0 * 3600.0 + 47.0 * 60.0,
        compression: 8,
        heading: 62.0,
        ordered_course: Some(87.0),
        speed: 8.4,
        telegraph: Telegraph::Standard,
        answered_telegraph: Telegraph::Standard,
        rudder: 15.0,
        depth: 4.0,
        ordered_depth: 0.0,
        periscope_depth: 11.0,
        battery: Some(1.0),
        fuel: Some(0.8),
        compressed_air: Some(0.95),
        co2: Some(0.05),
        noise: 0.2,
        tubes: tubes(4, 1, &[], &[]),
        log: log(&[
            ("CE", "Engines ahead standard"),
            ("CE", "Course set to 087"),
            ("WO", "Ship in sight, bearing 045, long range"),
        ]),
        ..Default::default()
    }
}

/// At periscope depth, a target in the solution, one torpedo running, tube I reloading.
fn attack() -> HudModel {
    HudModel {
        station: Station::AttackPeriscope,
        clock: 5.0 * 3600.0 + 12.0 * 60.0,
        compression: 1,
        heading: 300.0,
        speed: 2.1,
        telegraph: Telegraph::Slow,
        answered_telegraph: Telegraph::Slow,
        depth: 11.0,
        ordered_depth: 11.0,
        periscope_depth: 11.0,
        battery: Some(0.85),
        compressed_air: Some(170.0),
        co2: Some(0.2),
        silent_running: true,
        noise: 0.05,
        tubes: tubes(4, 1, &[0], &[]),
        selected_tube: 1,
        torpedoes_running: 1,
        tdc: Some(TdcModel {
            bearing: 12.0,
            range: 1200.0,
            angle_on_bow: 75.0,
            target_speed: 9.0,
            gyro_angle: 354.0,
            torpedo_depth: 4.0,
            torpedo_speed_setting: 2,
            torpedo_speed: 44.0,
            magnetic: true,
            spread: 4.0,
            locked: true,
            target_name: Some("Large Merchant".into()),
            run_time: Some(83.0),
            ..Default::default()
        }),
        card: opensh_ui::hud::TargetCard {
            ship: Some("Large Merchant".into()),
            range: Some(1200.0),
            angle_on_bow: Some(75.0),
            speed: Some(9.0),
        },
        zoom: 6.0,
        chronometer: 95.0,
        log: log(&[
            ("WE", "Tube 1 fired"),
            (
                "SO",
                "Sound contact: merchant, slow, closing, bearing 312, medium range",
            ),
        ]),
        ..Default::default()
    }
}

/// Deep, flank speed, hard to port, depth charges close, at 90 % of crush depth.
fn deep() -> HudModel {
    HudModel {
        station: Station::CommandRoom,
        clock: 22.0 * 3600.0 + 5.0 * 60.0,
        compression: 1,
        heading: 190.0,
        ordered_course: Some(120.0),
        speed: 6.5,
        ordered_speed: Some(7.5),
        telegraph: Telegraph::Flank,
        answered_telegraph: Telegraph::Flank,
        rudder: -35.0,
        depth: 182.0,
        ordered_depth: 200.0,
        crush_depth: Some(200.0),
        battery: Some(0.35),
        compressed_air: Some(90.0),
        co2: Some(0.55),
        noise: 0.9,
        night: true,
        tubes: tubes(4, 1, &[2], &[4]),
        log: log(&[
            ("SO", "Depth charges dropped"),
            ("CE", "Taking damage"),
            ("CE", "Bow torpedo room: taking water"),
            ("CE", "Depth set to 200 m"),
        ]),
        ..Default::default()
    }
}

struct Run {
    label: &'static str,
    ui: Ui,
    hud: Hud,
    commands: Vec<HudCommand>,
}

impl Run {
    fn draw(&mut self) {
        self.hud.draw(&mut self.ui, Viewport::new(W, H));
    }

    fn shot(&mut self, model: &HudModel, state: &str) {
        self.hud.update(&self.ui, model.clone());
        let list = self.hud.draw(&mut self.ui, Viewport::new(W, H));
        let img = raster::rasterize(&list, &self.ui.textures, W, H, [40, 60, 72, 255]);
        let dir = data::repo_root().join("tools/local/ui-hud");
        std::fs::create_dir_all(&dir).expect("output folder");
        let path = dir.join(format!(
            "{}-{state}-{}.png",
            self.label,
            format!("{:?}", model.station).to_ascii_lowercase()
        ));
        crate::common::save_image(&path, &img).expect("screenshot");
        if let Some(v) = self.hud.view_area(&self.ui) {
            println!(
                "[{}] {state} {:?}: view {:.0},{:.0} {:.0}x{:.0}{}",
                self.label,
                model.station,
                v.rect.x,
                v.rect.y,
                v.rect.w,
                v.rect.h,
                if v.circular { " circle" } else { "" }
            );
        }
    }

    fn input(&mut self, i: Input) {
        self.hud.handle(&self.ui, &i);
        self.commands.extend(self.hud.take_commands());
    }

    fn click_at(&mut self, x: f32, y: f32) {
        self.input(Input::PointerMoved { x, y });
        self.input(Input::PointerDown { x, y });
        self.input(Input::PointerUp { x, y });
    }

    fn click_named(&mut self, name: &str) -> bool {
        self.draw();
        let Some(id) = self.hud.item_named(&self.ui, name) else {
            return false;
        };
        // Hover first (twice: a slide-out panel opens at its on-screen sliver, then the
        // item moves to its open place).
        for _ in 0..2 {
            let Some(r) = self.hud.item_rect(&self.ui, id) else {
                return false;
            };
            let x = (r.x + r.w * 0.5).clamp(1.0, W as f32 - 1.0);
            let y = (r.y + r.h * 0.5).clamp(1.0, H as f32 - 1.0);
            self.input(Input::PointerMoved { x, y });
            self.draw();
        }
        let Some(r) = self.hud.item_rect(&self.ui, id) else {
            return false;
        };
        self.click_at(r.x + r.w * 0.5, r.y + r.h * 0.5);
        self.draw();
        true
    }

    /// The screen point at `angle` (degrees clockwise from up) on a needle's dial.
    fn dial_point(&self, needle: opensh_formats::menu::ItemId, angle: f32) -> (f32, f32) {
        let r = self.hud.item_rect(&self.ui, needle).expect("needle drawn");
        let (cx, cy) = (r.x + r.w * 0.5, r.y + r.h * 0.5);
        let rad = r.w.max(r.h) * 0.35;
        let a = angle.to_radians();
        (cx + a.sin() * rad, cy - a.cos() * rad)
    }

    fn take(&mut self) -> Vec<HudCommand> {
        std::mem::take(&mut self.commands)
    }
}

/// Runs `f` once per configured data set with that set's interface, the sets in parallel.
fn par_runs(f: impl Fn(Run) + Sync) {
    data::par_data_sets(|label, vfs| {
        let ui = Ui::load(vfs, "en", CanvasPolicy::Auto).expect("layout");
        let hud = Hud::new(&ui);
        f(Run {
            label,
            ui,
            hud,
            commands: Vec::new(),
        });
    });
}

/// The attack buttons have no `ToolTipBox`: their tooltip shows beside the pointer after
/// the pointer has rested on them, not at once, and is gone after the tooltip's time.
#[test]
#[ignore]
fn real_ui_hud_tdc_buttons_show_pointer_tooltips() {
    // The tooltip: the `Tool tip` group's box picture (`Ui::tooltip_boxes`).
    let tip_boxes = |ui: &mut Ui, list: &opensh_ui::draw::DrawList| ui.tooltip_boxes(list).len();
    par_runs(|mut run| {
        // The fire button: in the weapons officer's row (OAE) or in his torpedo attack
        // orders (stock, GWX).
        let fire = opensh_formats::menu::ItemId(0x3F13_0004);
        run.hud.select_officer(Some(Officer::Weapons));
        run.hud.update(&run.ui, attack());
        run.draw();
        if run.hud.item_rect(&run.ui, fire).is_none() {
            assert!(
                run.click_named("&>WP Torpedo attack"),
                "[{}] attack orders",
                run.label
            );
            run.hud.update(&run.ui, attack());
            run.draw();
        }
        run.input(Input::Tick(8.0)); // a tooltip of the clicks ends first
        let r = run.hud.item_rect(&run.ui, fire).expect("fire button drawn");
        let (x, y) = (r.x + r.w * 0.5, r.y + r.h * 0.5);
        run.input(Input::PointerMoved { x, y });
        let list = run.hud.draw(&mut run.ui, Viewport::new(W, H));
        assert_eq!(
            tip_boxes(&mut run.ui, &list),
            0,
            "[{}] no tooltip at once",
            run.label
        );
        // Half way through the fade in (0.5 s wait, 0.2 s fade): the box at half strength.
        run.input(Input::Tick(0.6));
        let list = run.hud.draw(&mut run.ui, Viewport::new(W, H));
        let fill = run.ui.tooltip_boxes(&list).first().map(|b| b.1[3]);
        // The box's colour in all three sets: `Tip box` `Color=0xC8C8C8C8`.
        let half = f32::from(0xC8u8) * 0.5;
        assert!(
            fill.is_some_and(|a| (f32::from(a) - half).abs() <= 2.0),
            "[{}] fading in: {fill:?}",
            run.label
        );
        run.input(Input::Tick(0.4));
        let list = run.hud.draw(&mut run.ui, Viewport::new(W, H));
        assert_eq!(
            tip_boxes(&mut run.ui, &list),
            1,
            "[{}] tooltip after a second",
            run.label
        );
        run.input(Input::Tick(7.0));
        let list = run.hud.draw(&mut run.ui, Viewport::new(W, H));
        assert_eq!(
            tip_boxes(&mut run.ui, &list),
            0,
            "[{}] tooltip gone after 8 s",
            run.label
        );
    });
}

/// The crew of a small boat in seven compartments (as observed on the crew screen).
fn crew() -> CrewModel {
    let c = |name: &str, efficiency: f32, crew: &[usize]| CompartmentModel {
        name: name.into(),
        efficiency,
        crew: crew.to_vec(),
        ..CompartmentModel::default()
    };
    CrewModel {
        date: "September 1, 1939".into(),
        boat: "U-2 TypeIIA".into(),
        hull_integrity: 1.0,
        boat_type: 0,
        tower: None,
        guns: Vec::new(),
        labels: Vec::new(),
        compartments: vec![
            c("electric engines", 0.4, &[1, 1, 2]),
            c("diesel engines", 0.05, &[1, 1, 1, 2]),
            c("stern quarters", 0.0, &[]),
            c("command room", 1.0, &[3, 3, 3, 0, 0, 0]),
            c("sonar radio", 0.5, &[4, 5]),
            c("bow quarters", 0.1, &[0, 0, 0, 0, 0, 0, 0, 0]),
            c("bow torpedo", 0.15, &[6, 6, 6, 0]),
        ],
    }
}

/// The 2D pages: captain's log, radio messages, crew, the recognition manual with a page
/// from the data, the notepad's range sheet, the stations column and the map tool strip
/// slid out.
#[test]
#[ignore]
fn real_ui_hud_pages() {
    par_runs(|mut run| {
        let book = opensh_ui::recognition::load_book(&run.ui.vfs, "en");
        println!("[{}] recognition manual: {} pages", run.label, book.len());
        assert!(book.len() > 20, "[{}] book", run.label);
        let mut m = cruising();
        m.captains_log = (1..=30)
            .map(|d| format!("September {d}, 1939, 08:00|Patrolling grid AN47. Nothing sighted."))
            .collect();
        m.radio_messages = vec![
            LogLine {
                time: (8, 15),
                role: "BdU".into(),
                text: "Proceed to grid AN47.|Report contacts.".into(),
                ..LogLine::default()
            },
            LogLine {
                time: (13, 2),
                role: String::new(),
                text: "Weather report: wind 4, visibility good.".into(),
                category: opensh_ui::hud::model::RadioCategory::Sent,
            },
        ]
        .into();
        m.log.push(LogLine {
            time: (13, 45),
            role: String::new(),
            text: "A line without a role".into(),
            ..LogLine::default()
        });
        m.crew = Some(crew());
        for s in [Station::CaptainsLog, Station::RadioMessages, Station::Crew] {
            m.station = s;
            run.shot(&m, "pages");
        }
        // Recognition manual open at a page from the data, notepad range sheet.
        let mut a = attack();
        a.recognition_manual = true;
        a.recognition = Some(RecognitionModel {
            entry: book[book.len() / 2].entry.clone(),
            selected: true,
        });
        a.stadimeter = Some(StadimeterModel {
            mast: book[book.len() / 2].entry.mast,
            angle: Some(2.5),
            range: Some(1450.0),
            measuring: false,
        });
        run.hud.update(&run.ui, a.clone());
        run.click_named("Range");
        run.shot(&a, "manual-sheet");
        assert!(run.click_named("Next unit"), "[{}] next unit", run.label);
        assert!(
            run.hud
                .take_page_commands()
                .contains(&PageCommand::RecognitionPage(1)),
            "[{}] next unit command",
            run.label
        );
        // The stations column and the map tools slid out (hovered).
        let mut n = cruising();
        n.station = Station::NavigationMap;
        run.hud.update(&run.ui, n.clone());
        run.draw();
        if let Some(v) = run.hud.map_view(&run.ui) {
            println!(
                "[{}] map chart {:.0},{:.0} {:.0}x{:.0}; tools {:?}",
                run.label,
                v.chart.x,
                v.chart.y,
                v.chart.w,
                v.chart.h,
                v.tools
                    .iter()
                    .map(|t| (t.0.as_str(), t.1.map(|r| (r.x as i32, r.y as i32))))
                    .collect::<Vec<_>>()
            );
        }
        let hover = |run: &mut Run, x: f32, y: f32| {
            run.input(Input::PointerMoved { x, y });
            run.draw();
        };
        hover(&mut run, 3.0, H as f32 * 0.2);
        run.shot(&n, "slid-column");
        if let Some(t) = run
            .hud
            .map_view(&run.ui)
            .and_then(|v| v.tools.first().and_then(|t| t.1))
        {
            hover(&mut run, t.x + t.w * 0.5, 2.0);
            hover(&mut run, t.x + t.w * 0.5, t.y.max(0.0) + 2.0);
            run.shot(&n, "slid-tools");
        }
        let open = run
            .hud
            .slides()
            .list
            .iter()
            .filter(|s| s.open > 0.5)
            .count();
        println!(
            "[{}] {} slide-out panels, {open} open",
            run.label,
            run.hud.slides().list.len()
        );
    });
}

/// Every station in the three states; the optics report their view opening.
#[test]
#[ignore]
fn real_ui_hud_screens() {
    par_runs(|mut run| {
        let t = std::time::Instant::now();
        let mut shots = 0;
        // Surfaced: command room with the chief engineer's menu, bridge, maps, crew.
        let mut m = cruising();
        run.hud.update(&run.ui, m.clone());
        run.hud.select_officer(Some(Officer::ChiefEngineer));
        for s in [
            Station::CommandRoom,
            Station::NavigationMap,
            Station::Uzo,
            Station::Binoculars,
            Station::Crew,
            Station::MissionOrders,
        ] {
            m.station = s;
            run.shot(&m, "cruise");
            shots += 1;
        }
        // Periscope attack: periscopes, recognition manual, attack map with the TDC.
        let mut m = attack();
        run.hud.select_officer(Some(Officer::Weapons));
        for s in [
            Station::AttackPeriscope,
            Station::ObsPeriscope,
            Station::AttackMap,
        ] {
            m.station = s;
            run.shot(&m, "attack");
            shots += 1;
        }
        m.station = Station::AttackPeriscope;
        m.recognition_manual = true;
        m.periscope_raised = false;
        run.shot(&m, "attack-manual");
        shots += 1;
        let view = run.hud.view_area(&run.ui).expect("periscope opening");
        assert!(view.circular, "[{}] periscope circle", run.label);
        assert!(
            view.rect.w > 500.0 && (view.rect.w - view.rect.h).abs() < view.rect.w * 0.05,
            "[{}] periscope opening {view:?}",
            run.label
        );
        // Deep: alternative instruments (speed, rudder, coarse depth), gauges pop-up.
        let m = deep();
        run.hud.update(&run.ui, m.clone());
        run.draw();
        for toggle in [
            "Toggle Throttle Speed",
            "Toggle Rudder Heading",
            "Toggle Ruder Heading",
            "Toggle Depth25 Depth250",
        ] {
            run.click_named(toggle);
        }
        run.hud.select_officer(Some(Officer::ChiefEngineer));
        run.hud.update(&run.ui, m.clone());
        // The gauges pop-up (stock and OAE; GWX moves the gauges out of the officer menu).
        if !run.click_named("&>CE Report dials") {
            println!("[{}] no report-dials category", run.label);
        }
        run.shot(&m, "deep");
        shots += 1;
        let mut m2 = m.clone();
        m2.station = Station::AttackMap;
        run.shot(&m2, "deep");
        shots += 1;
        println!("[{}] {shots} screenshots, {:?}", run.label, t.elapsed());
    });
}

/// Clicks and drags: telegraph notch, depth dial drag, station and officer menus, time
/// compression.
#[test]
#[ignore]
fn real_ui_hud_interaction() {
    par_runs(|mut run| {
        let label = run.label;
        let m = cruising();
        run.hud.update(&run.ui, m.clone());
        run.draw();

        // Telegraph: press on the throttle dial at the angle of a notch.
        let throttle = run.hud.dial_needles(&run.ui, DialKind::Throttle);
        let needle = *throttle.first().expect("throttle needle drawn");
        let def = run.hud.dial_def(needle).unwrap().clone();
        // Every astern sector (four red ones) and an ahead one.
        for t in [
            Telegraph::EmergencyAstern,
            Telegraph::FullAstern,
            Telegraph::HalfAstern,
            Telegraph::SlowAstern,
            Telegraph::Full,
        ] {
            let a = def.angle(opensh_ui::hud::telegraph_value(t));
            let (x, y) = run.dial_point(needle, a);
            run.click_at(x, y);
            let got = run.take();
            assert!(
                got.contains(&HudCommand::Telegraph(t)),
                "[{label}] telegraph notch {t:?}: {got:?}"
            );
        }

        // Depth: drag the fine depth dial from 5 m to 20 m.
        let depth = run.hud.dial_needles(&run.ui, DialKind::Depth);
        let needle = *depth.first().expect("depth needle drawn");
        let def = run.hud.dial_def(needle).unwrap().clone();
        let (x0, y0) = run.dial_point(needle, def.angle(5.0));
        let (x1, y1) = run.dial_point(needle, def.angle(20.0));
        run.input(Input::PointerMoved { x: x0, y: y0 });
        run.input(Input::PointerDown { x: x0, y: y0 });
        // A command dial without `CmdOnDrag` orders at the press and again on release.
        let got = run.take();
        assert!(
            matches!(got[..], [HudCommand::Depth(d)] if (d - 5.0).abs() < 1.0),
            "[{label}] the press orders the depth under the pointer: {got:?}"
        );
        run.input(Input::PointerMoved {
            x: (x0 + x1) * 0.5,
            y: (y0 + y1) * 0.5,
        });
        run.input(Input::PointerMoved { x: x1, y: y1 });
        assert!(
            run.take().is_empty(),
            "[{label}] no depth order while dragging"
        );
        run.input(Input::PointerUp { x: x1, y: y1 });
        let got = run.take();
        let ok = got
            .iter()
            .any(|c| matches!(c, HudCommand::Depth(d) if (d - 20.0).abs() < 1.0));
        assert!(ok, "[{label}] depth drag: {got:?}");

        // Course: a click on the compass card ahead of the bow orders the heading.
        let compass = run.hud.dial_needles(&run.ui, DialKind::Compass);
        if let Some(&needle) = compass.first() {
            let (x, y) = run.dial_point(needle, 30.0);
            run.click_at(x, y);
            let got = run.take();
            let ok = got.iter().any(
                |c| matches!(c, HudCommand::Course(c) if (c - (m.heading + 30.0)).abs() < 2.0),
            );
            assert!(ok, "[{label}] course: {got:?}");
        }

        // Stations column.
        assert!(run.click_named("&Navigation map"), "[{label}] station");
        assert!(
            run.take()
                .contains(&HudCommand::Station(Station::NavigationMap)),
            "[{label}] station command"
        );

        // Officer → category → order.
        assert!(run.click_named("&>Helmsman orders"), "[{label}] officer");
        assert_eq!(run.hud.officer(), Some(Officer::ChiefEngineer));
        assert!(
            run.click_named("&>CE Emergency orders") || run.click_named("&>CE Emergency Maneuvers"),
            "[{label}] category"
        );
        assert!(run.hud.popup().is_some(), "[{label}] order row open");
        assert!(run.click_named("&Crash dive"), "[{label}] crash dive");
        assert!(
            run.take().contains(&HudCommand::CrashDive),
            "[{label}] crash dive command"
        );
        assert!(run.hud.popup().is_none(), "[{label}] row closed");

        // Time compression and pause.
        assert!(run.click_named("Plus"), "[{label}] plus");
        assert!(run.click_named("Pause"), "[{label}] pause");
        assert_eq!(
            run.take(),
            vec![HudCommand::TimeCompression(1), HudCommand::TogglePause],
            "[{label}] time"
        );

        // Fire and tube selection on the periscope (the mods' extra panels are slid out
        // by default, so the buttons are free on all three sets).
        let mut a = attack();
        a.station = Station::AttackPeriscope;
        run.hud.update(&run.ui, a);
        assert!(run.click_named("Torp launch"), "[{label}] fire button");
        assert!(run.click_named("Tube III"), "[{label}] tube lamp");
        assert_eq!(
            run.take(),
            vec![HudCommand::Fire, HudCommand::SelectTube(2)],
            "[{label}] periscope"
        );
        println!("[{label}] interaction ok");
    });
}

/// The TDC page's FaT/LuT button swaps in the pattern dials, and a click on the straight
/// run dial orders a straight run (all three sets; screenshot `attack-pattern`).
#[test]
#[ignore]
fn real_ui_hud_tdc_pattern_dials() {
    use opensh_ui::hud::{AttackCommand, AttackModel, PatternModel};
    par_runs(|mut run| {
        let label = run.label;
        let mut a = attack();
        a.station = Station::AttackMap;
        a.selected_tube = 0;
        a.attack = Some(AttackModel {
            pattern_tubes: vec![true, false, false, false, false],
            pattern: PatternModel {
                straight_run: None,
                auto_run: 1500.0,
                second_gyro: 0.0,
                leg: 800.0,
                angle: 90.0,
            },
            solution_valid: Some(true),
        });
        run.hud.update(&run.ui, a.clone());
        run.draw();
        if !run.click_named("Fat/Lut I") {
            println!("[{label}] no FaT/LuT button on the TDC page");
            return;
        }
        let got = run.take();
        assert!(
            got.is_empty(),
            "[{label}] the selected tube's button: {got:?}"
        );
        run.shot(&a, "attack-pattern");
        let needles = run.hud.dial_needles(&run.ui, DialKind::StraightRun);
        let needle = *needles.first().expect("straight run dial drawn");
        let def = run.hud.dial_def(needle).unwrap().clone();
        // Drag from the needle (the auto run, 1500 m) to 3000 m: absolute and relative
        // dials (GWX's is `RelativeDrag`) both end there.
        let (x0, y0) = run.dial_point(needle, def.angle(1500.0));
        let (x1, y1) = run.dial_point(needle, def.angle(3000.0));
        run.input(Input::PointerMoved { x: x0, y: y0 });
        run.input(Input::PointerDown { x: x0, y: y0 });
        run.input(Input::PointerMoved {
            x: (x0 + x1) * 0.5,
            y: (y0 + y1) * 0.5,
        });
        run.input(Input::PointerMoved { x: x1, y: y1 });
        run.input(Input::PointerUp { x: x1, y: y1 });
        let got = run.hud.take_attack_commands();
        assert!(
            got.iter()
                .rev()
                .take(1)
                .any(|c| matches!(c, AttackCommand::StraightRun(m) if (m - 3000.0).abs() < 200.0)),
            "[{label}] straight run: {got:?}"
        );
        // Pressed again: the torpedo dials are back.
        assert!(run.click_named("Fat/Lut I"));
        assert!(
            run.hud
                .dial_needles(&run.ui, DialKind::StraightRun)
                .is_empty()
        );
        println!("[{label}] pattern dials ok");
    });
}

/// The TDC's salvo switch: a press throws it to salvo, the salvo knob then replaces the
/// single-tube knob, and the knob picks a salvo preset (all three sets).
#[test]
#[ignore]
fn real_ui_hud_tdc_salvo_switch() {
    use opensh_ui::hud::TdcSetting;
    par_runs(|mut run| {
        let label = run.label;
        let mut a = attack();
        a.station = Station::AttackMap;
        run.hud.update(&run.ui, a.clone());
        run.draw();
        let switches = run.hud.dial_needles(&run.ui, DialKind::SalvoMode);
        let Some(&switch) = switches.first() else {
            println!("[{label}] no salvo switch on the TDC page");
            return;
        };
        assert!(
            !run.hud.dial_needles(&run.ui, DialKind::Tube).is_empty()
                && run
                    .hud
                    .dial_needles(&run.ui, DialKind::SalvoTube)
                    .is_empty(),
            "[{label}] single mode shows the single-tube knob"
        );
        // A press on the lever itself (at its single-shot position) throws it over.
        let switch_def = run.hud.dial_def(switch).unwrap().clone();
        let (x, y) = run.dial_point(switch, switch_def.angle(0.0));
        run.click_at(x, y);
        let got = run.take();
        assert_eq!(
            got,
            [HudCommand::Tdc(TdcSetting::Salvo(true))],
            "[{label}] salvo switch"
        );
        run.shot(&a, "tdc-single");
        if let Some(t) = a.tdc.as_mut() {
            t.salvo = true;
            t.salvo_tubes = 0b1111;
            t.salvo_preset = Some(1);
            t.salvo_labels = [
                "I, III, II, IV",
                "I, II, IV",
                "I, III, IV",
                "I, IV",
                "II, III",
            ]
            .map(String::from)
            .to_vec();
        }
        run.shot(&a, "tdc-salvo");
        run.draw();
        let knobs = run.hud.dial_needles(&run.ui, DialKind::SalvoTube);
        let knob = *knobs.first().expect("salvo knob shown in salvo mode");
        assert!(
            run.hud.dial_needles(&run.ui, DialKind::Tube).is_empty(),
            "[{label}] single-tube knob hidden in salvo mode"
        );
        let def = run.hud.dial_def(knob).unwrap().clone();
        let (x, y) = run.dial_point(knob, def.angle(3.0));
        run.click_at(x, y);
        let got = run.take();
        assert!(
            got.contains(&HudCommand::Tdc(TdcSetting::SalvoPreset(3))),
            "[{label}] salvo knob: {got:?}"
        );
        // Pressed again: back to single shots.
        let (x, y) = run.dial_point(switch, switch_def.angle(1.0));
        run.click_at(x, y);
        assert_eq!(
            run.take(),
            [HudCommand::Tdc(TdcSetting::Salvo(false))],
            "[{label}] back to single"
        );
        println!("[{label}] salvo switch ok");
    });
}

/// The packs' optics pages have one tube knob for both modes: on single shots it shows the
/// single face, stands at the selected tube and selects one; on salvo it is the preset
/// knob with the layout's face. OAE has a `Single` picture for it, GWX the attack map's blank
/// ring with numerals.
#[test]
#[ignore]
fn real_ui_hud_optics_tube_knob_follows_the_mode() {
    use opensh_ui::hud::TdcSetting;
    par_runs(|mut run| {
        let label = run.label;
        let mut knobs = 0;
        for station in [
            Station::AttackPeriscope,
            Station::ObsPeriscope,
            Station::Uzo,
        ] {
            let mut a = attack();
            a.station = station;
            a.selected_tube = 2;
            if let Some(t) = a.tdc.as_mut() {
                t.salvo = false;
            }
            run.hud.update(&run.ui, a.clone());
            run.draw();
            assert!(
                run.hud
                    .dial_needles(&run.ui, DialKind::SalvoTube)
                    .is_empty(),
                "[{label}] {station:?}: a salvo knob on single shots"
            );
            let Some(&knob) = run.hud.dial_needles(&run.ui, DialKind::Tube).first() else {
                continue;
            };
            knobs += 1;
            run.shot(&a, &format!("optic-single-{station:?}"));
            let def = run.hud.dial_def(knob).unwrap().clone();
            // Which of the two faces the page draws: (single, salvo).
            let faces = |run: &mut Run| {
                let list = run.hud.draw(&mut run.ui, Viewport::new(W, H));
                let drawn = |name: &str| {
                    list.cmds.iter().any(|c| match c {
                        opensh_ui::draw::DrawCmd::Image { texture, .. } => run
                            .ui
                            .textures
                            .get(*texture)
                            .is_some_and(|t| t.path.to_ascii_lowercase().ends_with(name)),
                        _ => false,
                    })
                };
                (drawn("/single.tga"), drawn("/salvo.tga"))
            };
            if label == "oae" {
                assert_eq!(faces(&mut run), (true, false), "[{label}] {station:?}");
            }
            let (x, y) = run.dial_point(knob, def.angle(4.0));
            run.click_at(x, y);
            let got = run.take();
            assert!(
                got.contains(&HudCommand::Tdc(TdcSetting::Tube(3))),
                "[{label}] {station:?}: {got:?}"
            );
            if let Some(t) = a.tdc.as_mut() {
                t.salvo = true;
                t.salvo_preset = Some(1);
            }
            run.shot(&a, &format!("optic-salvo-{station:?}"));
            if label == "oae" {
                assert_eq!(faces(&mut run), (false, true), "[{label}] {station:?}");
            }
            assert_eq!(
                run.hud.dial_needles(&run.ui, DialKind::SalvoTube),
                [knob],
                "[{label}] {station:?}"
            );
        }
        println!("[{label}] {knobs} optics tube knobs");
        // The packs' attack and observation periscopes and their UZO.
        assert_eq!(knobs, if label == "stock" { 0 } else { 3 }, "[{label}]");
    });
}

/// The TDC's input switch (manual p. 19): on auto the target-data dials follow the
/// optics and a press on them does nothing; the switch (the stock `Autoupdate` check box,
/// the packs' type 56 dial) throws it to manual, and the dials then set the TDC (all sets).
#[test]
#[ignore]
fn real_ui_hud_tdc_input_switch_manual_mode() {
    use opensh_ui::hud::TdcSetting;
    /// Hovers an item until its slide-out panel is open; its screen rectangle then.
    fn reveal(run: &mut Run, id: opensh_formats::menu::ItemId) -> Rect {
        for _ in 0..2 {
            let r = run.hud.item_rect(&run.ui, id).expect("item drawn");
            run.input(Input::PointerMoved {
                x: (r.x + r.w * 0.5).clamp(1.0, W as f32 - 2.0),
                y: (r.y + r.h * 0.5).clamp(1.0, H as f32 - 2.0),
            });
            run.hud.tick(10.0);
            run.draw();
        }
        run.hud.item_rect(&run.ui, id).expect("item drawn")
    }
    fn press_range(run: &mut Run) -> Vec<HudCommand> {
        let range = *run
            .hud
            .dial_needles(&run.ui, DialKind::Range)
            .first()
            .unwrap_or_else(|| panic!("[{}] range dial on the TDC page", run.label));
        reveal(run, range);
        let def = run.hud.dial_def(range).unwrap().clone();
        let (x, y) = run.dial_point(range, def.angle(3000.0));
        run.click_at(x, y);
        run.take()
    }
    par_runs(|mut run| {
        let label = run.label;
        let mut a = attack();
        a.station = Station::AttackMap;
        if let Some(t) = a.tdc.as_mut() {
            t.auto_update = true;
        }
        run.hud.update(&run.ui, a.clone());
        run.draw();
        let got = press_range(&mut run);
        assert!(
            !got.iter()
                .any(|c| matches!(c, HudCommand::Tdc(TdcSetting::Range(_)))),
            "[{label}] auto: the range dial is not turned: {got:?}"
        );
        run.shot(&a, "tdc-input-auto");
        // The switch, as the set draws it: the packs' dial (a press on its face; the
        // needle is the strip of positions), else the stock check box.
        let dials = run.hud.dial_needles(&run.ui, DialKind::InputSwitch);
        if let Some(&switch) = dials.first() {
            let face = run.hud.dial_def(switch).unwrap().dial;
            let r = reveal(&mut run, face);
            run.click_at(r.x + r.w * 0.5, r.y + r.h * 0.5);
        } else {
            assert!(run.click_named("Autoupdate"), "[{label}] input switch");
        }
        let got = run.take();
        assert!(
            got.contains(&HudCommand::Tdc(TdcSetting::AutoUpdate(false))),
            "[{label}] switch to manual: {got:?}"
        );
        if let Some(t) = a.tdc.as_mut() {
            t.auto_update = false;
        }
        run.hud.update(&run.ui, a.clone());
        run.draw();
        let got = press_range(&mut run);
        assert!(
            got.iter()
                .any(|c| matches!(c, HudCommand::Tdc(TdcSetting::Range(_)))),
            "[{label}] manual: the range dial sets the TDC: {got:?}"
        );
        run.shot(&a, "tdc-input-manual");
        println!("[{label}] input switch ok ({} switch dials)", dials.len());
    });
}

/// The attack map's target symbol (`Target`, `maptarget.tga`): hidden without target data;
/// with it, centred on the TDC's target at the layout's size and turned to its course
/// (all sets).
#[test]
#[ignore]
fn real_ui_hud_attack_map_target_symbol() {
    par_runs(|mut run| {
        let label = run.label;
        let mut a = attack();
        a.station = Station::AttackMap;
        run.hud.update(&run.ui, a.clone());
        run.draw();
        // By its id: the packs' HUD page has another item of that name.
        let id = opensh_formats::menu::ItemId(0x3200_0003);
        let Some(node) = run.ui.tree.node(id) else {
            println!("[{label}] no target symbol on the attack map");
            return;
        };
        assert_eq!(
            run.ui.tree.layout.items[node].name.as_deref(),
            Some("Target")
        );
        assert!(run.hud.item_rect(&run.ui, id).is_none(), "[{label}] hidden");
        let (x, y) = (W as f32 * 0.55, H as f32 * 0.4);
        a.attack_target = Some(opensh_ui::hud::AttackTarget { x, y, course: 60.0 });
        run.hud.update(&run.ui, a.clone());
        run.draw();
        let r = run.hud.item_rect(&run.ui, id).expect("target symbol drawn");
        assert!(
            (r.x + r.w * 0.5 - x).abs() < 2.0 && (r.y + r.h * 0.5 - y).abs() < 2.0,
            "[{label}] centred on the target: {r:?}"
        );
        assert!(
            r.w > 100.0 && (r.w - r.h).abs() < 1.0,
            "[{label}] size {r:?}"
        );
        run.shot(&a, "target-symbol");
        println!("[{label}] target symbol at {r:?}");
    });
}

/// Close-ups of the quick-control dials at 4096x3072 (for checking needle angles against
/// the dial faces): one per telegraph step and one per instrument pair.
#[test]
#[ignore]
fn real_ui_hud_dial_closeups() {
    let (w, h) = (4096u32, 3072u32);
    par_runs(|mut run| {
        let dir = data::repo_root().join("tools/local/ui-hud/closeups");
        std::fs::create_dir_all(&dir).expect("output folder");
        let mut m = cruising();
        m.rudder = -20.0;
        for t in [
            Telegraph::EmergencyAstern,
            Telegraph::FullAstern,
            Telegraph::Stop,
            Telegraph::Slow,
            Telegraph::Flank,
        ] {
            m.telegraph = t;
            run.hud.update(&run.ui, m.clone());
            let list = run.hud.draw(&mut run.ui, Viewport::new(w, h));
            let img = raster::rasterize(&list, &run.ui.textures, w, h, [40, 60, 72, 255]);
            // The quick controls: the bottom right quarter-strip.
            let (x0, y0) = (w * 64 / 100, h * 80 / 100);
            let crop = crop(&img, x0, y0, w - x0, h - y0);
            let path = dir.join(format!("{}-dials-{t:?}.png", run.label).to_ascii_lowercase());
            crate::common::save_image(&path, &crop).expect("close-up");
        }
        // The alternative instruments and the gauges pop-up, deep.
        let m = deep();
        run.hud.update(&run.ui, m.clone());
        for toggle in [
            "Toggle Throttle Speed",
            "Toggle Rudder Heading",
            "Toggle Ruder Heading",
            "Toggle Depth25 Depth250",
        ] {
            run.click_named(toggle);
        }
        run.hud.select_officer(Some(Officer::ChiefEngineer));
        run.hud.update(&run.ui, m);
        run.click_named("&>CE Report dials");
        let list = run.hud.draw(&mut run.ui, Viewport::new(w, h));
        let img = raster::rasterize(&list, &run.ui.textures, w, h, [40, 60, 72, 255]);
        let (x0, y0) = (w * 64 / 100, h * 80 / 100);
        let path = dir.join(format!("{}-dials-alternative.png", run.label));
        crate::common::save_image(&path, &crop(&img, x0, y0, w - x0, h - y0)).expect("close-up");
        let (x0, y0) = (w * 20 / 100, h * 50 / 100);
        let path = dir.join(format!("{}-gauges.png", run.label));
        crate::common::save_image(&path, &crop(&img, x0, y0, w * 60 / 100, h * 50 / 100))
            .expect("close-up");
    });
}

/// Every dial `Type` a set's `cfg/Dials.cfg` uses maps to a kind the HUD model drives;
/// only the dropped types ([`DialKind::DROPPED`]: OAE's unused type-43 knob) stay
/// undriven. Each record left unbound is printed.
#[test]
#[ignore]
fn real_ui_hud_every_dial_type_is_driven() {
    data::par_data_sets(|label, vfs| {
        let defs = opensh_ui::dials::load(&vfs);
        assert!(!defs.is_empty(), "{label}: no dial definitions");
        let mut types: Vec<i64> = defs.iter().map(|d| d.kind).collect();
        types.sort_unstable();
        types.dedup();
        for d in defs
            .iter()
            .filter(|d| DialKind::of(d.kind) == DialKind::Other)
        {
            println!("[{label}] unbound dial {:?} type {}", d.name, d.kind);
        }
        let undriven: Vec<i64> = types
            .iter()
            .copied()
            .filter(|&t| DialKind::of(t) == DialKind::Other && !DialKind::DROPPED.contains(&t))
            .collect();
        println!("[{label}] dial types {types:?}");
        assert!(
            undriven.is_empty(),
            "{label}: undriven dial types {undriven:?}"
        );
    });
}

fn crop(
    img: &opensh_render::RgbaImage,
    x: u32,
    y: u32,
    w: u32,
    h: u32,
) -> opensh_render::RgbaImage {
    let mut pixels = Vec::with_capacity((w * h * 4) as usize);
    for row in y..y + h {
        let start = ((row * img.width + x) * 4) as usize;
        pixels.extend_from_slice(&img.pixels[start..start + (w * 4) as usize]);
    }
    opensh_render::RgbaImage {
        width: w,
        height: h,
        pixels,
    }
}

/// The contact dialog as the data draws it (all three sets): the dark panel over the whole
/// `Message box`, the title in opaque white, the three answer lines and the tick box in
/// their opaque state colours (grey, white under the pointer), and a click answering.
#[test]
#[ignore]
fn real_ui_hud_spotting_dialog() {
    use opensh_ui::draw::DrawCmd;
    use opensh_ui::hud::{SpottedKind, SpottingAnswer, SpottingChoice};

    let inside = |r: Rect, o: Rect| {
        r.x >= o.x - 1.0
            && r.y >= o.y - 1.0
            && r.x + r.w <= o.x + o.w + 1.0
            && r.y + r.h <= o.y + o.h + 1.0
    };
    // Tints of the small visible (glyph) images drawn inside `r` (the title's scroll-text
    // frame is drawn fully transparent).
    let glyphs = |list: &opensh_ui::draw::DrawList, r: Rect| -> Vec<[u8; 4]> {
        list.cmds
            .iter()
            .filter_map(|c| match c {
                DrawCmd::Image { dst, tint, .. }
                    if tint[3] > 0
                        && dst.w < r.w * 0.5
                        && dst.h <= r.h + 1.0
                        && inside(*dst, r) =>
                {
                    Some(*tint)
                }
                _ => None,
            })
            .collect()
    };
    par_runs(|mut run| {
        let label = run.label;
        let mut m = cruising();
        m.station = Station::AttackPeriscope;
        run.hud.update(&run.ui, m);
        run.hud.show_spotting(&run.ui, SpottedKind::Merchant);
        let list = run.hud.draw(&mut run.ui, Viewport::new(W, H));
        let rect = |run: &Run, name: &str| {
            let id = run.hud.item_named(&run.ui, name).expect(name);
            run.hud.item_rect(&run.ui, id).expect("placed")
        };
        let bx = rect(&run, "Message box");
        let middle = (bx.x + bx.w * 0.5, bx.y + bx.h * 0.5);
        assert!(
            (middle.0 - W as f32 * 0.5).abs() < 2.0 && (middle.1 - H as f32 * 0.5).abs() < 2.0,
            "[{label}] the box is centred: {bx:?}"
        );
        let panel = list.cmds.iter().any(|c| {
            matches!(c, DrawCmd::Image { dst, tint, .. }
                if (dst.w - bx.w).abs() < 1.0 && (dst.h - bx.h).abs() < 1.0
                    && (dst.x - bx.x).abs() < 1.0 && tint[3] == 255)
        });
        assert!(panel, "[{label}] panel over the whole box {bx:?}");
        let title = glyphs(&list, rect(&run, "Message"));
        assert!(!title.is_empty(), "[{label}] title drawn");
        assert!(
            title.iter().all(|t| *t == [255; 4]),
            "[{label}] title {title:?}"
        );
        for line in ["Engage", "Maintain orders", "Dive"] {
            let t = glyphs(&list, rect(&run, line));
            assert!(!t.is_empty(), "[{label}] {line} drawn");
            assert!(
                t.iter().all(|t| t[3] == 255 && t[0] >= 0xAA),
                "[{label}] {line} {t:?}"
            );
        }
        let check = glyphs(&list, rect(&run, "Always"));
        assert!(
            check.iter().any(|t| t[3] == 255),
            "[{label}] tick box label"
        );

        // Under the pointer the line turns white; a click answers.
        let e = rect(&run, "Engage");
        let (x, y) = (e.x + e.w * 0.5, e.y + e.h * 0.5);
        run.input(Input::PointerMoved { x, y });
        let list = run.hud.draw(&mut run.ui, Viewport::new(W, H));
        let hot = glyphs(&list, e);
        assert!(
            hot.iter().all(|t| *t == [255; 4]),
            "[{label}] hover {hot:?}"
        );
        run.input(Input::PointerDown { x, y });
        run.input(Input::PointerUp { x, y });
        assert_eq!(
            run.hud.take_spotting_answers(),
            vec![SpottingAnswer {
                kind: SpottedKind::Merchant,
                choice: SpottingChoice::Engage,
                set_default: false,
            }],
            "[{label}] answer"
        );
        println!("[{label}] contact dialog ok, box {bx:?}");
    });
}

/// The quick-control dials on the bridge and in the command room at 1280x720 and at a very
/// wide 2576x1040 (the observer's side-by-side screenshot with GWX, 2026-12-12): every dial
/// kind of the strip shows a lit face (GWX: the `Dials switch` picture under the needles),
/// the strip has no opaque black panel (GWX's `BarBkgrTransp` backings are transparent),
/// and the strip keeps its canvas proportions (GWX: the dials and the time box sit at the
/// centred canvas's offset, the chart tabs at the right edge). Stills in
/// `tools/local/game/gwx-hud/<set>-<station>-<w>x<h>.png`.
#[test]
#[ignore]
fn real_ui_hud_strip_dials_wide() {
    let bg = [40u8, 60, 72, 255];
    par_runs(|mut run| {
        let label = run.label;
        for (w, h) in [(1280u32, 720u32), (2576, 1040)] {
            for station in [Station::Bridge, Station::CommandRoom] {
                let mut m = cruising();
                m.station = station;
                run.hud.update(&run.ui, m.clone());
                let list = run.hud.draw(&mut run.ui, Viewport::new(w, h));
                let img = raster::rasterize(&list, &run.ui.textures, w, h, bg);
                let dir = data::repo_root().join("tools/local/game/gwx-hud");
                std::fs::create_dir_all(&dir).expect("output folder");
                let name = format!("{label}-{station:?}-{w}x{h}.png").to_ascii_lowercase();
                crate::common::save_image(&dir.join(name), &img).expect("still");
                let px = |x: f32, y: f32| -> [u8; 4] {
                    let (x, y) = (
                        (x as u32).min(img.width - 1),
                        (y as u32).min(img.height - 1),
                    );
                    let o = ((y * img.width + x) * 4) as usize;
                    [
                        img.pixels[o],
                        img.pixels[o + 1],
                        img.pixels[o + 2],
                        img.pixels[o + 3],
                    ]
                };
                let lum = |p: [u8; 4]| (p[0] as u32 + p[1] as u32 + p[2] as u32) / 3;
                let mut strip: Option<(f32, f32, f32, f32)> = None;
                // The dials along the row (centre x, the needle's half length).
                let mut faces: Vec<(f32, f32)> = Vec::new();
                let mut kinds = Vec::new();
                for kind in [
                    DialKind::Throttle,
                    DialKind::Rudder,
                    DialKind::Compass,
                    DialKind::Depth,
                ] {
                    for needle in run.hud.dial_needles(&run.ui, kind) {
                        let r = run.hud.item_rect(&run.ui, needle).expect("drawn");
                        if r.y < h as f32 * 0.5 || r.y + r.h * 0.5 > h as f32 {
                            continue; // pop-up gauges or slid-away panels, not the strip
                        }
                        let (cx, cy) = (r.x + r.w * 0.5, r.y + r.h * 0.5);
                        let rad = r.w.max(r.h) * 0.4;
                        let (mut lit, mut n) = (0, 0);
                        for i in 0..24 {
                            for k in 1..=4 {
                                let a = i as f32 * std::f32::consts::TAU / 24.0;
                                let d = rad * k as f32 / 4.0;
                                n += 1;
                                if lum(px(cx + a.sin() * d, cy - a.cos() * d)) > 70 {
                                    lit += 1;
                                }
                            }
                        }
                        let share = lit as f32 / n as f32;
                        println!(
                            "[{label}] {w}x{h} {station:?} {kind:?} at {cx:.0},{cy:.0}: lit {share:.2}"
                        );
                        assert!(
                            share > 0.4,
                            "[{label}] {w}x{h} {station:?} {kind:?} face dark ({share:.2})"
                        );
                        kinds.push(kind);
                        faces.push((cx, r.w.max(r.h) * 0.5));
                        let s = strip.get_or_insert((cx, cx, cy, rad));
                        s.0 = s.0.min(cx);
                        s.1 = s.1.max(cx);
                    }
                }
                let Some((x0, x1, y, _)) = strip else {
                    panic!("[{label}] {w}x{h} {station:?}: no strip dials");
                };
                // Opaque black behind the dials: the box round the strip's faces, outside
                // the faces (their hubs, needles and numerals are black of their own). The
                // largest needle spans its whole face (the compass ring), so its half is
                // the faces' radius.
                let face = faces.iter().map(|f| f.1).fold(0.0f32, f32::max);
                let (mut black, mut n) = (0, 0);
                let mut yy = y - face;
                while yy <= y + face {
                    let mut x = x0 - face;
                    while x <= x1 + face {
                        let on_face = faces.iter().any(|&(c, _)| (x - c).hypot(yy - y) < face);
                        if !on_face {
                            n += 1;
                            if lum(px(x, yy)) < 6 {
                                black += 1;
                            }
                        }
                        x += 1.0;
                    }
                    yy += 1.0;
                }
                let share = black as f32 / n.max(1) as f32;
                println!("[{label}] {w}x{h} {station:?}: black between dials {share:.2} of {n} px");
                assert!(
                    share < 0.15,
                    "[{label}] {w}x{h} {station:?}: opaque black behind the dials ({share:.2})"
                );
                if label == "gwx" {
                    // GWX shows all four (the rudder beside the compass, not instead).
                    for k in [
                        DialKind::Throttle,
                        DialKind::Rudder,
                        DialKind::Compass,
                        DialKind::Depth,
                    ] {
                        assert!(kinds.contains(&k), "[gwx] {w}x{h} {station:?}: no {k:?}");
                    }
                    // The visibility report shows one line (no fog without a weather value).
                    let none = run.hud.item_named(&run.ui, "Fog_None").expect("report");
                    let heavy = run.hud.item_named(&run.ui, "Fog_Heavy").expect("report");
                    assert!(
                        run.hud.item_rect(&run.ui, none).is_some(),
                        "[gwx] no fog shown"
                    );
                    assert!(
                        run.hud.item_rect(&run.ui, heavy).is_none(),
                        "[gwx] one line"
                    );
                }
                if label == "gwx" && w == 2576 {
                    // Centred canvas: telegraph to depth gauge keep their canvas spacing
                    // (canvas 951 → 1583 at scale 1040/1080) and the strip is centred.
                    let s = h as f32 / 1080.0;
                    let off = (w as f32 - 1920.0 * s) * 0.5;
                    assert!(
                        x0 > off + 900.0 * s && x1 < off + 1800.0 * s,
                        "[gwx] strip at {x0:.0}..{x1:.0}, canvas offset {off:.0}"
                    );
                    let tabs = run.hud.item_named(&run.ui, "Flaggen").expect("chart tab");
                    let r = run.hud.item_rect(&run.ui, tabs).expect("tab drawn");
                    assert!(
                        (r.x - (w as f32 - 60.0 * s)).abs() < 2.0,
                        "[gwx] chart tab at the right edge: {r:?}"
                    );
                }
            }
        }
    });
}

/// The top-left strip of the attack periscope (the station title, the launched-torpedo
/// icons, the mods' chart tabs) at 4:3, 16:9 and ultra-wide (the observer's 2576×1022 window)
/// on every set: the title and the station page's items keep their canvas arrangement
/// across (both move with the centred canvas; the title sticks to the top edge), the title goes after [`TITLE_SECONDS`], no two
/// text cells of the strip overlap then, and nothing of the station page is drawn beside
/// its canvas (the mods' chart sheets lie mostly left of it).
#[test]
#[ignore]
fn real_ui_hud_top_strip() {
    use opensh_ui::draw::DrawCmd;
    use opensh_ui::hud::TITLE_SECONDS;
    use opensh_ui::placement::{PageMode, PagePlacement};
    use std::collections::HashMap;

    par_runs(|run| {
        let Run { label, mut ui, .. } = run;
        for (w, h) in [(1024, 768), (1920, 1080), (2576, 1022)] {
            let vp = Viewport::new(w, h);
            let mut hud = Hud::new(&ui);
            let mut m = attack();
            m.station = Station::AttackPeriscope;
            hud.update(&ui, m.clone());
            let list = hud.draw(&mut ui, vp);
            let pages = hud.pages();
            let station: Vec<_> = pages
                .iter()
                .copied()
                .filter(|&p| PageMode::for_page(&ui.tree, p) == PageMode::Screen)
                .collect();
            assert!(!station.is_empty(), "[{label}] station page");
            let place: HashMap<_, _> = pages
                .iter()
                .map(|&p| (p, PagePlacement::new(&ui.tree, p, vp, &HashMap::new())))
                .collect();
            // In the strip: the top 80 canvas px of the left half.
            let in_strip = |tree: &opensh_ui::tree::UiTree, n: usize| {
                let c = tree.canvas(n);
                tree.nodes[n]
                    .rect
                    .is_some_and(|r| r.y < 80.0 && r.right() > 0.0 && r.x < c.width * 0.5)
            };
            // Same offset and scale as the centred canvas.
            let title = hud.item_named(&ui, "Title");
            let mut title_seen = false;
            let mut checked = 0;
            for p in &list.placed {
                let root = ui.tree.nodes[p.node].root;
                let pl = &place[&root];
                let id = ui.tree.layout.items[p.node].id;
                let is_title = Some(id) == title;
                title_seen |= is_title;
                if !(is_title || station.contains(&root) && in_strip(&ui.tree, p.node)) {
                    continue;
                }
                // The canvas rectangle with the slide-out offsets of it and its groups.
                let st = hud.state();
                let mut c = st.canvas_rect(id).or(ui.tree.nodes[p.node].rect).unwrap();
                let mut n = Some(p.node);
                while let Some(k) = n {
                    let (dx, dy) = st.offset(ui.tree.layout.items[k].id).unwrap_or((0.0, 0.0));
                    c.x += dx;
                    c.y += dy;
                    n = ui.tree.nodes[k].parent;
                }
                let want_x = pl.content.x + c.x * pl.scale;
                // Vertically the title sticks to the top edge (in the bar above a 16:9
                // page on a 4:3 screen); the station page is centred both ways.
                let want_y = if is_title {
                    c.y * pl.scale
                } else {
                    pl.content.y + c.y * pl.scale
                };
                assert!(
                    (p.rect.x - want_x).abs() < 1.0 && (p.rect.y - want_y).abs() < 1.0,
                    "[{label} {w}x{h}] {id} at {:?}, centred canvas puts it at {want_x},{want_y}",
                    p.rect
                );
                checked += 1;
            }
            assert!(title_seen, "[{label} {w}x{h}] title shown on arrival");
            // The title goes; then the strip's text cells do not overlap.
            hud.tick(TITLE_SECONDS + 0.5);
            hud.update(&ui, m.clone());
            let list = hud.draw(&mut ui, vp);
            assert!(
                !list
                    .placed
                    .iter()
                    .any(|p| Some(ui.tree.layout.items[p.node].id) == title),
                "[{label} {w}x{h}] title gone after {TITLE_SECONDS} s"
            );
            let cells: Vec<(String, Rect)> = list
                .placed
                .iter()
                .filter(|p| in_strip(&ui.tree, p.node))
                .filter_map(|p| {
                    let item = &ui.tree.layout.items[p.node];
                    let text = hud
                        .state()
                        .text(item.id)
                        .map(str::to_string)
                        .or_else(|| {
                            item.text
                                .and_then(|t| ui.strings.get(t))
                                .map(str::to_string)
                        })
                        .filter(|t| !t.trim().is_empty())?;
                    Some((format!("{} {text:?}", item.id), p.rect))
                })
                .collect();
            for (i, (a, ra)) in cells.iter().enumerate() {
                for (b, rb) in &cells[i + 1..] {
                    let overlap = ra.intersect(rb).map_or(0.0, |r| r.w * r.h);
                    assert!(
                        overlap < 1.0,
                        "[{label} {w}x{h}] text cells {a} and {b} overlap"
                    );
                }
            }
            // Nothing of the station page beside its canvas.
            let pl = &place[&station[0]];
            let content = pl.content;
            let only = ui.draw(&station, vp, hud.state(), &HashMap::new());
            let mut outside = 0;
            for cmd in &only.cmds {
                let (dst, clip) = match cmd {
                    DrawCmd::Image { dst, clip, .. } | DrawCmd::Rotated { dst, clip, .. } => {
                        (*dst, *clip)
                    }
                    DrawCmd::Fill { dst, .. } => (*dst, None),
                    DrawCmd::ExtendEdges { .. } => continue,
                };
                let Some(drawn) = clip.map_or(Some(dst), |c| dst.intersect(&c)) else {
                    continue;
                };
                let inside = drawn.x >= content.x - 0.5
                    && drawn.y >= content.y - 0.5
                    && drawn.right() <= content.right() + 0.5
                    && drawn.bottom() <= content.bottom() + 0.5;
                outside += usize::from(!inside);
            }
            assert_eq!(outside, 0, "[{label} {w}x{h}] drawn beside the canvas");
            println!(
                "[{label} {w}x{h}] strip: {checked} items on the canvas offset, {} text cells, \
                 {} commands inside the canvas",
                cells.len(),
                only.cmds.len()
            );
        }
    });
}

/// The attack periscope's lever is held, not clicked (observed by an agent playing the
/// original stock game, 2026-12-13): held on its upper half it raises, on the lower half it
/// lowers, let go it stops; a click raises nothing. The cover slides with the model's share.
#[test]
#[ignore]
fn real_ui_hud_periscope_lever() {
    par_runs(|mut run| {
        let label = run.label;
        let mut m = HudModel {
            station: Station::AttackPeriscope,
            periscope_cover: Some(0.0),
            ..Default::default()
        };
        run.hud.update(&run.ui, m.clone());
        run.draw();
        let id = run
            .hud
            .item_named(&run.ui, "Periscope move")
            .unwrap_or_else(|| panic!("[{label}] lever item"));
        let r = run.hud.item_rect(&run.ui, id).expect("lever drawn");
        let x = (r.x + r.w * 0.5).clamp(1.0, W as f32 - 1.0);
        let (top, bottom) = (r.y + r.h * 0.25, r.y + r.h * 0.75);
        run.input(Input::PointerMoved { x, y: top });
        run.input(Input::PointerDown { x, y: top });
        assert_eq!(
            run.take(),
            vec![HudCommand::PeriscopeLever(1)],
            "[{label}] held up"
        );
        run.input(Input::PointerUp { x, y: top });
        assert_eq!(
            run.take(),
            vec![HudCommand::PeriscopeLever(0)],
            "[{label}] let go"
        );
        run.input(Input::PointerDown { x, y: bottom });
        run.input(Input::PointerUp { x, y: bottom });
        assert_eq!(
            run.take(),
            vec![
                HudCommand::PeriscopeLever(-1),
                HudCommand::PeriscopeLever(0)
            ],
            "[{label}] held down"
        );
        // The cover's pieces show closed and go when open.
        if let Some(cover) = run.hud.item_named(&run.ui, "Bottom cover") {
            run.hud.update(&run.ui, m.clone());
            run.draw();
            assert!(
                run.hud.item_rect(&run.ui, cover).is_some(),
                "[{label}] closed"
            );
            m.periscope_cover = Some(1.0);
            run.hud.update(&run.ui, m);
            run.draw();
            assert!(
                run.hud.item_rect(&run.ui, cover).is_none(),
                "[{label}] open"
            );
        }
    });
}

/// The fire buttons (attack and observation periscopes, UZO, TDC) go down only while
/// pressed (the observer, 2026-12-14: the attack periscope's went down under the mere
/// pointer): hover draws the data's hover slot (2), not the pressed slot (3); a release
/// on the button fires; dragged off it springs up and the release fires nothing.
/// Close-ups of each look in `tools/local/firebtn/`.
#[test]
#[ignore]
fn real_ui_hud_fire_button_down_only_when_pressed() {
    use opensh_formats::menu::ItemKind;
    par_runs(|mut run| {
        let label = run.label;
        let dir = data::repo_root().join("tools/local/firebtn");
        std::fs::create_dir_all(&dir).expect("output folder");
        let mut checked = 0;
        for station in [
            Station::AttackPeriscope,
            Station::ObsPeriscope,
            Station::Uzo,
            Station::AttackMap,
        ] {
            let mut m = attack();
            m.station = station;
            run.hud.update(&run.ui, m.clone());
            run.draw();
            // The fire buttons drawn: `Torp launch` and the TDC `Fire` group's button.
            let tree = &run.ui.tree;
            let fire: Vec<_> = tree
                .layout
                .items
                .iter()
                .enumerate()
                .filter(|(n, it)| {
                    let parent = tree.nodes[*n]
                        .parent
                        .and_then(|p| tree.layout.items[p].name.as_deref());
                    // Buttons with a pressed cell (GWX's group also holds bare ones).
                    it.kind == ItemKind::Button
                        && it.materials.get(3).is_some_and(Option::is_some)
                        && (it.name.as_deref() == Some("Torp launch") || parent == Some("Fire"))
                })
                .filter_map(|(_, it)| {
                    let r = run.hud.item_rect(&run.ui, it.id)?;
                    // On screen (GWX's TDC panel keeps its lever beyond the right edge
                    // until slid in).
                    let on_screen = r.w > 0.0
                        && r.h > 0.0
                        && r.x >= 0.0
                        && r.y >= 0.0
                        && r.right() <= W as f32
                        && r.bottom() <= H as f32;
                    on_screen.then(|| (it.clone(), r))
                })
                .collect();
            for (item, r) in fire {
                let mat = |i: usize| item.materials.get(i).cloned().flatten();
                assert_ne!(
                    mat(2),
                    mat(3),
                    "[{label}] {station:?}: hover cell = pressed cell"
                );
                // The source cell drawn at the button's rectangle.
                let drawn = |run: &mut Run| {
                    let list = run.hud.draw(&mut run.ui, Viewport::new(W, H));
                    let src = list.cmds.iter().rev().find_map(|c| match c {
                        opensh_ui::draw::DrawCmd::Image { src, dst, .. }
                            if (dst.x - r.x).abs() < 1.0
                                && (dst.y - r.y).abs() < 1.0
                                && (dst.w - r.w).abs() < 1.0 =>
                        {
                            Some((src.x, src.y))
                        }
                        _ => None,
                    });
                    let img = raster::rasterize(&list, &run.ui.textures, W, H, [40, 60, 72, 255]);
                    (src.expect("fire button drawn"), img)
                };
                let save = |img: &opensh_render::RgbaImage, look: &str| {
                    let (x, y) = (r.x.max(0.0) as u32, r.y.max(0.0) as u32);
                    let (w, h) = ((r.w as u32).min(W - x), (r.h as u32).min(H - y));
                    let name = format!("{label}-{station:?}-{look}.png").to_ascii_lowercase();
                    crate::common::save_image(&dir.join(name), &crop(img, x, y, w, h))
                        .expect("close-up");
                };
                let (cx, cy) = (r.x + r.w * 0.5, r.y + r.h * 0.5);
                // Beside the button, three widths towards the screen's middle.
                let side = if cx > W as f32 * 0.5 { -3.0 } else { 3.0 };
                let away = (cx + side * r.w, cy);
                run.input(Input::PointerMoved {
                    x: away.0,
                    y: away.1,
                });
                let (normal, img) = drawn(&mut run);
                save(&img, "normal");
                run.input(Input::PointerMoved { x: cx, y: cy });
                let (hover, img) = drawn(&mut run);
                save(&img, "hover");
                run.input(Input::PointerDown { x: cx, y: cy });
                let (down, img) = drawn(&mut run);
                save(&img, "pressed");
                assert_ne!(
                    hover, down,
                    "[{label}] {station:?}: hover draws the pressed cell"
                );
                assert_ne!(
                    normal, down,
                    "[{label}] {station:?}: pressed shows no change"
                );
                assert_eq!(
                    hover == normal,
                    mat(2) == mat(1),
                    "[{label}] {station:?}: hover is the data's slot 2"
                );
                assert!(
                    !run.take().contains(&HudCommand::Fire),
                    "[{label}] {station:?}: a press alone fires"
                );
                run.input(Input::PointerUp { x: cx, y: cy });
                assert!(
                    run.take().contains(&HudCommand::Fire),
                    "[{label}] {station:?}: release on the button fires"
                );
                assert_eq!(drawn(&mut run).0, hover, "[{label}] {station:?}: up again");
                // Pressed, dragged off: up, and the release fires nothing.
                run.input(Input::PointerDown { x: cx, y: cy });
                run.input(Input::PointerMoved {
                    x: away.0,
                    y: away.1,
                });
                assert_eq!(
                    drawn(&mut run).0,
                    normal,
                    "[{label}] {station:?}: dragged off"
                );
                run.input(Input::PointerUp {
                    x: away.0,
                    y: away.1,
                });
                assert!(
                    !run.take().contains(&HudCommand::Fire),
                    "[{label}] {station:?}: released off the button"
                );
                checked += 1;
            }
        }
        assert!(checked >= 2, "[{label}] fire buttons checked: {checked}");
        println!("[{label}] {checked} fire buttons");
    });
}

/// The station title's dark box is as wide as its text ("NAVIGATION MAP" in a
/// box from x 0.045 to 0.17 of the screen, about 125 of 1024 canvas pixels),
/// not the layout's 200 pixels; a longer title gets a wider box.
#[test]
#[ignore]
fn real_ui_hud_title_box_fits_its_text() {
    par_runs(|run| {
        let Run {
            label,
            mut ui,
            mut hud,
            ..
        } = run;
        let vp = Viewport::new(1024, 768);
        let mut width = |station: Station| {
            let mut m = cruising();
            m.station = station;
            // The first draw loads the fonts; the next update measures the title.
            hud.update(&ui, m.clone());
            hud.draw(&mut ui, vp);
            hud.update(&ui, m);
            hud.draw(&mut ui, vp);
            let title = hud.item_named(&ui, "Title").expect("title");
            // The `Title` group (or its `Title` text) holds the box.
            let n = ui.tree.node(title).unwrap();
            let bkgr_in = |g: usize| {
                ui.tree.nodes[g]
                    .children
                    .iter()
                    .copied()
                    .find(|&c| ui.tree.layout.items[c].name.as_deref() == Some("Bkgr"))
            };
            let bkgr = bkgr_in(n)
                .or_else(|| bkgr_in(ui.tree.nodes[n].parent.unwrap()))
                .expect("the title's box");
            let id = ui.tree.layout.items[bkgr].id;
            hud.state().canvas_rect(id).expect("sized").w
        };
        let nav = width(Station::NavigationMap);
        let crew = width(Station::Crew);
        eprintln!("[{label}] title box: navigation map {nav:.0}, crew {crew:.0} canvas px");
        // Observed 124 (46..170); ours is 124 with the face's own advances and space.
        assert!((122.0..=126.0).contains(&nav), "[{label}] {nav}");
        assert!(crew > nav, "[{label}] {crew} vs {nav}");
    });
}

/// The officers' bar with each officer selected and the pointer on his first order:
/// crops of the bar in `tools/local/portraits/<set>-<officer>.png` (repository root).
#[test]
#[ignore]
fn real_ui_hud_officer_bar_shots() {
    let tag = std::env::var("OPENSH_SHOT_TAG").unwrap_or_default();
    par_runs(|mut run| {
        let m = cruising();
        for o in [
            Officer::ChiefEngineer,
            Officer::Navigator,
            Officer::Weapons,
            Officer::Sonar,
            Officer::Radio,
            Officer::Watch,
        ] {
            run.hud.update(&run.ui, m.clone());
            run.draw();
            run.hud.select_officer(Some(o));
            run.hud.update(&run.ui, m.clone());
            run.draw();
            // Hover the row's first visible order (the left-most).
            let first = run
                .hud
                .officer_orders(&run.ui)
                .into_iter()
                .filter_map(|id| run.hud.item_rect(&run.ui, id))
                .min_by(|a, b| a.x.total_cmp(&b.x));
            if let Some(r) = first {
                run.input(Input::PointerMoved {
                    x: r.x + r.w * 0.5,
                    y: r.y + r.h * 0.5,
                });
            }
            run.hud.update(&run.ui, m.clone());
            let list = run.hud.draw(&mut run.ui, Viewport::new(W, H));
            let img = raster::rasterize(&list, &run.ui.textures, W, H, [40, 60, 72, 255]);
            let b = run.hud.officer_button(o).expect("officer");
            let r = run.hud.item_rect(&run.ui, b).expect("drawn");
            // The bar: from the screen's left edge to past the portraits, 2.5 portraits up.
            let (x0, y0) = (0u32, (r.y - r.h * 1.6).max(0.0) as u32);
            let (x1, y1) = (((r.x + r.w * 7.0) as u32).min(W), H);
            let (w, h) = (x1 - x0, y1 - y0);
            let mut pixels = Vec::with_capacity((w * h * 4) as usize);
            for y in y0..y1 {
                let s = ((y * W + x0) * 4) as usize;
                pixels.extend_from_slice(&img.pixels[s..s + (w * 4) as usize]);
            }
            let crop = opensh_render::RgbaImage {
                width: w,
                height: h,
                pixels,
            };
            let dir = data::repo_root().join("tools/local/portraits");
            std::fs::create_dir_all(&dir).expect("output folder");
            let name = format!("{}-{:?}{tag}.png", run.label, o).to_ascii_lowercase();
            crate::common::save_image(&dir.join(name), &crop).expect("shot");
        }
    });
}

/// Each officer's portrait is a cell of the data's portrait sheet (the button's lit
/// materials, `Crop` per officer, one cell per role), and the selected officer's order
/// buttons draw one icon cell each, unsquashed: the sonar man's three buttons (stock/OAE
/// `Display=3` with `Crop u,v,1,1`) drew the whole order sheet into each button.
#[test]
#[ignore]
fn real_ui_hud_officer_portraits_and_orders_from_the_data() {
    use opensh_ui::draw::DrawCmd;
    const OFFICERS: [Officer; 6] = [
        Officer::ChiefEngineer,
        Officer::Navigator,
        Officer::Weapons,
        Officer::Sonar,
        Officer::Radio,
        Officer::Watch,
    ];
    par_runs(|mut run| {
        let label = run.label;
        // The portrait cells from the data: one sheet, a different cell per officer.
        let mut cells = Vec::new();
        for o in OFFICERS {
            let b = run.hud.officer_button(o).expect("portrait button");
            let n = run.ui.tree.node(b).unwrap();
            let item = &run.ui.tree.layout.items[n];
            let lit = item.materials.get(1).and_then(Option::as_ref).expect("lit");
            let crop = lit.crop.unwrap_or([0.0, 0.0, 1.0, 1.0]);
            eprintln!("[{label}] {o:?}: {} cell u {:.3}", lit.path, crop[0]);
            cells.push((lit.path.to_ascii_lowercase(), (crop[0] * 1000.0) as i32));
        }
        assert!(
            cells.iter().all(|c| c.0 == cells[0].0),
            "[{label}] one sheet"
        );
        let mut us: Vec<i32> = cells.iter().map(|c| c.1).collect();
        us.sort_unstable();
        us.dedup();
        assert_eq!(us.len(), 6, "[{label}] a cell per officer {cells:?}");
        // Drawn: each icon of the open row (and each portrait) keeps its aspect.
        let m = cruising();
        for o in OFFICERS {
            run.hud.select_officer(Some(o));
            run.hud.update(&run.ui, m.clone());
            let list = run.hud.draw(&mut run.ui, Viewport::new(W, H));
            let orders = run.hud.officer_orders(&run.ui);
            let mut rects: Vec<_> = orders
                .iter()
                .filter_map(|&id| run.hud.item_rect(&run.ui, id).map(|r| (id, r)))
                .collect();
            assert!(!rects.is_empty(), "[{label}] {o:?}: no order buttons drawn");
            let b = run.hud.officer_button(o).unwrap();
            rects.push((b, run.hud.item_rect(&run.ui, b).unwrap()));
            let mut pictures = 0;
            for (id, r) in rects {
                let inside = |d: &opensh_ui::tree::Rect| {
                    d.x >= r.x - 0.5
                        && d.y >= r.y - 0.5
                        && d.x + d.w <= r.x + r.w + 0.5
                        && d.y + d.h <= r.y + r.h + 0.5
                        && d.w > r.w * 0.5
                        && d.h > r.h * 0.5
                };
                let images: Vec<_> = list
                    .cmds
                    .iter()
                    .filter_map(|c| match c {
                        // Pictures, not the frames' and swatches' few texels.
                        DrawCmd::Image { src, dst, .. }
                            if inside(dst) && src.w.abs() > 8.0 && src.h.abs() > 8.0 =>
                        {
                            Some((*src, *dst))
                        }
                        _ => None,
                    })
                    .collect();
                // (Hidden spare entries of a row are placed without a picture.)
                pictures += usize::from(!images.is_empty());
                for (src, dst) in images {
                    let (sx, sy) = (dst.w / src.w.abs(), dst.h / src.h.abs());
                    assert!(
                        (sx / sy - 1.0).abs() < 0.15,
                        "[{label}] {o:?} {id:?}: squashed {src:?} -> {dst:?}"
                    );
                }
            }
            assert!(pictures >= 3, "[{label}] {o:?}: {pictures} pictures");
        }
    });
}

/// No optic page covers its view with opaque art (the observer, 2026-12-15: on GWX's
/// attack periscope a black sheet hid the view and the left of the torpedo panel). The
/// periscope cover lies under the page's frame: closing it changes only pixels where the
/// open view shows through; open, the view shows through at points round the opening. At the
/// observer's window (2492 × 1319), dived (scope down, cover shut), surfaced (scope up,
/// cover gone) and the default state. Images in `tools/local/gwxblack/`.
#[test]
#[ignore]
fn real_ui_hud_optics_keep_their_view_clear() {
    const SW: u32 = 2492;
    const SH: u32 = 1319;
    const BG: [u8; 4] = [255, 0, 255, 255];
    par_runs(|mut run| {
        let label = run.label;
        let dir = data::repo_root().join("tools/local/gwxblack");
        std::fs::create_dir_all(&dir).expect("output folder");
        for station in [
            Station::AttackPeriscope,
            Station::ObsPeriscope,
            Station::Uzo,
            Station::Binoculars,
        ] {
            let mut shot = |state: &str, m: HudModel| {
                run.hud.update(&run.ui, m);
                let list = run.hud.draw(&mut run.ui, Viewport::new(SW, SH));
                let img = raster::rasterize(&list, &run.ui.textures, SW, SH, BG);
                let name = format!("{label}-{station:?}-{state}.png").to_ascii_lowercase();
                crate::common::save_image(&dir.join(name), &img).expect("image");
                (img, run.hud.view_area(&run.ui))
            };
            let base = HudModel {
                station,
                ..Default::default()
            };
            // Once first: what shows only on arriving at a station (its title) is gone.
            shot("arrive", base.clone());
            let (shut, _) = shot(
                "dived",
                HudModel {
                    periscope_raised: false,
                    periscope_cover: Some(0.0),
                    ..base.clone()
                },
            );
            let (open, view) = shot(
                "surfaced",
                HudModel {
                    periscope_raised: true,
                    periscope_cover: Some(1.0),
                    ..base.clone()
                },
            );
            let (default, _) = shot("default", base.clone());
            // Every optic page of every set has a view (before, the mods' binoculars had
            // none and were skipped here).
            let view = view.unwrap_or_else(|| panic!("[{label}] {station:?}: no view"));
            let v = view.rect;
            let px = |img: &opensh_render::RgbaImage, x: u32, y: u32| {
                let k = ((y * SW + x) * 4) as usize;
                [img.pixels[k], img.pixels[k + 1], img.pixels[k + 2]]
            };
            // The view shows where the magenta clear colour does (maybe tinted by glass, or
            // faint under the soft rim of the lens: the interface blends in gamma space).
            let see_through = |[r, g, b]: [u8; 3]| r > 40 && b > 40 && g < r / 2;
            // The view dimmed by a frame's soft rim (gamma-space blend: OAE's and GWX's rims
            // fall to a few percent of the view over a few pixels): the clear colour's hue
            // at any brightness. Art is not magenta.
            let dimmed_view = |[r, g, b]: [u8; 3]| r > 0 && g < r / 2 && r.abs_diff(b) <= r / 8 + 2;
            // The closed cover changes only what the open view shows through.
            let (mut changed, mut art) = (0u32, 0u32);
            for y in (0..SH).step_by(3) {
                for x in (0..SW).step_by(3) {
                    let (a, b) = (px(&shut, x, y), px(&open, x, y));
                    if a.iter().zip(b).any(|(p, q)| p.abs_diff(q) > 8) {
                        changed += 1;
                        if !see_through(b) && !dimmed_view(b) {
                            art += 1;
                        }
                    }
                }
            }
            println!(
                "[{label}] {station:?}: view {:.0},{:.0} {:.0}x{:.0}, the cover changes {changed} pixels, {art} of them art",
                v.x, v.y, v.w, v.h
            );
            assert!(
                art * 50 <= changed.max(50),
                "[{label}] {station:?}: the closed cover hides {art} pixels of art ({changed} changed)"
            );
            // The field fills the lens's circle: its width on the periscopes (OAE's and
            // GWX's observation lenses are cut flat at the top and bottom), else the height.
            let periscope = matches!(station, Station::AttackPeriscope | Station::ObsPeriscope);
            let field = if view.circular {
                v.w.min(v.h)
            } else if periscope {
                v.w
            } else {
                v.h
            } / 2.0;
            assert!(
                (view.field - field).abs() < 2.0,
                "[{label}] {station:?}: field radius {} for {v:?} (circular {})",
                view.field,
                view.circular
            );
            if label == "stock" && periscope {
                rim_is_the_frames(&run.ui, &open, v);
            }
            // Open, the view shows through (the magenta clear colour, maybe tinted by glass).
            for (state, img) in [("surfaced", &open), ("default", &default)] {
                let (cx, cy) = (v.x + v.w * 0.5, v.y + v.h * 0.5);
                let clear = (0..8)
                    .filter(|i| {
                        let a = (22.5 + 45.0 * *i as f32).to_radians();
                        let x = (cx + a.sin() * v.w * 0.3).clamp(0.0, SW as f32 - 1.0);
                        let y = (cy - a.cos() * v.h * 0.3).clamp(0.0, SH as f32 - 1.0);
                        see_through(px(img, x as u32, y as u32))
                    })
                    .count();
                assert!(
                    clear >= 6,
                    "[{label}] {station:?} {state}: the view shows at {clear} of 8 points in {v:?}"
                );
            }
        }
    });
}

/// The stock periscope's soft lens rim, measured over the magenta clear colour along a
/// row through the lens, is `1 - alpha` of the frame picture there (gamma-space blend): the frame alone shades it. With the
/// `Black` surround drawn too, it read 0.38 where the frame gives 0.59.
fn rim_is_the_frames(ui: &Ui, img: &opensh_render::RgbaImage, view: Rect) {
    let bytes = ui
        .vfs
        .read(&opensh_vfs::normalise("data/menu/gui/Periscope.tga"))
        .expect("frame picture");
    let frame = opensh_formats::tga::decode(&bytes).expect("frame decodes");
    // The 1024 × 768 canvas centred on the screen, scaled by the height.
    let (sw, sh) = (img.width as f32, img.height as f32);
    let s = sh / 768.0;
    let ox = (sw - 1024.0 * s) / 2.0;
    let r = view.w / 2.0;
    let y = view.y + view.h / 2.0 + 0.15 * r;
    let (mut checked, mut off) = (0, Vec::new());
    for i in 0..(0.4 * r) as u32 {
        let x = view.x + i as f32 + 0.5;
        let (tx, ty) = (((x - ox) / s) as usize, (y / s) as usize);
        let a = frame.rgba[(ty * frame.width as usize + tx) * 4 + 3];
        if !(40..=200).contains(&a) {
            continue;
        }
        let k = ((y as u32 * img.width + x as u32) * 4) as usize;
        let got = f32::from(img.pixels[k]) / 255.0;
        let want = 1.0 - f32::from(a) / 255.0;
        checked += 1;
        if (got - want).abs() > 0.06 {
            off.push((x as u32, a, got, want));
        }
    }
    assert!(checked >= 20, "rim: {checked} points");
    assert!(
        off.len() * 5 <= checked,
        "rim: {} of {checked} points off 1 - alpha: {:?}",
        off.len(),
        &off[..off.len().min(8)]
    );
}

/// The binocular page of every set shows the view through its lens (the observer's window,
/// 2492 × 1319, and 1920 × 1080; day and night): the view area is found (stock: the
/// `Viewport`; OAE: the lens of its `Bkgr` picture; GWX: the lens of the `Background`
/// picture in its `Bkgr` group), lies inside the screen, and the clear colour shows through
/// at its centre and round it. Images in `tools/local/binocs/`.
#[test]
#[ignore]
fn real_ui_hud_binoculars_show_their_view() {
    const BG: [u8; 4] = [255, 0, 255, 255];
    par_runs(|mut run| {
        let label = run.label;
        let dir = data::repo_root().join("tools/local/binocs");
        std::fs::create_dir_all(&dir).expect("output folder");
        for (sw, sh) in [(2492u32, 1319u32), (1920, 1080)] {
            for night in [false, true] {
                let m = HudModel {
                    station: Station::Binoculars,
                    night,
                    zoom: 7.0,
                    ..Default::default()
                };
                run.hud.update(&run.ui, m);
                let list = run.hud.draw(&mut run.ui, Viewport::new(sw, sh));
                let img = raster::rasterize(&list, &run.ui.textures, sw, sh, BG);
                let time = if night { "night" } else { "day" };
                let name = format!("{label}-{sw}x{sh}-{time}.png");
                crate::common::save_image(&dir.join(name), &img).expect("image");
                let view = run.hud.view_area(&run.ui);
                let Some(v) = view else {
                    panic!("[{label}] {sw}x{sh} {time}: no binocular view");
                };
                let r = v.rect;
                println!(
                    "[{label}] {sw}x{sh} {time}: view {:.0},{:.0} {:.0}x{:.0}{}",
                    r.x,
                    r.y,
                    r.w,
                    r.h,
                    if v.circular { " circle" } else { "" }
                );
                assert!(
                    r.x >= -1.0
                        && r.y >= -1.0
                        && r.right() <= sw as f32 + 1.0
                        && r.bottom() <= sh as f32 + 1.0
                        && r.w > sw as f32 * 0.3
                        && r.h > sh as f32 * 0.3,
                    "[{label}] {sw}x{sh} {time}: view {r:?} off the screen or too small"
                );
                let px = |x: f32, y: f32| {
                    let (x, y) = (
                        x.clamp(0.0, sw as f32 - 1.0) as u32,
                        y.clamp(0.0, sh as f32 - 1.0) as u32,
                    );
                    let k = ((y * sw + x) * 4) as usize;
                    [img.pixels[k], img.pixels[k + 1], img.pixels[k + 2]]
                };
                let see_through = |[r, g, b]: [u8; 3]| r > 40 && b > 40 && g < r / 2;
                let (cx, cy) = (r.x + r.w * 0.5, r.y + r.h * 0.5);
                // The centre (in binoculars the two lenses meet there), the left and right
                // lens centres and points round them.
                let points: Vec<(f32, f32)> = [(0.0, 0.0), (-0.25, 0.0), (0.25, 0.0)]
                    .into_iter()
                    .chain((0..8).map(|i| {
                        let a = (22.5 + 45.0 * i as f32).to_radians();
                        (a.sin() * 0.3, -a.cos() * 0.3)
                    }))
                    .map(|(fx, fy)| (cx + fx * r.w, cy + fy * r.h))
                    .collect();
                let clear = points
                    .iter()
                    .filter(|&&(x, y)| see_through(px(x, y)))
                    .count();
                assert!(
                    clear + 1 >= points.len(),
                    "[{label}] {sw}x{sh} {time}: the view shows at {clear} of {} points in {r:?}",
                    points.len()
                );
            }
        }
    });
}

/// One canvas per layout: stock's is 1024x768, the packs' 1920x1080 (read from the
/// full-screen items); the packs' stock-page lists fit 1024x768; OAE's recognition manual
/// sits at the left edge of the 1080 canvas; the pause banner is drawn centred while paused.
#[test]
#[ignore]
fn real_ui_hud_layout_canvas_manual_and_pause_banner() {
    use opensh_app::profile::{ProfileId, ProfileSettings};
    use opensh_ui::tree::Canvas;
    data::par_data_sets(|label, vfs| {
        let mut ui = Ui::load(vfs, "en", CanvasPolicy::Auto).expect("layout");
        let (id, want) = match label {
            "stock" => (ProfileId::Stock, Canvas::STOCK),
            "oae" => (ProfileId::Oae, Canvas::WIDE),
            _ => (ProfileId::Gwx, Canvas::WIDE),
        };
        assert_eq!(ui.tree.layout_canvas(), want, "[{label}] layout canvas");
        let pages = ProfileSettings::built_in(id)
            .get_list("UI", "StockPages")
            .map(|r| r.value)
            .unwrap_or_default();
        let issues = ui.tree.recentre_stock_pages(&pages);
        assert!(issues.is_empty(), "[{label}] {issues:?}");
        // The manual's rectangle: at the canvas's left edge, on the layout's canvas.
        let manual = ui
            .tree
            .find_page("recognition manual")
            .expect("manual page");
        assert_eq!(ui.tree.canvas(manual), want, "[{label}] manual canvas");
        let rec = ui
            .tree
            .subtree(manual)
            .into_iter()
            .find(|&n| ui.tree.layout.items[n].name.as_deref() == Some("Rec manual"))
            .expect("Rec manual");
        let r = ui.tree.nodes[rec].rect.expect("manual rectangle");
        assert_eq!(r.x, 0.0, "[{label}] manual at the left edge");
        assert!(want.holds(&r), "[{label}] manual on its canvas: {r:?}");
        // The pause banner, drawn on a screen of the canvas's size: centred across.
        let mut hud = Hud::new(&ui);
        let (w, h) = (want.width as u32, want.height as u32);
        let paused = HudModel {
            paused: true,
            ..cruising()
        };
        hud.update(&ui, paused);
        let list = hud.draw(&mut ui, Viewport::new(w, h));
        let banner = ui.tree.find_page("Pause game").expect("pause group");
        let placed = list
            .placed
            .iter()
            .find(|p| p.node == banner)
            .expect("pause banner drawn");
        let centre = placed.rect.x + placed.rect.w * 0.5;
        assert!(
            (centre - w as f32 * 0.5).abs() <= 1.5,
            "[{label}] banner centre {centre} of {w}"
        );
        assert_eq!(hud.pages().last(), Some(&banner), "[{label}] drawn last");
        hud.update(&ui, cruising());
        let list = hud.draw(&mut ui, Viewport::new(w, h));
        assert!(
            !list.placed.iter().any(|p| p.node == banner),
            "[{label}] no banner while running"
        );
    });
}

/// The interface scale on the command room's HUD at 1920 x 1080: at HUD scale 75 % and
/// 200 % no item on the layout canvas that is on the screen at 100 % leaves it (layers
/// covering the canvas aside, which may overrun the window), small pieces grow by the
/// scale and large ones stop at the window (the hit tests use the same placed rectangles,
/// `placement` unit tests). The message log's large text draws taller glyphs and fits
/// fewer lines in the same box.
#[test]
#[ignore]
fn real_ui_hud_interface_scale() {
    use opensh_ui::draw::DrawCmd;
    par_runs(|mut run| {
        let label = run.label;
        let mut m = cruising();
        m.log = (0..24)
            .map(|i| LogLine {
                time: (13, i as u8),
                role: "WO".into(),
                text: format!("Report {i}: nothing in sight, sea calm, visibility good"),
                ..LogLine::default()
            })
            .collect();
        run.hud.update(&run.ui, m);
        let screen = Rect::new(0.0, 0.0, W as f32, H as f32);
        let inside = |r: &Rect| {
            r.x >= screen.x - 0.5
                && r.y >= screen.y - 0.5
                && r.right() <= screen.right() + 0.5
                && r.bottom() <= screen.bottom() + 0.5
        };
        // Items the rule keeps on the screen: on the layout canvas, not covering it.
        let kept = |ui: &Ui, n: usize| {
            let page = ui.tree.nodes[n].root;
            let c = ui.tree.canvas(page);
            let (mx, my) = (0.01 * c.width, 0.01 * c.height);
            ui.tree.nodes[n].rect.is_some_and(|r| {
                !(r.w >= 0.9 * c.width && r.h >= 0.9 * c.height)
                    && r.x >= -mx
                    && r.y >= -my
                    && r.right() <= c.width + mx
                    && r.bottom() <= c.height + my
            })
        };
        let draw = |run: &mut Run, k: f32| {
            let vp = Viewport {
                ui_scale: k,
                ..Viewport::new(W, H)
            };
            run.hud.draw(&mut run.ui, vp)
        };
        let base = draw(&mut run, 1.0);
        let on_screen: Vec<usize> = base
            .placed
            .iter()
            .filter(|p| inside(&p.rect) && kept(&run.ui, p.node))
            .map(|p| p.node)
            .collect();
        assert!(on_screen.len() > 20, "[{label}] {} items", on_screen.len());
        for k in [0.75, 2.0] {
            let list = draw(&mut run, k);
            let mut scales: Vec<f32> = Vec::new();
            for p in list.placed.iter().filter(|p| on_screen.contains(&p.node)) {
                assert!(
                    inside(&p.rect),
                    "[{label}] {k}: {:?} off the screen at {:?}",
                    run.ui.tree.layout.items[p.node].name,
                    p.rect
                );
                if !scales.iter().any(|s| (s - p.scale).abs() < 1e-3) {
                    scales.push(p.scale);
                }
            }
            let fit = (H as f32 / run.ui.tree.layout_canvas().height)
                .min(W as f32 / run.ui.tree.layout_canvas().width);
            println!(
                "[{label}] HUD scale {k}: piece scales {:?} (fit {fit:.3})",
                scales.iter().map(|s| s / fit).collect::<Vec<_>>()
            );
            if k < 1.0 {
                assert!(
                    scales.iter().all(|s| (s / fit - k).abs() < 1e-3),
                    "[{label}] every piece at 75 %"
                );
            } else {
                assert!(
                    scales.iter().any(|s| (s / fit - k).abs() < 1e-3),
                    "[{label}] small pieces at 200 %"
                );
                assert!(
                    scales
                        .iter()
                        .all(|s| *s / fit <= k + 1e-3 && *s / fit >= 1.0 - 1e-3)
                );
            }
        }
        draw(&mut run, 1.0);
        // The message log's text size: glyphs inside the log's text box.
        let glyphs = |run: &mut Run, scale: f32| -> (f32, usize) {
            run.hud.set_log_text_scale(&run.ui, scale);
            let list = run.hud.draw(&mut run.ui, Viewport::new(W, H));
            let Some(id) = run.hud.item_named(&run.ui, "Messages") else {
                return (0.0, 0);
            };
            let Some(bx) = run.hud.item_rect(&run.ui, id) else {
                return (0.0, 0);
            };
            let mut heights = Vec::new();
            let mut rows: Vec<f32> = Vec::new();
            for c in &list.cmds {
                if let DrawCmd::Image { dst, .. } = c
                    && dst.h < bx.h * 0.4
                    && dst.x >= bx.x - 1.0
                    && dst.right() <= bx.right() + 1.0
                    && dst.y >= bx.y - 1.0
                    && dst.bottom() <= bx.bottom() + 1.0
                {
                    heights.push(dst.h);
                    if !rows.iter().any(|y| (y - dst.y).abs() < dst.h * 0.5) {
                        rows.push(dst.y);
                    }
                }
            }
            heights.sort_by(f32::total_cmp);
            (
                heights.get(heights.len() / 2).copied().unwrap_or(0.0),
                rows.len(),
            )
        };
        let (normal_h, normal_rows) = glyphs(&mut run, 1.0);
        let (large_h, large_rows) = glyphs(&mut run, 1.25);
        glyphs(&mut run, 1.0);
        println!(
            "[{label}] log glyphs {normal_h:.1} px in {normal_rows} rows, large {large_h:.1} px in {large_rows} rows"
        );
        assert!(normal_rows > 0, "[{label}] log drawn");
        assert!(
            (large_h / normal_h - 1.25).abs() < 0.1,
            "[{label}] large glyphs {large_h} of {normal_h}"
        );
        assert!(large_rows < normal_rows, "[{label}] fewer lines fit");
    });
}
