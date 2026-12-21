//! Robustness of every parser against damaged input (`lib.rs`: parsers never panic on bad
//! input). Each synthetic fixture is cut at every length and has every byte flipped, zeroed
//! and saturated; every parser that takes the bytes must return (an error or a value)
//! without panicking. The same over small real files: `tests/it/real_formats.rs`,
//! `real_formats_robust_mutations`.

use std::panic::{AssertUnwindSafe, catch_unwind};

use crate::container::tests::push;
use crate::container::{Container, SIGNATURE, kind};
use crate::controllers::{self, ANIMATION_OBJECT_CLASS, LIP_SYNC_CLASS, STATE_MACHINE_CLASS};
use crate::ini::{Comments, Ini};
use crate::menu::{MenuLayout, StringTable};
use crate::music::MusicConfig;
use crate::off::Font;
use crate::scene::tests::{
    f, id, le32, material_payload, mesh_payload, name_payload, node_payload,
};
use crate::scene::{Controller, ControllerData, Scene};
use crate::sdl::{SoundRecord, SoundTable, encode};
use crate::{bfd, container::ObjectId, rl, tga};

/// Every damaged version of `bytes`: each prefix, and each byte xor 0xFF, set to 0, 0x7F
/// and 0x80.
pub(crate) fn mutations(bytes: &[u8]) -> impl Iterator<Item = Vec<u8>> + '_ {
    let cuts = (0..bytes.len()).map(|n| bytes[..n].to_vec());
    let flips = (0..bytes.len()).flat_map(move |i| {
        [None, Some(0u8), Some(0x7F), Some(0x80)].map(|to| {
            let mut v = bytes.to_vec();
            v[i] = to.unwrap_or(v[i] ^ 0xFF);
            v
        })
    });
    cuts.chain(flips)
}

/// Runs `parse` on every mutation of `bytes`; returns the descriptions of the panics.
pub(crate) fn panics(what: &str, bytes: &[u8], parse: impl Fn(&[u8])) -> Vec<String> {
    let mut out = Vec::new();
    for (n, m) in mutations(bytes).enumerate() {
        if let Err(e) = catch_unwind(AssertUnwindSafe(|| parse(&m))) {
            let msg = e
                .downcast_ref::<String>()
                .cloned()
                .or_else(|| e.downcast_ref::<&str>().map(|s| (*s).to_owned()))
                .unwrap_or_default();
            out.push(format!("{what} mutation {n} ({} bytes): {msg}", m.len()));
        }
    }
    out
}

/// Every parser of a scene file: the container, the scene (full and names only), the
/// embedded textures, and each controller's decoder.
pub(crate) fn parse_scene_file(bytes: &[u8]) {
    let _ = Container::parse(bytes);
    let _ = Scene::parse_names(bytes);
    let _ = crate::scene::embedded_textures(bytes);
    if let Ok(scene) = Scene::parse(bytes) {
        for c in &scene.controllers {
            let _ = controllers::decode(c);
        }
    }
}

fn scene_file() -> Vec<u8> {
    let mut file = Vec::new();
    push(&mut file, SIGNATURE, 2, &[]);
    push(&mut file, kind::MARKER, 0, &[]);
    push(&mut file, kind::MESH, 101, &mesh_payload());
    push(&mut file, kind::MATERIAL, 0, &material_payload("hull.tga"));
    push(&mut file, kind::TEXTURE, 0, &tga_file());
    push(&mut file, kind::NAME, 0, &name_payload(0x20, "HullMat"));
    push(
        &mut file,
        kind::NODE,
        100,
        &node_payload(0x30, 0, 0x10, &[0x20]),
    );
    push(&mut file, kind::NAME, 0, &name_payload(0x30, "Hull"));
    let mut light = node_payload(0x32, 0x30, 0, &[]);
    light.extend_from_slice(&le32(2));
    light.extend_from_slice(&[1, 2, 3, 4]);
    light.extend_from_slice(&f(1.5));
    light.extend_from_slice(&f(20.0));
    push(&mut file, kind::NODE, 2, &light);
    let mut ctl = id(0x40).to_vec();
    ctl.extend_from_slice(&id(0x30));
    ctl.push(0);
    ctl.extend_from_slice(b"WaterReflection\0");
    push(&mut file, kind::CONTROLLER, 0xFFFF_FFFF, &ctl);
    let mut data = id(0x40).to_vec();
    data.extend_from_slice(&[0; 8]);
    data.extend_from_slice(&[7, 7, 0, 0, 0, 0]);
    push(&mut file, kind::CONTROLLER_DATA, 0, &data);
    push(&mut file, kind::MARKER, 1, &[]);
    file
}

/// A 2 × 2 true-colour image, then the same run-length coded.
fn tga_file() -> Vec<u8> {
    let mut v = vec![0, 0, 2, 0, 0, 0, 0, 0, 0, 0, 0, 0, 2, 0, 2, 0, 24, 0];
    v.extend_from_slice(&[255, 0, 0, 0, 255, 0, 0, 0, 255, 255, 255, 255]);
    v
}

fn tga_rle_file() -> Vec<u8> {
    let mut v = vec![0, 0, 10, 0, 0, 0, 0, 0, 0, 0, 0, 0, 3, 0, 2, 0, 32, 8];
    // A run of three, then three literals.
    v.extend_from_slice(&[0x82, 1, 2, 3, 255, 0x02]);
    v.extend_from_slice(&[4, 5, 6, 255, 7, 8, 9, 255, 10, 11, 12, 255]);
    v
}

fn sound_table() -> Vec<u8> {
    let records = [
        SoundRecord {
            name: "Ship".into(),
            wave_name: "sample.wav".into(),
            is_folder: true,
            ..SoundRecord::default()
        },
        SoundRecord {
            name: "Ship.Engine".into(),
            wave_name: "x.wav".into(),
            looping: true,
            is_3d: true,
            volume: 90.0,
            min_radius: 20.0,
            max_radius: 900.0,
            ..SoundRecord::default()
        },
    ];
    encode(&records)
}

fn font_table() -> Vec<u8> {
    let mut v = Vec::new();
    v.extend(2u32.to_le_bytes());
    v.extend(1u32.to_le_bytes());
    v.extend(0u32.to_le_bytes());
    for (c, x, y, w, h) in [(b'A', 1u32, 2u32, 7u32, 9u32), (b'b', 10, 0, 5, 12)] {
        v.push(c);
        for n in [x, y, w, h] {
            v.extend(n.to_le_bytes());
        }
    }
    v
}

fn bfi() -> Vec<u8> {
    let mut v = 3u32.to_le_bytes().to_vec();
    for (name, size) in [("W005N049MK.RL2", 40u32), ("W005N049RS.RL", 20), ("X", 4)] {
        v.extend_from_slice(name.as_bytes());
        v.push(0);
        v.extend(size.to_le_bytes());
    }
    v
}

const MENU: &str = "[Fonts]\r\nFonts=1\r\nFont0=DATA/Menu/Fonts/A.tga\r\n\
    [Settings]\r\nSlidingSpeed=200\r\nCmdStatesColors=0x111111FF,0x222222FF,0x333333FF,0x444444FF\r\n\
    [Main groups and pages]\r\nGroupsNo=1\r\n1=0A;Page one\r\n\
    [G0A I1]\r\nName=Page one\r\nType=1027\r\nItemID=0xA000000\r\nParentID=0x0\r\nPos=0,0,0,0\r\n\
    [G0A I2]\r\nType=1031\r\nItemID=0xA010002\r\nParentID=0xA000000\r\nPos=3,-24,44.5,44\r\n\
    Materials=1\r\nmat 0=data/menu/x.tga\r\nCrop 0=0,0,0.25,0.5\r\nText=12;x\r\n\
    StatesColors=0x8B8989FF, 0xEBCF99FF\r\nTextID0=4\r\n";

const STRINGS: &str = "[STRINGS]\r\n1=One\r\n2=Two; not a comment\r\n17=\"quoted\"\r\n";

const MUSIC: &str = "[GENERAL]\r\nCertainityTime=1\r\nMinDuration=20\r\nFadeTime=2.5\r\n\
    [STATES]\r\nStates=1\r\nState1=NORMAL\r\n[NORMAL]\r\nTracks=1\r\nTrack1=a.ogg\r\n";

fn controller(class: &str, sub: u32, body: &[u8]) -> Controller {
    Controller {
        id: ObjectId(1),
        sub,
        target: ObjectId(2),
        unknown16: 0,
        class: class.into(),
        data: vec![ControllerData {
            sub: 0,
            body: body.to_vec(),
        }],
    }
}

/// The undamaged fixtures parse, so the mutations start from valid files.
#[test]
fn fixtures_are_valid() {
    let scene = Scene::parse(&scene_file()).unwrap();
    assert_eq!((scene.meshes.len(), scene.controllers.len()), (1, 1));
    assert_eq!(tga::decode(&tga_file()).unwrap().width, 2);
    assert_eq!(tga::decode(&tga_rle_file()).unwrap().width, 3);
    assert_eq!(SoundTable::parse(&sound_table()).unwrap().records.len(), 2);
    assert_eq!(Font::parse(&font_table()).unwrap().glyphs.len(), 2);
    assert!(bfd::BfdIndex::parse(&bfi()).is_ok());
    assert!(MusicConfig::parse(MUSIC.as_bytes()).is_ok());
    assert_eq!(MenuLayout::parse(MENU.as_bytes()).items.len(), 2);
}

/// A run-length picture whose header claims 65,535 × 65,535 pixels, or a size under the
/// accepted maximum, over a few bytes of packets is a format error. The decoder reserves
/// only what the remaining bytes can expand to (`tga::decode`), never the header's size, so
/// the refusal costs no large allocation.
#[test]
fn huge_run_length_headers_are_refused() {
    for (w, h) in [(65_535u16, 65_535u16), (8_192, 8_192), (65_535, 1_024)] {
        let mut v = vec![0, 0, 10, 0, 0, 0, 0, 0, 0, 0, 0, 0];
        v.extend_from_slice(&w.to_le_bytes());
        v.extend_from_slice(&h.to_le_bytes());
        v.extend_from_slice(&[32, 8]);
        v.extend_from_slice(&[0xFF, 1, 2, 3, 255]);
        assert!(tga::decode(&v).is_err(), "{w}x{h}");
    }
}

#[test]
fn damaged_input_never_panics() {
    let mut failed = Vec::new();
    failed.extend(panics("scene", &scene_file(), parse_scene_file));
    for (what, file) in [("tga", tga_file()), ("tga rle", tga_rle_file())] {
        failed.extend(panics(what, &file, |b| {
            let _ = tga::Header::parse(b);
            let _ = tga::decode(b);
        }));
    }
    failed.extend(panics("sdl", &sound_table(), |b| {
        let _ = SoundTable::parse(b);
    }));
    failed.extend(panics("off", &font_table(), |b| {
        let _ = Font::parse(b);
    }));
    let mut rl_stream = 6u32.to_le_bytes().to_vec();
    rl_stream.extend_from_slice(&[0xfe, 1, 2, 3, 0x65, 0xff, 9]);
    failed.extend(panics("rl", &rl_stream, |b| {
        let _ = rl::decode_rl(b);
        let _ = rl::decode_rl2(b);
        let _ = bfd::decode_mask(b);
        let _ = bfd::decode_relief(b);
    }));
    failed.extend(panics("bfi", &bfi(), |b| {
        let _ = bfd::BfdIndex::parse(b);
    }));
    for (what, text) in [("menu", MENU), ("strings", STRINGS), ("music", MUSIC)] {
        failed.extend(panics(what, text.as_bytes(), |b| {
            let _ = Ini::parse(b, Comments::Inline);
            let _ = Ini::parse(b, Comments::LineOnly);
            let _ = MenuLayout::parse(b);
            let _ = StringTable::parse(b);
            let _ = MusicConfig::parse(b);
        }));
    }
    // Controller bodies by class: lip sync, animation object, state machine, the track
    // subtypes and a property tree.
    let lip = [b"a\0".as_slice(), &[0; 4], &8i32.to_le_bytes()].concat();
    let mut tree = b"Prop\0".to_vec();
    tree.extend_from_slice(&[4, 0, 0, 0, 1, 2, 3, 4, 0]);
    let mut track = 2u32.to_le_bytes().to_vec();
    for k in [0.0f32, 1.0] {
        track.extend(k.to_le_bytes());
        track.extend([0.5f32; 4].iter().flat_map(|v| v.to_le_bytes()));
    }
    let bodies: Vec<(&str, u32, Vec<u8>)> = vec![
        (LIP_SYNC_CLASS, u32::MAX, lip),
        (ANIMATION_OBJECT_CLASS, u32::MAX, tree.clone()),
        (STATE_MACHINE_CLASS, u32::MAX, tree.clone()),
        ("Sun", u32::MAX, tree),
        ("", 1, track.clone()),
        ("", 2, track.clone()),
        ("", 4, track.clone()),
        ("", 5, track),
    ];
    for (class, sub, body) in &bodies {
        failed.extend(panics(&format!("controller {class:?}/{sub}"), body, |b| {
            let _ = controllers::decode(&controller(class, *sub, b));
        }));
    }
    assert!(failed.is_empty(), "{} panics: {failed:#?}", failed.len());
}

#[test]
fn mutations_cover_cuts_and_flips() {
    let m: Vec<Vec<u8>> = mutations(&[1, 2]).collect();
    assert_eq!(m.len(), 2 + 2 * 4);
    assert_eq!(m[0], Vec::<u8>::new());
    assert_eq!(m[1], [1]);
    assert_eq!(m[2], [0xFE, 2]);
}

/// About `max` damaged versions of `bytes`: cuts and flips at evenly spread places (a real
/// file is too long for every byte).
fn sampled_mutations(bytes: &[u8], max: usize) -> impl Iterator<Item = Vec<u8>> + '_ {
    let stride = (bytes.len() / (max / 5).max(1)).max(1);
    (0..bytes.len()).step_by(stride).flat_map(move |i| {
        let cut = bytes[..i].to_vec();
        [None, Some(0u8), Some(0x7F), Some(0x80)]
            .map(|to| {
                let mut v = bytes.to_vec();
                v[i] = to.unwrap_or(v[i] ^ 0xFF);
                v
            })
            .into_iter()
            .chain([cut])
    })
}

/// Small real files of every parsed kind, damaged ([`sampled_mutations`]) and parsed:
/// no panic. Up to four files under 32 KB per extension and set.
#[test]
#[ignore = "needs OPENSH_DATA (and optionally OPENSH_DATA_OAE/_GWX)"]
fn real_formats_robust_mutations() {
    type Parse = fn(&[u8]);
    let scene: Parse = parse_scene_file;
    let text: Parse = |b| {
        let _ = Ini::parse(b, Comments::Inline);
        let _ = MenuLayout::parse(b);
        let _ = StringTable::parse(b);
        let _ = MusicConfig::parse(b);
    };
    let kinds: [(&str, Parse); 12] = [
        ("dat", scene),
        ("sim", scene),
        ("zon", scene),
        ("dsd", scene),
        ("val", scene),
        ("cam", scene),
        ("anm", scene),
        ("tga", |b| {
            let _ = tga::decode(b);
        }),
        ("sdl", |b| {
            let _ = SoundTable::parse(b);
        }),
        ("off", |b| {
            let _ = Font::parse(b);
        }),
        ("cfg", text),
        ("ini", text),
    ];
    let results = opensh_testkit::par_sets(|label, vfs| {
        let mut failed = Vec::new();
        let mut files = 0;
        for (ext, parse) in kinds {
            let mut small: Vec<_> = vfs
                .files_with_extension(ext)
                .into_iter()
                .filter(|e| e.size > 0 && e.size < 32 * 1024)
                .collect();
            small.sort_by(|a, b| a.path.cmp(&b.path));
            for e in small.into_iter().take(4) {
                let bytes = vfs.read(&e.path).expect("readable");
                files += 1;
                for m in sampled_mutations(&bytes, 400) {
                    if catch_unwind(AssertUnwindSafe(|| parse(&m))).is_err() {
                        failed.push(format!("{label} {}: {} bytes", e.path, m.len()));
                    }
                }
            }
        }
        println!("{label}: {files} files damaged and parsed");
        failed
    });
    let failed: Vec<String> = results.into_iter().flatten().collect();
    assert!(failed.is_empty(), "{} panics: {failed:#?}", failed.len());
}
