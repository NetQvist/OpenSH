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
    // Down arrow at the bottom right scrolls.
    assert_eq!(
        click(&mut s, &t, &p, 290.0, 265.0),
        Some(UiEvent::Scrolled {
            item: list,
            first: 1
        })
    );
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
        click(&mut s, &t, &p, 590.0, 180.0),
        Some(UiEvent::Selected { item: sel, row: 1 })
    );
    assert_eq!(
        click(&mut s, &t, &p, 590.0, 180.0),
        Some(UiEvent::Selected { item: sel, row: 1 }),
        "clamped at the end"
    );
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
