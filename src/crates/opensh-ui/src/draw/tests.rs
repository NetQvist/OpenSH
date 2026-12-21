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

/// A synthetic font: glyphs (code, width, height) side by side in a 512 × 64 atlas, with
/// the header's letter spacing and line gap.
fn text_font(spacing: u32, line_gap: u32, glyphs: &[(u8, u32, u32)]) -> BitmapFont {
    let mut x = 0;
    let glyphs = glyphs
        .iter()
        .map(|&(code, width, height)| {
            let g = Glyph {
                code,
                x,
                y: 0,
                width,
                height,
            };
            x += width + 1;
            g
        })
        .collect();
    let table = Font {
        spacing,
        line_gap,
        glyphs,
    };
    BitmapFont::new(&table, TextureId(0), 512, 64)
}

/// `A` 4 px wide, `W` 9, `0` 5 (so the space is 5), `,` 2; all 6 high.
fn abc_font(spacing: u32) -> BitmapFont {
    text_font(
        spacing,
        0,
        &[(b'A', 4, 6), (b'W', 9, 6), (b'0', 5, 6), (b',', 2, 6)],
    )
}

/// The glyph destinations `text` draws in `rect` with `flags` at `scale`.
fn laid_out(font: &BitmapFont, text: &str, rect: Rect, flags: u32, scale: f32) -> Vec<Rect> {
    let mut out = Vec::new();
    layout_text(
        font,
        text,
        rect,
        &TextStyle::new(flags, scale, [255; 4]),
        &mut out,
    );
    out.iter()
        .map(|c| match c {
            DrawCmd::Image { dst, .. } => *dst,
            _ => unreachable!(),
        })
        .collect()
}

#[test]
fn text_alignment_and_lines() {
    let font = abc_font(0);
    // Right aligned + vertical centre, two lines, scale 2.
    let dst = laid_out(&font, "A|AA", Rect::new(0.0, 0.0, 100.0, 40.0), 0x6, 2.0);
    assert_eq!(dst.len(), 3);
    // Line height 6 × 2 = 12, two lines = 24 in a 40 box -> top 8.
    assert_eq!(dst[0], Rect::new(92.0, 8.0, 8.0, 12.0));
    // "AA" is 8 font px = 16 -> starts at 84.
    assert_eq!(dst[1].x, 84.0);
    assert_eq!(dst[1].y, 20.0);
    assert_eq!(text_align(0x1), (0.5, 0.0));
    assert_eq!(text_align(0x0), (0.0, 0.0));
    assert_eq!(text_align(0x9), (0.5, 1.0));
    assert_eq!(text_align(0x3), (1.0, 0.0), "right wins over centre");
    assert_eq!(
        text_align(0xC),
        (0.0, 1.0),
        "bottom wins over vertical centre"
    );
    // Wrapping: "A A A" in a box 13 font px wide (A = 4 px, space 5 px) -> "A A", "A".
    let lines = wrap_lines(&font, "A A A||A", 13.0, true);
    assert_eq!(
        lines,
        vec![b"A A".to_vec(), b"A".to_vec(), vec![], b"A".to_vec()]
    );
    assert_eq!(text_lines("a€|b"), vec![vec![b'a', 0x80], vec![b'b']]);
}

#[test]
fn header_spacing_and_gap_set_the_metrics() {
    let font = text_font(1, 2, &[(b'A', 4, 6), (b'g', 3, 8), (b'0', 5, 6)]);
    assert_eq!((font.spacing, font.line_gap), (1.0, 2.0));
    // Tallest glyph 8 + gap 2.
    assert_eq!(font.line_height, 10.0);
    assert_eq!(font.ink(b'A'), 4.0);
    assert_eq!(font.advance(b'A'), 5.0);
    assert_eq!(font.advance(b' '), 6.0, "the space gains the spacing too");
    assert_eq!(font.line_width(b"Ag"), 9.0);
    assert_eq!(font.align_width(b"Ag"), 8.0, "less one spacing");
    assert_eq!(font.align_width(b""), 0.0);
    // The pen moves by advance + spacing.
    let pens: Vec<f32> = place_line(&font, b"AgA", None, None)
        .0
        .iter()
        .map(|g| g.0)
        .collect();
    assert_eq!(pens, vec![0.0, 5.0, 9.0]);
    // Centred in a 20 px box by the sum of advances less one spacing: (20 - 8) / 2.
    let dst = laid_out(&font, "Ag", Rect::new(0.0, 0.0, 20.0, 20.0), 0x1, 1.0);
    assert_eq!(dst[0].x, 6.0);
    assert_eq!(dst[1].x, 11.0);
}

#[test]
fn space_is_glyph_127_else_zero_else_half_the_widest() {
    let with_127 = text_font(0, 0, &[(b'A', 4, 6), (0x7F, 3, 6), (b'0', 5, 6)]);
    assert_eq!(with_127.space, 3.0);
    let with_zero = text_font(0, 0, &[(b'A', 4, 6), (b'0', 5, 6)]);
    assert_eq!(with_zero.space, 5.0);
    let neither = text_font(0, 0, &[(b'A', 4, 6), (b'W', 9, 6)]);
    assert_eq!(neither.space, 4.5);
    assert_eq!(neither.advance(b' '), 4.5);
    // A code without a glyph advances like a space.
    assert_eq!(neither.advance(b'q'), 4.5);
}

#[test]
fn stock_style_fonts_with_no_spacing_keep_their_widths() {
    // Spacing 0, as in nearly every face of the data: the advance is the rectangle's
    // width, a line's width the sum of its glyphs' widths, the space the digit 0's.
    let font = abc_font(0);
    assert_eq!(font.advance(b'A'), 4.0);
    assert_eq!(font.advance(b'W'), 9.0);
    assert_eq!(font.space, 5.0);
    assert_eq!(font.line_width(b"AW A"), 4.0 + 9.0 + 5.0 + 4.0);
    assert_eq!(font.align_width(b"AW A"), font.line_width(b"AW A"));
    assert_eq!(font.line_height, 6.0);
    let dst = laid_out(&font, "AW", Rect::new(0.0, 0.0, 100.0, 6.0), 0x2, 1.0);
    assert_eq!(dst[0].x, 100.0 - 13.0);
    assert_eq!(dst[1].x, 100.0 - 9.0);
}

#[test]
fn without_wrap_a_line_breaks_before_the_letter_that_does_not_fit() {
    let font = abc_font(0);
    // 4 + 4 + 4 = 12 fits 13; the fourth A ends at 16.
    assert_eq!(
        break_text(&font, "AAAAAAA", 13.0, 0, None, None),
        vec![
            (0, b"AAA".to_vec()),
            (0, b"AAA".to_vec()),
            (0, b"A".to_vec())
        ]
    );
    // Spaces are letters here: "A A" ends at 13, the next space at 18.
    assert_eq!(
        wrap_lines(&font, "A A A", 13.0, false),
        vec![b"A A".to_vec(), b" A".to_vec()]
    );
    // A glyph wider than the box keeps a line of its own.
    assert_eq!(wrap_lines(&font, "WA", 5.0, false).len(), 2);
    // A text that fits stays whole, trailing blanks and all.
    assert_eq!(
        wrap_lines(&font, "AA  ", 100.0, false),
        vec![b"AA  ".to_vec()]
    );
    // The drawn text: three lines in a box tall enough.
    let dst = laid_out(&font, "AAAAAAA", Rect::new(0.0, 0.0, 13.0, 18.0), 0, 1.0);
    let ys: Vec<f32> = dst.iter().map(|r| r.y).collect();
    assert_eq!(ys, vec![0.0, 0.0, 0.0, 6.0, 6.0, 6.0, 12.0]);
}

#[test]
fn word_wrap_breaks_after_spaces_and_commas_and_splits_long_words() {
    let font = abc_font(0);
    // "AA,AA": the comma ends a word, so the line breaks after it.
    assert_eq!(
        break_text(&font, "AA,AA", 12.0, TEXT_WRAP, None, None),
        vec![(0, b"AA,".to_vec()), (0, b"AA".to_vec())]
    );
    // Words move whole; the space at the break is dropped.
    assert_eq!(
        wrap_lines(&font, "AA AA AA", 21.0, true),
        vec![b"AA AA".to_vec(), b"AA".to_vec()]
    );
    // A word wider than the box is split between its letters.
    assert_eq!(
        wrap_lines(&font, "A AAAAAAA", 13.0, true),
        vec![
            b"A".to_vec(),
            b"AAA".to_vec(),
            b"AAA".to_vec(),
            b"A".to_vec()
        ]
    );
    // Paragraph indices follow the `|` breaks.
    let lines = break_text(&font, "AA AA|A", 10.0, TEXT_WRAP, None, None);
    let paras: Vec<usize> = lines.iter().map(|l| l.0).collect();
    assert_eq!(paras, vec![0, 0, 1]);
}

#[test]
fn single_line_and_no_clip_texts_are_never_broken() {
    let font = abc_font(0);
    for flags in [TEXT_SINGLE_LINE, TEXT_SINGLE_LINE | TEXT_WRAP, TEXT_NO_CLIP] {
        assert_eq!(
            break_text(&font, "AA AA AA", 10.0, flags, None, None).len(),
            1,
            "flags {flags:#x}"
        );
        // The text's own breaks still start new lines.
        assert_eq!(break_text(&font, "AA|AA", 10.0, flags, None, None).len(), 2);
    }
    let rect = Rect::new(0.0, 0.0, 10.0, 6.0);
    // Single line: glyphs past the right edge are dropped (two As end at 8, the third 12).
    assert_eq!(
        laid_out(&font, "AAAA", rect, TEXT_SINGLE_LINE, 1.0).len(),
        2
    );
    // No clipping: every glyph and every line is drawn.
    let dst = laid_out(&font, "AAAA|AA", rect, TEXT_NO_CLIP, 1.0);
    assert_eq!(dst.len(), 6);
    assert_eq!(dst[5].y, 6.0, "the second line lies past the box's bottom");
}

#[test]
fn glyphs_past_the_right_edge_are_dropped_with_the_rest_of_the_line() {
    let font = abc_font(0);
    // A W (9 px) in a 5 px box without wrap: its own line, drawn from the left edge.
    let dst = laid_out(&font, "WA", Rect::new(0.0, 0.0, 5.0, 12.0), 0, 1.0);
    assert_eq!(
        dst,
        vec![Rect::new(0.0, 0.0, 9.0, 6.0), Rect::new(0.0, 6.0, 4.0, 6.0)]
    );
    // On a single line, once a glyph is dropped the rest of the line goes too.
    let dst = laid_out(
        &font,
        "AWA",
        Rect::new(0.0, 0.0, 12.0, 6.0),
        TEXT_SINGLE_LINE,
        1.0,
    );
    assert_eq!(dst.len(), 1);
}

#[test]
fn only_whole_lines_within_the_box_height_are_drawn() {
    let font = abc_font(0);
    // Three lines of 6 px in a 14 px box: two fit.
    let dst = laid_out(&font, "A|A|A", Rect::new(0.0, 0.0, 20.0, 14.0), 0, 1.0);
    assert_eq!(dst.len(), 2);
    // Scrolled by one line: the second and third.
    let mut out = Vec::new();
    let mut style = TextStyle::new(0, 1.0, [255; 4]);
    style.first_line = 1;
    let n = layout_text(
        &font,
        "A|W|A",
        Rect::new(0.0, 0.0, 20.0, 14.0),
        &style,
        &mut out,
    );
    assert_eq!(n, 3);
    assert_eq!(out.len(), 2);
    assert!(matches!(out[0], DrawCmd::Image { dst, .. } if dst.w == 9.0 && dst.y == 0.0));
    // A box lower than one line draws nothing.
    assert!(laid_out(&font, "A", Rect::new(0.0, 0.0, 20.0, 5.0), 0, 1.0).is_empty());
}

#[test]
fn an_overwide_aligned_line_starts_at_the_left_edge() {
    let font = abc_font(0);
    let rect = Rect::new(10.0, 0.0, 10.0, 6.0);
    for flags in [TEXT_CENTRE, TEXT_RIGHT] {
        // "AAA" is 12 px in a 10 px box: from the left edge, the third A dropped.
        let dst = laid_out(&font, "AAA", rect, flags | TEXT_SINGLE_LINE, 1.0);
        let xs: Vec<f32> = dst.iter().map(|r| r.x).collect();
        assert_eq!(xs, vec![10.0, 14.0], "flags {flags:#x}");
    }
    // A line that fits is still aligned.
    let dst = laid_out(&font, "AA", rect, TEXT_CENTRE, 1.0);
    assert_eq!(dst[0].x, 11.0);
}

#[test]
fn vertical_centring_only_when_the_text_fits() {
    let font = abc_font(0);
    // One line of 6 in a 20 box: centred at 7.
    let dst = laid_out(
        &font,
        "A",
        Rect::new(0.0, 0.0, 20.0, 20.0),
        TEXT_VCENTRE,
        1.0,
    );
    assert_eq!(dst[0].y, 7.0);
    // Four lines (24) in the 20 box: from the top, three whole lines drawn.
    let dst = laid_out(
        &font,
        "A|A|A|A",
        Rect::new(0.0, 0.0, 20.0, 20.0),
        TEXT_VCENTRE,
        1.0,
    );
    let ys: Vec<f32> = dst.iter().map(|r| r.y).collect();
    assert_eq!(ys, vec![0.0, 6.0, 12.0]);
    // Scrolled by two lines the rest would fit, but the text still does not: from the top.
    let mut out = Vec::new();
    let mut style = TextStyle::new(TEXT_VCENTRE, 1.0, [255; 4]);
    style.first_line = 2;
    layout_text(
        &font,
        "A|A|A|A",
        Rect::new(0.0, 0.0, 20.0, 20.0),
        &style,
        &mut out,
    );
    let ys: Vec<f32> = out
        .iter()
        .map(|c| match c {
            DrawCmd::Image { dst, .. } => dst.y,
            _ => unreachable!(),
        })
        .collect();
    assert_eq!(ys, vec![0.0, 6.0]);
    // Bottom-aligned when it fits.
    let dst = laid_out(
        &font,
        "A",
        Rect::new(0.0, 0.0, 20.0, 20.0),
        TEXT_BOTTOM,
        1.0,
    );
    assert_eq!(dst[0].y, 14.0);
    // A single line's height leaves out the line gap: tallest 6 + gap 4 = 10 per line,
    // one line 6 high, centred in 10 at 2.
    let gapped = text_font(0, 4, &[(b'A', 4, 6), (b'0', 5, 6)]);
    let dst = laid_out(
        &gapped,
        "A",
        Rect::new(0.0, 0.0, 20.0, 10.0),
        TEXT_VCENTRE,
        1.0,
    );
    assert_eq!(dst[0].y, 2.0);
    let dst = laid_out(&gapped, "A|A", Rect::new(0.0, 0.0, 20.0, 26.0), 0, 1.0);
    assert_eq!(dst[1].y, 10.0);
}

#[test]
fn at_most_1024_lines() {
    let font = abc_font(0);
    let text = vec!["A"; 2000].join("|");
    assert_eq!(
        break_text(&font, &text, 100.0, 0, None, None).len(),
        MAX_LINES
    );
    let long = "A".repeat(3000);
    assert_eq!(
        break_text(&font, &long, 2.0, 0, None, None).len(),
        MAX_LINES
    );
    assert_eq!(
        break_text(&font, &long, 2.0, TEXT_WRAP, None, None).len(),
        MAX_LINES
    );
}

#[test]
fn blank_lines_never_count_towards_the_line_cap() {
    let font = abc_font(0);
    // 1 500 blank lines from the text's own breaks, then one with a glyph: all kept.
    let text = format!("{}A", "|".repeat(1500));
    let lines = break_text(&font, &text, 100.0, 0, None, None);
    assert_eq!(lines.len(), 1501);
    assert_eq!(lines[1500], (1500, b"A".to_vec()));
    // Spaces between letters in a box narrower than every glyph: no line of blanks alone.
    let spaced = vec!["A"; 2000].join(" ");
    for flags in [0, TEXT_WRAP] {
        let lines = break_text(&font, &spaced, 2.0, flags, None, None);
        assert_eq!(lines.len(), MAX_LINES, "flags {flags:#x}");
        assert!(
            lines.iter().all(|(_, l)| l.contains(&b'A')),
            "flags {flags:#x}"
        );
    }
}

#[test]
fn a_very_long_single_line_is_kept_whole() {
    let font = abc_font(0);
    let long = "AW0,".repeat(5000);
    for flags in [TEXT_SINGLE_LINE, TEXT_SINGLE_LINE | TEXT_WRAP, TEXT_NO_CLIP] {
        let lines = break_text(&font, &long, 10.0, flags, None, None);
        assert_eq!(
            lines,
            vec![(0, long.as_bytes().to_vec())],
            "flags {flags:#x}"
        );
    }
    // Unclipped, every one of its 20 000 glyphs is drawn on the one line.
    let dst = laid_out(
        &font,
        &long,
        Rect::new(0.0, 0.0, 10.0, 6.0),
        TEXT_NO_CLIP,
        1.0,
    );
    assert_eq!(dst.len(), 20_000);
    assert!(dst.iter().all(|r| r.y == 0.0));
    let last = dst.last().unwrap();
    assert_eq!(last.x, 5000.0 * 20.0 - 2.0, "laid out to its last glyph");
    // Clipped, the box's width ends it, not its length.
    let dst = laid_out(
        &font,
        &long,
        Rect::new(0.0, 0.0, 10.0, 6.0),
        TEXT_SINGLE_LINE,
        1.0,
    );
    assert_eq!(dst.len(), 1, "A (0..4) drawn, W (4..13) past the edge");
}

#[test]
fn a_box_narrower_than_any_glyph_draws_one_glyph_a_line() {
    let font = abc_font(0);
    // Narrowest glyph: the comma, 2 px; the box is 1 px.
    for flags in [0, TEXT_WRAP] {
        let lines = break_text(&font, "AW A,0", 1.0, flags, None, None);
        let codes: Vec<Vec<u8>> = lines.into_iter().map(|(_, l)| l).collect();
        assert_eq!(
            codes,
            vec![
                b"A".to_vec(),
                b"W".to_vec(),
                b"A".to_vec(),
                b",".to_vec(),
                b"0".to_vec()
            ],
            "flags {flags:#x}"
        );
        // Every glyph is drawn, each on its own line at the box's left edge.
        let dst = laid_out(&font, "AW A,0", Rect::new(3.0, 0.0, 1.0, 60.0), flags, 1.0);
        let at: Vec<(f32, f32)> = dst.iter().map(|r| (r.x, r.y)).collect();
        assert_eq!(
            at,
            vec![
                (3.0, 0.0),
                (3.0, 6.0),
                (3.0, 12.0),
                (3.0, 18.0),
                (3.0, 24.0)
            ],
            "flags {flags:#x}"
        );
    }
    // A long text there stops at the cap of lines with glyphs, none of them empty.
    let long = "AW".repeat(1000);
    let lines = break_text(&font, &long, 1.0, TEXT_WRAP, None, None);
    assert_eq!(lines.len(), MAX_LINES);
    assert!(lines.iter().all(|(_, l)| l.len() == 1));
    // A piece of a code without a glyph (q) draws nothing and gets no line.
    for wrap in [false, true] {
        assert_eq!(
            wrap_lines(&font, "qW", 1.0, wrap),
            vec![b"W".to_vec()],
            "wrap {wrap}"
        );
    }
    // A word wider than the box keeps the blank after it as the gap to the next word.
    assert_eq!(
        wrap_lines(&font, "WW A", 5.0, true),
        vec![b"W".to_vec(), b"W".to_vec(), b"A".to_vec()]
    );
    assert_eq!(
        wrap_lines(&font, "WWW A", 20.0, true),
        vec![b"WW".to_vec(), b"W A".to_vec()]
    );
}

#[test]
fn a_long_player_written_log_entry_wraps_without_loss() {
    // A font of the lower-case letters (3 to 6 px), the digits, the comma and the full
    // stop, with one pixel of letter spacing, as a log page's face.
    let mut glyphs: Vec<(u8, u32, u32)> = (b'a'..=b'z')
        .map(|c| (c, 3 + u32::from(c % 4), 8))
        .collect();
    glyphs.extend((b'0'..=b'9').map(|c| (c, 5, 8)));
    glyphs.extend([(b',', 2, 8), (b'.', 2, 8)]);
    let font = text_font(1, 2, &glyphs);
    let sentence = "sighted a convoy of nine ships at grid ca 52, heading 270, speed 8, \
                    two escorts on the flanks. closing on the surface at night.";
    let entry = vec![sentence; 40].join(" ");
    let width = 180.0;
    let lines = wrap_lines(&font, &entry, width, true);
    assert!(lines.len() > 40 && lines.len() < MAX_LINES);
    for line in &lines {
        assert!(!line.is_empty(), "no empty line");
        assert!(
            font.line_width(line) - font.spacing <= width,
            "every line fits"
        );
        assert!(line[0] != b' ' && *line.last().unwrap() != b' ');
    }
    // The words come back in order: the lines joined by the blanks dropped at the breaks.
    let joined: Vec<u8> = lines.join(&b' ');
    assert_eq!(joined, entry.as_bytes());
    // Drawn in a box tall enough, every glyph shows.
    let rect = Rect::new(0.0, 0.0, width, lines.len() as f32 * font.line_height);
    let dst = laid_out(&font, &entry, rect, TEXT_WRAP, 1.0);
    assert_eq!(dst.len(), entry.bytes().filter(|&c| c != b' ').count());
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
    let table = Font {
        spacing: 0,
        line_gap: 0,
        glyphs,
    };
    let font = BitmapFont::new(&table, TextureId(0), 8, 8);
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

/// A layout with the pointer tooltip's `Tool tip` group: stock's (font 1, 170 × 22) or
/// GWX's (font 18, 180 × 32), with the data's colours.
fn tip_layout(font: u32, w: u32, h: u32) -> String {
    format!(
        "[G11 I1]\r\nName=Tool tip\r\nType=1026\r\nItemID=0x11000000\r\nParentID=0x0\r\nPos=0,16,0,0\r\nColor=0xFFFFFFFF\r\n\
         [G11 I2]\r\nName=Tip text\r\nType=1029\r\nItemID=0x11000002\r\nParentID=0x11000000\r\nPos=0,32,{w},{h}\r\nColor=0xC8C8C8C8\r\nFont={font}\r\nText=0\r\nTextFlags=0x5\r\n\
         [G11 I3]\r\nName=Tip box\r\nType=1030\r\nItemID=0x11000001\r\nParentID=0x11000000\r\nPos=0,32,{w},{h}\r\nColor=0xC8C8C8C8\r\nMaterials=1\r\nDisplay=4;All directions\r\nMat 0=data/menu/data/border.tga\r\n\
         [G31 I1]\r\nName=Group officers\r\nType=1026\r\nItemID=0x31000000\r\nParentID=0x0\r\nPos=0,0,0,0\r\n\
         [G31 I2]\r\nName=Tip text\r\nType=1029\r\nItemID=0x31000001\r\nParentID=0x31000000\r\nPos=0,700,300,20\r\nFont=7\r\n"
    )
}

fn tip_tree(font: u32, w: u32, h: u32) -> crate::tree::UiTree {
    use crate::tree::{CanvasPolicy, UiTree};
    use opensh_formats::menu::MenuLayout;
    UiTree::new(
        MenuLayout::parse(tip_layout(font, w, h).as_bytes()),
        CanvasPolicy::Auto,
    )
}

#[test]
fn the_tooltip_look_is_the_layouts_tool_tip_group() {
    use crate::tooltip::TipLook;
    let t = tip_tree(1, 170, 22);
    let look = TipLook::read(&t).expect("group");
    assert_eq!(look.font, 1, "the group's own line, not another `Tip text`");
    assert_eq!(look.text_color, [0xC8; 4]);
    assert_eq!(look.text_flags, 0x5);
    assert_eq!(look.box_node, t.node(ItemId(0x1100_0001)));
    assert_eq!((look.box_at, look.box_height), ((0.0, 32.0), 22.0));
    assert_eq!((look.text_at, look.text_height), ((0.0, 32.0), 22.0));
    // GWX's group: font 18 in a box 32 high.
    let gwx = TipLook::read(&tip_tree(18, 180, 32)).expect("group");
    assert_eq!(gwx.font, 18);
    assert_eq!(gwx.box_height, 32.0);
    // A layout without the group draws no pointer tooltip.
    let none = crate::tree::UiTree::new(
        opensh_formats::menu::MenuLayout::parse(
            b"[G31 I1]\r\nType=1027\r\nItemID=0x31000000\r\nParentID=0x0\r\nPos=0,0,0,0\r\n",
        ),
        crate::tree::CanvasPolicy::Auto,
    );
    assert_eq!(TipLook::read(&none), None);
}

#[test]
fn the_tooltip_box_is_the_text_plus_8_at_the_groups_offset_and_stays_on_screen() {
    use crate::tooltip::{TIP_BOX_MARGIN, TipLook};
    let look = TipLook::read(&tip_tree(1, 170, 22)).expect("group");
    assert_eq!(TIP_BOX_MARGIN, 8.0);
    // A text 50 font pixels wide at scale 2: a box 116 px wide, 44 high, 64 px under
    // the pointer.
    let (frame, line) = look.rects(50.0, (100.0, 100.0), 2.0, (1000.0, 1000.0));
    assert_eq!(frame, Rect::new(100.0, 164.0, 116.0, 44.0));
    assert_eq!(line, frame, "the text centred in the box");
    // Near the bottom-right corner the box moves back inside the screen.
    let (frame, _) = look.rects(50.0, (990.0, 990.0), 1.0, (1000.0, 1000.0));
    assert_eq!(frame, Rect::new(942.0, 978.0, 58.0, 22.0));
    // GWX's taller box.
    let gwx = TipLook::read(&tip_tree(18, 180, 32)).expect("group");
    let (frame, _) = gwx.rects(100.0, (0.0, 0.0), 1.0, (1000.0, 1000.0));
    assert_eq!(frame, Rect::new(0.0, 32.0, 108.0, 32.0));
}

#[test]
fn the_tooltip_box_is_nine_sliced_in_its_colour_and_fades_as_a_whole() {
    use crate::assets::{FontStore, Texture, TextureStore};
    use opensh_formats::menu::StringTable;
    let mut ui = Ui {
        vfs: opensh_vfs::Vfs::default(),
        tree: tip_tree(1, 170, 22),
        strings: StringTable::default(),
        own: StringTable::default(),
        textures: TextureStore::default(),
        fonts: FontStore::default(),
        help: Default::default(),
    };
    let key = opensh_vfs::normalise("data/menu/data/border.tga");
    let texture = Texture::from_rgba(&key, 8, 8, vec![255; 8 * 8 * 4]);
    ui.textures.add_decoded(vec![key], vec![Ok(texture)]);
    let draw = |ui: &mut Ui, alpha: f32| {
        let mut cmds = Vec::new();
        // No font in this layout's data: the text measures 0, the box is the margin wide.
        ui.cursor_tooltip("x", (10.0, 10.0), 4.0, (1000.0, 1000.0), alpha, &mut cmds);
        DrawList {
            cmds,
            ..Default::default()
        }
    };
    let full = draw(&mut ui, 1.0);
    let images = full
        .cmds
        .iter()
        .filter(|c| matches!(c, DrawCmd::Image { .. }))
        .count();
    // Sliced: the 8-texel picture spans the 8-pixel-wide box at once across, and is cut
    // in three down its 22 pixels (scale 4: 32 x 88 on screen).
    assert_eq!(images, 3, "{:?}", full.cmds);
    let boxes = ui.tooltip_boxes(&full);
    assert_eq!(boxes.len(), 1);
    assert_eq!(boxes[0].0.x, 10.0);
    assert_eq!(boxes[0].0.y, 10.0 + 32.0 * 4.0);
    assert_eq!(boxes[0].1, [0xC8; 4], "the box's colour");
    let half = draw(&mut ui, 0.5);
    assert_eq!(ui.tooltip_boxes(&half)[0].1, [0xC8, 0xC8, 0xC8, 100]);
    let gone = draw(&mut ui, 0.0);
    assert_eq!(ui.tooltip_boxes(&gone)[0].1[3], 0);
}
