//! The multiplayer pages on a synthetic layout with the data's page and item names, ids
//! and string ids: the flow from MULTIPLAYER to the session room, the room's actions, the
//! results tables and the battle pages.

use super::*;
use crate::assets::{FontStore, TextureStore};
use crate::placement::Viewport;
use crate::screens::frontend::MainMenu;
use crate::screens::{FrontEndData, Input};
use crate::state::Key;
use crate::tree::{CanvasPolicy, UiTree};
use opensh_formats::menu::{MenuLayout, StringTable};
use opensh_vfs::Vfs;

/// One item: id, type, parent id, canvas rect (top-down), name, string, more keys.
type It = (u32, u32, u32, [f32; 4], &'static str, u32, &'static str);

const LIST: &str = "VisibleItems=10\r\n";

/// The pages: (page id byte, page name, items).
fn pages() -> Vec<(u8, &'static str, Vec<It>)> {
    let yes_no = "Materials=12\r\nMat 8=l.tga\r\nMat 10=r.tga\r\nTextID0=11\r\nTextID1=10\r\n";
    vec![
        (
            0x63,
            "Page main",
            vec![(
                0x6300_0005,
                1032,
                0x6300_0000,
                [0., 400., 200., 40.],
                "",
                5,
                "",
            )],
        ),
        (
            0x50,
            "Page Net Main",
            vec![
                (
                    0x5000_0001,
                    1032,
                    0x5000_0000,
                    [80., 490., 360., 40.],
                    "",
                    3001,
                    "",
                ),
                (
                    0x5000_0003,
                    1032,
                    0x5000_0000,
                    [80., 550., 360., 40.],
                    "",
                    3003,
                    "",
                ),
                (
                    0x5000_001C,
                    1032,
                    0x5000_0000,
                    [13., 662., 40., 40.],
                    "BackB",
                    0,
                    "",
                ),
                (
                    0x5001_0000,
                    1026,
                    0x5000_0000,
                    [0., 0., 1024., 768.],
                    "Player Name",
                    0,
                    "",
                ),
                (
                    0x5001_0004,
                    1035,
                    0x5001_0000,
                    [380., 244., 270., 35.],
                    "Name",
                    0,
                    "TextMaxLen=16\r\n",
                ),
                (
                    0x5001_0023,
                    1032,
                    0x5001_0000,
                    [675., 344., 54., 43.],
                    "OK",
                    12,
                    "",
                ),
                (
                    0x5001_0001,
                    1032,
                    0x5001_0000,
                    [285., 347., 109., 42.],
                    "Cancel",
                    88,
                    "",
                ),
            ],
        ),
        (
            0x51,
            "Page Net Lobby",
            vec![
                (
                    0x5100_0040,
                    1037,
                    0x5100_0000,
                    [115., 252., 758., 300.],
                    "Servers List",
                    0,
                    LIST,
                ),
                (
                    0x5100_0005,
                    1029,
                    0x5100_0000,
                    [114., 76., 300., 32.],
                    "Sort by",
                    3015,
                    "",
                ),
                (
                    0x5100_0003,
                    1029,
                    0x5100_0000,
                    [115., 210., 733., 32.],
                    "Server List",
                    0,
                    "",
                ),
                (
                    0x5100_0002,
                    1032,
                    0x5100_0000,
                    [605., 651., 269., 32.],
                    "Join",
                    3012,
                    "",
                ),
                (
                    0x5100_0001,
                    1032,
                    0x5100_0000,
                    [114., 651., 256., 32.],
                    "Create",
                    3011,
                    "",
                ),
                (
                    0x5100_0006,
                    1032,
                    0x5100_0000,
                    [392., 76., 300., 32.],
                    "GameMode",
                    3044,
                    "",
                ),
                (
                    0x5100_0007,
                    1032,
                    0x5100_0000,
                    [392., 116., 300., 32.],
                    "Difficulty",
                    3048,
                    "",
                ),
                (
                    0x5100_0008,
                    1032,
                    0x5100_0000,
                    [392., 156., 300., 32.],
                    "Ping",
                    3067,
                    "",
                ),
            ],
        ),
        (
            0x56,
            "Page Net Login",
            vec![
                (
                    0x5600_0004,
                    1035,
                    0x5600_0000,
                    [352., 286., 273., 35.],
                    "Password",
                    0,
                    "",
                ),
                (
                    0x5600_0023,
                    1032,
                    0x5600_0000,
                    [673., 379., 54., 43.],
                    "OK",
                    12,
                    "",
                ),
                (
                    0x5600_0001,
                    1032,
                    0x5600_0000,
                    [258., 379., 109., 42.],
                    "Cancel",
                    88,
                    "",
                ),
            ],
        ),
        (
            0x57,
            "Page Net SessionSettings",
            vec![
                (
                    0x5700_0002,
                    1035,
                    0x5700_0000,
                    [219., 230., 207., 33.],
                    "Server Name",
                    0,
                    "",
                ),
                (
                    0x5700_0001,
                    1035,
                    0x5700_0000,
                    [219., 280., 210., 33.],
                    "Password",
                    0,
                    "",
                ),
                (
                    0x5700_0005,
                    1035,
                    0x5700_0000,
                    [281., 331., 146., 32.],
                    "Players Number",
                    0,
                    "",
                ),
                (
                    0x5700_000C,
                    1041,
                    0x5700_0000,
                    [773., 231., 200., 32.],
                    "Game Difficulty",
                    0,
                    "Materials=12\r\nMat 8=l.tga\r\nMat 10=r.tga\r\nTextID0=2302\r\nTextID1=2303\r\nTextID2=2304\r\nTextID3=2305\r\n",
                ),
                (
                    0x5700_0018,
                    1041,
                    0x5700_0000,
                    [773., 281., 200., 32.],
                    "Game Mode",
                    0,
                    "Materials=12\r\nMat 8=l.tga\r\nMat 10=r.tga\r\nTextID0=360\r\nTextID1=3062\r\n",
                ),
                (
                    0x5700_000E,
                    1041,
                    0x5700_0000,
                    [773., 331., 200., 32.],
                    "In Game Chat",
                    0,
                    "Materials=12\r\nMat 8=l.tga\r\nMat 10=r.tga\r\nTextID0=3064\r\nTextID1=3063\r\n",
                ),
                (
                    0x5700_000F,
                    1041,
                    0x5700_0000,
                    [773., 425., 200., 32.],
                    "Allow Sub Sel",
                    0,
                    yes_no,
                ),
                (
                    0x5700_0010,
                    1041,
                    0x5700_0000,
                    [773., 477., 200., 32.],
                    "Allow Crew Sel",
                    0,
                    yes_no,
                ),
                (
                    0x5700_0011,
                    1041,
                    0x5700_0000,
                    [773., 527., 200., 32.],
                    "Allow Wepon Sel",
                    0,
                    yes_no,
                ),
                (
                    0x5700_0023,
                    1032,
                    0x5700_0000,
                    [902., 655., 72., 48.],
                    "OK",
                    12,
                    "",
                ),
                (
                    0x5700_0019,
                    1032,
                    0x5700_0000,
                    [564., 655., 240., 48.],
                    "Default",
                    3065,
                    "",
                ),
            ],
        ),
        (
            0x58,
            "Page Net GameSettings",
            vec![
                (
                    0x5800_000A,
                    1037,
                    0x5800_0000,
                    [645., 253., 300., 353.],
                    "Mission Description",
                    0,
                    LIST,
                ),
                (
                    0x5800_0006,
                    1040,
                    0x5800_0000,
                    [66., 230., 551., 260.],
                    "Mission Description",
                    0,
                    "",
                ),
                (
                    0x5800_0007,
                    1037,
                    0x5800_0000,
                    [645., 253., 300., 353.],
                    "Mission List",
                    0,
                    LIST,
                ),
                (
                    0x5800_0003,
                    1032,
                    0x5800_0000,
                    [902., 655., 72., 48.],
                    "Ok",
                    12,
                    "",
                ),
                (
                    0x5800_0004,
                    1029,
                    0x5800_0000,
                    [80., 537., 532., 32.],
                    "Mission Description",
                    0,
                    "",
                ),
            ],
        ),
        (
            0x59,
            "Page Net Mission Settings",
            vec![
                (
                    0x5900_0002,
                    1041,
                    0x5900_0000,
                    [275., 256., 200., 32.],
                    "Starting Year",
                    0,
                    "Materials=12\r\nMat 8=l.tga\r\nMat 10=r.tga\r\nTextID0=3237\r\nTextID1=3238\r\nTextID2=3239\r\n",
                ),
                (
                    0x5900_000F,
                    1041,
                    0x5900_0000,
                    [770., 436., 200., 32.],
                    "Air Cover",
                    0,
                    yes_no,
                ),
                (
                    0x5900_0023,
                    1032,
                    0x5900_0000,
                    [902., 655., 72., 48.],
                    "OK",
                    12,
                    "",
                ),
            ],
        ),
        (
            0x52,
            "Page Net Session",
            vec![
                (
                    0x5200_0004,
                    1040,
                    0x5200_0000,
                    [708., 68., 269., 320.],
                    "Game Settings",
                    0,
                    "",
                ),
                (
                    0x5200_0040,
                    1037,
                    0x5200_0000,
                    [8., 78., 603., 297.],
                    "Sessions List",
                    0,
                    LIST,
                ),
                (
                    0x5200_0002,
                    1029,
                    0x5200_0000,
                    [7., 47., 609., 24.],
                    "",
                    0,
                    "",
                ),
                (
                    0x5200_000A,
                    1035,
                    0x5200_0000,
                    [5., 634., 613., 20.],
                    "Chat Edit",
                    0,
                    "TextMaxLen=255\r\n",
                ),
                (
                    0x5200_0009,
                    1040,
                    0x5200_0000,
                    [3., 385., 613., 245.],
                    "Chat Window",
                    0,
                    "",
                ),
                (
                    0x5200_0005,
                    1037,
                    0x5200_0000,
                    [775., 396., 202., 139.],
                    "Subs List",
                    0,
                    "VisibleItems=5\r\n",
                ),
                (
                    0x5200_000F,
                    1041,
                    0x5200_0000,
                    [791., 571., 200., 32.],
                    "Crew Selection",
                    0,
                    "Materials=12\r\nMat 8=l.tga\r\nMat 10=r.tga\r\nTextID0=3243\r\nTextID1=3244\r\nTextID2=3245\r\n",
                ),
                (
                    0x5201_0000,
                    1026,
                    0x5200_0000,
                    [0., 0., 1024., 768.],
                    "Master Actions",
                    0,
                    "",
                ),
                (
                    0x5201_0005,
                    1032,
                    0x5201_0000,
                    [626., 84., 117., 62.],
                    "Kick",
                    3079,
                    "",
                ),
                (
                    0x5201_0023,
                    1032,
                    0x5201_0000,
                    [857., 654., 120., 48.],
                    "Start",
                    4010,
                    "",
                ),
                (
                    0x5200_0007,
                    1032,
                    0x5200_0000,
                    [849., 600., 123., 48.],
                    "Ready",
                    3041,
                    "",
                ),
                (
                    0x5200_000B,
                    1029,
                    0x5200_0000,
                    [50., 728., 927., 29.],
                    "Status",
                    3231,
                    "",
                ),
                (
                    0x5200_001C,
                    1032,
                    0x5200_0000,
                    [13., 662., 40., 40.],
                    "BackB",
                    0,
                    "",
                ),
            ],
        ),
        (
            0x2D,
            "Page Net Results",
            vec![
                (
                    0x2D00_0040,
                    1037,
                    0x2D00_0000,
                    [38., 252., 953., 299.],
                    "BATTLE RESULTS",
                    0,
                    LIST,
                ),
                (
                    0x2D00_0006,
                    1032,
                    0x2D00_0000,
                    [39., 211., 90., 32.],
                    "CAPTAIN",
                    3405,
                    "",
                ),
                (
                    0x2D00_0007,
                    1032,
                    0x2D00_0000,
                    [167., 212., 85., 32.],
                    "U-Boat",
                    3406,
                    "",
                ),
                (
                    0x2D00_0008,
                    1032,
                    0x2D00_0000,
                    [259., 212., 135., 32.],
                    "SHIPS SUNK",
                    3407,
                    "",
                ),
                (
                    0x2D00_0001,
                    1032,
                    0x2D00_0000,
                    [402., 212., 122., 32.],
                    "SHIP TYPE",
                    3408,
                    "",
                ),
                (
                    0x2D00_0009,
                    1032,
                    0x2D00_0000,
                    [536., 212., 77., 32.],
                    "TONNAGE",
                    3409,
                    "",
                ),
                (
                    0x2D00_000A,
                    1032,
                    0x2D00_0000,
                    [615., 212., 77., 32.],
                    "RENOWN",
                    49,
                    "",
                ),
                (
                    0x2D00_000B,
                    1032,
                    0x2D00_0000,
                    [698., 212., 101., 32.],
                    "ALLEGIANCE",
                    3411,
                    "",
                ),
                (
                    0x2D00_000C,
                    1032,
                    0x2D00_0000,
                    [805., 212., 76., 32.],
                    "TIME",
                    3412,
                    "",
                ),
                (
                    0x2D00_0002,
                    1032,
                    0x2D00_0000,
                    [714., 659., 269., 32.],
                    "TO RANKINGS",
                    3421,
                    "",
                ),
            ],
        ),
        (
            0x2E,
            "Page Net Clasament",
            vec![
                (
                    0x2E00_0040,
                    1037,
                    0x2E00_0000,
                    [115., 252., 751., 292.],
                    "",
                    0,
                    LIST,
                ),
                (
                    0x2E00_0006,
                    1032,
                    0x2E00_0000,
                    [123., 190., 133., 55.],
                    "CAPTAIN",
                    3405,
                    "",
                ),
                (
                    0x2E00_0007,
                    1032,
                    0x2E00_0000,
                    [351., 191., 86., 53.],
                    "U-BOAT",
                    3406,
                    "",
                ),
                (
                    0x2E00_0008,
                    1032,
                    0x2E00_0000,
                    [442., 186., 130., 59.],
                    "TMTONAGE",
                    3422,
                    "",
                ),
                (
                    0x2E00_0001,
                    1032,
                    0x2E00_0000,
                    [588., 186., 128., 58.],
                    "TWTONAGE",
                    3423,
                    "",
                ),
                (
                    0x2E00_0002,
                    1032,
                    0x2E00_0000,
                    [724., 187., 103., 58.],
                    "TRENOWN",
                    3424,
                    "",
                ),
                (
                    0x2E00_0009,
                    1032,
                    0x2E00_0000,
                    [612., 659., 371., 32.],
                    "TO RESULTS",
                    3414,
                    "",
                ),
            ],
        ),
        (
            0x53,
            "Page Net Chat",
            vec![
                (
                    0x5300_0002,
                    1029,
                    0x5300_0000,
                    [50., 2., 924., 592.],
                    "",
                    0,
                    "",
                ),
                (
                    0x5300_0003,
                    1035,
                    0x5300_0000,
                    [50., 595., 924., 17.],
                    "",
                    0,
                    "TextMaxLen=63\r\n",
                ),
            ],
        ),
        (
            0x54,
            "Page Net Final",
            vec![
                (
                    0x5400_0001,
                    1032,
                    0x5400_0000,
                    [490., 652., 500., 40.],
                    "Continue",
                    3101,
                    "",
                ),
                (
                    0x5400_0002,
                    1032,
                    0x5400_0000,
                    [490., 700., 500., 40.],
                    "Exit",
                    3102,
                    "",
                ),
            ],
        ),
        (
            0x10,
            "Page message",
            vec![
                (0x64, 1029, 0x1000_0000, [320., 300., 300., 100.], "", 0, ""),
                (0x7, 1032, 0x1000_0000, [320., 410., 64., 32.], "", 0, ""),
                (0x8, 1032, 0x1000_0000, [390., 410., 64., 32.], "", 0, ""),
                (0x9, 1032, 0x1000_0000, [460., 410., 64., 32.], "", 0, ""),
                (0xA, 1032, 0x1000_0000, [530., 410., 64., 32.], "", 0, ""),
            ],
        ),
    ]
}

/// The layout text of [`pages`] (positions y up, from the page's or group's top).
fn layout() -> String {
    let pages = pages();
    let mut s = format!("[Main groups and pages]\r\nGroupsNo={}\r\n", pages.len());
    for (i, (g, name, _)) in pages.iter().enumerate() {
        s += &format!("{}={g:02X};{name}\r\n", i + 1);
    }
    s += "\r\n";
    for (g, _, items) in &pages {
        let root = u32::from(*g) << 24;
        let (kind, pos) = if *g == 0x10 {
            (1026, "0,768,1024,768")
        } else {
            (1027, "0,0,0,0")
        };
        s += &format!(
            "[G{g:02X} I0]\r\nType={kind}\r\nItemID=0x{root:08X}\r\nParentID=0x0\r\nPos={pos}\r\n"
        );
        for (i, &(id, kind, parent, [x, y, w, h], name, text, extra)) in items.iter().enumerate() {
            // Under a page: y up from the canvas bottom; under a group at the top: below it.
            let up = if parent == root && *g != 0x10 {
                768.0 - y
            } else {
                -y
            };
            s += &format!(
                "[G{g:02X} I{}]\r\nType={kind}\r\nItemID=0x{id:08X}\r\nParentID=0x{parent:08X}\r\nPos={x},{up},{w},{h}\r\nName={name}\r\n",
                i + 1
            );
            if text != 0 {
                s += &format!("Text={text}\r\n");
            }
            s += extra;
        }
    }
    s
}

const STRINGS: &str = "5=MULTIPLAYER\r\n10=Yes\r\n11=No\r\n12=OK\r\n49=RENOWN\r\n52=CREW\r\n88=Cancel\r\n\
    360=Normal\r\n2302=EASY\r\n2303=NORMAL\r\n2304=HARD\r\n2305=REALISTIC\r\n3001=LAN GAME\r\n\
    3011=Create game\r\n3012=Join game\r\n3015=Sort by\r\n3041=Ready\r\n3040=Please wait for all players ready!\r\n\
    3048=Game Difficulty\r\n3050=Game Mode\r\n3054=Players\r\n3055=You are hosting this server. Cancel server?\r\n\
    3058=Allow U-Boat Selection\r\n3059=Allow Crew Selection\r\n3060=Unlimited torpedoes\r\n3062=Generated\r\n\
    3063=Free\r\n3064=Restricted\r\n3066=In Game Chat\r\n3072=No sinking\r\n\
    3073=War period: year %d, month %s|Time of day: %s\r\n3076=Invalid player name '%s'! The name must have at least %d characters.\r\n\
    3095=<Game>: Cannot send messages while underwater!\r\n3101=Continue as an observer\r\n3102=Return to base\r\n\
    3226=Range to Enemy\r\n3231=Wait for the players to be ready and press Start\r\n3237=1939\r\n3238=1940\r\n3239=1941\r\n\
    3243=recruit\r\n3244=regular\r\n3245=veteran\r\n3246=Select your U-boat and press ready button\r\n\
    3405=CAPTAIN\r\n3406=U-BOAT\r\n4010=Start\r\n";

fn ui() -> Ui {
    Ui {
        vfs: Vfs::default(),
        tree: UiTree::new(MenuLayout::parse(layout().as_bytes()), CanvasPolicy::Auto),
        strings: StringTable::parse(STRINGS.as_bytes()),
        own: StringTable::parse(
            b"90500=Host address\r\n90502=Connecting to %s ...\r\n90505=Type the address\r\n",
        ),
        textures: TextureStore::default(),
        fonts: FontStore::default(),
        help: Default::default(),
    }
}

fn vp() -> Viewport {
    Viewport::new(1024, 768)
}

fn click(s: &mut ScreenStack, ui: &mut Ui, id: u32) -> Vec<Action> {
    s.draw(ui, vp());
    s.click_item(ui, ItemId(id))
        .unwrap_or_else(|| panic!("{id:#x} not on screen ({})", s.current()))
}

fn click_text(s: &mut ScreenStack, ui: &mut Ui, text: u32) -> Vec<Action> {
    s.draw(ui, vp());
    let id = s.item_by_text(ui, text).expect("item");
    s.click_item(ui, id).expect("on screen")
}

/// Clicks a selector's next arrow (right end).
fn next(s: &mut ScreenStack, ui: &mut Ui, id: u32) -> Vec<Action> {
    s.draw(ui, vp());
    let r = s.item_rect(ItemId(id), ui).expect("selector");
    s.click_at(ui, r.right() - 2.0, r.y + r.h * 0.5)
        .expect("on screen")
}

/// Clicks row `row` of a list with ten rows.
fn row(s: &mut ScreenStack, ui: &mut Ui, id: u32, row: usize, rows: f32) -> Vec<Action> {
    s.draw(ui, vp());
    let r = s.item_rect(ItemId(id), ui).expect("list");
    let y = r.y + r.h / rows * (row as f32 + 0.5);
    s.click_at(ui, r.x + 5.0, y).expect("on screen")
}

fn nets(out: &[Action]) -> Vec<NetAction> {
    out.iter()
        .filter_map(|a| match a {
            Action::Net(n) => Some(n.clone()),
            _ => None,
        })
        .collect()
}

fn type_text(s: &mut ScreenStack, ui: &mut Ui, text: &str) -> Vec<Action> {
    s.handle(ui, Input::Text(text.into()))
}

#[test]
fn name_then_join_by_address() {
    let mut ui = ui();
    let mut data = FrontEndData::default();
    data.net.join.recent = vec!["host.example:47624".into()];
    let mut s = ScreenStack::new(&mut ui, data, Box::new(MainMenu));
    click_text(&mut s, &mut ui, 5);
    assert_eq!(s.current(), "net name");
    let st = s.state().unwrap();
    assert!(
        !st.is_visible(ItemId(0x5000_0001)),
        "LAN GAME after the name"
    );
    assert!(!st.is_visible(ItemId(0x5000_0003)), "no online service");
    assert_eq!(st.focus, Some(ItemId(0x5001_0004)));
    // An empty name is refused with the data's message.
    click(&mut s, &mut ui, 0x5001_0023);
    let d = s.dialog().expect("refused");
    assert!(d.text.contains("at least 1"), "{}", d.text);
    s.handle(&mut ui, Input::Key(Key::Escape));
    type_text(&mut s, &mut ui, "Prien");
    let out = s.handle(&mut ui, Input::Key(Key::Enter));
    assert_eq!(nets(&out), vec![NetAction::SetName("Prien".into())]);
    assert!(s.state().unwrap().is_visible(ItemId(0x5000_0001)));
    assert!(!s.state().unwrap().is_visible(ItemId(0x5001_0000)));
    click_text(&mut s, &mut ui, strings::LAN_GAME);
    assert_eq!(s.current(), "net join");
    let st = s.state().unwrap();
    assert!(!st.is_visible(ItemId(0x5100_0006)), "no sort buttons");
    assert_eq!(st.text(ItemId(0x5100_0005)), Some("Host address"));
    assert_eq!(st.text(ItemId(join_ids::STATUS)), Some("Type the address"));
    assert_eq!(st.focus, Some(ItemId(join_ids::ADDRESS)));
    // The address box sits right of the label, the status line under it.
    s.draw(&mut ui, vp());
    let label = s.item_rect(ItemId(0x5100_0005), &ui).unwrap();
    let edit = s.item_rect(ItemId(join_ids::ADDRESS), &ui).unwrap();
    let status = s.item_rect(ItemId(join_ids::STATUS), &ui).unwrap();
    assert!(edit.x > label.right() - 30.0 && (edit.y - label.y).abs() < 1.0);
    assert!((status.y - 116.0).abs() < 1.0, "{status:?}");
    // A recent row fills the box; Join sends it.
    row(&mut s, &mut ui, 0x5100_0040, 0, 10.0);
    assert_eq!(
        s.state().unwrap().text(ItemId(join_ids::ADDRESS)),
        Some("host.example:47624")
    );
    let out = click_text(&mut s, &mut ui, strings::JOIN);
    assert_eq!(
        nets(&out),
        vec![NetAction::Join {
            address: "host.example:47624".into(),
            password: None
        }]
    );
    assert_eq!(
        s.state().unwrap().text(ItemId(join_ids::STATUS)),
        Some("Connecting to host.example:47624 ...")
    );
    // A password refusal: the game opens the question; OK joins again with it.
    s.data.net.join.notice = Some(NetNotice::WrongPassword);
    open(&mut s, &mut ui, NetPage::Password);
    assert_eq!(s.current(), "net password");
    type_text(&mut s, &mut ui, "wolf");
    // The box shows stars; the text stays plain.
    let st = s.state().unwrap();
    let edit = st.focus.unwrap();
    assert!(st.is_masked(edit));
    assert_eq!(st.text(edit), Some("wolf"));
    let out = click(&mut s, &mut ui, 0x5600_0023);
    assert_eq!(
        nets(&out),
        vec![NetAction::Join {
            address: "host.example:47624".into(),
            password: Some("wolf".into())
        }]
    );
    assert_eq!(s.current(), "net join");
    // Taken: the room opens over the join page; leaving returns to it.
    s.data.net.room.players = vec![RoomPlayer {
        name: "Host".into(),
        host: true,
        ..Default::default()
    }];
    open(&mut s, &mut ui, NetPage::Room);
    assert_eq!(s.current(), "net session");
    let out = s.handle(&mut ui, Input::Key(Key::Escape));
    assert_eq!(nets(&out), vec![NetAction::Leave]);
    assert_eq!(s.current(), "net join");
}

fn host_stack(ui: &mut Ui) -> ScreenStack {
    let mut data = FrontEndData::default();
    data.net.settings.max_players = 8;
    data.net.settings.draft.server_name = "Wolfpack".into();
    data.net.settings.missions = vec![
        NetMission {
            name: "Morning".into(),
            description: "At dawn".into(),
        },
        NetMission {
            name: "Night".into(),
            description: "At night".into(),
        },
    ];
    ScreenStack::new(ui, data, Box::new(NetJoin))
}

#[test]
fn host_settings_mission_and_generated() {
    let mut ui = ui();
    let mut s = host_stack(&mut ui);
    let out = click_text(&mut s, &mut ui, strings::CREATE);
    assert_eq!(nets(&out), vec![NetAction::Create]);
    assert_eq!(s.current(), "net session settings");
    let st = s.state().unwrap();
    assert_eq!(st.text(ItemId(0x5700_0002)), Some("Wolfpack"));
    assert_eq!(st.selected_row(ItemId(0x5700_000C)), Some(1), "NORMAL");
    assert!(st.is_masked(ItemId(0x5700_0001)), "the password box");
    assert!(!st.is_masked(ItemId(0x5700_0002)), "the name box");
    // HARD, Free chat, U-boat choice; 12 players are 8.
    next(&mut s, &mut ui, 0x5700_000C);
    next(&mut s, &mut ui, 0x5700_000E);
    next(&mut s, &mut ui, 0x5700_000F);
    s.draw(&mut ui, vp());
    s.click_item(&mut ui, ItemId(0x5700_0005));
    s.handle(&mut ui, Input::Key(Key::Backspace));
    type_text(&mut s, &mut ui, "12");
    click(&mut s, &mut ui, 0x5700_0023);
    assert_eq!(s.current(), "net missions");
    let d = &s.data.net.settings.draft;
    assert_eq!(d.difficulty, Preset::Hard);
    assert_eq!(d.chat, ChatRule::Free);
    assert!(d.allow_boat_choice && !d.allow_crew_choice);
    assert_eq!(d.players, 8);
    let st = s.state().unwrap();
    assert!(!st.is_visible(ItemId(0x5800_000A)), "the twin list hidden");
    assert_eq!(st.text(ItemId(0x5800_0006)), Some("At dawn"));
    row(&mut s, &mut ui, 0x5800_0007, 1, 10.0);
    assert_eq!(s.state().unwrap().text(ItemId(0x5800_0004)), Some("Night"));
    let out = click(&mut s, &mut ui, 0x5800_0003);
    let [NetAction::ApplySettings(set)] = &nets(&out)[..] else {
        panic!("{out:?}")
    };
    assert_eq!(set.mission, Some(1));
    assert_eq!(s.current(), "net session");
    // Generated: back to the settings page through the room is not possible; a new run.
    let mut s = host_stack(&mut ui);
    click_text(&mut s, &mut ui, strings::CREATE);
    next(&mut s, &mut ui, 0x5700_0018);
    click(&mut s, &mut ui, 0x5700_0023);
    assert_eq!(s.current(), "net generated");
    next(&mut s, &mut ui, 0x5900_0002);
    next(&mut s, &mut ui, 0x5900_000F);
    // Back returns to the settings, which keep the mode.
    s.handle(&mut ui, Input::Key(Key::Escape));
    assert_eq!(s.current(), "net session settings");
    click(&mut s, &mut ui, 0x5700_0023);
    let out = click(&mut s, &mut ui, 0x5900_0023);
    let [NetAction::ApplySettings(set)] = &nets(&out)[..] else {
        panic!("{out:?}")
    };
    assert_eq!(set.mode, GameMode::Generated);
    assert_eq!(set.generated.year(), Some(1940));
    assert_eq!(set.generated.label(GeneratedField::AirCover), "Yes");
    assert_eq!(set.generated.pick(GeneratedField::Sea), 0);
    // The rules panel words the generated battle with the data's line.
    let rules = s
        .state()
        .unwrap()
        .text(ItemId(0x5200_0004))
        .unwrap()
        .to_string();
    assert!(rules.contains("War period: year 1940"), "{rules}");
    assert!(rules.contains("Game Mode: Generated"), "{rules}");
}

fn room(is_host: bool) -> SessionRoomModel {
    let p = |name: &str, ready: bool, host: bool| RoomPlayer {
        name: name.into(),
        ready,
        boat: "Type VIIC".into(),
        crew: CrewGrade::Regular,
        ping_ms: (!host).then_some(40),
        host,
    };
    SessionRoomModel {
        players: vec![
            p("Host", false, true),
            p("Kretschmer", true, false),
            p("Schepke", false, false),
        ],
        me: if is_host { 0 } else { 1 },
        is_host,
        boats: vec!["Type VIIB".into(), "Type VIIC".into()],
        boat: Some(1),
        chat: vec!["Host: welcome".into()],
        settings: SessionSettings {
            allow_boat_choice: true,
            ..Default::default()
        },
        mission: "Morning".into(),
        ..Default::default()
    }
}

#[test]
fn session_room_host_and_client() {
    let mut ui = ui();
    let mut data = FrontEndData::default();
    data.net.room = room(true);
    let mut s = ScreenStack::new(&mut ui, data, Box::new(NetJoin));
    open(&mut s, &mut ui, NetPage::Room);
    let st = s.state().unwrap();
    assert!(!st.is_visible(ItemId(0x5200_0007)), "the host has no Ready");
    assert!(st.is_visible(ItemId(0x5201_0000)));
    assert!(!st.is_visible(ItemId(room_ids::HEADER)));
    assert_eq!(st.text(ItemId(room_ids::HEADINGS)), Some("CAPTAIN"));
    let names = st.list(ItemId(room_ids::COLUMNS)).unwrap();
    assert_eq!(names.rows, ["Host", "Kretschmer", "Schepke"]);
    let ready = &st.list(ItemId(room_ids::COLUMNS + 3)).unwrap().rows;
    assert_eq!(ready, &["Ready", "Ready", ""]);
    assert_eq!(st.text(ItemId(0x5200_0009)), Some("Host: welcome"));
    assert!(st.text(ItemId(0x5200_0004)).unwrap().contains("Morning"));
    // Start with a player not ready: the status line asks to wait.
    let out = click(&mut s, &mut ui, 0x5201_0023);
    assert!(nets(&out).is_empty());
    assert_eq!(
        s.state().unwrap().text(ItemId(0x5200_000B)),
        Some("Please wait for all players ready!")
    );
    // Kick the third row (selected in any column).
    row(&mut s, &mut ui, room_ids::COLUMNS + 1, 2, 10.0);
    assert_eq!(
        s.state().unwrap().selected_row(ItemId(room_ids::COLUMNS)),
        Some(2)
    );
    let out = click(&mut s, &mut ui, 0x5201_0005);
    assert_eq!(nets(&out), vec![NetAction::Kick(2)]);
    // Chat.
    s.draw(&mut ui, vp());
    s.click_item(&mut ui, ItemId(0x5200_000A));
    type_text(&mut s, &mut ui, "Attack at | dawn");
    let out = s.handle(&mut ui, Input::Key(Key::Enter));
    assert_eq!(nets(&out), vec![NetAction::Chat("Attack at / dawn".into())]);
    // Everyone ready: Start.
    s.data.net.room.players[2].ready = true;
    s.data.net.room.notice = None;
    refresh(&mut s, &mut ui);
    let out = click(&mut s, &mut ui, 0x5201_0023);
    assert_eq!(nets(&out), vec![NetAction::Start]);
    // Leaving asks the host; Yes cancels the server.
    s.handle(&mut ui, Input::Key(Key::Escape));
    assert!(s.dialog().is_some());
    s.draw(&mut ui, vp());
    let yes = s.dialog_button(&ui, 0).unwrap();
    let out = s.click_item(&mut ui, yes).unwrap();
    assert_eq!(nets(&out), vec![NetAction::ConfirmCancelServer]);
    assert_eq!(s.current(), "net join");

    // A joined player: Ready, the boat (allowed) and the crew (not allowed).
    let mut data = FrontEndData::default();
    data.net.room = room(false);
    let mut s = ScreenStack::new(&mut ui, data, Box::new(NetSession::default()));
    let st = s.state().unwrap();
    assert!(!st.is_visible(ItemId(0x5201_0000)));
    assert_eq!(
        st.text(ItemId(0x5200_000B)),
        Some("Select your U-boat and press ready button")
    );
    let out = click(&mut s, &mut ui, 0x5200_0007);
    assert_eq!(nets(&out), vec![NetAction::Ready(true)]);
    let out = row(&mut s, &mut ui, 0x5200_0005, 0, 5.0);
    assert_eq!(nets(&out), vec![NetAction::PickBoat(0)]);
    assert_eq!(
        s.state().unwrap().interaction(ItemId(0x5200_000F)),
        crate::state::Interaction::Disabled
    );
}

#[test]
fn results_and_ranking_tables() {
    let mut ui = ui();
    let mut data = FrontEndData::default();
    let r = |captain: &str, ship: Option<&str>, tonnage| ResultRow {
        captain: captain.into(),
        boat: "U-47".into(),
        ship: ship.map(Into::into),
        ship_type: "Freighter".into(),
        tonnage,
        renown: 10,
        allegiance: "British".into(),
        time: "05:12".into(),
    };
    data.net.results.rows = vec![
        r("Prien", Some("Ajax"), 4000),
        r("Kretschmer", None, 0),
        r("Schepke", Some("Bree"), 6000),
    ];
    data.net.ranking.rows = vec![RankRow {
        captain: "Prien".into(),
        boat: "U-47".into(),
        merchant_tons: 4000,
        warship_tons: 0,
        renown: 10,
    }];
    let mut s = ScreenStack::new(&mut ui, data, Box::new(MainMenu));
    open(&mut s, &mut ui, NetPage::Results);
    let st = s.state().unwrap();
    assert!(!st.is_visible(ItemId(0x2D00_0040)));
    let col = |st: &crate::state::UiState, c: u32| {
        st.list(ItemId(results_ids::RESULTS + c))
            .unwrap()
            .rows
            .clone()
    };
    assert_eq!(col(st, 2), ["Ajax", "No sinking", "Bree"]);
    assert_eq!(col(st, 4), ["4000", "", "6000"]);
    // The columns lie under their headings.
    s.draw(&mut ui, vp());
    let tons = s.item_rect(ItemId(results_ids::RESULTS + 4), &ui).unwrap();
    assert!(
        (tons.x - 536.0).abs() < 1.0 && (tons.w - 79.0).abs() < 1.0,
        "{tons:?}"
    );
    // TONNAGE sorts largest first.
    click(&mut s, &mut ui, 0x2D00_0009);
    assert_eq!(
        col(s.state().unwrap(), 0),
        ["Schepke", "Prien", "Kretschmer"]
    );
    click_text(&mut s, &mut ui, strings::TO_RANKING);
    assert_eq!(s.current(), "net ranking");
    let st = s.state().unwrap();
    assert_eq!(
        st.list(ItemId(results_ids::RANKING + 2)).unwrap().rows,
        ["4000"]
    );
    let out = s.handle(&mut ui, Input::Key(Key::Escape));
    assert_eq!(nets(&out), vec![NetAction::ResultsDone]);
    assert_eq!(s.current(), "main menu");
}

#[test]
fn battle_chat_and_final() {
    let mut ui = ui();
    let mut data = FrontEndData::default();
    data.net.chat.lines = vec!["Prien: contact".into()];
    data.net.chat.blocked = true;
    let mut s = ScreenStack::new(&mut ui, data, Box::new(NetChat));
    assert_eq!(s.state().unwrap().focus, Some(ItemId(0x5300_0003)));
    type_text(&mut s, &mut ui, "hello");
    let out = s.handle(&mut ui, Input::Key(Key::Enter));
    assert!(nets(&out).is_empty(), "blocked submerged");
    assert_eq!(
        s.state().unwrap().text(ItemId(0x5300_0002)),
        Some("Prien: contact|<Game>: Cannot send messages while underwater!")
    );
    s.data.net.chat.blocked = false;
    type_text(&mut s, &mut ui, "hello");
    let out = s.handle(&mut ui, Input::Key(Key::Enter));
    assert_eq!(nets(&out), vec![NetAction::Chat("hello".into())]);
    // One Escape closes the chat from the focused box.
    assert!(s.state().unwrap().focus.is_some());
    let out = s.handle(&mut ui, Input::Key(Key::Escape));
    assert_eq!(nets(&out), vec![NetAction::ChatClosed]);

    let mut s = ScreenStack::new(&mut ui, FrontEndData::default(), Box::new(MainMenu));
    open(&mut s, &mut ui, NetPage::Final);
    let out = click_text(&mut s, &mut ui, strings::OBSERVER);
    assert_eq!(nets(&out), vec![NetAction::ContinueAsObserver]);
    assert_eq!(s.current(), "main menu");
}
