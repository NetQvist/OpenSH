//! Renders interface pages of a data set headless to an image.
//!
//! ```text
//! cargo run --release -p opensh-ui --example page -- --data ../assets/stock \
//!     --page main --aspect 16:9 --out ../tools/local/ui/main.png
//! ```
//! `--page` may repeat (drawn bottom to top, e.g. `--page background --page main`);
//! `--list` prints the pages with their canvas and mode. `--gpu` draws with the renderer
//! instead of the CPU raster; `--bench N` then times N frames (layer redrawn each frame,
//! layer reused, no layer); `--ui-filter` and `--crisp-text` set the GPU's interface
//! scaling options (`--no-fields` leaves the shape fields out) (`documentation/rendering/ui-scaling.md`);
//! `--crisp-text` also draws the CPU raster's magnified glyphs and needles from their
//! shape fields (`opensh_ui::raster::RasterOptions`).

use std::path::PathBuf;

use anyhow::{Context, Result, bail};
use clap::Parser;
use opensh_ui::draw::DrawList;
use opensh_ui::gpu::{self, GpuUi};
use opensh_ui::placement::{PageMode, Viewport, has_backdrop};
use opensh_ui::state::UiState;
use opensh_ui::tree::CanvasPolicy;
use opensh_ui::{Ui, raster};

#[derive(Parser, Debug)]
struct Args {
    /// Data root (else `OPENSH_DATA`).
    #[arg(long)]
    data: Vec<PathBuf>,
    /// Page by name or hex id; repeat to stack pages.
    #[arg(long)]
    page: Vec<String>,
    /// Screen aspect `W:H`.
    #[arg(long, default_value = "16:9")]
    aspect: String,
    /// Output height in pixels.
    #[arg(long, default_value_t = 1080)]
    height: u32,
    /// Output image (.png or .jpg).
    #[arg(long)]
    out: Option<PathBuf>,
    /// Language of the string table.
    #[arg(long, default_value = "en")]
    lang: String,
    /// Canvas policy: auto, stock or wide.
    #[arg(long, default_value = "auto")]
    canvas: String,
    /// UI scale for HUD pages.
    #[arg(long, default_value_t = 1.0)]
    ui_scale: f32,
    /// Background colour `RRGGBB` behind the pages.
    #[arg(long, default_value = "303438")]
    background: String,
    /// Simulate the pointer at screen `x,y` (hover highlight).
    #[arg(long)]
    hover: Option<String>,
    /// Keep modal pop-up groups visible (hidden by default).
    #[arg(long)]
    show_modals: bool,
    /// Let this many seconds of menu time pass (the ticker's position).
    #[arg(long, default_value_t = 0.0)]
    tick: f32,
    /// List the pages and exit.
    #[arg(long)]
    list: bool,
    /// Print the item tree of the pages (id, kind, name, canvas rect, materials) and exit.
    #[arg(long)]
    dump: bool,
    /// With `--dump`: also print each item's remaining keys (all but the common ones).
    #[arg(long)]
    keys: bool,
    /// Draw on the GPU (`opensh_ui::gpu`) instead of the CPU raster.
    #[arg(long)]
    gpu: bool,
    /// With `--gpu`: time this many frames per case and print ms per frame.
    #[arg(long, default_value_t = 0)]
    bench: u32,
    /// With `--gpu`: the interface filter (`smooth`, `edges`, `pixels`).
    #[arg(long, default_value = "smooth")]
    ui_filter: String,
    /// Crisp text (with the glyphs' and needles' shape fields), on the GPU or the CPU.
    #[arg(long)]
    crisp_text: bool,
    /// With `--gpu`: upload no shape fields (`opensh_ui::field`; crisp text then re-cuts the
    /// glyphs' coverage only, as before the fields).
    #[arg(long)]
    no_fields: bool,
    /// Writes only this part of the image: `x,y,w,h` in output pixels.
    #[arg(long)]
    crop: Option<String>,
}

fn main() -> Result<()> {
    opensh_app::logging::init_logging(true);
    let args = Args::parse();
    let vfs = opensh_app::data::open_vfs(&args.data)?;
    let policy = match args.canvas.as_str() {
        "stock" => CanvasPolicy::Stock,
        "wide" => CanvasPolicy::Wide,
        _ => CanvasPolicy::Auto,
    };
    let mut ui = Ui::load(vfs, &args.lang, policy)?;
    if args.list {
        for (node, name) in ui.tree.page_list() {
            let c = ui.tree.canvas(node);
            let mode = PageMode::for_page(&ui.tree, node);
            let id = ui.tree.layout.items[node].id.page();
            println!(
                "{id:02X} {name:<32} {}x{} {mode:?}{} {} items",
                c.width,
                c.height,
                if has_backdrop(&ui.tree, node) {
                    " backdrop"
                } else {
                    ""
                },
                ui.tree.subtree(node).len()
            );
        }
        return Ok(());
    }
    if args.page.is_empty() {
        bail!("give --page <name or id> (or --list)");
    }
    let pages = args
        .page
        .iter()
        .map(|q| {
            ui.tree
                .find_page(q)
                .with_context(|| format!("no page {q:?}"))
        })
        .collect::<Result<Vec<_>>>()?;
    if args.dump {
        for &page in &pages {
            for node in ui.tree.subtree(page) {
                let item = &ui.tree.layout.items[node];
                let mut depth = 0;
                let mut cur = node;
                while let Some(p) = ui.tree.nodes[cur].parent {
                    depth += 1;
                    cur = p;
                }
                let r = ui.tree.nodes[node].rect;
                let mats: Vec<String> = item
                    .materials
                    .iter()
                    .flatten()
                    .map(|m| {
                        let name = m.path.rsplit(['/', '\\']).next().unwrap_or(&m.path);
                        match m.crop {
                            Some(c) => format!("{name}{c:?}"),
                            None => name.to_string(),
                        }
                    })
                    .collect();
                println!(
                    "{:indent$}{} {:?} {:?} {} color={:?} states={:?} disp={:?} flags={:?}/{:?} text={:?} font={:?} tf={:?} {:?}",
                    "",
                    item.id,
                    item.kind,
                    item.name.as_deref().unwrap_or(""),
                    r.map_or("-".into(), |r| format!("{},{} {}x{}", r.x, r.y, r.w, r.h)),
                    item.color.map(|c| format!("{:08X}", c.0)),
                    item.states_colors
                        .map(|s| s.map(|c| format!("{:08X}", c.0))),
                    item.display,
                    item.mat_flags,
                    item.tex_fmt,
                    item.text,
                    item.font,
                    item.text_flags,
                    mats,
                    indent = depth * 2
                );
                if args.keys {
                    const COMMON: [&str; 16] = [
                        "Name",
                        "Type",
                        "ItemID",
                        "ParentID",
                        "Pos",
                        "Color",
                        "Materials",
                        "Display",
                        "MatFlags",
                        "TexFmt",
                        "Font",
                        "Text",
                        "TextFlags",
                        "StatesColors",
                        "Crop",
                        "Mat",
                    ];
                    let rest: Vec<String> = item
                        .keys
                        .iter()
                        .filter(|(k, _)| {
                            !COMMON.iter().any(|c| k.eq_ignore_ascii_case(c))
                                && !k.to_ascii_lowercase().starts_with("mat")
                                && !k.to_ascii_lowercase().starts_with("crop")
                        })
                        .map(|(k, v)| format!("{k}={v}"))
                        .collect();
                    if !rest.is_empty() {
                        println!(
                            "{:indent$}  keys: {}",
                            "",
                            rest.join(" "),
                            indent = depth * 2
                        );
                    }
                }
            }
        }
        return Ok(());
    }
    let (aw, ah) = args
        .aspect
        .split_once(':')
        .and_then(|(a, b)| Some((a.parse::<f32>().ok()?, b.parse::<f32>().ok()?)))
        .context("--aspect W:H")?;
    let height = args.height;
    let width = ((height as f32) * aw / ah).round() as u32;
    let mut viewport = Viewport::new(width, height);
    viewport.ui_scale = args.ui_scale;
    let bg = u32::from_str_radix(&args.background, 16).context("--background RRGGBB")?;
    let [_, r, g, b] = bg.to_be_bytes();

    let mut state = UiState::default();
    state.tick(args.tick);
    if !args.show_modals {
        for &p in &pages {
            state.hide_modal_groups(&ui.tree, p);
        }
    }
    // A first pass places the items so a hover point can be resolved.
    if let Some(h) = &args.hover {
        let (x, y) = h
            .split_once(',')
            .and_then(|(x, y)| Some((x.parse::<f32>().ok()?, y.parse::<f32>().ok()?)))
            .context("--hover x,y")?;
        let list = ui.draw(&pages, viewport, &state, &Default::default());
        state.pointer_moved(&ui.tree, &list.placed, x, y);
    }
    let t = std::time::Instant::now();
    let list = ui.draw(&pages, viewport, &state, &Default::default());
    let image = if args.gpu {
        let graphics = opensh_render::GraphicsSettings {
            ui_filter: opensh_ui::settings::ui_filter_from_key(&args.ui_filter)
                .context("--ui-filter: smooth, edges or pixels")?,
            crisp_text: args.crisp_text,
            ..Default::default()
        };
        let gpu = if args.no_fields {
            GpuUi::without_fields()
        } else {
            GpuUi::default()
        };
        render_gpu(
            &list,
            &ui,
            gpu,
            (width, height),
            [r, g, b],
            args.bench,
            graphics,
        )?
    } else {
        let options = raster::RasterOptions {
            crisp: args.crisp_text,
        };
        raster::rasterize_with(&list, &ui.textures, width, height, [r, g, b, 255], options)
    };
    eprintln!(
        "{} commands, {} placed items, {width}x{height}, {:?}",
        list.cmds.len(),
        list.placed.len(),
        t.elapsed()
    );
    let image = match &args.crop {
        Some(c) => crop(&image, c)?,
        None => image,
    };
    let out = args.out.unwrap_or_else(|| PathBuf::from("ui-page.png"));
    opensh_app::image_io::save_image(&out, &image)?;
    println!("{}", out.display());
    Ok(())
}

/// Draws `list` on the GPU; with `bench > 0` also times frames with the layer redrawn
/// every frame, reused, and absent (each includes the frame's readback, so compare the
/// differences).
/// The part `x,y,w,h` of `image` (clamped to it).
fn crop(image: &opensh_render::RgbaImage, spec: &str) -> Result<opensh_render::RgbaImage> {
    let v: Vec<u32> = spec
        .split(',')
        .map(|s| s.trim().parse::<u32>())
        .collect::<Result<_, _>>()
        .context("--crop x,y,w,h")?;
    let [x, y, w, h] = v[..] else {
        bail!("--crop x,y,w,h");
    };
    let x = x.min(image.width);
    let y = y.min(image.height);
    let w = w.min(image.width - x);
    let h = h.min(image.height - y);
    let mut pixels = Vec::with_capacity(w as usize * h as usize * 4);
    for row in y..y + h {
        let at = (row as usize * image.width as usize + x as usize) * 4;
        pixels.extend_from_slice(&image.pixels[at..at + w as usize * 4]);
    }
    Ok(opensh_render::RgbaImage {
        width: w,
        height: h,
        pixels,
    })
}

fn render_gpu(
    list: &DrawList,
    ui: &Ui,
    mut gpu: GpuUi,
    (width, height): (u32, u32),
    background: [u8; 3],
    bench: u32,
    graphics: opensh_render::GraphicsSettings,
) -> Result<opensh_render::RgbaImage> {
    let mut renderer = opensh_render::Renderer::new(opensh_render::RendererOptions::default())?;
    renderer.set_graphics(graphics);
    renderer.set_bloom_settings(opensh_render::BloomSettings::OFF);
    renderer.set_exposure_settings(opensh_render::ExposureSettings::MANUAL);
    eprintln!("GPU: {:?}", renderer.adapter_summary());
    let t = std::time::Instant::now();
    let image = gpu::render_image(
        &mut renderer,
        &mut gpu,
        list,
        &ui.textures,
        (width, height),
        background,
    )?;
    eprintln!(
        "first GPU frame (uploads {} textures): {:?}, {} UI draw calls",
        ui.textures.len(),
        t.elapsed(),
        renderer.last_frame_stats().ui_draw_calls
    );
    if bench > 0 {
        let frame = opensh_render::ui2d::blank_frame();
        let time =
            |renderer: &mut opensh_render::Renderer, gpu: &mut GpuUi, mode: u8| -> Result<f64> {
                if mode == 1 {
                    gpu.set_over(
                        renderer,
                        list,
                        &ui.textures,
                        width,
                        height,
                        Some(background),
                    )?;
                } else if mode == 2 {
                    renderer.set_ui(None)?;
                }
                // Warm-up.
                renderer.render_image(&frame, width, height)?;
                let t = std::time::Instant::now();
                for _ in 0..bench {
                    if mode == 0 {
                        gpu.set_over(
                            renderer,
                            list,
                            &ui.textures,
                            width,
                            height,
                            Some(background),
                        )?;
                    }
                    renderer.render_image(&frame, width, height)?;
                }
                Ok(t.elapsed().as_secs_f64() * 1000.0 / f64::from(bench))
            };
        // GPU time of the interface pass alone, the layer redrawn every frame (the
        // background alternates by one step so the packed frame differs).
        if renderer.set_gpu_timing(true) {
            let mut ui_ms = Vec::new();
            for i in 0..bench + 4 {
                let bg = [background[0], background[1], background[2] ^ (i & 1) as u8];
                gpu.set_over(&mut renderer, list, &ui.textures, width, height, Some(bg))?;
                renderer.render_image(&frame, width, height)?;
                if let Some(t) = renderer.gpu_times().filter(|_| i >= 4) {
                    ui_ms.push(t.passes[7]);
                }
            }
            renderer.set_gpu_timing(false);
            ui_ms.sort_by(f32::total_cmp);
            if let Some(m) = ui_ms.get(ui_ms.len() / 2) {
                eprintln!(
                    "GPU interface pass (redrawn): median {m:.3} ms, min {:.3} ms",
                    ui_ms[0]
                );
            }
        }
        let redraw = time(&mut renderer, &mut gpu, 0)?;
        let reuse = time(&mut renderer, &mut gpu, 1)?;
        let none = time(&mut renderer, &mut gpu, 2)?;
        let t = std::time::Instant::now();
        for _ in 0..bench.min(10) {
            std::hint::black_box(raster::rasterize(
                list,
                &ui.textures,
                width,
                height,
                [background[0], background[1], background[2], 255],
            ));
        }
        let cpu = t.elapsed().as_secs_f64() * 1000.0 / f64::from(bench.min(10));
        eprintln!(
            "{width}x{height}, {} commands, {bench} frames each: redraw {redraw:.3} ms, \
             reuse {reuse:.3} ms, no UI {none:.3} ms per frame (with readback) -> \
             UI redraw {:.3} ms, composite {:.3} ms; CPU raster {cpu:.1} ms",
            list.cmds.len(),
            redraw - none,
            reuse - none
        );
    }
    Ok(image)
}
