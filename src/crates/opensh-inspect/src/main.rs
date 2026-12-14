//! `opensh-inspect`: list and dump original data files through the VFS and the format
//! parsers. Read-only; prints to stdout.

use std::path::PathBuf;

use anyhow::{Context, Result, bail};
use clap::{Parser, Subcommand};
use opensh_formats::container::{Container, ObjectId};
use opensh_formats::ini::{Comments, Ini};
use opensh_formats::scene::{NodeKind, Scene};
use opensh_formats::tga;
use opensh_vfs::{Vfs, extension_of};

/// Inspect original data files.
#[derive(Debug, Parser)]
#[command(version)]
struct Cli {
    /// Data root(s), later ones overlay earlier ones. Defaults to `OPENSH_DATA`.
    #[arg(long, global = true)]
    data: Vec<PathBuf>,
    #[command(subcommand)]
    command: Command,
}

#[derive(Debug, Subcommand)]
enum Command {
    /// List files (virtual paths and sizes).
    Files {
        /// Only this extension (e.g. `dat`).
        #[arg(long)]
        ext: Option<String>,
        /// Only below this virtual folder (e.g. `data/Sea`).
        #[arg(long)]
        dir: Option<String>,
    },
    /// Dump an INI-dialect file (`.cfg .eqp .sns .ini .log .txt`).
    Ini {
        /// Virtual path.
        path: String,
    },
    /// List the records of a container file (`.dat .sim .zon .dsd .val .cam .anm`).
    Records {
        /// Virtual path.
        path: String,
    },
    /// Summarise a scene file: node tree, meshes, materials, controllers.
    Scene {
        /// Virtual path.
        path: String,
        /// Also list materials and controllers.
        #[arg(long)]
        full: bool,
        /// With `--full`: also print each controller's decoded property tree.
        #[arg(long)]
        values: bool,
        /// With `--values`: print every key of a track, not only the first and last.
        #[arg(long)]
        keys: bool,
    },
    /// Show a TGA header and check that it decodes.
    Tga {
        /// Virtual path.
        path: String,
        /// Also write the decoded image as PNG to this file (outside the data folders).
        #[arg(long)]
        png: Option<std::path::PathBuf>,
    },
    /// Cut a rectangle out of a screenshot (PNG/JPG) and enlarge it (nearest neighbour), for
    /// reading small details of observed screens. Needs no data root.
    Crop {
        /// Input image.
        input: PathBuf,
        /// Output PNG (outside the data folders).
        output: PathBuf,
        /// Rectangle `x,y,w,h` in input pixels.
        #[arg(long, value_delimiter = ',')]
        rect: Vec<u32>,
        /// Enlargement factor.
        #[arg(long, default_value_t = 2)]
        scale: u32,
    },
}

fn main() -> Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(tracing_subscriber::EnvFilter::from_default_env())
        .with_writer(std::io::stderr)
        .init();
    let cli = Cli::parse();
    if let Command::Crop {
        input,
        output,
        rect,
        scale,
    } = &cli.command
    {
        return crop(input, output, rect, *scale);
    }
    let mut roots = cli.data;
    if roots.is_empty() {
        match std::env::var_os("OPENSH_DATA") {
            Some(r) => roots.push(PathBuf::from(r)),
            None => bail!("no data root: pass --data <dir> or set OPENSH_DATA"),
        }
    }
    let vfs = Vfs::new(roots).context("opening data roots")?;
    match cli.command {
        Command::Files { ext, dir } => files(&vfs, ext.as_deref(), dir.as_deref()),
        Command::Ini { path } => ini(&vfs, &path),
        Command::Records { path } => records(&vfs, &path),
        Command::Scene {
            path,
            full,
            values,
            keys,
        } => scene(&vfs, &path, full, values, keys),
        Command::Tga { path, png } => tga_info(&vfs, &path, png.as_deref()),
        Command::Crop { .. } => unreachable!("handled before the data root"),
    }
}

fn files(vfs: &Vfs, ext: Option<&str>, dir: Option<&str>) -> Result<()> {
    let list = match dir {
        Some(d) => vfs.files_in(d),
        None => vfs.files(),
    };
    let wanted = ext.map(|e| e.trim_start_matches('.').to_ascii_lowercase());
    let mut count = 0;
    for e in list {
        if wanted.as_ref().is_some_and(|w| e.extension() != *w) {
            continue;
        }
        println!("{:>12}  {}", e.size, e.path);
        count += 1;
    }
    println!("{count} files");
    Ok(())
}

fn ini(vfs: &Vfs, path: &str) -> Result<()> {
    let data = vfs.read(path)?;
    let doc = Ini::parse(&data, Comments::for_extension(&extension_of(path)));
    for s in &doc.sections {
        println!("[{}]", s.name);
        for (k, v) in s.pairs() {
            println!("  {k} = {v}");
        }
    }
    for w in &doc.warnings {
        println!("warning: line {}: {:?}", w.line, w.kind);
    }
    Ok(())
}

fn records(vfs: &Vfs, path: &str) -> Result<()> {
    let data = vfs.read(path)?;
    let c = Container::parse(&data)?;
    println!("variant {:#010X}, {} records", c.variant, c.records.len());
    for r in &c.records {
        println!(
            "{:>10}  type {:>5}  sub {:>10}  {:>9} bytes",
            r.offset,
            r.kind,
            r.sub,
            r.payload.len()
        );
    }
    Ok(())
}

fn scene(vfs: &Vfs, path: &str, full: bool, values: bool, keys: bool) -> Result<()> {
    let data = vfs.read(path)?;
    let s = Scene::parse(&data)?;
    let faces: usize = s.meshes.iter().map(|m| m.faces.len()).sum();
    println!(
        "variant {:#010X}: {} nodes, {} meshes ({faces} faces), {} materials, {} texture maps, \
         {} instances, {} controllers",
        s.variant,
        s.nodes.len(),
        s.meshes.len(),
        s.materials.len(),
        s.texture_maps.len(),
        s.instances.len(),
        s.controllers.len()
    );
    for root in s.roots() {
        print_node(&s, root.id, 0);
    }
    if full {
        println!("materials:");
        for m in &s.materials {
            let tex = m.texture.as_ref().map_or("-".to_string(), |t| {
                format!(
                    "{}{}",
                    t.name,
                    if t.embedded.is_some() {
                        " (embedded)"
                    } else {
                        ""
                    }
                )
            });
            println!(
                "  {} {:<24} diffuse {:?} flags {:#06X} {tex}",
                m.id,
                s.name(m.id).unwrap_or(""),
                m.diffuse,
                m.texture_flags
            );
            for t in s.texture_maps_of(m.id) {
                println!(
                    "      + {} channel {}: {}",
                    t.kind, t.channel, t.texture.name
                );
            }
        }
        println!("controllers:");
        for c in &s.controllers {
            println!(
                "  {} {:<24} -> {} {} ({} data records)",
                c.id,
                if c.class.is_empty() {
                    "(track)"
                } else {
                    &c.class
                },
                c.target,
                s.name(c.target).unwrap_or(""),
                c.data.len()
            );
            if values {
                print_body(c, keys);
            }
        }
    }
    for w in &s.warnings {
        println!("warning: offset {}: {}", w.offset, w.message);
    }
    Ok(())
}

/// A controller's decoded body: a property tree's values, a track's keys (first and last, or
/// all with `all_keys`).
fn print_body(c: &opensh_formats::scene::Controller, all_keys: bool) {
    use opensh_formats::controllers::{ControllerBody, TrackKeys};
    match opensh_formats::controllers::decode(c) {
        Ok(ControllerBody::Tree(tree)) => {
            for p in &tree.properties {
                println!("      {} = {:?}", p.name, p.value);
            }
        }
        Ok(ControllerBody::Track(t)) => {
            fn keys_of<K: std::fmt::Debug>(k: &[K], all: bool) {
                if all {
                    println!("      {} keys:", k.len());
                    for key in k {
                        println!("        {key:?}");
                    }
                } else {
                    println!("      {} keys: {:?} .. {:?}", k.len(), k[0], k[k.len() - 1]);
                }
            }
            match &t.keys {
                TrackKeys::Position(k) if !k.is_empty() => keys_of(k, all_keys),
                TrackKeys::Rotation(k) if !k.is_empty() => keys_of(k, all_keys),
                TrackKeys::Scalar(k) if !k.is_empty() => keys_of(k, all_keys),
                TrackKeys::Transform(_) => println!("      transform track"),
                _ => println!("      empty or morph track"),
            }
        }
        Ok(ControllerBody::AnimationObject(a)) => {
            println!("      clip {} ({} bindings)", a.name, a.bindings.len());
        }
        Ok(_) => {}
        Err(e) => println!("      undecoded: {e}"),
    }
}

fn print_node(s: &Scene, id: ObjectId, depth: usize) {
    let Some(n) = s.node(id) else { return };
    let mut info = String::new();
    if let Some(m) = s.mesh(n.mesh) {
        info += &format!(" mesh {}v/{}f", m.positions.len(), m.faces.len());
    }
    match &n.kind {
        NodeKind::Plain => {}
        NodeKind::Light(l) => info += &format!(" light kind {}", l.kind),
        NodeKind::Room { .. } => info += " room",
        NodeKind::Other { tail } => info += &format!(" sub {} ({} raw bytes)", n.sub, tail.len()),
    }
    if !n.visible {
        info += " hidden";
    }
    println!(
        "{:indent$}{} {}{info}",
        "",
        n.id,
        s.name(n.id).unwrap_or("?"),
        indent = depth * 2
    );
    for child in s.children(id) {
        print_node(s, child.id, depth + 1);
    }
}

fn tga_info(vfs: &Vfs, path: &str, png: Option<&std::path::Path>) -> Result<()> {
    let data = vfs.read(path)?;
    let (h, img) = tga::decode_with_header(&data)?;
    println!(
        "{}×{}, image type {}, {} bpp, {} alpha bits, origin {}, {} bytes",
        img.width,
        img.height,
        h.image_type,
        h.depth,
        h.alpha_bits(),
        if h.top_to_bottom() { "top" } else { "bottom" },
        data.len()
    );
    if let Some(out) = png {
        let rgba = image::RgbaImage::from_raw(img.width, img.height, img.rgba.clone())
            .ok_or_else(|| anyhow::anyhow!("decoded size does not match the pixels"))?;
        rgba.save(out)?;
        println!("wrote {}", out.display());
    }
    Ok(())
}

fn crop(input: &std::path::Path, output: &std::path::Path, rect: &[u32], scale: u32) -> Result<()> {
    let &[x, y, w, h] = rect else {
        bail!("--rect needs x,y,w,h");
    };
    let img = image::open(input)
        .with_context(|| format!("reading {}", input.display()))?
        .to_rgba8();
    let part = image::imageops::crop_imm(&img, x, y, w, h).to_image();
    let scale = scale.max(1);
    let big = image::imageops::resize(
        &part,
        part.width() * scale,
        part.height() * scale,
        image::imageops::FilterType::Nearest,
    );
    big.save(output)
        .with_context(|| format!("writing {}", output.display()))?;
    println!("{}x{} -> {}", big.width(), big.height(), output.display());
    Ok(())
}
