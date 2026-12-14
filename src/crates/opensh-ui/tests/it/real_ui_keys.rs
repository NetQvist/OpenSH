//! The HUD's parts the key table's last commands open, on real data (`#[ignore]`): the
//! console page (`Page Console`, the data's `Console`) and the typed value box on the
//! boat's dials by their data command (`Set_depth`, `Set_course`, ...), with stills in
//! `tools/local/keyspages/<set>-<what>.png` (repository root). Run with
//! `python tools/test.py area ui_keys -p opensh-ui`.

use crate::common::data;

use opensh_ui::hud::{Hud, HudModel, Station, Telegraph};
use opensh_ui::placement::Viewport;
use opensh_ui::screens::Input;
use opensh_ui::state::Key;
use opensh_ui::tree::CanvasPolicy;
use opensh_ui::{Ui, raster};

const W: u32 = 1920;
const H: u32 = 1080;

fn model() -> HudModel {
    HudModel {
        station: Station::CommandRoom,
        clock: 13.0 * 3600.0 + 47.0 * 60.0,
        compression: 1,
        heading: 62.0,
        ordered_course: Some(87.0),
        speed: 4.0,
        telegraph: Telegraph::Standard,
        answered_telegraph: Telegraph::Standard,
        depth: 4.0,
        periscope_depth: 11.0,
        ..Default::default()
    }
}

fn shot(ui: &mut Ui, hud: &mut Hud, label: &str, what: &str) {
    let list = hud.draw(ui, Viewport::new(W, H));
    let img = raster::rasterize(&list, &ui.textures, W, H, [40, 60, 72, 255]);
    let dir = data::repo_root().join("tools/local/keyspages");
    std::fs::create_dir_all(&dir).expect("output folder");
    let path = dir.join(format!("{label}-{what}.png"));
    opensh_app::image_io::save_image(&path, &img).expect("still");
}

/// Every set's layout has the console page: Scroll Lock's page shows over the HUD, takes
/// the typed line and hands it over on Enter; Escape closes it.
#[test]
#[ignore]
fn real_ui_keys_console() {
    data::par_data_sets(|label, vfs| {
        let mut ui = Ui::load(vfs, "en", CanvasPolicy::Auto).expect("layout");
        let mut hud = Hud::new(&ui);
        assert!(hud.has_console(), "{label}");
        hud.update(&ui, model());
        hud.draw(&mut ui, Viewport::new(W, H));
        hud.set_console(true);
        hud.console_print("Console: help, commands, time <n>, clear");
        for t in ["Crash", "_dive"] {
            assert!(hud.handle(&ui, &Input::Text(t.into())));
        }
        assert!(hud.handle(&ui, &Input::Key(Key::Enter)));
        assert_eq!(
            hud.take_console_line().as_deref(),
            Some("Crash_dive"),
            "{label}"
        );
        hud.handle(&ui, &Input::Text("time 8".into()));
        hud.update(&ui, model());
        shot(&mut ui, &mut hud, label, "console");
        assert!(hud.handle(&ui, &Input::Key(Key::Escape)));
        assert!(!hud.console_open(), "{label}");
    });
}

/// The value commands open the typed box on the shown dial that sends them (the data's
/// `Cmd` in `Menu/cfg/Dials.cfg`): the depth gauge at the command room.
#[test]
#[ignore]
fn real_ui_keys_dial_entry_by_command() {
    data::par_data_sets(|label, vfs| {
        let mut ui = Ui::load(vfs, "en", CanvasPolicy::Auto).expect("layout");
        let mut hud = Hud::new(&ui);
        let mut opened = Vec::new();
        for (station, cmd) in [
            (Station::CommandRoom, "set_depth"),
            (Station::CommandRoom, "set_course"),
            (Station::CommandRoom, "set_speed"),
            (Station::CommandRoom, "set_rudder"),
            (Station::CommandRoom, "set_telegraph_by_off"),
        ] {
            let mut m = model();
            m.station = station;
            hud.update(&ui, m.clone());
            hud.draw(&mut ui, Viewport::new(W, H));
            if hud.open_dial_entry_for(&ui, cmd) {
                opened.push(cmd);
                hud.update(&ui, m);
                shot(&mut ui, &mut hud, label, &format!("dial-{cmd}"));
                hud.handle(&ui, &Input::Key(Key::Escape));
            }
        }
        eprintln!("{label}: typed boxes by command: {opened:?}");
        assert!(
            !opened.is_empty(),
            "{label}: no dial of the value commands shown"
        );
    });
}
