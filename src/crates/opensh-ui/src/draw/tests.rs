#[test]
fn scroll_lines_fade_at_both_edges() {
    use super::scroll_fade;
    assert_eq!(scroll_fade(100.0, 0.0, 200.0, 20.0), 1.0);
    assert_eq!(scroll_fade(200.0, 0.0, 200.0, 20.0), 0.0);
    assert_eq!(scroll_fade(0.0, 0.0, 200.0, 20.0), 0.0);
    assert_eq!(scroll_fade(190.0, 0.0, 200.0, 20.0), 0.5);
    assert_eq!(scroll_fade(10.0, 0.0, 200.0, 20.0), 0.5);
    assert_eq!(scroll_fade(300.0, 0.0, 200.0, 20.0), 0.0);
}
use super::*;
use opensh_formats::off::{Font, Glyph};

#[test]
fn raised_sheets_draw_last_with_their_parts() {
    use crate::tree::{CanvasPolicy, UiTree};
    use opensh_formats::menu::MenuLayout;
    // A page with a sheet, a tool handle with two parts, and a button.
    const L: &str = "[G31 I1]\r\nType=1027\r\nItemID=0x31000000\r\nParentID=0x0\r\nPos=0,0,0,0\r\n\
        [G31 I2]\r\nType=1031\r\nItemID=0x31000001\r\nParentID=0x31000000\r\nPos=0,768,100,100\r\nDrag=true\r\nMat 0=a.tga\r\n\
        [G31 I3]\r\nType=1031\r\nItemID=0x31000200\r\nParentID=0x31000000\r\nPos=50,700,100,20\r\nDrag=true\r\n\
        [G31 I4]\r\nType=1030\r\nItemID=0x31000201\r\nParentID=0x31000200\r\nPos=0,0,100,20\r\nDrag=true\r\nMat 0=w.tga\r\n\
        [G31 I5]\r\nType=1030\r\nItemID=0x31000202\r\nParentID=0x31000200\r\nPos=0,100,100,100\r\nDrag=true\r\nMat 0=k.tga\r\n\
        [G31 I6]\r\nType=1032\r\nItemID=0x31000003\r\nParentID=0x31000000\r\nPos=500,768,40,40\r\n";
    let t = UiTree::new(MenuLayout::parse(L.as_bytes()), CanvasPolicy::Auto);
    let n = |id: u32| t.node(ItemId(id)).expect("node");
    let page = n(0x3100_0000);
    let plain = t.subtree(page);
    assert_eq!(front_order(&t, page, &[]), plain);
    let mut s = UiState::default();
    s.raise(n(0x3100_0200));
    s.raise(n(0x3100_0001));
    let order = front_order(&t, page, s.front());
    assert_eq!(order.len(), plain.len());
    let tail: Vec<u32> = order[order.len() - 4..]
        .iter()
        .map(|&i| t.layout.items[i].id.0)
        .collect();
    // The handle with its parts, then the sheet raised after it on top.
    assert_eq!(tail[0], 0x3100_0200);
    assert!(tail[1..3].contains(&0x3100_0201) && tail[1..3].contains(&0x3100_0202));
    assert_eq!(tail[3], 0x3100_0001);
    // Raising the handle again puts it back on top.
    s.raise(n(0x3100_0200));
    let order = front_order(&t, page, s.front());
    assert_eq!(t.layout.items[order[order.len() - 3]].id.0, 0x3100_0200);
}

#[test]
fn lowered_items_draw_first_under_their_siblings() {
    use crate::tree::{CanvasPolicy, UiTree};
    use opensh_formats::menu::MenuLayout;
    // A page with a frame picture, a button, and a group of two (a periscope cover
    // listed after the frame, as on the GWX pages).
    const L: &str = "[G31 I1]\r\nType=1027\r\nItemID=0x31000000\r\nParentID=0x0\r\nPos=0,0,0,0\r\n\
        [G31 I2]\r\nType=1031\r\nItemID=0x31000001\r\nParentID=0x31000000\r\nPos=0,768,100,100\r\nMat 0=a.tga\r\n\
        [G31 I3]\r\nType=1032\r\nItemID=0x31000003\r\nParentID=0x31000000\r\nPos=500,768,40,40\r\n\
        [G31 I4]\r\nType=1027\r\nItemID=0x31000200\r\nParentID=0x31000000\r\nPos=0,768,100,100\r\n\
        [G31 I5]\r\nType=1031\r\nItemID=0x31000201\r\nParentID=0x31000200\r\nPos=0,768,100,20\r\nMat 0=w.tga\r\n\
        [G31 I6]\r\nType=1031\r\nItemID=0x31000202\r\nParentID=0x31000200\r\nPos=0,700,100,100\r\nMat 0=k.tga\r\n";
    let t = UiTree::new(MenuLayout::parse(L.as_bytes()), CanvasPolicy::Auto);
    let n = |id: u32| t.node(ItemId(id)).expect("node");
    let page = n(0x3100_0000);
    let mut s = UiState::default();
    s.lower(n(0x3100_0200));
    let mut order = front_order(&t, page, s.front());
    lower_in_order(&t, &mut order, page, s.back());
    let ids: Vec<u32> = order.iter().map(|&i| t.layout.items[i].id.0).collect();
    // The page, then the group with its parts, then the frame and the button.
    assert_eq!(ids.len(), 6);
    assert_eq!(&ids[..2], &[0x3100_0000, 0x3100_0200]);
    assert!(ids[2..4].contains(&0x3100_0201) && ids[2..4].contains(&0x3100_0202));
    assert!(ids[4..].contains(&0x3100_0001) && ids[4..].contains(&0x3100_0003));
}

#[test]
fn screen_pages_are_cut_to_their_canvas() {
    let content = Rect::new(100.0, 0.0, 800.0, 600.0);
    let image = |dst: Rect, clip: Option<Rect>| DrawCmd::Image {
        texture: TextureId(0),
        src: Rect::new(0.0, 0.0, 1.0, 1.0),
        dst,
        tint: [255; 4],
        clip,
    };
    let below = image(Rect::new(0.0, 0.0, 50.0, 50.0), None);
    let mut cmds = vec![
        below.clone(),
        // A chart sheet running off the left edge, one wholly beside the page, a
        // clipped text box, a fill and the edge extension.
        image(Rect::new(-500.0, 0.0, 650.0, 40.0), None),
        image(Rect::new(0.0, 100.0, 90.0, 40.0), None),
        image(
            Rect::new(90.0, 10.0, 40.0, 20.0),
            Some(Rect::new(80.0, 10.0, 40.0, 20.0)),
        ),
        DrawCmd::Fill {
            dst: Rect::new(850.0, 500.0, 100.0, 200.0),
            color: [0; 4],
        },
        DrawCmd::ExtendEdges { content },
    ];
    clip_to_page(&mut cmds, 1, content);
    assert_eq!(cmds.len(), 5, "the command beside the page is dropped");
    assert_eq!(cmds[0], below, "earlier pages untouched");
    assert!(matches!(cmds[1], DrawCmd::Image { clip: Some(c), .. } if c == content));
    assert!(matches!(
        cmds[2],
        DrawCmd::Image { clip: Some(c), .. } if c == Rect::new(100.0, 10.0, 20.0, 20.0)
    ));
    assert!(matches!(
        cmds[3],
        DrawCmd::Fill { dst, .. } if dst == Rect::new(850.0, 500.0, 50.0, 100.0)
    ));
    assert!(matches!(cmds[4], DrawCmd::ExtendEdges { .. }));
}

#[test]
fn sources_wrap_at_the_texture_edge() {
    let dst = Rect::new(0.0, 0.0, 512.0, 200.0);
    let p = wrap_pieces(Rect::new(404.0, 0.0, 512.0, 200.0), dst, 512.0, 256.0);
    assert_eq!(p.len(), 2);
    assert_eq!(p[0].0, Rect::new(404.0, 0.0, 108.0, 200.0));
    assert_eq!(p[0].1, Rect::new(0.0, 0.0, 108.0, 200.0));
    assert_eq!(p[1].0, Rect::new(0.0, 0.0, 404.0, 200.0));
    assert_eq!(p[1].1, Rect::new(108.0, 0.0, 404.0, 200.0));
    let inside = Rect::new(10.0, 10.0, 40.0, 40.0);
    assert_eq!(wrap_pieces(inside, dst, 512.0, 256.0), vec![(inside, dst)]);
}

#[test]
fn text_alignment_and_lines() {
    let glyphs = vec![Glyph {
        code: b'A',
        x: 0,
        y: 0,
        width: 4,
        height: 6,
    }];
    let font = BitmapFont::new(&Font { flag: 0, glyphs }, TextureId(0), 8, 8);
    let mut out = Vec::new();
    // Right aligned + vertical centre, two lines, scale 2.
    layout_text(
        &font,
        "A|AA",
        Rect::new(0.0, 0.0, 100.0, 40.0),
        &TextStyle::new(0x6, 2.0, [255; 4]),
        &mut out,
    );
    let dst: Vec<Rect> = out
        .iter()
        .map(|c| match c {
            DrawCmd::Image { dst, .. } => *dst,
            _ => unreachable!(),
        })
        .collect();
    assert_eq!(dst.len(), 3);
    // Line height 12, two lines = 24 in a 40 box -> top 8.
    assert_eq!(dst[0], Rect::new(92.0, 8.0, 8.0, 12.0));
    // One glyph width only, so the face counts as fixed pitch (no letter spacing):
    // "AA" is 8 font px = 16 -> starts at 84.
    assert_eq!(dst[1].x, 84.0);
    assert_eq!(dst[1].y, 20.0);
    assert_eq!(text_align(0x1), (0.5, 0.0));
    assert_eq!(text_align(0x0), (0.0, 0.0));
    assert_eq!(text_align(0x9), (0.5, 1.0));
    // Wrapping: "A A A" in a box 9 font px wide (A = 4 px, space 4 px) -> "A A", "A".
    let lines = wrap_lines(&font, "A A A||A", 12.0, true);
    assert_eq!(
        lines,
        vec![b"A A".to_vec(), b"A".to_vec(), vec![], b"A".to_vec()]
    );
    assert_eq!(wrap_lines(&font, "A A A", 12.0, false).len(), 1);
    assert_eq!(text_lines("a€|b"), vec![vec![b'a', 0x80], vec![b'b']]);
}

#[test]
fn tabs_put_the_pen_at_a_fixed_column() {
    let glyphs = vec![Glyph {
        code: b'A',
        x: 0,
        y: 0,
        width: 4,
        height: 6,
    }];
    let font = BitmapFont::new(&Font { flag: 0, glyphs }, TextureId(0), 8, 8);
    let at = |text: &[u8]| -> Vec<f32> {
        place_line(&font, text, Some(20.0), None)
            .0
            .iter()
            .map(|g| g.0)
            .collect()
    };
    assert_eq!(at(b"A\tA"), vec![0.0, 20.0]);
    assert_eq!(at(b"A\t\t\tA"), vec![0.0, 20.0]);
    // Text already past the column: the next word is drawn back at it.
    assert_eq!(at(b"AAAAAAA\tA")[7], 20.0);
    // With a second column the line's second run goes there (the damage page).
    let two: Vec<f32> = place_line(&font, b"A\tA\tA", Some(20.0), Some(50.0))
        .0
        .iter()
        .map(|g| g.0)
        .collect();
    assert_eq!(two, vec![0.0, 20.0, 50.0]);
}

#[test]
fn source_clipping_keeps_scale() {
    let (s, d) = clip_source(
        Rect::new(96.0, 0.0, 64.0, 32.0),
        Rect::new(10.0, 10.0, 128.0, 64.0),
        128.0,
        128.0,
    )
    .unwrap();
    assert_eq!(s, Rect::new(96.0, 0.0, 32.0, 32.0));
    assert_eq!(d, Rect::new(10.0, 10.0, 64.0, 64.0));
    assert!(clip_source(Rect::new(200.0, 0.0, 8.0, 8.0), d, 128.0, 128.0).is_none());
    // Mirrored: starts at 32 and runs left past 0; the visible half maps to the
    // destination's left half and stays mirrored.
    let (s, d) = clip_source(
        Rect::new(32.0, 0.0, -64.0, 8.0),
        Rect::new(0.0, 0.0, 64.0, 8.0),
        128.0,
        128.0,
    )
    .unwrap();
    assert_eq!(s, Rect::new(32.0, 0.0, -32.0, 8.0));
    assert_eq!(d, Rect::new(0.0, 0.0, 32.0, 8.0));
    // Mirrored from 0 over the whole width: wraps to the far edge, the full row.
    let (s, d) = clip_source(
        Rect::new(0.0, 0.0, -128.0, 8.0),
        Rect::new(0.0, 0.0, 64.0, 8.0),
        128.0,
        128.0,
    )
    .unwrap();
    assert_eq!(s, Rect::new(128.0, 0.0, -128.0, 8.0));
    assert_eq!(d, Rect::new(0.0, 0.0, 64.0, 8.0));
    // Starting right at the far edge: wraps to the start (the empty-place outline crops
    // `0, 1, -1, 0.59375`: its top rows, mirrored).
    let (s, d) = clip_source(
        Rect::new(0.0, 32.0, -64.0, 19.0),
        Rect::new(0.0, 0.0, 128.0, 19.0),
        64.0,
        32.0,
    )
    .unwrap();
    assert_eq!(s, Rect::new(64.0, 0.0, -64.0, 19.0));
    assert_eq!(d, Rect::new(0.0, 0.0, 128.0, 19.0));
}

/// A bitmap array with a fill draws the second cell over the first, cut at the share of
/// its width.
#[test]
fn a_fill_draws_the_second_cell_over_part_of_the_first() {
    use crate::assets::{FontStore, Texture, TextureStore};
    use crate::tree::{CanvasPolicy, UiTree};
    use opensh_formats::menu::{MenuLayout, StringTable};
    const L: &str = "[G31 I1]\r\nType=1027\r\nItemID=0x31000000\r\nParentID=0x0\r\nPos=0,0,0,0\r\n\
        [G31 I2]\r\nType=1031\r\nItemID=0x31000001\r\nParentID=0x31000000\r\nPos=10,758,100,20\r\n\
        Materials=2\r\nDisplay=2;Linear\r\nMat 0=data/a.tga\r\nCrop 0=0,0,1,0.5\r\n\
        Mat 1=data/a.tga\r\nCrop 1=0,0.5,1,0.5\r\n";
    let mut ui = Ui {
        vfs: opensh_vfs::Vfs::default(),
        tree: UiTree::new(MenuLayout::parse(L.as_bytes()), CanvasPolicy::Auto),
        strings: StringTable::default(),
        own: StringTable::default(),
        textures: TextureStore::default(),
        fonts: FontStore::default(),
        help: Default::default(),
    };
    let key = opensh_vfs::normalise("data/a.tga");
    let texture = Texture::from_rgba(&key, 16, 16, vec![255; 16 * 16 * 4]);
    ui.textures.add_decoded(vec![key], vec![Ok(texture)]);
    let page = ui.tree.node(ItemId(0x3100_0000)).expect("page");
    let id = ItemId(0x3100_0001);
    let images = |ui: &mut Ui, state: &UiState| -> Vec<DrawCmd> {
        ui.draw(&[page], Viewport::new(1024, 768), state, &HashMap::new())
            .cmds
            .into_iter()
            .filter(|c| matches!(c, DrawCmd::Image { .. }))
            .collect()
    };
    let mut state = UiState::default();
    state.set_value(id, 0);
    assert_eq!(images(&mut ui, &state).len(), 1);
    state.set_fill(id, Some((1, 0.25)));
    let filled = images(&mut ui, &state);
    assert_eq!(filled.len(), 2, "{filled:?}");
    let DrawCmd::Image { src, clip, dst, .. } = filled[1] else {
        panic!("{filled:?}");
    };
    assert_eq!(src.y, 8.0);
    let clip = clip.expect("cut");
    assert!((clip.x - dst.x).abs() < 1.0, "{clip:?} {dst:?}");
    assert!((clip.w - dst.w * 0.25).abs() < 1.0, "{clip:?} {dst:?}");
    // An empty fill draws nothing more.
    state.set_fill(id, Some((1, 0.0)));
    assert_eq!(images(&mut ui, &state).len(), 1);
}

/// The stock binoculars' quarter pieces: a crop half a texel past the picture's edge
/// (`0.00195313, 0, 1, 1` of 256 texels) keeps its whole destination, so it meets its
/// mirrored twin (`1, 0, -1, 1`); a crop past the edge by more is still cut.
#[test]
fn sub_texel_overrun_is_the_edge() {
    let dst = Rect::new(366.7, 0.0, 879.3, 573.6);
    let (s, d) = clip_source(Rect::new(0.5, 0.0, 256.0, 256.0), dst, 256.0, 256.0).unwrap();
    assert_eq!(s, Rect::new(0.5, 0.0, 255.5, 256.0));
    assert_eq!(d, dst);
    let (s, d) = clip_source(Rect::new(256.0, 0.0, -256.5, 256.0), dst, 256.0, 256.0).unwrap();
    assert_eq!(s, Rect::new(256.0, 0.0, -256.0, 256.0));
    assert_eq!(d, dst);
    let (_, d) = clip_source(Rect::new(8.0, 0.0, 256.0, 256.0), dst, 256.0, 256.0).unwrap();
    assert!(d.w < dst.w - 20.0, "{d:?}");
}

/// Pieces that meet on the canvas meet on screen: both sides of a fractional shared
/// edge round to the same pixel.
#[test]
fn pictures_snap_to_whole_pixels() {
    let left = snap_to_pixels(Rect::new(366.7, 0.0, 879.3, 573.6));
    let right = snap_to_pixels(Rect::new(1246.0, 0.0, 879.3, 573.6));
    let below = snap_to_pixels(Rect::new(366.7, 573.6, 879.3, 659.5));
    assert_eq!(left, Rect::new(367.0, 0.0, 879.0, 574.0));
    assert_eq!(left.x + left.w, right.x);
    assert_eq!(left.y + left.h, below.y);
    // Too small to round to a pixel: kept.
    let dot = Rect::new(10.2, 10.2, 0.2, 0.2);
    assert_eq!(snap_to_pixels(dot), dot);
}

#[test]
fn tint_multiplies() {
    assert_eq!(
        mul([255, 128, 0, 255], [255, 255, 255, 128]),
        [255, 128, 0, 128]
    );
}
