//! The front-end flow on real data (ADR 0004): scripted clicks through main menu, single
//! missions, difficulty, options, video, sound, credits and the quit question, with a
//! screenshot of every step in `tools/local/ui-flow/<set>-NN-<step>.png` (repository
//! root). Ignored by default; run with
//! `cargo test -p opensh-ui --release --test real_ui_flow -- --ignored --nocapture`.

use crate::common::data;

use opensh_formats::menu::ItemId;
use opensh_ui::placement::Viewport;
use opensh_ui::screens::controls::{self, KeyRow};
use opensh_ui::screens::frontend::{MainMenu, strings};
use opensh_ui::screens::graphics;
use opensh_ui::screens::{Action, Input, ScreenStack};
use opensh_ui::tree::CanvasPolicy;
use opensh_ui::{Ui, raster};

const W: u32 = 1920;
const H: u32 = 1080;

struct Run {
    label: &'static str,
    ui: Ui,
    stack: ScreenStack,
    step: usize,
    actions: Vec<Action>,
}

impl Run {
    /// Draws (for hit-testing) and saves a screenshot.
    fn shot(&mut self, name: &str) {
        let list = self.stack.draw(&mut self.ui, Viewport::new(W, H));
        let img = raster::rasterize(&list, &self.ui.textures, W, H, [0, 0, 0, 255]);
        let dir = data::repo_root().join("tools/local/ui-flow");
        std::fs::create_dir_all(&dir).expect("output folder");
        self.step += 1;
        let path = dir.join(format!("{}-{:02}-{name}.png", self.label, self.step));
        opensh_app::image_io::save_image(&path, &img).expect("screenshot");
        let lit = img.pixels.chunks_exact(4).filter(|p| p[0] > 30).count();
        assert!(
            lit > (W * H / 20) as usize,
            "[{}] {name}: screen nearly black",
            self.label
        );
    }

    fn draw(&mut self) {
        self.stack.draw(&mut self.ui, Viewport::new(W, H));
    }

    fn click(&mut self, id: ItemId, what: &str) {
        self.draw();
        let out = self
            .stack
            .click_item(&mut self.ui, id)
            .unwrap_or_else(|| panic!("[{}] {what} not on screen", self.label));
        self.actions.extend(out);
    }

    fn click_text(&mut self, text: u32, what: &str) {
        self.draw();
        let id = self
            .stack
            .item_by_text(&self.ui, text)
            .unwrap_or_else(|| panic!("[{}] no item with string {text} ({what})", self.label));
        self.click(id, what);
    }

    fn named(&mut self, name: &str) -> ItemId {
        self.draw();
        self.stack
            .item_named(&self.ui, name)
            .unwrap_or_else(|| panic!("[{}] no item {name}", self.label))
    }

    fn back(&mut self) {
        let out = self
            .stack
            .handle(&mut self.ui, Input::Key(opensh_ui::state::Key::Escape));
        self.actions.extend(out);
    }

    fn expect_screen(&self, name: &str) {
        assert_eq!(self.stack.current(), name, "[{}]", self.label);
    }
}

#[test]
#[ignore]
fn real_ui_flow_front_end() {
    data::par_data_sets(|label, vfs| {
        let t = std::time::Instant::now();
        let data = data::front_end_data(&vfs, "en");
        let missions = data.missions.len();
        let realism_normal = data.realism.percentage(&data.settings.realism);
        let realistic = data.realism.preset(opensh_ui::settings::Preset::Realistic);
        let mut ui = Ui::load(vfs, "en", CanvasPolicy::Auto).expect("layout");
        let stack = ScreenStack::new(&mut ui, data, Box::new(MainMenu));
        let mut r = Run {
            label,
            ui,
            stack,
            step: 0,
            actions: Vec::new(),
        };
        r.stack.handle(&mut r.ui, Input::Tick(4.0));
        r.shot("main-menu");

        // Single missions: sub-menu, list, a second mission, difficulty, start.
        r.click_text(strings::SINGLE_MISSION, "SINGLE MISSION");
        r.expect_screen("single mission menu");
        r.shot("single-mission-menu");
        r.click_text(strings::SINGLE_MISSIONS, "SINGLE MISSIONS");
        r.expect_screen("single missions");
        r.shot("single-missions");
        assert!(missions > 0, "[{label}] missions listed");
        let list = ItemId(0x6600_0004);
        r.draw();
        let rect = r.stack.item_rect(list, &r.ui).expect("mission list drawn");
        let rows = 12.0;
        let row_h = rect.h / rows;
        r.actions.extend(
            r.stack
                .click_at(&mut r.ui, rect.x + 20.0, rect.y + row_h * 1.5)
                .unwrap(),
        );
        assert_eq!(
            r.stack.state().unwrap().selected_row(list),
            Some(1.min(missions - 1)),
            "[{label}] second mission selected"
        );
        r.stack.handle(
            &mut r.ui,
            Input::Wheel {
                x: rect.x + 20.0,
                y: rect.y + 20.0,
                lines: 3,
            },
        );
        r.shot("mission-selected");
        r.click_text(strings::CHANGE_REALISM, "Change Realism");
        r.expect_screen("difficulty settings");
        // Hover an option: its description shows.
        r.draw();
        let first_option = r
            .stack
            .item_by_text(&r.ui, opensh_ui::settings::REALISM_LABEL)
            .expect("realism option");
        let (x, y) = r.stack.item_center(first_option, &r.ui).unwrap();
        r.stack.handle(&mut r.ui, Input::PointerMoved { x, y });
        r.shot("difficulty");
        // A preset ticks its boxes at once; ACCEPT asks first (observed).
        r.click_text(strings::EASY + 3, "REALISTIC");
        assert!(
            r.stack.dialog().is_none(),
            "[{label}] preset applies at once"
        );
        r.shot("difficulty-realistic");
        r.click_text(strings::ACCEPT, "ACCEPT");
        assert!(r.stack.dialog().is_some(), "[{label}] accept asks first");
        r.shot("difficulty-confirm");
        r.draw();
        let yes = r.stack.dialog_button(&r.ui, 0).unwrap();
        r.click(yes, "Yes");
        assert!(r.stack.dialog().is_none());
        r.expect_screen("single missions");
        let accepted = r.actions.iter().rev().find_map(|a| match a {
            Action::SettingsChanged(s) => Some(s.realism),
            _ => None,
        });
        assert_eq!(accepted, Some(realistic), "[{label}] realistic accepted");
        r.shot("single-missions-realistic");
        r.click(ItemId(0x6600_0002), "Start");
        let launch = r.actions.iter().find_map(|a| match a {
            Action::StartMission(l) => Some(l.clone()),
            _ => None,
        });
        let launch = launch.unwrap_or_else(|| panic!("[{label}] start emitted"));
        assert!(launch.mission.path.to_ascii_lowercase().ends_with(".mis"));
        println!(
            "[{label}] {missions} missions; start: 1 mission, boat {:?}; realism Normal {realism_normal} %",
            launch.boat.as_ref().map(|b| b.label())
        );
        r.back();
        r.back();
        r.expect_screen("main menu");

        // Options: a language step, video (check box, slider), sound (knob).
        r.click_text(strings::OPTIONS, "OPTIONS");
        r.expect_screen("options");
        r.shot("options");
        let texts = r.named("Texts list");
        // The selector lists the text languages the set has (OAE: English only).
        let languages = r
            .stack
            .state()
            .unwrap()
            .list(texts)
            .map_or(0, |l| l.rows.len());
        assert!(languages > 0, "[{label}] text languages listed");
        let rect = r.stack.item_rect(texts, &r.ui).unwrap();
        r.actions.extend(
            r.stack
                .click_at(&mut r.ui, rect.right() - 4.0, rect.y + rect.h * 0.5)
                .unwrap(),
        );
        assert_eq!(
            r.stack.state().unwrap().selected_row(texts),
            Some(1.min(languages - 1)),
            "[{label}] the next text language"
        );
        r.shot("options-language");
        r.click_text(strings::VIDEO, "Video settings");
        r.expect_screen("video settings");
        r.click_text(strings::SYNCHRONIZED, "Synchronized");
        r.draw();
        let slider = r
            .stack
            .item_rect(ItemId(0x1D00_0006), &r.ui)
            .expect("slider drawn");
        let (sx, sy) = (slider.x + slider.w * 0.5, slider.y + slider.h * 0.5);
        r.stack
            .handle(&mut r.ui, Input::PointerDown { x: sx, y: sy });
        r.stack.handle(&mut r.ui, Input::PointerUp { x: sx, y: sy });
        r.shot("video");
        r.click_text(strings::APPLY, "Apply");
        let video = r.actions.iter().rev().find_map(|a| match a {
            Action::SettingsChanged(s) => Some(s.video.clone()),
            _ => None,
        });
        let video = video.expect("video applied");
        assert!(video.vsync, "[{label}] synchronized ticked");
        assert!(
            (40..=60).contains(&video.particle_density),
            "[{label}] slider"
        );
        r.back();
        r.click_text(strings::SOUND, "Sound settings");
        r.expect_screen("sound settings");
        let knob = r.named("Value");
        let k = r.stack.item_rect(knob, &r.ui).unwrap();
        // Press on the knob's top edge: it turns to point straight up (half level).
        let (kx, ky) = (k.x + k.w * 0.5, k.y + 3.0);
        r.stack
            .handle(&mut r.ui, Input::PointerDown { x: kx, y: ky });
        let dial = {
            let st = r.stack.state().unwrap();
            st.angle(knob)
        };
        r.stack.handle(&mut r.ui, Input::PointerUp { x: kx, y: ky });
        assert!(
            dial.abs() < 30.0,
            "[{label}] knob follows the pointer ({dial})"
        );
        r.shot("sound");
        r.back();

        // Controls (OpenSH's page): a new key for the first command, applied.
        let row = |c: &str, k: &str| KeyRow {
            command: c.into(),
            text: None,
            keys: vec![k.into()],
            defaults: vec![k.into()],
        };
        r.stack.data.keys = vec![row("Dive", "D"), row("Surface", "S")];
        r.click(ItemId(controls::OPEN_BUTTON), "Controls");
        r.expect_screen("controls");
        let list = r.named("Controls list");
        let rect = r.stack.item_rect(list, &r.ui).unwrap();
        r.actions.extend(
            r.stack
                .click_at(&mut r.ui, rect.x + 30.0, rect.y + rect.h / 26.0)
                .unwrap(),
        );
        let change = r.named("Change key");
        r.click(change, "Change key");
        r.stack.handle(&mut r.ui, Input::Chord("Shift+F5".into()));
        let apply = r.named("Apply");
        r.click(apply, "Apply");
        r.shot("controls");
        let keys = r.actions.iter().rev().find_map(|a| match a {
            Action::KeysChanged(k) => Some(k.clone()),
            _ => None,
        });
        assert_eq!(
            keys,
            Some(vec![(
                "Dive".to_string(),
                Some(vec!["Shift+F5".to_string()])
            )]),
            "[{label}] controls page"
        );
        r.back();

        // Graphics (OpenSH's page): the render scale one step up, applied.
        r.click(ItemId(graphics::OPEN_BUTTON), "Graphics");
        r.expect_screen("graphics");
        let list = r.named("Graphics list");
        let rect = r.stack.item_rect(list, &r.ui).unwrap();
        let row = graphics::Row::ALL
            .iter()
            .position(|&w| w == graphics::Row::RenderScale)
            .unwrap() as f32;
        // Row k's centre: the list shows 12 rows.
        let y = rect.y + rect.h * (row + 0.5) / 12.0;
        r.actions
            .extend(r.stack.click_at(&mut r.ui, rect.x + 30.0, y).unwrap());
        let next = r.named("Next");
        r.click(next, "Next");
        let apply = r.named("Apply");
        r.click(apply, "Apply");
        r.shot("graphics");
        let video = r.actions.iter().rev().find_map(|a| match a {
            Action::SettingsChanged(s) => Some(s.video.clone()),
            _ => None,
        });
        assert_eq!(
            video.map(|v| v.graphics.render_scale),
            Some(110),
            "[{label}] graphics page"
        );
        r.back();
        r.shot("options-after");
        r.back();
        r.expect_screen("main menu");

        r.click_text(strings::CREDITS, "CREDITS");
        r.expect_screen("credits");
        r.shot("credits");
        r.back();

        // Stubs come back.
        r.click_text(strings::CAREER, "CAREER");
        r.shot("career-stub");
        r.back();
        r.expect_screen("main menu");

        r.click_text(strings::EXIT, "EXIT GAME");
        assert!(r.stack.dialog().is_some());
        r.shot("quit-confirm");
        r.draw();
        let yes = r.stack.dialog_button(&r.ui, 0).unwrap();
        r.click(yes, "Yes");
        assert!(r.actions.contains(&Action::Quit), "[{label}] quit");
        println!(
            "[{label}] flow ok, {} screenshots, {:?}",
            r.step,
            t.elapsed()
        );
    });
}

#[test]
#[ignore]
fn real_ui_flow_dump_message() {
    data::par_data_sets(|label, vfs| {
        let ui = Ui::load(vfs, "en", CanvasPolicy::Auto).expect("layout");
        let root = ui.tree.node(ItemId(0x1000_0000)).expect("message box");
        for n in ui.tree.subtree(root) {
            let i = &ui.tree.layout.items[n];
            println!(
                "[{label}] {:08X} {:?} {:?} rect {:?} text {:?} sc {:?} mats {}",
                i.id.0,
                i.kind,
                i.name,
                ui.tree.nodes[n].rect,
                i.text,
                i.states_colors,
                i.materials.len()
            );
        }
    });
}
