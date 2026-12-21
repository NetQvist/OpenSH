use super::*;
use crate::Ui;
use crate::assets::{FontStore, TextureStore};
use crate::placement::Viewport;
use crate::screens::Input;
use crate::screens::frontend::SingleMissionMenu;
use crate::screens::saves::PauseMenu;
use crate::screens::{FrontEndData, ScreenStack};
use crate::tree::{CanvasPolicy, UiTree};
use opensh_formats::menu::{MenuLayout, StringTable};

/// The single-mission menu, the replay page, the pause page, the message box and the video
/// settings page's slider as the stock layout has them (ids, kinds, strings, positions;
/// authored).
const L: &str = "[Main groups and pages]\r\nGroupsNo=5\r\n1=1F;Page SelMission\r\n\
    2=1B;Page Replay\r\n3=1A;Page SaveInGame\r\n4=10;Page message\r\n5=1D;video settings\r\n\r\n\
    [G1F I1]\r\nType=1027\r\nItemID=0x1F000000\r\nParentID=0x0\r\nPos=0,0,0,0\r\n\
    [G1F I2]\r\nType=1032\r\nItemID=0x1F000005\r\nParentID=0x1F000000\r\nPos=80,448,400,40\r\nText=1941\r\n\
    [G1F I3]\r\nType=1032\r\nItemID=0x1F000002\r\nParentID=0x1F000000\r\nPos=80,408,530,40\r\nText=1943\r\n\
    [G1B I1]\r\nType=1027\r\nItemID=0x1B000000\r\nParentID=0x0\r\nPos=0,0,0,0\r\n\
    [G1B I2]\r\nName=BackB\r\nType=1031\r\nItemID=0x1B00001C\r\nParentID=0x1B000000\r\nPos=6,48,40,41\r\n\
    [G1B I3]\r\nType=1037\r\nItemID=0x1B000004\r\nParentID=0x1B000000\r\nPos=622,622,294,399\r\nVisibleItems=12\r\n\
    [G1B I4]\r\nType=1032\r\nItemID=0x1B000001\r\nParentID=0x1B000000\r\nPos=693,79,80,43\r\nText=1971\r\n\
    [G1B I5]\r\nType=1032\r\nItemID=0x1B000002\r\nParentID=0x1B000000\r\nPos=851,80,80,43\r\nText=4010\r\n\
    [G1B I6]\r\nType=1029\r\nItemID=0x1B000008\r\nParentID=0x1B000000\r\nPos=782,755,300,32\r\nText=1452\r\n\
    [G1D I1]\r\nType=1027\r\nItemID=0x1D000000\r\nParentID=0x0\r\nPos=0,0,0,0\r\n\
    [G1D I2]\r\nType=1034\r\nItemID=0x1D000009\r\nParentID=0x1D000000\r\nPos=100,400,200,16\r\nSliderNumSteps=100\r\n\
    [G1A I1]\r\nType=1027\r\nItemID=0x1A000000\r\nParentID=0x0\r\nPos=0,0,0,0\r\n\
    [G1A I2]\r\nName=Edit grp\r\nType=1026\r\nItemID=0x1A020000\r\nParentID=0x1A000000\r\nPos=397,497,438,349\r\n\
    [G1A I3]\r\nName=NameEdit\r\nType=1035\r\nItemID=0x1A020008\r\nParentID=0x1A020000\r\nPos=34,-60,250,35\r\nText=0\r\n\
    [G1A I4]\r\nName=OK\r\nType=1032\r\nItemID=0x1A020009\r\nParentID=0x1A020000\r\nPos=298,-52,140,52\r\nText=12\r\n\
    [G1A I5]\r\nName=NameList\r\nType=1037\r\nItemID=0x1A02000A\r\nParentID=0x1A020000\r\nPos=36,-122,343,178\r\nVisibleItems=5\r\n\
    [G1A I6]\r\nName=Options grp\r\nType=1026\r\nItemID=0x1A010000\r\nParentID=0x1A000000\r\nPos=50,766,255,766\r\n\
    [G1A I7]\r\nType=1032\r\nItemID=0x1A010003\r\nParentID=0x1A010000\r\nPos=5,-266,400,40\r\nText=1925\r\n\
    [G1A I8]\r\nType=1032\r\nItemID=0x1A010002\r\nParentID=0x1A010000\r\nPos=5,-221,400,40\r\nText=1924\r\n\
    [G1A I9]\r\nType=1032\r\nItemID=0x1A010004\r\nParentID=0x1A010000\r\nPos=5,-354,400,80\r\nText=1926\r\n\
    [G10 I1]\r\nType=1026\r\nItemID=0x10000000\r\nParentID=0x0\r\nPos=320,468,0,0\r\n\
    [G10 I2]\r\nType=1029\r\nItemID=0x64\r\nParentID=0x10000000\r\nPos=0,0,300,100\r\n\
    [G10 I3]\r\nType=1032\r\nItemID=0x7\r\nParentID=0x10000000\r\nPos=0,-110,64,32\r\n\
    [G10 I4]\r\nType=1032\r\nItemID=0x8\r\nParentID=0x10000000\r\nPos=70,-110,64,32\r\n";

const S: &[u8] = b"10=Yes\r\n11=No\r\n12=OK\r\n157=Nothing to load.\r\n1452=REPLAY\r\n\
    1921=Save Replay\r\n1924=Continue\r\n1925=Exit Patrol\r\n1941=SINGLE MISSIONS\r\n\
    1943=SAVED MISSIONS\r\n1971=Delete\r\n1972=Delete replay?\r\n2047=Overwrite replay?\r\n\
    4010=Start\r\n";

fn ui() -> Ui {
    Ui {
        vfs: opensh_vfs::Vfs::default(),
        tree: UiTree::new(MenuLayout::parse(L.as_bytes()), CanvasPolicy::Auto),
        strings: StringTable::parse(S),
        own: StringTable::parse(b"90846=Replays are not recorded.\r\n91900=From %s of %s\r\n"),
        textures: TextureStore::default(),
        fonts: FontStore::default(),
        help: Default::default(),
    }
}

fn temp_dir(name: &str) -> std::path::PathBuf {
    let d = std::env::temp_dir().join(format!("opensh-ui-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

#[test]
fn the_list_plays_and_deletes_replays_reached_from_single_mission() {
    let dir = temp_dir("replays");
    for n in ["game-1", "Kept"] {
        std::fs::write(dir.join(format!("{n}.replay")), "x").unwrap();
    }
    std::fs::write(dir.join("other.patrol"), "x").unwrap();
    let mut ui = ui();
    let vp = Viewport::new(1024, 768);
    let data = FrontEndData {
        replays_dir: Some(dir.clone()),
        ..Default::default()
    };
    let mut s = ScreenStack::new(&mut ui, data, Box::new(SingleMissionMenu));
    s.draw(&mut ui, vp);
    // The added entry: under SAVED MISSIONS, one row down, its height.
    let saved = s
        .item_rect(ItemId(0x1F00_0002), &ui)
        .expect("saved missions");
    let entry = s
        .item_rect(ItemId(ids::ENTRY), &ui)
        .expect("the REPLAY entry");
    assert!(
        (entry.y - saved.y - saved.h).abs() < 1.0,
        "{entry:?} under {saved:?}"
    );
    s.click_item(&mut ui, ItemId(ids::ENTRY));
    assert_eq!(s.current(), "replays");
    s.draw(&mut ui, vp);
    let st = s.state().unwrap();
    let rows = &st.list(ItemId(0x1B00_0004)).expect("rows").rows;
    assert_eq!(rows.len(), 2, "replays only: {rows:?}");
    let out = s.click_item(&mut ui, ItemId(0x1B00_0002)).expect("Start");
    let Some(Action::PlayReplay { path, from }) = out.first() else {
        panic!("no PlayReplay: {out:?}");
    };
    assert_eq!(*from, 0.0, "from the start");
    assert_eq!(path.extension().and_then(|e| e.to_str()), Some("replay"));
    // Delete asks, Yes removes the file.
    s.click_item(&mut ui, ItemId(0x1B00_0001));
    assert_eq!(s.dialog().map(|d| d.text.as_str()), Some("Delete replay?"));
    s.draw(&mut ui, vp);
    let yes = s.dialog_button(&ui, 0).expect("Yes");
    s.click_item(&mut ui, yes);
    assert!(!path.exists());
    assert_eq!(list_replays(&dir).len(), 1);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn save_replay_names_the_recording_or_says_it_is_off() {
    let dir = temp_dir("save-replay");
    std::fs::write(dir.join("Replay 1.replay"), "x").unwrap();
    let mut ui = ui();
    let vp = Viewport::new(1024, 768);
    // Recording off: a message, nothing saved.
    let data = FrontEndData {
        game_running: true,
        replays_dir: Some(dir.clone()),
        ..Default::default()
    };
    let mut s = ScreenStack::new(&mut ui, data, Box::new(PauseMenu::default()));
    s.draw(&mut ui, vp);
    // Under the column's lowest button (Save and exit), the column's gap apart.
    let last = s
        .item_rect(ItemId(0x1A01_0004), &ui)
        .expect("Save and exit");
    let save = s.item_rect(ItemId(ids::SAVE), &ui).expect("Save Replay");
    assert!(
        (save.y - last.y - last.h - 5.0).abs() < 1.0,
        "{save:?} under {last:?}"
    );
    let out = s.click_item(&mut ui, ItemId(ids::SAVE)).expect("on screen");
    assert!(out.is_empty());
    assert_eq!(
        s.dialog().map(|d| d.text.as_str()),
        Some("Replays are not recorded.")
    );
    // Recording on: the name box lists the replays; a taken name asks first.
    let data = FrontEndData {
        game_running: true,
        replays_dir: Some(dir.clone()),
        replay_recorded: true,
        ..Default::default()
    };
    let mut s = ScreenStack::new(&mut ui, data, Box::new(PauseMenu::default()));
    s.draw(&mut ui, vp);
    s.click_item(&mut ui, ItemId(ids::SAVE));
    let st = s.state().unwrap();
    assert!(st.is_visible(ItemId(0x1A02_0000)), "the name box");
    assert_eq!(st.list(ItemId(0x1A02_000A)).map(|l| l.rows.len()), Some(1));
    assert_eq!(st.text(ItemId(0x1A02_0008)), Some("Replay 2"));
    s.draw(&mut ui, vp);
    let out = s.click_item(&mut ui, ItemId(0x1A02_0009)).expect("OK");
    assert_eq!(
        out,
        vec![Action::SaveReplay {
            name: "Replay 2".into()
        }]
    );
    s.click_item(&mut ui, ItemId(ids::SAVE));
    // The listed replay's row puts its name in the box.
    s.draw(&mut ui, vp);
    let list = s.item_rect(ItemId(0x1A02_000A), &ui).expect("the list");
    s.click_at(&mut ui, list.x + 10.0, list.y + list.h / 10.0);
    assert_eq!(
        s.state().unwrap().text(ItemId(0x1A02_0008)),
        Some("Replay 1")
    );
    s.draw(&mut ui, vp);
    let out = s.click_item(&mut ui, ItemId(0x1A02_0009)).expect("OK");
    assert!(out.is_empty());
    assert_eq!(
        s.dialog().map(|d| d.text.as_str()),
        Some("Overwrite replay?")
    );
    s.draw(&mut ui, vp);
    let yes = s.dialog_button(&ui, 0).expect("Yes");
    let out = s.click_item(&mut ui, yes).expect("answer");
    assert_eq!(
        out,
        vec![Action::SaveReplay {
            name: "Replay 1".into()
        }]
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// A replay file's text as far as the list reads it: the `replay` member with its length.
fn replay_text(seconds: Option<f64>) -> String {
    let seconds = seconds.map_or(String::new(), |s| format!("    \"seconds\": {s:?},\n"));
    format!(
        "{{\n  \"format\": 2,\n  \"hashes\": {{}},\n  \"replay\": {{\n    \"end\": 36000,\n\
         {seconds}    \"start\": 0\n  }},\n  \"sim\": {{}}\n}}\n"
    )
}

#[test]
fn the_seek_bar_chooses_where_the_playback_begins() {
    let dir = temp_dir("replay-seek");
    let (long, old) = (dir.join("Long.replay"), dir.join("Old.replay"));
    std::fs::write(&long, replay_text(Some(1800.0))).unwrap();
    std::fs::write(&old, replay_text(None)).unwrap();
    // The long one newest: listed first, chosen.
    let later = std::time::SystemTime::now() + std::time::Duration::from_secs(60);
    std::fs::File::options()
        .write(true)
        .open(&long)
        .unwrap()
        .set_modified(later)
        .unwrap();
    assert_eq!(replay_span(&long), Some(1800.0));
    assert_eq!(replay_span(&old), None, "an older format has no length");
    let mut ui = ui();
    let vp = Viewport::new(1024, 768);
    let data = FrontEndData {
        replays_dir: Some(dir.clone()),
        ..Default::default()
    };
    let mut s = ScreenStack::new(&mut ui, data, Box::new(ReplayList::default()));
    s.draw(&mut ui, vp);
    let line = |s: &ScreenStack| {
        s.state()
            .unwrap()
            .text(ItemId(ids::SEEK_TIME))
            .unwrap_or_default()
            .to_string()
    };
    // Under the list, as wide as it; the line under the bar (a copy of the page's title, the
    // page having no empty text line, as the data's pages have none).
    let list = s.item_rect(ItemId(0x1B00_0004), &ui).expect("the list");
    let bar = s.item_rect(ItemId(ids::SEEK), &ui).expect("the seek bar");
    let text = s.item_rect(ItemId(ids::SEEK_TIME), &ui).expect("its line");
    assert!(
        bar.y >= list.bottom() && (bar.w - list.w).abs() < 1.0,
        "{bar:?} {list:?}"
    );
    assert!(text.y >= bar.bottom(), "{text:?} under {bar:?}");
    assert!(s.state().unwrap().is_visible(ItemId(ids::SEEK)));
    assert_eq!(line(&s), "From 0:00:00 of 0:30:00");
    // The keys: a minute, ten with Shift, kept within the replay.
    s.handle(&mut ui, Input::Chord("Right".into()));
    assert_eq!(line(&s), "From 0:01:00 of 0:30:00");
    s.handle(&mut ui, Input::Chord("Shift+Right".into()));
    assert_eq!(line(&s), "From 0:11:00 of 0:30:00");
    for _ in 0..3 {
        s.handle(&mut ui, Input::Chord("Shift+Right".into()));
    }
    assert_eq!(line(&s), "From 0:30:00 of 0:30:00");
    s.handle(&mut ui, Input::Chord("Shift+Left".into()));
    assert_eq!(line(&s), "From 0:20:00 of 0:30:00");
    // A click halfway along the bar.
    s.draw(&mut ui, vp);
    s.click_at(&mut ui, bar.x + bar.w / 2.0, bar.y + bar.h / 2.0);
    let from = match s
        .click_item(&mut ui, ItemId(0x1B00_0002))
        .expect("Start")
        .first()
    {
        Some(Action::PlayReplay { path, from }) => {
            assert_eq!(path, &long);
            *from
        }
        other => panic!("no PlayReplay: {other:?}"),
    };
    assert!((from - 900.0).abs() <= 20.0, "halfway: {from}");
    // The older replay: no bar, the keys left alone, played from its start.
    s.draw(&mut ui, vp);
    let row = list.h / 12.0;
    s.click_at(&mut ui, list.x + 10.0, list.y + row * 1.5);
    assert!(!s.state().unwrap().is_visible(ItemId(ids::SEEK)));
    s.handle(&mut ui, Input::Chord("Right".into()));
    let out = s.click_item(&mut ui, ItemId(0x1B00_0002)).expect("Start");
    assert_eq!(
        out,
        vec![Action::PlayReplay {
            path: old,
            from: 0.0
        }]
    );
    let _ = std::fs::remove_dir_all(&dir);
}
