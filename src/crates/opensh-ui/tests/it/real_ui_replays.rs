//! The replay pages on real data (`documentation/game/replays.md`, "In the menus"): the
//! pause menu's added "Save Replay" lies under the column's buttons without touching one,
//! in every set; the SINGLE MISSION menu's REPLAY entry opens the replay list where the
//! set's page is placed (stock, OAE) and is left out where it is not (GWX). Stills in
//! `tools/local/front/<set>-*.png` (repository root).

use crate::common::data;

use opensh_formats::menu::ItemId;
use opensh_ui::placement::Viewport;
use opensh_ui::screens::ScreenStack;
use opensh_ui::screens::frontend::SingleMissionMenu;
use opensh_ui::screens::replays::{ids, strings};
use opensh_ui::screens::saves::PauseMenu;
use opensh_ui::tree::CanvasPolicy;
use opensh_ui::{Ui, raster};

const W: u32 = 1024;
const H: u32 = 768;

fn shot(stack: &mut ScreenStack, ui: &mut Ui, name: &str) {
    let list = stack.draw(ui, Viewport::new(W, H));
    let img = raster::rasterize(&list, &ui.textures, W, H, [0, 0, 0, 255]);
    let dir = data::repo_root().join("tools/local/front");
    std::fs::create_dir_all(&dir).expect("output folder");
    opensh_app::image_io::save_image(&dir.join(format!("{name}.png")), &img).expect("still");
}

#[test]
#[ignore]
fn real_ui_replays_pages() {
    data::par_data_sets(|label, vfs| {
        let mut ui = Ui::load(vfs, "en", CanvasPolicy::Auto).expect("layout");
        // The pause menu: Save Replay under the column, clear of every button.
        let mut data = data::front_end_data(&ui.vfs, "en");
        data.game_running = true;
        let mut s = ScreenStack::new(&mut ui, data.clone(), Box::new(PauseMenu::default()));
        s.draw(&mut ui, Viewport::new(W, H));
        let save = s
            .item_rect(ItemId(ids::SAVE), &ui)
            .unwrap_or_else(|| panic!("[{label}] Save Replay placed"));
        let buttons: Vec<_> = [1923, 1924, 1925, 1926, 1928]
            .into_iter()
            .filter_map(|t| s.item_by_text(&ui, t))
            .filter_map(|id| s.item_rect(id, &ui))
            .collect();
        assert_eq!(buttons.len(), 5, "[{label}] the pause menu's buttons");
        for b in &buttons {
            assert!(save.y >= b.bottom() - 0.5, "[{label}] {save:?} under {b:?}");
        }
        assert!(save.bottom() <= H as f32, "[{label}] on screen: {save:?}");
        assert_eq!(
            s.item_by_text(&ui, strings::SAVE_REPLAY),
            Some(ItemId(ids::SAVE))
        );
        shot(&mut s, &mut ui, &format!("{label}-pause-save-replay"));
        // The SINGLE MISSION menu's entry and the list it opens.
        let mut s = ScreenStack::new(&mut ui, data, Box::new(SingleMissionMenu));
        s.draw(&mut ui, Viewport::new(W, H));
        let entry = s.item_rect(ItemId(ids::ENTRY), &ui);
        if label == "gwx" {
            assert!(entry.is_none(), "[{label}] the set empties its replay page");
            return;
        }
        assert!(entry.is_some(), "[{label}] the REPLAY entry");
        s.click_item(&mut ui, ItemId(ids::ENTRY));
        assert_eq!(s.current(), "replays", "[{label}]");
        shot(&mut s, &mut ui, &format!("{label}-replay-list"));
    });
}
