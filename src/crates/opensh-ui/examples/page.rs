//! Renders interface pages of a data set headless to an image.
//!
//! ```text
//! cargo run --release -p opensh-ui --example page -- --data ../assets/stock \
//!     --page main --aspect 16:9 --out ../tools/local/ui/main.png
//! ```
//! `--page` may repeat (drawn bottom to top, e.g. `--page background --page main`);
//! `--list` prints the pages with their canvas and mode.

use std::path::PathBuf;

use anyhow::{Context, Result, bail};
use clap::Parser;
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
    /// List the pages and exit.
    #[arg(long)]
    list: bool,
    /// Print the item tree of the pages (id, kind, name, canvas rect, materials) and exit.
    #[arg(long)]
    dump: bool,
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
    let image = raster::rasterize(&list, &ui.textures, width, height, [r, g, b, 255]);
    eprintln!(
        "{} commands, {} placed items, {width}x{height}, {:?}",
        list.cmds.len(),
        list.placed.len(),
        t.elapsed()
    );
    let out = args.out.unwrap_or_else(|| PathBuf::from("ui-page.png"));
    opensh_app::image_io::save_image(&out, &image)?;
    println!("{}", out.display());
    Ok(())
}
