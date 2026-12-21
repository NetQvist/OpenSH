//! The sound station on the stock, OAE and GWX data (`#[ignore]`, `OPENSH_DATA`,
//! `OPENSH_DATA_OAE`, `OPENSH_DATA_GWX`; each set skipped if unset;
//! `documentation/game/sound.md`, "Hydrophone station"):
//! - the rooms: every boat type has the hydrophone's eye point (camera 22); the room parts
//!   that turn it map (the dials with a hydrophone command become grips at camera 22, the
//!   type 2 room's buttons and GWX's object turn the dial), and the bearing dials show the
//!   station's bearing;
//! - the page: the interior page's notepad loads from the layout and shows the dial's
//!   bearing and the picked type; its `Next type` and `Accept` give their page orders;
//! - the sound: in the slice, submerged, the headphones play the merchant the hydrophone
//!   hears; turned to its bearing it is louder than turned away (the headphones' gain and
//!   the rendered mix);
//! - the hydrophone block: OAE reads its block depths by boat type (profile `[SENSORS]
//!   HydrophoneBlockDepth`), stock and GWX have none.

use opensh::hydrophone::{CAMERA_HYDROPHONE, DIAL_BEARING, Grip, HydrophoneStation};
use opensh::keymap::{HydrophoneTurn, KeyOp, Resolved, command_resolved};
use opensh::room_pick::{Target, dial_grips, target_of};
use opensh_assets::AssetCache;
use opensh_assets::interior::{self, Interior, InteriorState};
use opensh_testkit::{SETS, data_root, par_sets};
use opensh_vfs::Vfs;

/// The set's root folder by its label.
fn root_of(label: &str) -> std::path::PathBuf {
    let var = SETS.iter().find(|s| s.0 == label).unwrap().1;
    data_root(var).unwrap()
}

#[test]
#[ignore = "needs OPENSH_DATA / OPENSH_DATA_OAE / OPENSH_DATA_GWX"]
fn real_hydrophone_room_parts_map() {
    par_sets(|label, vfs: &Vfs| {
        let mut cache = AssetCache::new();
        let mut grips = 0;
        let mut buttons = 0;
        for boat in interior::boat_types(vfs) {
            let rooms: Vec<Interior> = interior::rooms_of(vfs, &boat)
                .into_iter()
                .map(|r| Interior::load(vfs, &mut cache, &boat, r).unwrap())
                .collect();
            assert!(
                rooms
                    .iter()
                    .any(|r| r.eye_by_camera(CAMERA_HYDROPHONE).is_some()),
                "{label} type {boat}: no hydrophone eye point"
            );
            for room in &rooms {
                for g in dial_grips(room) {
                    assert_eq!(g.cameras, vec![CAMERA_HYDROPHONE]);
                    assert!(matches!(g.target, Some(Target::Hydrophone(_))));
                    assert!(
                        room.eye_by_camera(CAMERA_HYDROPHONE).is_some(),
                        "{label} type {boat} {:?}: a grip in a room without the eye",
                        room.room
                    );
                    grips += 1;
                }
                for d in room.dials.iter().filter(|d| !d.command.is_empty()) {
                    println!(
                        "{label} type {boat} {:?}: dial {} type {} {:?} {:?} -> {:?}",
                        room.room,
                        d.name,
                        d.kind,
                        d.command,
                        d.bounds.is_some(),
                        Grip::of_command(&d.command)
                    );
                }
                // The bearing dials show the station's bearing.
                let mut station = HydrophoneStation::default();
                station.turn(90.0);
                let (by_type, by_command) = station.dial_values();
                let state = InteriorState {
                    by_type,
                    by_command,
                    ..InteriorState::default()
                };
                for d in room.dials.iter().filter(|d| d.kind == DIAL_BEARING) {
                    let shown = d.display_for(state.value(d).unwrap());
                    let want = d.display.x + 0.25 * (d.display.y - d.display.x);
                    assert!(
                        (shown - want).abs() < 0.5,
                        "{label} type {boat}: dial {} shows {shown} for 90°",
                        d.name
                    );
                }
                // The objects that turn the hydrophone.
                for c in &room.clickables {
                    let name = c.focusable.command.to_ascii_lowercase();
                    if name.starts_with("sonar_rotate") || name == "rotate_hydrophone" {
                        let t = target_of(&c.focusable);
                        println!("{label} type {boat}: {:?} -> {t:?}", c.focusable.command);
                        assert!(
                            matches!(
                                command_resolved(&name),
                                Some(Resolved::Op(KeyOp::Hydrophone(HydrophoneTurn::Bearing(_))))
                            ),
                            "{label}: {name}"
                        );
                        assert!(t.is_some(), "{label} type {boat}: {name} leads nowhere");
                        buttons += 1;
                    }
                }
            }
        }
        println!("{label}: {grips} grips, {buttons} turning buttons");
        // Stock: the bearing hand wheel and the volume knob of types 2 (its command room),
        // 7, 9 and 21; the buttons of type 2.
        if label == "stock" {
            assert!(grips >= 8, "{label}: {grips} grips");
            assert!(buttons >= 2, "{label}: {buttons} buttons");
        }
        assert!(grips + buttons > 0, "{label}: nothing turns the hydrophone");
    });
}

#[test]
#[ignore = "needs OPENSH_DATA / OPENSH_DATA_OAE / OPENSH_DATA_GWX"]
fn real_hydrophone_page_loads() {
    use opensh_ui::hud::{Hud, HudModel, HydrophoneNotes, PageCommand, Station};
    use opensh_ui::screens::Input;
    par_sets(|label, _| {
        let ui_vfs = opensh::session::open_vfs(&[root_of(label)]).unwrap();
        let mut ui =
            opensh_ui::Ui::load(ui_vfs, "en", opensh_ui::tree::CanvasPolicy::Auto).expect("layout");
        let mut hud = Hud::new(&ui);
        let model = HudModel {
            station: Station::RadioRoom,
            hydrophone: Some(HydrophoneNotes {
                bearing_deg: 45,
                type_string: 821,
            }),
            ..Default::default()
        };
        hud.update(&ui, model);
        let viewport = opensh_ui::placement::Viewport::new(1024, 768);
        let list = hud.draw(&mut ui, viewport);
        let warship = ui.strings.get(821).unwrap().trim().to_string();
        let rect = |name: &str| {
            let id = hud
                .item_named(&ui, name)
                .unwrap_or_else(|| panic!("{label}: no {name}"));
            assert!(
                list.placed
                    .iter()
                    .any(|p| ui.tree.layout.items[p.node].id == id),
                "{label}: {name} not drawn"
            );
            (id, hud.item_rect(&ui, id).unwrap())
        };
        let (bearing, _) = rect("Bearing val");
        let (kind, _) = rect("Type val");
        assert_eq!(hud.state().text(bearing), Some("045"), "{label}");
        assert_eq!(hud.state().text(kind), Some(warship.as_str()), "{label}");
        let buttons = [
            (
                "Next type",
                PageCommand::HydrophoneNextType,
                rect("Next type").1,
            ),
            ("Accept", PageCommand::HydrophoneAccept, rect("Accept").1),
        ];
        for (name, want, r) in buttons {
            let (x, y) = (r.x + r.w * 0.5, r.y + r.h * 0.5);
            hud.handle(&ui, &Input::PointerMoved { x, y });
            hud.handle(&ui, &Input::PointerDown { x, y });
            hud.handle(&ui, &Input::PointerUp { x, y });
            assert_eq!(hud.take_page_commands(), vec![want], "{label}: {name}");
        }
        println!("{label}: the notepad shows {warship} 045");
        // Away from the station: no notepad.
        hud.update(
            &ui,
            HudModel {
                station: Station::RadioRoom,
                ..Default::default()
            },
        );
        hud.draw(&mut ui, viewport);
        assert!(hud.item_named(&ui, "Bearing val").is_none(), "{label}");
    });
}

#[test]
#[ignore = "needs OPENSH_DATA / OPENSH_DATA_OAE / OPENSH_DATA_GWX"]
fn real_hydrophone_turning_raises_the_sound() {
    use opensh::session::{Session, load_scenario, open_vfs};
    use opensh::view::View;
    use opensh_gamesound::audio::{AudioOptions, GameAudio, Headphones, Output};
    use opensh_gamesound::events::EventLog;
    use opensh_sim::{SimEvent, Snapshot, UnitId};
    const RATE: u32 = 22_050;
    par_sets(|label, _| {
        let root = root_of(label);
        let vfs = open_vfs(std::slice::from_ref(&root)).unwrap();
        let scenario = load_scenario(&vfs, None, "slice", 1).unwrap();
        let mut session = Session::new(scenario).unwrap();
        let output = Output::Offline {
            path: None,
            sample_rate: RATE,
        };
        let options = AudioOptions {
            music: 0.0,
            ..AudioOptions::default()
        };
        let mut sound = GameAudio::open(&[root], &output, options, 1)
            .unwrap()
            .expect("a sound table");
        let view = View::default();
        // The loudest unit heard, chosen once heard; then 10 s on its bearing and 10 s
        // turned away.
        let mut target: Option<(UnitId, f64)> = None;
        let mut gains = [0.0f32; 2];
        let mut times = [0.0f64; 2];
        let mut observe = |snap: &Snapshot, events: &[SimEvent], log: &mut EventLog| {
            let t = snap.tick.seconds();
            let p = snap.player.as_ref().unwrap();
            let heading = snap.unit(p.id).unwrap().heading;
            if target.is_none()
                && t >= 40.0
                && let Some(s) = p
                    .hydrophone
                    .iter()
                    .max_by(|a, b| a.margin().total_cmp(&b.margin()))
            {
                target = Some((s.target, t));
            }
            let worn = target.and_then(|(id, from)| {
                let s = p.hydrophone.iter().find(|s| s.target == id)?;
                let rel = s.bearing - heading;
                let away = t - from >= 10.0;
                Some(Headphones {
                    bearing: if away {
                        rel + std::f64::consts::PI
                    } else {
                        rel
                    },
                    volume: 1.0,
                })
            });
            sound.set_headphones(worn);
            let ears = view.snapshot_ears(snap, true, |c| sound.camera_environment(c));
            sound.tick(ears, snap, events, log);
            if let Some((id, from)) = target {
                let g = sound
                    .headphone_gains()
                    .into_iter()
                    .find(|(u, _)| *u == id)
                    .map_or(0.0, |g| g.1);
                let phase = usize::from(t - from >= 10.0);
                if t - from < 20.0 {
                    gains[phase] = g;
                    times[phase] = t;
                }
            }
        };
        let script = opensh::script::parse("t=0:depth 30").unwrap();
        session.run_observed(&script, 90 * 20, |_| 0.0, Some(&mut observe));
        let (id, from) = target.unwrap_or_else(|| panic!("{label}: the hydrophone heard nothing"));
        let mix = sound.finish().unwrap().unwrap();
        let rms = |a: f64, b: f64| {
            let r = f64::from(mix.sample_rate);
            let s = &mix.samples[(a * r) as usize * 2..(b * r) as usize * 2];
            (s.iter().map(|x| f64::from(*x).powi(2)).sum::<f64>() / s.len() as f64).sqrt()
        };
        let (on, off) = (rms(from + 2.0, from + 9.5), rms(from + 12.0, from + 19.5));
        println!(
            "{label}: unit {} heard from {from:.0} s: gain {:.3} on its bearing, {:.3} away; \
             mix rms {on:.0} / {off:.0}",
            id.0, gains[0], gains[1]
        );
        assert!(gains[0] > 4.0 * gains[1], "{label}: {gains:?} at {times:?}");
        assert!(on > off, "{label}: rms {on:.0} on, {off:.0} away");
    });
}

#[test]
#[ignore = "needs OPENSH_DATA / OPENSH_DATA_OAE / OPENSH_DATA_GWX"]
fn real_hydrophone_block_depths() {
    use opensh::profile::{CompressionLimits, load_tuning};
    use opensh_app::profile::{self, ProfileId, ProfileSettings};
    par_sets(|label, vfs: &Vfs| {
        let p = profile::detect(vfs);
        let settings = ProfileSettings::built_in(p.id);
        let limits = CompressionLimits::load(vfs, &settings);
        let depths = load_tuning(vfs, &settings, &limits).hydrophone_block_depth;
        println!("{label}: hydrophone block depths {depths:?}");
        // II, VII, IX, XXI (m, keel; *reference*): only OAE blocks the player's hydrophone.
        let want = (p.id == ProfileId::Oae).then_some([7.7, 9.0, 9.5, 8.5]);
        assert_eq!(depths, want, "{label}");
    });
}
