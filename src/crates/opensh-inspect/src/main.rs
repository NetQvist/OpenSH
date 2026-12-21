//! `opensh-inspect`: list and dump original data files through the VFS and the format
//! parsers, and check the layered data for modders (`check`). Read-only; prints to stdout.
#![cfg_attr(test, allow(clippy::float_cmp))]

mod check;
mod image_diff;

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
    /// Check the layered data for broken references, out-of-range values, portability
    /// issues, malformed records and layer overrides (`documentation/game/data-checker.md`).
    /// Prints `level  path[:line]  rule  message`; exit 0 clean (info only), 1 warnings,
    /// 2 errors, 3 the data could not be opened.
    Check {
        /// A mod layer over the data roots (a folder holding `data/`); repeatable, later
        /// layers win.
        #[arg(long = "mod")]
        mods: Vec<PathBuf>,
        /// Print the findings as one JSON object instead of lines.
        #[arg(long)]
        json: bool,
        /// Count warnings as errors.
        #[arg(long)]
        strict: bool,
        /// List the rules (id, level, summary) and exit; needs no data.
        #[arg(long)]
        rules: bool,
    },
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
    /// Survey vertex morphs: every morph track (kind 5) of every container file below a
    /// folder, with its clip, node, keys and frames, and every `MeshAnimation` node with its
    /// mesh's position count.
    Morphs {
        /// Only below this virtual folder (default: all).
        #[arg(long)]
        dir: Option<String>,
    },
    /// Dump a scene file's mesh as CSV: per face corner the position, UV (channel 1) and
    /// the face's material name, for reading a mesh's mapping (e.g. a sky dome's).
    Mesh {
        /// Virtual path.
        path: String,
        /// Mesh index in file order.
        #[arg(long, default_value_t = 0)]
        index: usize,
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
    /// Compare two stills of one size (PNG/JPG): mean and largest difference, the share and
    /// bounds of the changed pixels, the change of brightness, as one JSON line. Needs no
    /// data root.
    ImageDiff {
        /// The picture before.
        first: PathBuf,
        /// The picture after.
        second: PathBuf,
        /// Also write the differences over the darkened first picture as PNG (red: darker
        /// now, green: brighter, blue: another colour).
        #[arg(long)]
        output: Option<PathBuf>,
        /// Factor on the differences in that picture.
        #[arg(long, default_value_t = 8.0)]
        gain: f32,
        /// The largest difference (0-255) that counts as unchanged.
        #[arg(long, default_value_t = 0)]
        threshold: u8,
        /// Exit 1 when the mean difference (0-255) is over this.
        #[arg(long)]
        max_mean: Option<f64>,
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
    if let Command::ImageDiff {
        first,
        second,
        output,
        gain,
        threshold,
        max_mean,
    } = &cli.command
    {
        return image_diff::run(
            (first, second),
            output.as_deref(),
            *gain,
            *threshold,
            *max_mean,
        );
    }
    if let Command::Check {
        mods,
        json,
        strict,
        rules,
    } = &cli.command
    {
        let code = run_check(&cli.data, mods, *json, *strict, *rules);
        std::process::exit(code);
    }
    let mut roots = cli.data;
    if roots.is_empty() {
        match opensh_vfs::env_root("OPENSH_DATA") {
            Some(r) => roots.push(r),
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
        Command::Morphs { dir } => morphs(&vfs, dir.as_deref()),
        Command::Mesh { path, index } => mesh_csv(&vfs, &path, index),
        Command::Tga { path, png } => tga_info(&vfs, &path, png.as_deref()),
        Command::Crop { .. } | Command::ImageDiff { .. } | Command::Check { .. } => {
            unreachable!("handled before the data root")
        }
    }
}

/// `check`: opens the data roots (`OPENSH_DATA` without `--data`) and the mod layers,
/// runs every rule and prints the report; returns the exit code.
fn run_check(
    data: &[PathBuf],
    mods: &[PathBuf],
    json: bool,
    strict: bool,
    list_rules: bool,
) -> i32 {
    if list_rules {
        for r in check::rules() {
            println!("{:<26} {:<8} {}", r.id, r.level.word(), r.summary);
        }
        return check::EXIT_CLEAN;
    }
    let mut roots = data.to_vec();
    if roots.is_empty() {
        match opensh_vfs::env_root("OPENSH_DATA") {
            Some(r) => roots.push(r),
            None => {
                eprintln!("no data root: pass --data <dir> or set OPENSH_DATA");
                return check::EXIT_NO_DATA;
            }
        }
    }
    roots.extend(mods.iter().cloned());
    let vfs = match Vfs::new(roots) {
        Ok(v)
            if v.files()
                .iter()
                .any(|e| e.path.to_ascii_lowercase().starts_with("data/")) =>
        {
            v
        }
        Ok(_) => {
            eprintln!("the data roots hold no data folder");
            return check::EXIT_NO_DATA;
        }
        Err(e) => {
            eprintln!("opening the data: {e}");
            return check::EXIT_NO_DATA;
        }
    };
    let report = check::run(&vfs);
    if json {
        println!("{}", report.json(strict));
    } else {
        print!("{}", report.text(strict));
        println!("{}", report.summary(strict));
    }
    report.exit_code(strict)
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
                TrackKeys::Morph(m) => print_morph(m, all_keys),
                _ => println!("      empty track"),
            }
        }
        Ok(ControllerBody::AnimationObject(a)) => {
            println!("      clip {} ({} bindings)", a.name, a.bindings.len());
        }
        Ok(_) => {}
        Err(e) => println!("      undecoded: {e}"),
    }
}

/// A vertex-morph track (`anm.md`): its keys (first and last, or all), the frame count, the
/// stored values per frame and each frame's header read as `f32 scale, f32 offset` with the
/// range of its values decoded as `i16 × scale + offset`.
fn print_morph(m: &opensh_formats::controllers::MorphTrack, all_keys: bool) {
    use opensh_formats::controllers::MorphFrames;
    let times: Vec<String> = m
        .keys
        .iter()
        .map(|k| format!("{}@{}", k.frame, k.time))
        .collect();
    let shown = if all_keys || times.len() <= 6 {
        times.join(" ")
    } else {
        format!(
            "{} .. {}",
            times[..3].join(" "),
            times[times.len() - 3..].join(" ")
        )
    };
    println!("      morph: {} keys (frame@time): {shown}", m.keys.len());
    match &m.frames {
        MorphFrames::Frames {
            vertex_count,
            frames,
        } => {
            println!("      {} frames × {vertex_count} values", frames.len());
            for (i, f) in frames.iter().enumerate() {
                if !all_keys && i >= 3 && i + 1 < frames.len() {
                    continue;
                }
                let h = f.header;
                let scale = f32::from_le_bytes([h[0], h[1], h[2], h[3]]);
                let offset = f32::from_le_bytes([h[4], h[5], h[6], h[7]]);
                let (lo, hi) = f.data.iter().fold((i16::MAX, i16::MIN), |(lo, hi), &v| {
                    (lo.min(v as i16), hi.max(v as i16))
                });
                println!(
                    "        frame {i}: scale {scale} offset {offset}, i16 {lo}..{hi} -> {}..{}",
                    f32::from(lo) * scale + offset,
                    f32::from(hi) * scale + offset
                );
            }
        }
        MorphFrames::Raw(b) => println!("      {} bytes not following the size rule", b.len()),
    }
}

/// `morphs`: one line per morph track (`track <file> clip=<clip> node=<node> …`) and per
/// `MeshAnimation` node (`meshanim <file> node=<node> positions=<n>`).
fn morphs(vfs: &Vfs, dir: Option<&str>) -> Result<()> {
    use opensh_formats::controllers::{ControllerBody, MorphFrames, TrackKeys, decode};
    use std::collections::HashMap;
    let list = match dir {
        Some(d) => vfs.files_in(d),
        None => vfs.files(),
    };
    for e in list {
        if !matches!(
            e.extension().as_str(),
            "dat" | "anm" | "sim" | "val" | "zon" | "dsd"
        ) {
            continue;
        }
        let Ok(data) = vfs.read(&e.path) else {
            continue;
        };
        let Ok(s) = Scene::parse(&data) else { continue };
        let mut bound: HashMap<ObjectId, (String, String)> = HashMap::new();
        for c in &s.controllers {
            if let Ok(ControllerBody::AnimationObject(a)) = decode(c) {
                for b in &a.bindings {
                    bound.insert(b.track, (a.name.clone(), b.node.clone()));
                }
            }
        }
        for c in &s.controllers {
            if c.class == "MeshAnimation" {
                let positions = s
                    .node(c.target)
                    .and_then(|n| s.mesh(n.mesh))
                    .map_or(0, |m| m.positions.len());
                println!(
                    "meshanim {} node={} positions={positions}",
                    e.path,
                    s.name(c.target).unwrap_or("?")
                );
            }
            let Ok(ControllerBody::Track(t)) = decode(c) else {
                continue;
            };
            let TrackKeys::Morph(m) = &t.keys else {
                continue;
            };
            let (clip, node) = bound
                .get(&c.id)
                .cloned()
                .unwrap_or_else(|| ("-".into(), s.name(c.target).unwrap_or("-").into()));
            // What the track targets: a mesh (then the nodes showing it), a node, a
            // controller or nothing in this file.
            use opensh_formats::scene::ObjectRef;
            let target = match s.find(c.target) {
                Some(ObjectRef::Mesh(i)) => {
                    let users: Vec<&str> = s
                        .nodes
                        .iter()
                        .filter(|n| n.mesh == c.target)
                        .map(|n| s.name(n.id).unwrap_or("?"))
                        .collect();
                    format!(
                        "mesh(positions={} nodes={})",
                        s.meshes[i].positions.len(),
                        users.join(",")
                    )
                }
                Some(ObjectRef::Node(_)) => "node".into(),
                Some(_) => "other".into(),
                None if s.controllers.iter().any(|o| o.id == c.target) => "controller".into(),
                None => "none".into(),
            };
            let (t0, t1) = m
                .keys
                .first()
                .zip(m.keys.last())
                .map_or((0.0, 0.0), |(a, b)| (a.time, b.time));
            let frames = match &m.frames {
                MorphFrames::Frames {
                    vertex_count,
                    frames,
                } => format!("dense frames={} values={vertex_count}", frames.len()),
                MorphFrames::Raw(b) => {
                    let f = b.get(..8).map_or((0, 0), |h| {
                        (
                            u32::from_le_bytes([h[0], h[1], h[2], h[3]]),
                            u32::from_le_bytes([h[4], h[5], h[6], h[7]]),
                        )
                    });
                    format!("raw bytes={} frames={} values={}", b.len(), f.0, f.1)
                }
            };
            let frames_used: std::collections::BTreeSet<u16> =
                m.keys.iter().map(|k| k.frame).collect();
            println!(
                "track {} clip={clip} node={node} target={target} flags={:#04x} keys={} \
                 t={t0}..{t1} distinct_frames={} {frames}",
                e.path,
                t.flags,
                m.keys.len(),
                frames_used.len()
            );
        }
    }
    Ok(())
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

fn mesh_csv(vfs: &Vfs, path: &str, index: usize) -> Result<()> {
    let data = vfs.read(path)?;
    let scene = Scene::parse(&data)?;
    let Some(mesh) = scene.meshes.get(index) else {
        bail!("{path}: no mesh {index} ({} meshes)", scene.meshes.len());
    };
    // The face's material by name, through the node that carries the mesh.
    let slots = scene
        .nodes
        .iter()
        .find(|n| n.mesh == mesh.id)
        .map(|n| n.materials.clone())
        .unwrap_or_default();
    let material = |i: u8| {
        slots
            .get(usize::from(i))
            .and_then(|&id| scene.name(id))
            .unwrap_or("")
            .to_string()
    };
    println!("face,corner,vertex,x,y,z,u,v,material");
    for (f, face) in mesh.faces.iter().enumerate() {
        let name = material(face.material);
        for k in 0..3 {
            let p = mesh.positions[usize::from(face.positions[k])];
            let uv = mesh.uvs[usize::from(face.uvs[k])];
            println!(
                "{f},{k},{},{},{},{},{},{},{name}",
                face.positions[k], p[0], p[1], p[2], uv[0], uv[1]
            );
        }
    }
    Ok(())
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
        let rgba = image::RgbaImage::from_raw(img.width, img.height, img.rgba)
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
