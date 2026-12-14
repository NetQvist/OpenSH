//! The interface in German (`documentation/game/languages.md`; group `real_ui`): with the
//! text language German the main menu's entries are the stock set's `de_menu.txt` strings
//! and OpenSH's own lines its German table; the picture goes to
//! `tools/local/lang/main-menu-de.jpg`.

use crate::common::data;

use opensh_formats::lines::{OWN_FIRST, built_in_for, display_part};
use opensh_formats::menu::StringTable;
use opensh_ui::placement::Viewport;
use opensh_ui::screens::ScreenStack;
use opensh_ui::screens::frontend::{MainMenu, strings};
use opensh_ui::tree::CanvasPolicy;
use opensh_ui::{Ui, raster};

#[test]
#[ignore]
fn real_ui_main_menu_in_german() {
    let Some((label, vfs)) = data::data_sets().into_iter().find(|(l, _)| *l == "stock") else {
        return;
    };
    let file = StringTable::parse(&vfs.read("data/Menu/de_menu.txt").expect("German table"));
    let fe = data::front_end_data(&vfs, "de");
    let mut ui = Ui::load(vfs, "de", CanvasPolicy::Auto).expect("layout");
    for id in [strings::CAREER, strings::OPTIONS, strings::EXIT] {
        let want = opensh_ui::format::first_alternative(file.get(id).unwrap());
        assert_eq!(ui.menu_string(id), want.trim_end(), "{label}: string {id}");
    }
    let own = built_in_for("de").unwrap().get(OWN_FIRST).map(display_part);
    assert_eq!(
        Some(ui.menu_string(OWN_FIRST).as_str()),
        own,
        "own line in German"
    );
    let mut stack = ScreenStack::new(&mut ui, fe, Box::new(MainMenu));
    let (w, h) = (1280, 720);
    let list = stack.draw(&mut ui, Viewport::new(w, h));
    let img = raster::rasterize(&list, &ui.textures, w, h, [0, 0, 0, 255]);
    let dir = data::repo_root().join("tools/local/lang");
    std::fs::create_dir_all(&dir).expect("output folder");
    opensh_app::image_io::save_image(&dir.join("main-menu-de.jpg"), &img).expect("screenshot");
}
