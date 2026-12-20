use super::*;
use opensh_formats::off::Glyph;

/// `TexFmt=0x5` pictures: 4 bits per channel, rounded (the crew boxes' alpha 127 to
/// 7/15, the squares' frame 199 to 204, as on the observer's crew screens).
#[test]
fn rgba4_rounds_to_sixteen_levels() {
    let mut px = [0, 127, 199, 255, 8, 9, 247, 128];
    to_rgba4(&mut px);
    assert_eq!(px, [0, 119, 204, 255, 0, 17, 255, 136]);
}

#[test]
fn texture_key_prefixes_stack() {
    assert_eq!(key_parts("a/b.tga"), ("a/b.tga", false, false));
    assert_eq!(key_parts("rgba4:a/b.tga"), ("a/b.tga", false, true));
    assert_eq!(key_parts("opaque:rgba4:a/b.tga"), ("a/b.tga", true, true));
    assert_eq!(material_file("rgba4:opaque:a/b.tga"), "a/b.tga");
}

fn font(glyphs: Vec<Glyph>) -> BitmapFont {
    BitmapFont::new(
        &off::Font {
            spacing: 0,
            line_gap: 0,
            glyphs,
        },
        TextureId(0),
        64,
        32,
    )
}

fn g(code: u8, x: u32, w: u32, h: u32) -> Glyph {
    Glyph {
        code,
        x,
        y: 0,
        width: w,
        height: h,
    }
}

/// A 32-bit TGA declaring no alpha bits keeps its fourth byte as alpha; 24-bit stays
/// opaque.
#[test]
fn interface_tga_fourth_byte_is_alpha() {
    let tga = |depth: u8, px: &[u8]| {
        let mut b = vec![
            0u8, 0, 2, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1, 0, 1, 0, depth, 0x20,
        ];
        b.extend_from_slice(px);
        b
    };
    let img = decode_tga(tga(32, &[1, 2, 3, 0])).expect("decodes");
    assert_eq!(img.rgba, vec![3, 2, 1, 0]);
    let img = decode_tga(tga(24, &[1, 2, 3])).expect("decodes");
    assert_eq!(img.rgba, vec![3, 2, 1, 255]);
}

#[test]
fn typographic_quotes_borrow_the_plain_marks() {
    let f = font(vec![g(b'"', 0, 3, 8), g(b'\'', 4, 1, 8), g(0x93, 6, 4, 8)]);
    assert_eq!(f.glyph(0x84), f.glyph(b'"'));
    assert_eq!(f.glyph(0x92), f.glyph(b'\''));
    assert_ne!(f.glyph(0x93), f.glyph(b'"'), "a face's own glyph stays");
}

#[test]
fn proportional_metrics() {
    let f = font(vec![
        g(b'A', 0, 7, 10),
        g(b'i', 8, 3, 8),
        g(b'0', 60, 6, 10),
    ]);
    assert_eq!(f.line_height, 10.0);
    // The space is as wide as the digit 0 (its rectangle, not the clamped one).
    assert_eq!(f.space, 6.0);
    // No letter spacing in the header: the advance is the rectangle's width.
    assert_eq!(f.advance(b'A'), 7.0);
    assert_eq!(f.line_width(b"Ai"), 10.0);
    assert_eq!(f.line_width(b"A "), 13.0);
    // Clamped to the atlas: x 60 + 6 > 64.
    assert_eq!(f.glyph(b'0').unwrap().w, 4.0);
    assert_eq!(f.glyph(b'z'), None);
    let f = font(vec![
        g(b'A', 0, 7, 10),
        g(b'i', 8, 3, 8),
        g(b'B', 12, 6, 10),
    ]);
    // No glyph 127 and no digit 0: half the widest glyph.
    assert_eq!(f.space, 3.5);
}

#[test]
fn fixed_pitch_metrics() {
    let f = font(
        (0..20)
            .map(|i| g(b'A' + i, u32::from(i) * 3, 3, 5))
            .collect(),
    );
    // A fixed-pitch face without a digit 0: half its glyph width.
    assert_eq!(f.space, 1.5);
    assert_eq!(f.line_width(b"AB C"), 10.5);
}

/// A 32-bit uncompressed top-left TGA of one colour (synthetic fixture).
fn tga_bytes(w: u16, h: u16) -> Vec<u8> {
    let mut b = vec![0u8, 0, 2, 0, 0, 0, 0, 0, 0, 0, 0, 0];
    b.extend_from_slice(&w.to_le_bytes());
    b.extend_from_slice(&h.to_le_bytes());
    b.extend_from_slice(&[32, 0x28]);
    for _ in 0..u32::from(w) * u32::from(h) {
        b.extend_from_slice(&[0, 0, 255, 255]);
    }
    b
}

/// Many textures decode in parallel into the ids a one-by-one load gives; repeats,
/// loaded and missing paths are handled as by `load`.
#[test]
fn load_many_matches_one_by_one() {
    let dir = std::env::temp_dir().join(format!("opensh-ui-many-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let names: Vec<String> = (0..12).map(|i| format!("t{i}.tga")).collect();
    for (i, n) in names.iter().enumerate() {
        std::fs::write(dir.join(n), tga_bytes(4 + i as u16, 2)).unwrap();
    }
    let vfs = Vfs::new([&dir]).unwrap();
    let mut one = TextureStore::default();
    for n in &names {
        one.load(&vfs, n);
    }
    let mut many = TextureStore::default();
    let first = many.load(&vfs, &names[3]).unwrap();
    let mut paths: Vec<&str> = names.iter().map(String::as_str).collect();
    paths.push("T5.TGA");
    paths.push("missing.tga");
    assert_eq!(
        many.missing(paths.iter().copied()).len(),
        12,
        "11 new and the missing one"
    );
    assert_eq!(many.load_many(&vfs, paths.iter().copied()), 11);
    assert!(many.is_loaded("missing.tga"), "a failure is remembered");
    assert_eq!(many.load(&vfs, &names[3]), Some(first));
    for n in &names {
        let a = {
            let id = one.load(&vfs, n).unwrap();
            one.get(id).unwrap()
        };
        let b = {
            let id = many.load(&vfs, n).unwrap();
            many.get(id).unwrap()
        };
        assert_eq!(
            (a.width(), a.levels.len()),
            (b.width(), b.levels.len()),
            "{n}"
        );
    }
    assert_eq!(many.load_many(&vfs, paths.iter().copied()), 0, "all loaded");
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn released_pixels_of_uploaded_files() {
    let dir = std::env::temp_dir().join(format!("opensh-ui-release-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("needle.tga"), tga_bytes(64, 4)).unwrap();
    std::fs::write(dir.join("panel.tga"), tga_bytes(32, 32)).unwrap();
    let vfs = Vfs::new([&dir]).unwrap();
    let mut store = TextureStore::default();
    let needle = store.load(&vfs, "needle.tga").unwrap();
    let panel = store.load(&vfs, "panel.tga").unwrap();
    let made = store.insert(Texture::from_rgba("made", 2, 2, vec![255; 16]));
    let full = store.bytes();
    store.release_pixels(|_| false);
    assert_eq!(store.bytes(), full, "nothing uploaded, nothing freed");
    store.release_pixels(|id| id == needle);
    assert!(!store.has_pixels(needle));
    assert!(store.has_pixels(panel));
    // All levels go, sizes stay; textures not from files keep their pixels.
    store.release_pixels(|_| true);
    assert_eq!(store.bytes(), store.get(made).unwrap().bytes());
    assert_eq!(store.get(needle).unwrap().width(), 64);
    assert_eq!(store.get(needle).unwrap().levels.len(), 7);
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn texture_mips() {
    let t = Texture::from_rgba("x", 4, 2, vec![255; 32]);
    assert_eq!(t.levels.len(), 3);
    assert_eq!((t.width(), t.height()), (4, 2));
    let mut store = TextureStore::default();
    let id = store.insert(t);
    assert_eq!(store.get(id).unwrap().levels[2].width, 1);
}

#[test]
fn crisp_text_only_for_atlases_of_opaque_glyphs() {
    // Texels by alpha: empty ones, an anti-aliased rim and opaque cores.
    let atlas = |rim: u8, core: u8, cores: usize| {
        let mut px = vec![[255, 255, 255, 0]; 100];
        px.extend(std::iter::repeat_n([255, 255, 255, rim], 40));
        px.extend(std::iter::repeat_n([255, 255, 255, core], cores));
        px.concat()
    };
    assert!(crisp_text_atlas(&atlas(128, 255, 10)));
    // See-through strokes: the cores are only half covered.
    assert!(!crisp_text_atlas(&atlas(60, 140, 60)));
    // Hardly any opaque texel (under 5 % of the covered ones).
    assert!(!crisp_text_atlas(&atlas(128, 255, 2)));
    assert!(!crisp_text_atlas(&[0; 64]));
    let mut store = TextureStore::default();
    let id = store.insert(Texture::from_rgba("f.tga", 1, 1, vec![255; 4]));
    assert!(!store.is_text(id));
    store.mark_text(id);
    assert!(store.is_text(id));
}
