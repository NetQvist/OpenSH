use super::*;
use crate::assets::{FontStore, TextureStore};
use crate::placement::Viewport;
use crate::screens::Input;
use crate::tree::CanvasPolicy;
use opensh_formats::menu::{MenuLayout, StringTable};

#[test]
fn depth_scale_calibration() {
    let p = calibration("Gradation (4,33)(10,228)(20,412)");
    assert_eq!(p, vec![(4.0, 33.0), (10.0, 228.0), (20.0, 412.0)]);
    assert_eq!(interpolate(&p, 10.0), Some(228.0));
    assert_eq!(interpolate(&p, 15.0), Some(320.0));
    assert_eq!(interpolate(&p, 7.0), Some(130.5));
    assert!(interpolate(&p, 2.0).unwrap() < 33.0, "extrapolated");
    assert!(calibration("Gradation").is_empty());
}

/// The bearing strip follows the look: the centre of the shown window is the look's
/// texel on a 0–360° strip, and the window wraps past 360° into 0°.
#[test]
fn bearing_strip_scrolls_to_the_look() {
    // A 1024-texel strip shown 180 texels wide (stock attack periscope) at 2× scale.
    let src = Rect::new(0.0, 0.0, 180.0, 16.0);
    let dst = Rect::new(546.0, 136.0, 360.0, 32.0);
    let centre_deg = |pieces: &[(Rect, Rect, (f32, f32))]| {
        // The texel under the screen centre, as degrees.
        let cx = dst.x + dst.w / 2.0;
        let (s, d, _) = pieces
            .iter()
            .find(|(_, d, _)| d.x <= cx && cx <= d.x + d.w)
            .expect("a piece under the centre");
        (s.x + (cx - d.x) / d.w * s.w) / 1024.0 * 360.0
    };
    for look in [0.0_f32, 45.0, 170.0, 300.0] {
        let p = bearing_strip_pieces(1024.0, src, dst, look, 1);
        let got = centre_deg(&p);
        let err = (got - look + 540.0).rem_euclid(360.0) - 180.0;
        assert!(err.abs() < 0.1, "look {look}: centre at {got}");
        let width: f32 = p.iter().map(|(_, d, _)| d.w).sum();
        assert!((width - dst.w).abs() < 0.01, "covers the item");
        assert!(p.iter().all(|(s, _, _)| s.x >= 0.0 && s.x + s.w <= 1024.01));
    }
    // At 0° the window straddles the wrap: two pieces, the right end of the texture
    // then its left end.
    let p = bearing_strip_pieces(1024.0, src, dst, 0.0, 1);
    assert_eq!(p.len(), 2);
    assert!((p[0].0.x - (1024.0 - 90.0)).abs() < 0.01);
    assert!(p[1].0.x.abs() < 0.01);
    // At 170° one piece, not the texture's start (the bug: a static 0–60° window).
    let p = bearing_strip_pieces(1024.0, src, dst, 170.0, 1);
    assert_eq!(p.len(), 1);
    assert!(p[0].0.x > 300.0);
    // The faded ink cuts it into parts, each knowing its share of the strip.
    let p = bearing_strip_pieces(1024.0, src, dst, 170.0, STRIP_FADE_PIECES);
    assert_eq!(p.len(), STRIP_FADE_PIECES);
    assert_eq!(p[0].2.0, 0.0);
    assert_eq!(p[STRIP_FADE_PIECES - 1].2.1, 1.0);
}

/// A synthetic frame picture `w` × `h`: opaque, clear where `hole(x, y)` holds.
fn frame(w: u32, h: u32, hole: impl Fn(f32, f32) -> bool) -> Vec<u8> {
    (0..w * h)
        .flat_map(|i| {
            let (x, y) = ((i % w) as f32 + 0.5, (i / w) as f32 + 0.5);
            [20, 20, 20, if hole(x, y) { 0 } else { 255 }]
        })
        .collect()
}

/// An optic page without a lens item gets its opening from its frame picture's alpha:
/// a round hole gives that circle; a round lens cut flat at the top and bottom gives the
/// circle's width; an opaque picture none.
#[test]
fn a_frame_pictures_round_hole_gives_its_circle() {
    let full = (0.0, 0.0, 1.0, 1.0);
    let (cx, cy, r) = (100.0, 128.0, 60.0);
    let round = frame(256, 256, |x, y| (x - cx).hypot(y - cy) < r);
    let hole = hole_in(&round, 256, 256, full, Some((256.0, 256.0))).expect("a hole");
    assert_eq!(hole.shape, HoleShape::Round);
    // Within a grid step (4 texels) of the circle's box.
    let px = |f: f32| f * 256.0;
    let near = |a: f32, b: f32| (a - b).abs() <= 4.5;
    assert!(
        near(px(hole.rect.x), cx - r) && near(px(hole.rect.y), cy - r),
        "{hole:?}"
    );
    assert!(
        near(px(hole.rect.w), 2.0 * r) && near(px(hole.rect.h), 2.0 * r),
        "{hole:?}"
    );
    // Shown on a 1920 × 1080 page the circle's box is no longer square: not a circle.
    let stretched = hole_in(&round, 256, 256, full, Some((1920.0, 1080.0))).expect("a hole");
    assert_ne!(stretched.shape, HoleShape::Round);
    // A lens cut flat (its box wider than tall, long chords at the top and bottom).
    let cut = frame(256, 256, |x, y| {
        (x - 128.0).hypot(y - 128.0) < 90.0 && (y - 128.0).abs() < 55.0
    });
    let hole = hole_in(&cut, 256, 256, full, Some((256.0, 256.0))).expect("a hole");
    assert_eq!(hole.shape, HoleShape::FlatCut);
    assert!(near(px(hole.rect.w), 180.0), "{hole:?}");
    // Stray clear texels are not a lens; an opaque frame has none.
    let specks = frame(256, 256, |x, y| (x - 30.0).hypot(y - 30.0) < 6.0);
    assert_eq!(hole_in(&specks, 256, 256, full, None), None);
    assert_eq!(
        hole_in(&frame(64, 64, |_, _| false), 64, 64, full, None),
        None
    );
    // Within a crop: the hole as a fraction of the crop.
    let half = hole_in(&round, 256, 256, (0.0, 0.0, 1.0, 0.5), None).expect("a hole");
    assert!(near(half.rect.y * 128.0, cy - r), "{half:?}");
}

/// A synthetic attack periscope page with a stopwatch item and another picture.
const SCOPE: &str = "[Main groups and pages]\r\n1=26;Page attack periscope\r\n\r\n\
    [G26 I1]\r\nType=1027\r\nItemID=0x26000000\r\nParentID=0x0\r\nPos=0,0,0,0\r\nName=Page attack periscope\r\n\
    [G26 I2]\r\nType=1031\r\nItemID=0x260D0004\r\nParentID=0x26000000\r\nPos=100,600,40,40\r\nName=Start chrono\r\n\
    [G26 I3]\r\nType=1031\r\nItemID=0x26000099\r\nParentID=0x26000000\r\nPos=300,600,40,40\r\nName=Other\r\n";

/// A click on the profile's stopwatch item works the stopwatch (as a click on the
/// chronometer's face); the item shows its second frame while it runs.
#[test]
fn a_click_on_the_stopwatch_item_starts_the_stopwatch() {
    let mut ui = Ui {
        vfs: opensh_vfs::Vfs::default(),
        tree: UiTree::new(MenuLayout::parse(SCOPE.as_bytes()), CanvasPolicy::Auto),
        strings: StringTable::default(),
        own: StringTable::default(),
        textures: TextureStore::default(),
        fonts: FontStore::default(),
        help: Default::default(),
    };
    let item = ItemId(0x260D_0004);
    let mut hud = super::super::Hud::new(&ui);
    let model = |running: bool| HudModel {
        station: Station::AttackPeriscope,
        stopwatch_running: running,
        ..HudModel::default()
    };
    let click = |hud: &mut super::super::Hud, ui: &mut Ui, id: ItemId| {
        hud.draw(ui, Viewport::new(1024, 768));
        let r = hud.item_rect(ui, id).expect("placed");
        let (x, y) = (r.x + r.w * 0.5, r.y + r.h * 0.5);
        hud.handle(ui, &Input::PointerDown { x, y });
        hud.handle(ui, &Input::PointerUp { x, y });
        hud.take_page_commands()
    };
    hud.update(&ui, model(false));
    assert!(click(&mut hud, &mut ui, item).is_empty(), "not bound yet");
    // An id on no optic page is skipped.
    assert_eq!(
        hud.bind_stopwatch_items(&ui, &[item, ItemId(0x3F00_0001)]),
        1
    );
    hud.update(&ui, model(false));
    assert_eq!(
        click(&mut hud, &mut ui, item),
        vec![PageCommand::Chronometer]
    );
    assert!(click(&mut hud, &mut ui, ItemId(0x2600_0099)).is_empty());
    assert_eq!(hud.state().value(item), 0);
    hud.update(&ui, model(true));
    assert_eq!(hud.state().value(item), 1, "pressed while it runs");
}
