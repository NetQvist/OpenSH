//! The gun sounds of an escort engaging the surfaced boat, per data set (`#[ignore]`;
//! `OPENSH_DATA`, `OPENSH_DATA_OAE`, `OPENSH_DATA_GWX`, relative roots resolved against
//! `src/`). The escort class with the most firing mounts (cfg `UnitType` 3–4) lies stopped
//! broadside 900 m from the stopped, surfaced boat for 90 s; the listener is on the bridge.
//! Each round's report is mapped as the game does (`sound_map::report_sound` from the
//! gun's muzzle effect, `CombatView::gun_reports`) and passed through the one-shot gate
//! (`opensh_audio::limit`) with the table's lengths, radii and priorities. Prints, per set,
//! the reports per sound and the voices: started per second and sounding at once, without
//! the gate and with the old mapping (every ship gun the big gun's report) against the
//! gate. Checks that light flak sounds the machine-gun report, that the gate caps the
//! voices and that every report the data names is in the table.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use glam::DVec3;
use opensh::combat::CombatView;
use opensh::sound_map::{self, CueContext};
use opensh::unit_sounds::Listening;
use opensh_audio::limit::{Decision, LimitSettings, OneShot, OneShotLimiter};
use opensh_audio::{SoundBank, SoundFiles};
use opensh_sim::data::UnitCatalog;
use opensh_sim::guns::GunRole;
use opensh_sim::state::ClassParams;
use opensh_sim::{
    Body, Command, Order, Side, SimEventKind, Snapshot, TICKS_PER_SECOND, UnitKind, step,
};
use opensh_vfs::Vfs;

fn data_sets() -> Vec<(&'static str, PathBuf)> {
    let mut out = Vec::new();
    for (label, var) in [
        ("stock", "OPENSH_DATA"),
        ("oae", "OPENSH_DATA_OAE"),
        ("gwx", "OPENSH_DATA_GWX"),
    ] {
        if let Some(root) = std::env::var_os(var) {
            let mut root = PathBuf::from(root);
            if root.is_relative() {
                root = Path::new(env!("CARGO_MANIFEST_DIR"))
                    .join("../..")
                    .join(root);
            }
            out.push((label, root));
        }
    }
    if out.is_empty() {
        eprintln!("skipped: set OPENSH_DATA (and optionally OPENSH_DATA_OAE/_GWX)");
    }
    out
}

const DATE: u32 = 19420601;
const SECONDS: u64 = 90;

/// Voices of one-shots: start and end times.
#[derive(Default)]
struct Voices {
    spans: Vec<(f64, f64)>,
}

impl Voices {
    fn peak(&self) -> usize {
        let mut edges: Vec<(f64, i32)> = self
            .spans
            .iter()
            .flat_map(|&(a, b)| [(a, 1), (b, -1)])
            .collect();
        edges.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
        let mut n = 0i32;
        let mut peak = 0;
        for (_, d) in edges {
            n += d;
            peak = peak.max(n);
        }
        peak as usize
    }

    fn per_second(&self) -> f64 {
        self.spans.len() as f64 / SECONDS as f64
    }
}

#[test]
#[ignore = "needs OPENSH_DATA"]
fn real_gun_audio_escort_engagement() {
    for (label, root) in data_sets() {
        let vfs = Arc::new(Vfs::new([root]).expect("data root readable"));
        let files: Arc<dyn SoundFiles> = vfs.clone();
        let bank = SoundBank::open(files).expect("sound table");
        let effect_sounds = sound_map::particle_sounds(bank.defs().iter().map(|d| d.name.as_str()));
        // The escort class with the most firing mounts on the date.
        let catalog = UnitCatalog::build(&vfs);
        let mut best = None;
        for entry in catalog.entries() {
            if entry.kind != UnitKind::Ship {
                continue;
            }
            let Ok(class) = catalog.load(&vfs, &entry.class_name) else {
                continue;
            };
            let ClassParams::Ship(p) = &class.params else {
                continue;
            };
            if !(3..=4).contains(&p.unit_type) {
                continue;
            }
            let (lib, _) = catalog.combat_libraries(&vfs);
            let n = lib
                .unit_guns(&vfs, &class.model, DATE, None)
                .iter()
                .filter(|g| g.fires())
                .count();
            if best.as_ref().is_none_or(|(m, _)| n > *m) {
                best = Some((n, class));
            }
        }
        let (n, class) = best.expect("an escort class");
        let mut state = opensh_sim::mission::slice_scenario(&vfs, 1)
            .expect("slice scenario")
            .state;
        let boat = state.player().expect("boat");
        for id in state.ids().filter(|&id| id != boat).collect::<Vec<_>>() {
            state.bodies[id.index()].position = DVec3::new(0.0, 0.0, 80_000.0);
        }
        state.bodies[boat.index()].position = DVec3::ZERO;
        state.bodies[boat.index()].speed = 0.0;
        let c = state.add_class(class.clone());
        let ship = state.spawn(
            "escort",
            UnitKind::Ship,
            Side::Allies,
            c,
            false,
            Body {
                position: DVec3::new(0.0, 0.0, -900.0),
                heading: std::f64::consts::FRAC_PI_2,
                ..Body::default()
            },
        );
        state
            .ai
            .set_route(ship, opensh_sim::ai::Route::new(Vec::new(), 0.0));
        opensh_sim::guns::equip_units(&vfs, &mut state, DATE, &[ship]);
        let mut events = Vec::new();
        step(
            &mut state,
            &[
                Order {
                    unit: ship,
                    command: Command::Speed(0.0),
                },
                Order {
                    unit: boat,
                    command: Command::Speed(0.0),
                },
            ],
            &mut events,
        );
        let mut limiter = OneShotLimiter::new(LimitSettings::default());
        let (mut raw_old, mut raw_new, mut gated) =
            (Voices::default(), Voices::default(), Voices::default());
        let mut by_sound: BTreeMap<(String, &'static str), usize> = BTreeMap::new();
        let mut rounds = 0;
        for _ in 0..SECONDS * u64::from(TICKS_PER_SECOND) {
            events.clear();
            step(&mut state, &[], &mut events);
            if !state.units[boat.index()].alive {
                break;
            }
            let now = state.tick.seconds();
            let snap = Snapshot::capture(&state);
            let view = CombatView::capture(&state, &events);
            let ear = state.bodies[boat.index()].position + DVec3::Y * 5.0;
            let ctx = CueContext {
                player: Some((boat, state.bodies[boat.index()].position)),
                listening: Listening::Deck,
                pick: 0,
            };
            for e in &events {
                let SimEventKind::GunFired { unit, mount, .. } = e.kind else {
                    continue;
                };
                rounds += 1;
                let cue = sound_map::event_cues(e, &snap, &ctx)[0];
                let report = view
                    .gun_reports
                    .iter()
                    .find(|(k, _)| *k == (unit, mount))
                    .map(|(_, r)| r.clone())
                    .expect("a report for every gun that fired");
                let new = sound_map::report_sound(&report, &effect_sounds).to_string();
                let role = state.guns.mounts(unit)[usize::from(mount)].gun.role;
                let kind = match role {
                    GunRole::Surface => "surface",
                    GunRole::AntiAircraft => "light/AA",
                };
                *by_sound.entry((new.clone(), kind)).or_default() += 1;
                if role == GunRole::AntiAircraft && report.calibre < 0.045 {
                    assert!(
                        new.contains("MGun"),
                        "{label}: light gun {} sounds {new}",
                        report.calibre
                    );
                }
                let length = |name: &str| {
                    let id = bank.id(name).expect("the report is in the table");
                    let def = bank.def(id).unwrap();
                    let secs = bank.buffer(id).map_or(1.0, |b| b.duration()) / f64::from(def.pitch);
                    (secs, def.max_radius, def.priority)
                };
                let (old_len, ..) = length(cue.sound);
                raw_old.spans.push((now, now + old_len));
                let (len, radius, priority) = length(&new);
                raw_new.spans.push((now, now + len));
                let shot = OneShot {
                    sound: &new,
                    source: cue.source,
                    distance: cue.at.map(|p| (p - ear).length() as f32),
                    max_radius: radius,
                    priority,
                    duration: len as f32,
                };
                if !matches!(limiter.admit(&shot, now), Decision::Drop(_)) {
                    limiter.bind(opensh_audio::VoiceId(rounds));
                    gated.spans.push((now, now + len));
                }
            }
        }
        let s = limiter.stats();
        println!(
            "{label}: {} ({n} firing mounts), {rounds} rounds in {SECONDS} s",
            class.name
        );
        for ((sound, kind), count) in &by_sound {
            println!("    {kind:<9} {sound:<36} {count:>5}");
        }
        println!(
            "    voices without the gate, old mapping: {:.1} started/s, {} at once",
            raw_old.per_second(),
            raw_old.peak()
        );
        println!(
            "    voices without the gate, own reports: {:.1} started/s, {} at once",
            raw_new.per_second(),
            raw_new.peak()
        );
        println!(
            "    voices with the gate: {:.1} started/s, {} at once (merged per gun {}, per \
             sound {}, out of range {}, busy {}, replaced {})",
            gated.per_second(),
            gated.peak(),
            s.source_repeat,
            s.same_sound,
            s.out_of_range,
            s.busy,
            s.replaced
        );
        assert!(gated.peak() <= LimitSettings::default().max_one_shots);
        assert!(s.peak <= LimitSettings::default().max_one_shots);
    }
}
