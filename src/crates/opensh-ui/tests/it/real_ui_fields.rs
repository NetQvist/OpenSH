//! Shape fields on the data's fonts and turning pieces (`opensh_ui::field`,
//! `documentation/ui/pipeline.md`, "Shape fields"). Ignored by default; run with
//! `cargo test -p opensh-ui --release -- --ignored --nocapture real_ui_fields`.

use std::time::Instant;

use crate::common::data::data_sets;
use opensh_ui::Ui;
use opensh_ui::field::{self, Verdict};
use opensh_ui::tree::CanvasPolicy;

/// Every font glyph and turning piece of every set gets a verdict; those drawn with a
/// field give back their bitmap (1:1 difference and area bounds); the census is printed
/// (per texture: fields, soft, no edge, mismatch; per turning piece its numbers).
#[test]
#[ignore]
fn real_ui_fields_census() {
    for (label, vfs) in data_sets() {
        let mut ui = Ui::load(vfs, "en", CanvasPolicy::Auto).expect("layout");
        let t = Instant::now();
        ui.fonts
            .load_all(&ui.vfs, &ui.tree.layout, &mut ui.textures);
        let fonts_ms = t.elapsed().as_secs_f64() * 1000.0;
        let keys: Vec<String> = field::requests(&ui.tree.layout).into_keys().collect();
        let t = Instant::now();
        ui.textures
            .load_many(&ui.vfs, keys.iter().map(String::as_str));
        let pieces_ms = t.elapsed().as_secs_f64() * 1000.0;
        println!("[{label}] fonts loaded in {fonts_ms:.0} ms, turning pieces in {pieces_ms:.0} ms");
        let font_ids: Vec<u32> = ui.tree.layout.fonts.iter().map(|f| f.id).collect();
        let font_textures: Vec<_> = font_ids
            .iter()
            .filter_map(|&id| ui.fonts.get(id).map(|f| f.texture))
            .collect();
        let (mut total, mut fields, mut bytes) = (0usize, 0usize, 0usize);
        for i in 0..ui.textures.len() {
            let id = opensh_ui::assets::TextureId(i as u32);
            let Some(sf) = ui.textures.field(id) else {
                continue;
            };
            let path = ui
                .textures
                .get(id)
                .map(|t| t.path.clone())
                .unwrap_or_default();
            let stem = path.rsplit('/').next().unwrap_or(&path).to_string();
            let is_font = font_textures.contains(&id);
            let mut counts = [0usize; 4];
            for (rect, verdict) in sf.verdicts() {
                total += 1;
                let k = match verdict {
                    Verdict::Field(s) => {
                        fields += 1;
                        assert!(s.max_area <= field::MAX_AREA_DIFF, "{stem} {rect:?} {s:?}");
                        0
                    }
                    Verdict::Soft => 1,
                    Verdict::NoEdge => 2,
                    Verdict::Mismatch(_) => 3,
                };
                counts[k] += 1;
                if !is_font || (label == "stock" && stem == "fphunt12.tga") {
                    println!(
                        "[{label}]   {stem} {:>3},{:>3} {:>3}x{:<3} {verdict:?}",
                        rect.x, rect.y, rect.w, rect.h
                    );
                }
            }
            bytes += sf.bytes();
            println!(
                "[{label}] {} {stem}: field {} soft {} no-edge {} mismatch {}",
                if is_font { "font " } else { "piece" },
                counts[0],
                counts[1],
                counts[2],
                counts[3]
            );
        }
        println!("[{label}] {fields} of {total} rectangles with a field, {bytes} bytes");
        assert!(fields > 0, "[{label}] no field at all");
    }
}
