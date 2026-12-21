//! The original HUD driving the game (`documentation/game/hud.md`, "HUD"): the built-in slice
//! on the stock data, the HUD filled from the session's snapshot, clicks on the telegraph
//! and a drag on the depth dial fed through the HUD's input path, the resulting orders
//! given to the simulation, which must respond. `#[ignore]`, needs `OPENSH_DATA` (relative
//! roots are resolved against `src/`); run with
//! `cargo test -p opensh --release --test real_hud -- --ignored --nocapture`.

use opensh::script::ScriptEntry;
use opensh::session::{Session, load_scenario, open_vfs};
use opensh::view::View;
use opensh_hud::game_hud::{self, GameHud, HudContext, HudOp};
use opensh_sim::{EngineOrder, Snapshot, TICKS_PER_SECOND};
use opensh_testkit::stock_root;
use opensh_ui::hud::{DialKind, HudCommand, Station, Telegraph, telegraph_value};
use opensh_ui::screens::Input;

const W: u32 = 1920;
const H: u32 = 1080;

struct Run {
    session: Session,
    ghud: GameHud,
    view: View,
    station: Station,
}

impl Run {
    /// Fills and draws the HUD from the session's current state.
    fn frame(&mut self) {
        let snap = Snapshot::capture(&self.session.state);
        let log_lines = self
            .ghud
            .log_lines
            .of(&self.session.log, &self.session.info)
            .clone();
        let model = game_hud::model(&HudContext {
            snapshot: &snap,
            info: &self.session.info,
            station: self.station,
            compression: 1,
            effective: 1.0,
            paused: false,
            view: &self.view,
            fire: &self.session.fire,
            attack: &self.session.attack,
            log: &self.session.log,
            log_lines: &log_lines,
            night: false,
            chronometer: 0.0,
            orders: None,
            book: &self.ghud.book,
            captains_log: &Default::default(),
            radio: &Default::default(),
            guns: &[],
            attack_scale: None,
            attack_target: None,
        });
        self.ghud.frame(model, W, H);
    }

    /// Feeds inputs; the HUD commands they produced.
    fn input(&mut self, inputs: &[Input]) -> Vec<HudCommand> {
        let mut out = Vec::new();
        for i in inputs {
            out.extend(self.ghud.input(i).1);
        }
        out
    }

    /// Gives the commands' orders now and runs `seconds`.
    fn give_and_run(&mut self, commands: &[HudCommand], seconds: u64) {
        let at = self.session.state.tick;
        let mut entries = Vec::new();
        for c in commands {
            for op in game_hud::ops(c) {
                match op {
                    HudOp::Order(action) => entries.push(ScriptEntry {
                        at,
                        action: action.into(),
                    }),
                    HudOp::Game(g) => panic!("unexpected game op {g:?}"),
                }
            }
        }
        self.session
            .run(&entries, seconds * u64::from(TICKS_PER_SECOND), |_| 0.0);
    }

    /// The screen point at `angle` (degrees clockwise from up) on a needle's dial.
    fn dial_point(&self, needle: opensh_formats::menu::ItemId, angle: f32) -> (f32, f32) {
        let r = self
            .ghud
            .hud
            .item_rect(&self.ghud.ui, needle)
            .expect("needle drawn");
        let (cx, cy) = (r.x + r.w * 0.5, r.y + r.h * 0.5);
        let rad = r.w.max(r.h) * 0.35;
        let a = angle.to_radians();
        (cx + a.sin() * rad, cy - a.cos() * rad)
    }
}

#[test]
#[ignore]
fn real_hud_slice_telegraph_and_depth() {
    let Some(root) = stock_root() else {
        eprintln!("OPENSH_DATA not set; skipped");
        return;
    };
    let vfs = open_vfs(&[root]).unwrap();
    let t = std::time::Instant::now();
    let session = Session::new(load_scenario(&vfs, None, "slice", 1).unwrap()).unwrap();
    let ghud = GameHud::load(vfs.roots(), "en").unwrap();
    println!("slice and HUD loaded in {:.2?}", t.elapsed());
    let mut run = Run {
        session,
        ghud,
        view: View::default(),
        station: Station::CommandRoom,
    };
    run.frame();

    // Telegraph: a click on the throttle dial's "ahead full" notch.
    let needle = *run
        .ghud
        .hud
        .dial_needles(&run.ghud.ui, DialKind::Throttle)
        .first()
        .expect("throttle needle drawn");
    let def = run.ghud.hud.dial_def(needle).unwrap().clone();
    let (x, y) = run.dial_point(needle, def.angle(telegraph_value(Telegraph::Full)));
    let got = run.input(&[
        Input::PointerMoved { x, y },
        Input::PointerDown { x, y },
        Input::PointerUp { x, y },
    ]);
    assert!(
        got.contains(&HudCommand::Telegraph(Telegraph::Full)),
        "telegraph click: {got:?}"
    );
    let before = Snapshot::capture(&run.session.state);
    let speed0 = before
        .player
        .as_ref()
        .and_then(|p| before.unit(p.id))
        .unwrap()
        .speed;
    run.give_and_run(&got, 30);
    let snap = Snapshot::capture(&run.session.state);
    let p = snap.player.as_ref().unwrap();
    let speed = snap.unit(p.id).unwrap().speed;
    println!(
        "telegraph {:?}, speed {speed0:.2} -> {speed:.2} m/s",
        p.telegraph
    );
    assert_eq!(p.telegraph, EngineOrder::Full);
    assert!(
        speed > speed0 + 0.5,
        "the boat speeds up: {speed0} -> {speed}"
    );

    // The HUD shows it: the speed readout's model follows.
    run.frame();
    assert_eq!(
        run.ghud.hud.model().telegraph,
        Telegraph::Full,
        "the HUD's telegraph follows the simulation"
    );

    // Depth: drag the fine depth dial to 20 m.
    let needle = *run
        .ghud
        .hud
        .dial_needles(&run.ghud.ui, DialKind::Depth)
        .first()
        .expect("depth needle drawn");
    let def = run.ghud.hud.dial_def(needle).unwrap().clone();
    let (x0, y0) = run.dial_point(needle, def.angle(5.0));
    let (x1, y1) = run.dial_point(needle, def.angle(20.0));
    let got = run.input(&[
        Input::PointerMoved { x: x0, y: y0 },
        Input::PointerDown { x: x0, y: y0 },
        Input::PointerMoved {
            x: (x0 + x1) * 0.5,
            y: (y0 + y1) * 0.5,
        },
        Input::PointerMoved { x: x1, y: y1 },
        Input::PointerUp { x: x1, y: y1 },
    ]);
    // The press orders the depth under the pointer, the release the depth dragged to.
    let ordered = got.iter().rev().find_map(|c| match c {
        HudCommand::Depth(d) => Some(*d),
        _ => None,
    });
    assert!(
        ordered.is_some_and(|d| (d - 20.0).abs() < 1.0),
        "depth drag: {got:?}"
    );
    let depth0 = p.keel_depth;
    run.give_and_run(&got, 90);
    let snap = Snapshot::capture(&run.session.state);
    let p = snap.player.as_ref().unwrap();
    println!(
        "ordered depth {:.1} m, keel depth {depth0:.1} -> {:.1} m",
        p.ordered_depth, p.keel_depth
    );
    assert!((p.ordered_depth - 20.0).abs() < 1.0);
    assert!(
        p.keel_depth > depth0 + 3.0,
        "the boat dives: {depth0} -> {}",
        p.keel_depth
    );

    // A station button switches the station (a game operation, not an order).
    run.frame();
    let id = run
        .ghud
        .hud
        .item_named(&run.ghud.ui, "&Navigation map")
        .expect("stations column");
    let r = run.ghud.hud.item_rect(&run.ghud.ui, id).unwrap();
    let (x, y) = (r.x + r.w * 0.5, r.y + r.h * 0.5);
    let got = run.input(&[
        Input::PointerMoved { x, y },
        Input::PointerDown { x, y },
        Input::PointerUp { x, y },
    ]);
    assert!(
        got.contains(&HudCommand::Station(Station::NavigationMap)),
        "station button: {got:?}"
    );
    println!("HUD session done in {:.2?}", t.elapsed());
}

/// OAE's HUD clock (dial types 8 and 9: hours, minutes and the seconds hand) shows the
/// HUD clock and turns as the game runs. `#[ignore]`, needs `OPENSH_DATA_OAE`.
#[test]
#[ignore]
fn real_hud_oae_clock_hands_turn() {
    let Some(root) = opensh_testkit::data_root("OPENSH_DATA_OAE") else {
        eprintln!("OPENSH_DATA_OAE not set; skipped");
        return;
    };
    let vfs = open_vfs(&[root]).unwrap();
    let hands: Vec<_> = opensh_ui::dials::load(&vfs)
        .into_iter()
        .filter(|d| {
            matches!(
                DialKind::of(d.kind),
                DialKind::ClockHour | DialKind::ClockMinute
            )
        })
        .collect();
    assert_eq!(hands.len(), 3, "OAE's clock has three hands: {hands:?}");
    let session = Session::new(load_scenario(&vfs, None, "slice", 1).unwrap()).unwrap();
    let ghud = GameHud::load(vfs.roots(), "en").unwrap();
    let mut run = Run {
        session,
        ghud,
        view: View::default(),
        station: Station::CommandRoom,
    };
    let angles = |run: &Run| -> Vec<f32> {
        hands
            .iter()
            .map(|d| run.ghud.hud.state().angle(d.needle))
            .collect()
    };
    run.frame();
    let before = angles(&run);
    // Each hand stands at the HUD clock's value on its own face.
    let clock = run.ghud.hud.model().clock;
    for (d, &a) in hands.iter().zip(&before) {
        let v = match DialKind::of(d.kind) {
            DialKind::ClockHour => clock.rem_euclid(86_400.0) / 3600.0,
            _ => clock.rem_euclid(3600.0) / 60.0,
        };
        assert!(
            (a - d.angle(v as f32)).abs() < 0.01,
            "{}: {a} at clock {clock}",
            d.name
        );
    }
    run.give_and_run(&[], 90);
    run.frame();
    let after = angles(&run);
    println!("clock hands {before:?} -> {after:?}");
    for ((d, a0), a1) in hands.iter().zip(&before).zip(&after) {
        assert!(
            (a1 - a0).abs() > 0.1,
            "{} does not turn: {a0} -> {a1}",
            d.name
        );
    }
}

/// The teaching overlays are presentation only (`documentation/game/teaching.md`): the stock
/// Torpedoes course run as an exam with its lesson watching every second ends in the same
/// state (hash) and with the same exam result as the same run without it, and the lesson
/// moves on by what the run shows. `#[ignore]`, needs `OPENSH_DATA`.
#[test]
#[ignore]
fn real_hud_teaching_leaves_the_course_unchanged() {
    use opensh_hud::teach::{LessonSet, Observed, Teacher};
    use opensh_ui::screens::academy::{AcademyRules, COURSES, load_course};
    let Some(root) = stock_root() else {
        eprintln!("OPENSH_DATA not set; skipped");
        return;
    };
    let vfs = open_vfs(&[root]).unwrap();
    let course = COURSES.iter().position(|&c| c == "Torpedoes").unwrap();
    let mission = load_course(&vfs, course, "en", &|_| true)
        .mission
        .expect("the stock Torpedoes course");
    let launch = opensh_ui::screens::MissionLaunch {
        mission,
        boat: None,
        realism: [false; opensh_ui::settings::REALISM_OPTIONS],
        exam: Some(course),
        course: Some(course),
    };
    let script = opensh::script::parse(
        "t=0:periscope; t=0:telegraph third; t=40:periscope up; t=60:tdc lock; \
         t=70:tdc stadimeter; t=80:tdc send; t=100:fire",
    )
    .unwrap();
    let seconds = 240;
    let run = |teach: bool| {
        let loaded = opensh::menu::load_launch(&vfs, &launch, 7).unwrap();
        let mut session = Session::new(loaded.scenario).unwrap();
        let mut teacher = Teacher::new(LessonSet::Course(course)).unwrap();
        for s in 0..seconds {
            let from = opensh_sim::Tick(s * u64::from(TICKS_PER_SECOND));
            let to = opensh_sim::Tick((s + 1) * u64::from(TICKS_PER_SECOND));
            let due: Vec<_> = script
                .iter()
                .filter(|e| e.at >= from && e.at < to)
                .cloned()
                .collect();
            session.run(&due, u64::from(TICKS_PER_SECOND), |_| 0.0);
            if teach {
                let snap = Snapshot::capture(&session.state);
                let mut look = Observed::of_snapshot(&snap, &[]);
                look.station = Some(Station::AttackPeriscope);
                look.notepad_range = session.attack.notepad.range;
                look.identified = session.attack.notepad.ship.is_some();
                teacher.observe(look);
            }
        }
        let hash = opensh::replay::state_hash(&session.state);
        let result = opensh_sim::mission::debrief::Debriefing::of(&session.state, None)
            .map(|d| AcademyRules::load(&vfs).result(course, &opensh::modes::exam_outcome(&d)));
        (hash, result, teacher.step_index())
    };
    let (plain_hash, plain, _) = run(false);
    let (taught_hash, taught, step) = run(true);
    println!("hash {plain_hash:08x}, result {plain:?}, lesson at step {step}");
    assert_eq!(
        taught_hash, plain_hash,
        "the same state with the lesson watching"
    );
    assert_eq!(taught, plain, "the same exam result");
    assert!(
        step >= 2,
        "the lesson moved on: at the periscope, raised ({step})"
    );
}
