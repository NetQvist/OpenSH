use super::*;
use crate::tree::CanvasPolicy;
use opensh_formats::menu::MenuLayout;

const L: &str = "[G0A I1]\r\nType=1027\r\nItemID=0xA000000\r\nParentID=0x0\r\nPos=0,0,0,0\r\n\
    [G0A I2]\r\nType=1032\r\nItemID=0xA000001\r\nParentID=0xA000000\r\nPos=0,768,100,50\r\n\
    [G0A I3]\r\nType=1031\r\nItemID=0xA000002\r\nParentID=0xA000000\r\nPos=0,768,100,50\r\nNeedFocus=true\r\nIdGroup=2\r\nMat 0=a.tga\r\n\
    [G0A I4]\r\nType=1031\r\nItemID=0xA000003\r\nParentID=0xA000000\r\nPos=100,768,100,50\r\nNeedFocus=true\r\nIdGroup=2\r\nMat 0=a.tga\r\n\
    [G0A I7]\r\nType=1031\r\nItemID=0xA000006\r\nParentID=0xA000000\r\nPos=0,768,1024,768\r\nNeedFocus=true\r\n\
    [G0A I5]\r\nType=1033\r\nItemID=0xA000004\r\nParentID=0xA000000\r\nPos=300,768,100,50\r\n\
    [G0A I6]\r\nType=1029\r\nItemID=0xA000005\r\nParentID=0xA000000\r\nPos=500,768,100,50\r\n\
    [G0A I8]\r\nType=1037\r\nItemID=0xA000007\r\nParentID=0xA000000\r\nPos=0,600,300,100\r\nMaterials=12\r\nMat 8=u.tga\r\nMat 10=d.tga\r\nVisibleItems=4\r\n\
    [G0A I9]\r\nType=1041\r\nItemID=0xA000008\r\nParentID=0xA000000\r\nPos=400,600,200,32\r\nMaterials=12\r\nMat 8=l.tga\r\nMat 10=r.tga\r\n\
    [G0A I10]\r\nType=1034\r\nItemID=0xA000009\r\nParentID=0xA000000\r\nPos=0,400,200,16\r\nSliderNumSteps=10\r\n\
    [G0A I11]\r\nType=1035\r\nItemID=0xA00000A\r\nParentID=0xA000000\r\nPos=0,300,200,30\r\nTextMaxLen=3\r\n\
    [G0A I12]\r\nType=1032\r\nItemID=0xA00000B\r\nParentID=0xA000000\r\nPos=700,768,100,50\r\n";

/// A push button: hover is not down; a press is; dragged off it springs up and the
/// release clicks nothing; a release on it clicks.
#[test]
fn button_down_only_while_pressed_on_it() {
    let (t, p) = setup();
    let b = ItemId(0x0A00_000B);
    let mut s = UiState::default();
    assert_eq!(s.button_look(b), ButtonLook::Normal);
    s.pointer_moved(&t, &p, 750.0, 10.0);
    assert_eq!(s.button_look(b), ButtonLook::Hovered);
    s.pointer_pressed(&t, &p, 750.0, 10.0);
    assert_eq!(s.button_look(b), ButtonLook::Down);
    assert_eq!(
        s.pointer_released(&t, &p, 750.0, 10.0),
        Some(UiEvent::Clicked(b))
    );
    assert_eq!(s.button_look(b), ButtonLook::Hovered);
    s.pointer_pressed(&t, &p, 750.0, 10.0);
    s.pointer_moved(&t, &p, 950.0, 10.0);
    assert_eq!(s.button_look(b), ButtonLook::Normal);
    s.pointer_moved(&t, &p, 750.0, 10.0);
    assert_eq!(s.button_look(b), ButtonLook::Down);
    s.pointer_moved(&t, &p, 950.0, 10.0);
    assert_eq!(s.pointer_released(&t, &p, 950.0, 10.0), None);
    assert_eq!(s.button_look(b), ButtonLook::Normal);
    // Lit by the game: down without the pointer; disabled wins.
    s.set_lit(b, true);
    assert_eq!(s.button_look(b), ButtonLook::Down);
    s.set_enabled(b, false);
    assert_eq!(s.button_look(b), ButtonLook::Disabled);
    // Hover slots: the data's slot 2, else the only highlight (slot 3).
    assert_eq!(ButtonLook::Hovered.slots()[..2], [2, 3]);
    assert_eq!(ButtonLook::Down.slots()[0], 3);
}

fn setup() -> (UiTree, Vec<Placed>) {
    let t = UiTree::new(MenuLayout::parse(L.as_bytes()), CanvasPolicy::Auto);
    let placed = (1..t.nodes.len())
        .map(|n| Placed {
            node: n,
            rect: t.nodes[n].rect.unwrap(),
            scale: 1.0,
        })
        .collect();
    (t, placed)
}

fn click(s: &mut UiState, t: &UiTree, p: &[Placed], x: f32, y: f32) -> Option<UiEvent> {
    s.pointer_pressed(t, p, x, y);
    s.pointer_released(t, p, x, y)
}

#[test]
fn hit_test_takes_topmost_interactive() {
    let (t, p) = setup();
    let mut s = UiState::default();
    assert_eq!(s.hit_test(&t, &p, 10.0, 10.0), Some(ItemId(0x0A00_0002)));
    assert_eq!(s.hit_test(&t, &p, 510.0, 10.0), None, "static text");
    s.set_enabled(ItemId(0x0A00_0002), false);
    assert_eq!(s.hit_test(&t, &p, 10.0, 10.0), Some(ItemId(0x0A00_0001)));
    assert_eq!(s.interaction(ItemId(0x0A00_0002)), Interaction::Disabled);
}

#[test]
fn clicks_select_exclusively_and_toggle() {
    let (t, p) = setup();
    let mut s = UiState::default();
    s.pointer_pressed(&t, &p, 10.0, 10.0);
    assert_eq!(s.interaction(ItemId(0x0A00_0002)), Interaction::Highlighted);
    assert_eq!(
        s.pointer_released(&t, &p, 10.0, 10.0),
        Some(UiEvent::Clicked(ItemId(0x0A00_0002)))
    );
    click(&mut s, &t, &p, 110.0, 10.0);
    assert!(!s.is_selected(ItemId(0x0A00_0002)));
    assert!(s.is_selected(ItemId(0x0A00_0003)));
    s.pointer_moved(&t, &p, 900.0, 10.0);
    assert_eq!(s.interaction(ItemId(0x0A00_0003)), Interaction::Selected);
    // Check box toggles; release elsewhere is no click.
    assert_eq!(
        click(&mut s, &t, &p, 310.0, 10.0),
        Some(UiEvent::Toggled(ItemId(0x0A00_0004), true))
    );
    s.pointer_pressed(&t, &p, 310.0, 10.0);
    assert_eq!(s.pointer_released(&t, &p, 10.0, 10.0), None);
    assert!(s.is_selected(ItemId(0x0A00_0004)));
}

#[test]
fn lists_select_scroll_and_step() {
    let (t, p) = setup();
    let mut s = UiState::default();
    let list = ItemId(0x0A00_0007);
    s.set_rows(list, (0..10).map(|i| format!("row {i}")).collect());
    // Rows are 25 high from top-down y 168; second row.
    assert_eq!(
        click(&mut s, &t, &p, 10.0, 168.0 + 30.0),
        Some(UiEvent::Selected { item: list, row: 1 })
    );
    // The down arrow at the bottom right scrolls as it is pressed (the release adds
    // nothing).
    assert_eq!(
        s.pointer_pressed(&t, &p, 290.0, 265.0),
        Some(UiEvent::Scrolled {
            item: list,
            first: 1
        })
    );
    assert_eq!(s.pointer_released(&t, &p, 290.0, 265.0), None);
    assert_eq!(
        s.wheel(&t, &p, 10.0, 200.0, 10),
        Some(UiEvent::Scrolled {
            item: list,
            first: 6
        })
    );
    s.select_row(list, Some(2), 4);
    assert_eq!(s.list(list).unwrap().first, 2);
    let sel = ItemId(0x0A00_0008);
    s.set_rows(sel, vec!["English".into(), "German".into()]);
    assert_eq!(
        s.pointer_pressed(&t, &p, 590.0, 180.0),
        Some(UiEvent::Selected { item: sel, row: 1 })
    );
    s.pointer_released(&t, &p, 590.0, 180.0);
    assert_eq!(
        s.pointer_pressed(&t, &p, 590.0, 180.0),
        Some(UiEvent::Selected { item: sel, row: 1 }),
        "clamped at the end"
    );
    s.pointer_released(&t, &p, 590.0, 180.0);
}

#[test]
fn sliders_drag_in_steps_and_edit_boxes_type() {
    let (t, p) = setup();
    let mut s = UiState::default();
    let slider = ItemId(0x0A00_0009);
    let y = 368.0 + 8.0;
    assert!(matches!(
        s.pointer_pressed(&t, &p, 8.0, y),
        Some(UiEvent::SliderChanged { fraction, .. }) if fraction == 0.0
    ));
    let ev = s.pointer_moved(&t, &p, 100.0, y);
    assert!(
        matches!(ev, Some(UiEvent::SliderChanged { item, fraction }) if item == slider && (fraction - 0.5).abs() < 1e-6)
    );
    assert_eq!(s.pointer_released(&t, &p, 100.0, y), None);
    assert_eq!(s.pointer_moved(&t, &p, 190.0, y), None, "drag ended");
    let edit = ItemId(0x0A00_000A);
    click(&mut s, &t, &p, 10.0, 470.0);
    assert_eq!(s.focus, Some(edit));
    s.text_input(&t, "Hans");
    assert_eq!(s.text(edit), Some("Han"), "TextMaxLen");
    s.key(Key::Backspace);
    assert_eq!(s.text(edit), Some("Ha"));
    assert_eq!(s.key(Key::Enter), Some(UiEvent::TextSubmitted(edit)));
}

/// A page of five buttons in a cross, a button off the diagonal and a full-screen
/// click-capture image under them (top-down canvas: centre button at 400-500 x 300-350).
const CROSS: &str = "[G0B I1]\r\nType=1027\r\nItemID=0xB000000\r\nParentID=0x0\r\nPos=0,0,0,0\r\n\
    [G0B I2]\r\nType=1031\r\nItemID=0xB000009\r\nParentID=0xB000000\r\nPos=0,768,1024,768\r\nNeedFocus=true\r\nMat 0=a.tga\r\n\
    [G0B I3]\r\nType=1032\r\nItemID=0xB000001\r\nParentID=0xB000000\r\nPos=400,468,100,50\r\n\
    [G0B I4]\r\nType=1032\r\nItemID=0xB000002\r\nParentID=0xB000000\r\nPos=400,668,100,50\r\n\
    [G0B I5]\r\nType=1032\r\nItemID=0xB000003\r\nParentID=0xB000000\r\nPos=400,268,100,50\r\n\
    [G0B I6]\r\nType=1032\r\nItemID=0xB000004\r\nParentID=0xB000000\r\nPos=100,468,100,50\r\n\
    [G0B I7]\r\nType=1032\r\nItemID=0xB000005\r\nParentID=0xB000000\r\nPos=700,468,100,50\r\n\
    [G0B I8]\r\nType=1032\r\nItemID=0xB000006\r\nParentID=0xB000000\r\nPos=650,648,100,50\r\n\
    [G0B I9]\r\nType=1032\r\nItemID=0xB000007\r\nParentID=0xB000000\r\nPos=900,100,100,50\r\n";

/// The page placed at `k` times its canvas size from `(ox, oy)` (another screen size).
fn placed_at(t: &UiTree, k: f32, ox: f32, oy: f32) -> Vec<Placed> {
    (1..t.nodes.len())
        .map(|n| {
            let r = t.nodes[n].rect.unwrap();
            Placed {
                node: n,
                rect: Rect::new(ox + r.x * k, oy + r.y * k, r.w * k, r.h * k),
                scale: k,
            }
        })
        .collect()
}

/// The arrow keys move the focus to the nearest control in their direction, at every
/// screen size: along the direction plus twice across it (the button off the diagonal
/// loses to the one straight right), never onto a control that covers the focused one;
/// nothing that way keeps the focus. Enter clicks the focused button, which draws hovered.
#[test]
fn arrow_keys_move_the_focus_by_geometry() {
    let t = UiTree::new(MenuLayout::parse(CROSS.as_bytes()), CanvasPolicy::Auto);
    let id = |n: u32| ItemId(0x0B00_0000 + n);
    for (k, ox, oy) in [(1.0, 0.0, 0.0), (1.40625, 240.0, 0.0), (0.75, 10.0, 96.0)] {
        let p = placed_at(&t, k, ox, oy);
        let mut s = UiState::default();
        // Nothing focused: Down takes the first control in reading order (never the
        // capture layer behind them all).
        assert_eq!(s.nav_key(&t, &p, Key::Down), None);
        assert_eq!(s.key_focus(), Some(id(2)));
        s.set_key_focus(Some(id(1)));
        for (key, want) in [
            (Key::Up, 2),
            (Key::Down, 1),
            (Key::Down, 3),
            (Key::Up, 1),
            (Key::Left, 4),
            (Key::Right, 1),
            (Key::Right, 5),
            (Key::Right, 7),
            (Key::Right, 7),
        ] {
            s.nav_key(&t, &p, key);
            assert_eq!(s.key_focus(), Some(id(want)), "{key:?} at scale {k}");
        }
        // Across counts twice: left of the bottom-right button the low one wins.
        assert_eq!(s.move_focus(&t, &p, Direction::Left), Some(id(3)));
        s.set_key_focus(Some(id(5)));
        assert_eq!(s.move_focus(&t, &p, Direction::Up), Some(id(6)));
        assert!(s.key_focus_shown());
        assert_eq!(s.button_look(id(6)), ButtonLook::Hovered);
        assert_eq!(s.interaction(id(6)), Interaction::Highlighted);
        assert_eq!(s.nav_key(&t, &p, Key::Enter), Some(UiEvent::Clicked(id(6))));
        // The pointer onto another control takes the focus and the key's look goes.
        let r = p
            .iter()
            .find(|q| t.layout.items[q.node].id == id(2))
            .unwrap()
            .rect;
        s.pointer_moved(&t, &p, r.x + 1.0, r.y + 1.0);
        assert_eq!(s.key_focus(), Some(id(2)));
        assert!(!s.key_focus_shown());
        assert_eq!(s.button_look(id(6)), ButtonLook::Normal);
        // A key moving on from under the pointer: one hover look, the key's.
        s.nav_key(&t, &p, Key::Down);
        assert_eq!(s.key_focus(), Some(id(1)));
        assert_eq!(s.button_look(id(1)), ButtonLook::Hovered);
        assert_eq!(s.button_look(id(2)), ButtonLook::Normal);
        assert_eq!(s.interaction(id(2)), Interaction::Normal);
        // Tab goes on in reading order and wraps.
        s.set_key_focus(Some(id(7)));
        s.nav_key(&t, &p, Key::Tab);
        assert_eq!(s.key_focus(), Some(id(2)), "wraps to the top row");
        // A disabled or hidden control never takes it.
        s.set_key_focus(Some(id(1)));
        s.set_enabled(id(5), false);
        s.nav_key(&t, &p, Key::Right);
        assert_eq!(s.key_focus(), Some(id(6)), "the next one right instead");
    }
}

/// A left-aligned column of buttons of two widths, and a control parked off screen.
const COLUMN: &str = "[G0C I1]\r\nType=1027\r\nItemID=0xC000000\r\nParentID=0x0\r\nPos=0,0,0,0\r\n\
    [G0C I2]\r\nType=1032\r\nItemID=0xC000001\r\nParentID=0xC000000\r\nPos=70,700,700,30\r\n\
    [G0C I3]\r\nType=1032\r\nItemID=0xC000002\r\nParentID=0xC000000\r\nPos=70,660,400,30\r\n\
    [G0C I4]\r\nType=1032\r\nItemID=0xC000003\r\nParentID=0xC000000\r\nPos=70,620,400,30\r\n\
    [G0C I5]\r\nType=1032\r\nItemID=0xC000004\r\nParentID=0xC000000\r\nPos=70,580,700,30\r\n\
    [G0C I6]\r\nType=1032\r\nItemID=0xC000005\r\nParentID=0xC000000\r\nPos=70,540,400,30\r\n\
    [G0C I7]\r\nType=1032\r\nItemID=0xC000006\r\nParentID=0xC000000\r\nPos=70,500,700,30\r\n\
    [G0C I8]\r\nType=1032\r\nItemID=0xC000007\r\nParentID=0xC000000\r\nPos=-1000,1,1,1\r\n";

/// Down and Up walk a left-aligned column of mixed-width buttons one by one (across counts
/// the gap between the rectangles, not between their centres), and never onto a control
/// parked off screen.
#[test]
fn arrow_keys_walk_a_mixed_width_column() {
    let t = UiTree::new(MenuLayout::parse(COLUMN.as_bytes()), CanvasPolicy::Auto);
    let id = |n: u32| ItemId(0x0C00_0000 + n);
    for (k, ox, oy) in [(1.0, 0.0, 0.0), (1.40625, 240.0, 0.0)] {
        let p = placed_at(&t, k, ox, oy);
        let mut s = UiState::default();
        s.set_key_focus(Some(id(1)));
        for want in 2..=6 {
            assert_eq!(s.nav_key(&t, &p, Key::Down), None);
            assert_eq!(s.key_focus(), Some(id(want)), "Down at scale {k}");
        }
        assert_eq!(
            s.move_focus(&t, &p, Direction::Down),
            None,
            "the parked one"
        );
        assert_eq!(s.key_focus(), Some(id(6)));
        for want in (1..=5).rev() {
            s.nav_key(&t, &p, Key::Up);
            assert_eq!(s.key_focus(), Some(id(want)), "Up at scale {k}");
        }
    }
}

/// Two buttons side by side, the right one a little lower and taller, over a third.
const ROW: &str = "[G0D I1]\r\nType=1027\r\nItemID=0xD000000\r\nParentID=0x0\r\nPos=0,0,0,0\r\n\
    [G0D I2]\r\nType=1032\r\nItemID=0xD000001\r\nParentID=0xD000000\r\nPos=100,500,100,30\r\n\
    [G0D I3]\r\nType=1032\r\nItemID=0xD000002\r\nParentID=0xD000000\r\nPos=205,499,100,40\r\n\
    [G0D I4]\r\nType=1032\r\nItemID=0xD000003\r\nParentID=0xD000000\r\nPos=100,440,100,30\r\n";

/// Down from a button goes to the one below it, not to its neighbour in the row whose
/// centre lies a little lower; Right still goes to the neighbour.
#[test]
fn arrow_keys_prefer_controls_wholly_beyond() {
    let t = UiTree::new(MenuLayout::parse(ROW.as_bytes()), CanvasPolicy::Auto);
    let id = |n: u32| ItemId(0x0D00_0000 + n);
    for (k, ox, oy) in [(1.0, 0.0, 0.0), (1.40625, 240.0, 0.0)] {
        let p = placed_at(&t, k, ox, oy);
        let mut s = UiState::default();
        s.set_key_focus(Some(id(1)));
        assert_eq!(
            s.move_focus(&t, &p, Direction::Down),
            Some(id(3)),
            "scale {k}"
        );
        s.set_key_focus(Some(id(1)));
        assert_eq!(
            s.move_focus(&t, &p, Direction::Right),
            Some(id(2)),
            "scale {k}"
        );
    }
}

/// A focused list: Up/Down a row scrolled into view, Page Up/Down a page, Home/End the
/// ends, Left/Right previous and next, Enter activates the selected row.
#[test]
fn list_keys_select_and_scroll() {
    let (t, p) = setup();
    let list = ItemId(0x0A00_0007);
    let mut s = UiState::default();
    s.set_rows(list, (0..10).map(|i| format!("row {i}")).collect());
    s.set_key_focus(Some(list));
    assert!(s.holds_keyboard(&t));
    let sel = |row| Some(UiEvent::Selected { item: list, row });
    assert_eq!(s.nav_key(&t, &p, Key::Down), sel(0), "first shown row");
    assert_eq!(s.nav_key(&t, &p, Key::Down), sel(1));
    assert_eq!(s.nav_key(&t, &p, Key::Up), sel(0));
    assert_eq!(s.nav_key(&t, &p, Key::Up), None, "at the top");
    assert_ne!(
        s.key_focus(),
        Some(list),
        "Up past the first row leaves the list"
    );
    s.set_key_focus(Some(list));
    assert_eq!(s.nav_key(&t, &p, Key::PageDown), sel(4));
    assert_eq!(s.list(list).unwrap().first, 1, "scrolled to show it");
    assert_eq!(s.nav_key(&t, &p, Key::End), sel(9));
    assert_eq!(s.list(list).unwrap().first, 6);
    assert_eq!(s.nav_key(&t, &p, Key::PageDown), None);
    assert_eq!(s.nav_key(&t, &p, Key::PageUp), sel(5));
    assert_eq!(s.nav_key(&t, &p, Key::Home), sel(0));
    assert_eq!(s.list(list).unwrap().first, 0);
    assert_eq!(
        s.nav_key(&t, &p, Key::Right),
        Some(UiEvent::Stepped {
            item: list,
            forward: true
        })
    );
    assert_eq!(
        s.nav_key(&t, &p, Key::Left),
        Some(UiEvent::Stepped {
            item: list,
            forward: false
        })
    );
    assert_eq!(
        s.nav_key(&t, &p, Key::Enter),
        Some(UiEvent::Activated { item: list, row: 0 })
    );
    assert_eq!(s.key_focus(), Some(list), "the list keeps the focus");
    // Down past the last row goes on to the slider below; an empty list never keeps the
    // arrow keys either.
    s.nav_key(&t, &p, Key::End);
    assert_eq!(s.nav_key(&t, &p, Key::Down), None);
    assert_eq!(s.key_focus(), Some(ItemId(0x0A00_0009)));
    s.set_rows(list, Vec::new());
    s.set_key_focus(Some(list));
    s.nav_key(&t, &p, Key::Down);
    assert_eq!(s.key_focus(), Some(ItemId(0x0A00_0009)), "empty list");
}

/// A focused selector: Left/Right step its value, stopping at the ends unless it wraps;
/// Enter chooses (activates) the value; Up/Down move the focus away.
#[test]
fn selector_keys_step_and_wrap() {
    let (t, p) = setup();
    let sel = ItemId(0x0A00_0008);
    let mut s = UiState::default();
    s.set_rows(sel, vec!["a".into(), "b".into(), "c".into()]);
    s.select_row(sel, Some(0), 1);
    s.set_key_focus(Some(sel));
    let at = |row| Some(UiEvent::Selected { item: sel, row });
    assert_eq!(s.nav_key(&t, &p, Key::Left), None, "stops at the first");
    assert_eq!(s.nav_key(&t, &p, Key::Right), at(1));
    assert_eq!(s.nav_key(&t, &p, Key::Right), at(2));
    assert_eq!(s.nav_key(&t, &p, Key::Right), None, "stops at the last");
    s.set_wrap(sel, true);
    assert_eq!(s.nav_key(&t, &p, Key::Right), at(0), "wraps");
    assert_eq!(s.nav_key(&t, &p, Key::Left), at(2), "wraps back");
    assert_eq!(
        s.nav_key(&t, &p, Key::Enter),
        Some(UiEvent::Activated { item: sel, row: 2 })
    );
    // The arrows wrap too.
    assert_eq!(s.pointer_pressed(&t, &p, 590.0, 180.0), at(0));
    s.pointer_released(&t, &p, 590.0, 180.0);
    s.nav_key(&t, &p, Key::Down);
    assert_ne!(s.key_focus(), Some(sel), "Down leaves the selector");
}

/// A held list arrow steps as it is pressed and again every 0.1 s of interface time
/// while the pointer stays on it; off the arrow it waits, the release ends it.
#[test]
fn held_list_arrow_repeats_every_tenth_of_a_second() {
    let (t, p) = setup();
    let list = ItemId(0x0A00_0007);
    let mut s = UiState::default();
    s.set_rows(list, (0..20).map(|i| format!("row {i}")).collect());
    let first = |s: &UiState| s.list(list).unwrap().first;
    s.pointer_moved(&t, &p, 290.0, 265.0);
    assert!(s.pointer_pressed(&t, &p, 290.0, 265.0).is_some());
    assert_eq!(first(&s), 1);
    s.tick(0.05);
    assert!(s.take_repeats().is_empty(), "not yet");
    s.tick(0.05);
    assert_eq!(
        s.take_repeats(),
        vec![UiEvent::Scrolled {
            item: list,
            first: 2
        }]
    );
    // A slow frame: two steps.
    s.tick(0.25);
    assert_eq!(s.take_repeats().len(), 2);
    assert_eq!(first(&s), 4);
    // Off the arrow: no steps; back on it, the count starts again.
    s.pointer_moved(&t, &p, 10.0, 200.0);
    s.tick(0.3);
    assert!(s.take_repeats().is_empty());
    s.pointer_moved(&t, &p, 290.0, 265.0);
    s.tick(0.1);
    assert_eq!(s.take_repeats().len(), 1);
    assert_eq!(s.pointer_released(&t, &p, 290.0, 265.0), None);
    s.tick(1.0);
    assert!(s.take_repeats().is_empty(), "released");
    assert_eq!(first(&s), 5);
    // Thirty ticks of a frame each at 60 Hz: five steps in half a second.
    s.pointer_pressed(&t, &p, 290.0, 265.0);
    let mut steps = 0;
    for _ in 0..30 {
        s.tick(1.0 / 60.0);
        steps += s.take_repeats().len();
    }
    assert_eq!(steps, 5);
    s.pointer_released(&t, &p, 290.0, 265.0);
}

/// Two clicks on one row within half a second of interface time activate it; slower, or
/// on another row, they select.
#[test]
fn a_double_click_on_a_row_activates_it() {
    let (t, p) = setup();
    let list = ItemId(0x0A00_0007);
    let mut s = UiState::default();
    s.set_rows(list, (0..10).map(|i| format!("row {i}")).collect());
    let (x, y) = (10.0, 168.0 + 30.0);
    assert_eq!(
        click(&mut s, &t, &p, x, y),
        Some(UiEvent::Selected { item: list, row: 1 })
    );
    s.tick(0.3);
    assert_eq!(
        click(&mut s, &t, &p, x, y),
        Some(UiEvent::Activated { item: list, row: 1 })
    );
    // A third click starts again.
    assert_eq!(
        click(&mut s, &t, &p, x, y),
        Some(UiEvent::Selected { item: list, row: 1 })
    );
    s.tick(0.6);
    assert_eq!(
        click(&mut s, &t, &p, x, y),
        Some(UiEvent::Selected { item: list, row: 1 }),
        "too slow"
    );
    assert_eq!(
        click(&mut s, &t, &p, x, y + 25.0),
        Some(UiEvent::Selected { item: list, row: 2 }),
        "another row"
    );
}

/// An edit box taking text keeps its editing keys; Up and Tab leave it for the next
/// control; Enter on a focused edit box starts typing again. Sliders step by key.
#[test]
fn edit_boxes_and_sliders_under_the_keys() {
    let (t, p) = setup();
    let mut s = UiState::default();
    let edit = ItemId(0x0A00_000A);
    click(&mut s, &t, &p, 10.0, 470.0);
    assert_eq!(s.focus, Some(edit));
    assert!(s.holds_keyboard(&t));
    s.text_input(&t, "Ab");
    assert_eq!(s.nav_key(&t, &p, Key::Left), None, "no caret");
    assert_eq!(
        s.nav_key(&t, &p, Key::Backspace),
        Some(UiEvent::TextEdited(edit))
    );
    assert_eq!(s.text(edit), Some("A"));
    s.nav_key(&t, &p, Key::Up);
    assert_eq!(s.focus, None, "left the box");
    let slider = ItemId(0x0A00_0009);
    assert_eq!(s.key_focus(), Some(slider), "the slider above it");
    assert!(!s.holds_keyboard(&t));
    assert!(matches!(
        s.nav_key(&t, &p, Key::Right),
        Some(UiEvent::SliderChanged { item, fraction }) if item == slider && (fraction - 0.1).abs() < 1e-6
    ));
    s.nav_key(&t, &p, Key::Down);
    assert_eq!(s.key_focus(), Some(edit));
    assert_eq!(s.nav_key(&t, &p, Key::Enter), Some(UiEvent::Clicked(edit)));
    assert_eq!(s.focus, Some(edit), "typing again");
}

/// A show or hide given a time fades the item's alpha at 1 / time: none, half and full
/// (or clear and hidden) at 0, half and the whole time; without a time it switches.
#[test]
fn show_and_hide_fade_at_one_over_the_time() {
    let id = ItemId(0x0A00_0005);
    let mut s = UiState::default();
    s.set_visible(id, false);
    s.show(id, true, Some(0.2));
    assert!(s.is_visible(id));
    assert_eq!(s.alpha(id), 0.0);
    s.tick(0.1);
    assert!((s.alpha(id) - 0.5).abs() < 1e-5);
    s.tick(0.1);
    assert_eq!(s.alpha(id), 1.0);
    assert!(!s.animating());
    s.show(id, false, Some(0.2));
    assert!(s.is_visible(id), "still shown while it fades out");
    assert_eq!(s.alpha(id), 1.0);
    s.tick(0.1);
    assert!((s.alpha(id) - 0.5).abs() < 1e-5);
    s.tick(0.1);
    assert!(!s.is_visible(id));
    // Shown again half way out: back in from where it was.
    s.show(id, true, None);
    s.show(id, false, Some(0.2));
    s.tick(0.1);
    s.show(id, true, Some(0.2));
    assert!((s.alpha(id) - 0.5).abs() < 1e-5);
    s.tick(0.1);
    assert_eq!(s.alpha(id), 1.0);
    // No time: at once; a switch at once ends a fade.
    s.show(id, false, None);
    assert!(!s.is_visible(id));
    s.show(id, true, Some(1.0));
    s.set_visible(id, true);
    assert_eq!(s.alpha(id), 1.0);
}

/// A list's rows stay invisible before 80 % of its reveal and rise to full at its end.
#[test]
fn a_list_reveals_its_rows_late_in_its_timer() {
    let list = ItemId(0x0A00_0007);
    let mut s = UiState::default();
    assert_eq!(s.list_alpha(list), 1.0);
    s.reveal_list(list, 0.2);
    assert_eq!(s.list_alpha(list), 0.0);
    s.tick(0.15);
    assert_eq!(s.list_alpha(list), 0.0, "invisible before 80 %");
    s.tick(0.02);
    assert!((s.list_alpha(list) - 0.25).abs() < 1e-3);
    s.tick(0.03);
    assert_eq!(s.list_alpha(list), 1.0);
    assert!(!s.animating());
}

/// A selector's new value is scrambled for its steps, a new shift each step, the count
/// running down to the plain text.
#[test]
fn the_selector_scramble_runs_down() {
    let sel = ItemId(0x0A00_0008);
    let mut s = UiState::default();
    assert_eq!(s.selector_text(sel, "Hard"), "Hard");
    s.scramble(sel);
    assert_eq!(s.scramble_steps(sel), widgets::SCRAMBLE_STEPS);
    let first = s.selector_text(sel, "Hard").into_owned();
    assert_ne!(first, "Hard");
    assert_eq!(first, first.to_lowercase());
    let mut steps = vec![s.scramble_steps(sel)];
    for _ in 0..widgets::SCRAMBLE_STEPS {
        s.tick(widgets::SCRAMBLE_STEP_SECONDS);
        steps.push(s.scramble_steps(sel));
    }
    let want: Vec<u32> = (0..=widgets::SCRAMBLE_STEPS).rev().collect();
    assert_eq!(steps, want);
    assert_eq!(s.selector_text(sel, "Hard"), "Hard");
}

/// Typed and counted texts show their part while they run; finishing ends every
/// animation as at its end.
#[test]
fn texts_type_and_count_and_finish_on_input() {
    let (title, day, list) = (ItemId(1), ItemId(2), ItemId(3));
    let mut s = UiState::default();
    s.type_text(title, 7);
    s.count_up(day, 1);
    s.reveal_list(list, 0.2);
    s.set_visible(ItemId(4), true);
    s.show(ItemId(4), false, Some(0.2));
    assert_eq!(s.shown_text(title, "OPTIONS"), "");
    assert_eq!(s.shown_text(day, "17"), "1");
    s.tick(0.1);
    assert_eq!(s.shown_text(title, "OPTIONS"), "OPT");
    assert_eq!(s.shown_text(day, "17"), "3");
    s.finish_animations();
    assert!(!s.animating());
    assert_eq!(s.shown_text(title, "OPTIONS"), "OPTIONS");
    assert_eq!(s.shown_text(day, "17"), "17");
    assert_eq!(s.list_alpha(list), 1.0);
    assert!(!s.is_visible(ItemId(4)), "a hide in progress ends hidden");
}

/// A text item's size: 1 unless set; 1, zero or a non-number clears it.
#[test]
fn text_scale_is_set_and_cleared() {
    let mut s = UiState::default();
    let id = ItemId(7);
    assert_eq!(s.text_scale(id), 1.0);
    s.set_text_scale(id, Some(1.25));
    assert_eq!(s.text_scale(id), 1.25);
    for clear in [Some(1.0), Some(0.0), Some(f32::NAN), None] {
        s.set_text_scale(id, Some(0.85));
        s.set_text_scale(id, clear);
        assert_eq!(s.text_scale(id), 1.0, "{clear:?}");
    }
}
