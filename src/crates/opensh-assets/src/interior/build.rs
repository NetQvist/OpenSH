//! Loading a room: the steps of [`Interior::load`], the camera library and the helpers they
//! share.

use super::library::CameraLibrary;
use super::*;

/// A lamp with its glow sprites and their material ids, textures not yet resolved.
type LampSprites = (Lamp, Vec<(GlowSprite, Option<ObjectId>)>);

/// What the room file's own controllers give: light, fog, flicker, billboards, lamps.
struct RoomScan {
    light: RoomLight,
    fog: Option<RoomFog>,
    flicker: Vec<Vec<(f32, f32)>>,
    billboard_nodes: Vec<usize>,
    lamps: Vec<LampSprites>,
}

/// What the `.sim` file gives: dials, pendulums, indicator bulbs and gauge glass.
struct SimScan {
    dials: Vec<Dial>,
    pendulums: Vec<Pendulum>,
    bulbs: Vec<(usize, crate::statetex::SelfColor)>,
    glass: Vec<(usize, crate::statetex::TextureChange)>,
}

/// What the `.cam` file gives: eyes, hidden nodes and clickable objects.
struct CamScan {
    eyes: Vec<Eye>,
    hidden: Vec<(usize, Vec<i32>)>,
    focusables: Vec<Focusable>,
}

/// Loads a room of a boat type through `cache`.
pub(super) fn load(
    vfs: &Vfs,
    cache: &mut AssetCache,
    boat: &str,
    room: Room,
) -> Result<Interior, AssetError> {
    let dat = room_path(boat, room, "dat");
    let scene = cache.scene(vfs, &dat)?;
    let mut builder = ModelBuilder::new(vfs, cache);
    // The room's many large textures read and decoded on all cores first (most of the
    // room's load time on one thread); the build then finds them decoded.
    let prefetched = builder.prefetch_textures(&dat)?;
    builder.add_file(&dat, Mat4::IDENTITY)?;
    drop(prefetched);
    let index: HashMap<ObjectId, usize> = scene
        .nodes
        .iter()
        .filter_map(|n| builder.node_from(&dat, n.id).map(|i| (n.id, i)))
        .collect();

    let world = Pose::new(builder.model()).world().to_vec();

    let RoomScan {
        light,
        fog,
        flicker,
        billboard_nodes,
        lamps,
    } = scan_room_controllers(&scene, &index, &world);
    let mut lamps = lamp_glows(vfs, &mut builder, &scene, &dat, lamps);
    let SimScan {
        mut dials,
        pendulums,
        bulbs,
        glass,
    } = scan_sim(vfs, &mut builder, boat, room, &scene, &index);

    // Eyes and hidden nodes (`.cam`), with the camera library.
    let library = CameraLibrary::load(vfs, builder.cache());
    let CamScan {
        mut eyes,
        hidden,
        focusables,
    } = scan_cam(vfs, &mut builder, boat, room, &library, &index, &world);

    let mut model = builder.finish();
    // Before the pick meshes go: they are what the clicks hit.
    let mut clickables: Vec<Clickable> = focusables
        .into_iter()
        .map(|f| Clickable {
            bounds: model
                .subtree_bounds(f.node)
                .map(|(lo, hi)| Aabb::new(lo, hi)),
            position: world[f.node].w_axis.truncate(),
            focusable: f,
        })
        .collect();
    for d in dials.iter_mut().filter(|d| !d.command.is_empty()) {
        d.bounds = model
            .subtree_bounds(d.node)
            .map(|(lo, hi)| Aabb::new(lo, hi));
    }
    model.parts.retain(|p| !is_helper(&p.name));
    let billboards: Vec<usize> = model
        .parts
        .iter()
        .enumerate()
        .filter(|(_, p)| billboard_nodes.contains(&p.node))
        .map(|(i, _)| i)
        .collect();
    mark_materials(&mut model, &billboards);
    let switches = material_switches(&mut model, &bulbs, &glass);
    // The first fixed eye (the room's main view; mods' merged rooms are long, so the
    // bounds centre can be far from it), else the centre of the geometry.
    let origin = eyes
        .iter()
        .find(|e| !e.free)
        .map(Eye::position)
        .or_else(|| model.bounds().map(|(lo, hi)| (lo + hi) * 0.5))
        .unwrap_or(Vec3::ZERO);
    rebase(&mut model, origin);
    shift_to_origin(origin, &mut eyes, &mut lamps, &mut dials, &mut clickables);
    let free_index = library
        .index_named(room.free_camera_name())
        .unwrap_or_else(|| room.free_camera_index());
    let free_camera = library.free_camera(free_index);
    // The hatches the hatch order opens (`DD_Hatch` graphs, the packs only).
    let fittings = crate::fittings::fitting_rigs(vfs, cache, &model);
    Ok(Interior {
        boat: boat.to_string(),
        room,
        free_camera,
        fittings,
        switches,
        model,
        origin,
        eyes,
        dials,
        pendulums,
        lamps,
        billboards,
        light,
        fog,
        flicker,
        hidden,
        clickables,
    })
}

/// Controllers of the room file itself: light, fog, flicker, billboards, lamps.
fn scan_room_controllers(
    scene: &Scene,
    index: &HashMap<ObjectId, usize>,
    world: &[Mat4],
) -> RoomScan {
    let node_of = |id: ObjectId| index.get(&id).copied();
    let mut light = RoomLight::default();
    let mut light_seen = false;
    let mut fog = None;
    let mut flicker = Vec::new();
    let mut billboard_nodes = Vec::new();
    let mut lamps = Vec::new();
    for c in &scene.controllers {
        match c.class.as_str() {
            // The first one: mods merge the radio room, with its own light, into the
            // command room file.
            "InteriorLight" if !light_seen => {
                light_seen = true;
                if let Some(t) = tree_of(c) {
                    light.day = rgba_linear(t.get("DayLightColor")).unwrap_or(light.day);
                    light.night = rgba_linear(t.get("NightLightColor")).unwrap_or(light.night);
                }
                if let Some(node) = scene.node(c.target)
                    && let NodeKind::Light(l) = &node.kind
                    && l.intensity.is_finite()
                {
                    light.intensity = l.intensity.max(0.0);
                }
            }
            "FogParameters" => {
                if let Some(t) = tree_of(c) {
                    let f = |k: &str| t.get(k).and_then(Value::as_f32);
                    if let (Some(near_m), Some(far_m), Some(color)) = (
                        f("NearDistance"),
                        f("FarDistance"),
                        rgba_linear(t.get("Color")),
                    ) && far_m > near_m
                        && fog.is_none()
                    {
                        fog = Some(RoomFog {
                            near_m,
                            far_m,
                            color,
                        });
                    }
                }
            }
            "LightEffect" if flicker.is_empty() => {
                if let Some(t) = tree_of(c) {
                    flicker = flicker_patterns(&t);
                }
            }
            "LookAt" => {
                if let Some(n) = node_of(c.target) {
                    billboard_nodes.push(n);
                }
            }
            "ParticleGenerator" => {
                let is_halo = scene
                    .name(c.target)
                    .is_some_and(|n| n.to_ascii_lowercase().starts_with("halo"));
                if is_halo
                    && let Some(n) = node_of(c.target)
                    && !lamps.iter().any(|(l, _): &(Lamp, _)| l.node == n)
                {
                    let sprites = crate::particle_gen::ParticleGen::of_controller(c)
                        .map(|g| GlowSprite::of_generator(&g))
                        .unwrap_or_default();
                    lamps.push((
                        Lamp {
                            node: n,
                            position: world[n].w_axis.truncate(),
                            glow: Vec::new(),
                        },
                        sprites,
                    ));
                }
            }
            _ => {}
        }
    }
    RoomScan {
        light,
        fog,
        flicker,
        billboard_nodes,
        lamps,
    }
}

/// The lamps' glow textures: the bitmaps' materials in the room or the library.
fn lamp_glows(
    vfs: &Vfs,
    builder: &mut ModelBuilder,
    scene: &Scene,
    dat: &str,
    lamps: Vec<LampSprites>,
) -> Vec<Lamp> {
    lamps
        .into_iter()
        .map(|(mut lamp, sprites)| {
            lamp.glow = sprites
                .into_iter()
                .map(|(mut s, material)| {
                    s.texture =
                        material.and_then(|m| glow_texture(vfs, builder.cache(), scene, dat, m));
                    s
                })
                .collect();
            lamp
        })
        .collect()
}

/// Dials and pendulums (`.sim`), indicator bulbs and gauge glass (`crate::statetex`).
fn scan_sim(
    vfs: &Vfs,
    builder: &mut ModelBuilder,
    boat: &str,
    room: Room,
    scene: &Scene,
    index: &HashMap<ObjectId, usize>,
) -> SimScan {
    let node_of = |id: ObjectId| index.get(&id).copied();
    let mut dials = Vec::new();
    let mut pendulums = Vec::new();
    let mut bulbs: Vec<(usize, crate::statetex::SelfColor)> = Vec::new();
    let mut glass: Vec<(usize, crate::statetex::TextureChange)> = Vec::new();
    if let Some(sim) = optional_scene(vfs, builder.cache(), &room_path(boat, room, "sim")) {
        for c in &sim.controllers {
            let Some(node) = node_of(c.target) else {
                continue;
            };
            match c.class.as_str() {
                "Dial" => {
                    if let Some(d) = tree_of(c).and_then(|t| dial_of(&t, node, scene, c.target)) {
                        dials.push(d);
                    }
                }
                "obj_Pendulum" => {
                    let length_m = scene
                        .node(c.target)
                        .and_then(|n| scene.mesh(n.mesh))
                        .map(|m| {
                            let low = m.positions.iter().map(|p| p[1]).fold(0.0f32, f32::min);
                            -low * frame::UNIT_METRES * 0.5
                        })
                        .unwrap_or(0.2)
                        .max(0.05);
                    pendulums.push(Pendulum { node, length_m });
                }
                crate::statetex::SELF_COLOR_CLASS => {
                    if let Some(b) = crate::statetex::SelfColor::from_controller(c) {
                        bulbs.push((node, b));
                    }
                }
                crate::statetex::TEXTURE_CHANGER_CLASS => {
                    if let Some(g) = crate::statetex::TextureChange::from_controller(c) {
                        glass.push((node, g));
                    }
                }
                _ => {}
            }
        }
    }
    SimScan {
        dials,
        pendulums,
        bulbs,
        glass,
    }
}

/// Eyes, hidden nodes and clickable objects (`.cam`).
fn scan_cam(
    vfs: &Vfs,
    builder: &mut ModelBuilder,
    boat: &str,
    room: Room,
    library: &CameraLibrary,
    index: &HashMap<ObjectId, usize>,
    world: &[Mat4],
) -> CamScan {
    let node_of = |id: ObjectId| index.get(&id).copied();
    let mut eyes = Vec::new();
    let mut hidden = Vec::new();
    let mut focusables = Vec::new();
    if let Some(cam) = optional_scene(vfs, builder.cache(), &room_path(boat, room, "cam")) {
        for c in &cam.controllers {
            let Some(node) = node_of(c.target) else {
                continue;
            };
            let Some(t) = tree_of(c) else { continue };
            match c.class.as_str() {
                "CamUserData" => {
                    if let Some(index) = t.get("Camera").and_then(Value::as_i32) {
                        eyes.push(library.eye(index, node, world[node]));
                    }
                }
                "HideObj" => {
                    let cams = int_list(t.get("CamerasList"));
                    hidden.push((node, cams));
                }
                "Focusable3DObj" => focusables.push(Focusable {
                    node,
                    command: t
                        .get("Command")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .trim()
                        .to_string(),
                    tooltip: t.get("Tooltip").and_then(Value::as_i32).unwrap_or(0),
                    param: t.get("Param").and_then(Value::as_i32).unwrap_or(0),
                    cameras: int_list(t.get("CamerasList")),
                }),
                _ => {}
            }
        }
    }
    CamScan {
        eyes,
        hidden,
        focusables,
    }
}

/// Moves the eyes, lamps, dial bounds and clickables by `-origin`.
fn shift_to_origin(
    origin: Vec3,
    eyes: &mut [Eye],
    lamps: &mut [Lamp],
    dials: &mut [Dial],
    clickables: &mut [Clickable],
) {
    let shift = Mat4::from_translation(-origin);
    for e in eyes {
        e.transform = shift * e.transform;
        e.mount = shift * e.mount;
    }
    for l in lamps {
        l.position -= origin;
    }
    for b in dials.iter_mut().filter_map(|d| d.bounds.as_mut()) {
        b.min -= origin;
        b.max -= origin;
    }
    for c in clickables {
        c.position -= origin;
        if let Some(b) = &mut c.bounds {
            b.min -= origin;
            b.max -= origin;
        }
    }
}

/// `Min`/`Max` of a struct property as degrees; `None` when both are 0 (no limit).
pub(super) fn range_of(t: &PropertyTree, key: &str) -> Option<Vec2> {
    let v = t.get(key)?;
    let f = |k: &str| v.get(k).and_then(Value::as_f32);
    let (lo, hi) = (f("Min")?, f("Max")?);
    (lo != 0.0 || hi != 0.0).then_some(Vec2::new(lo.min(hi), lo.max(hi)))
}

pub(super) fn dial_of(t: &PropertyTree, node: usize, scene: &Scene, id: ObjectId) -> Option<Dial> {
    let kind = t.get("Type").and_then(Value::as_i32)?;
    let pair = |k: &str| {
        t.get(k)
            .and_then(Value::as_vec2)
            .map(|[a, b]| Vec2::new(a, b))
    };
    let motion = match t.get("Display").and_then(Value::as_i32) {
        Some(1) => DialMotion::Slide,
        _ => DialMotion::Rotate,
    };
    let mut display = pair("DispVal")?;
    if motion == DialMotion::Slide {
        display *= frame::UNIT_METRES;
    }
    Some(Dial {
        node,
        name: scene.name(id).unwrap_or("").trim().to_string(),
        kind,
        role: DialRole::from_type(kind),
        motion,
        display,
        real: pair("RealVal")?,
        log_factor: t.get("LogFactor").and_then(Value::as_f32).unwrap_or(0.0),
        command: t
            .get("Command")
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim()
            .to_string(),
        bounds: None,
    })
}

pub(super) fn flicker_patterns(t: &PropertyTree) -> Vec<Vec<(f32, f32)>> {
    let Some(categories) = t.get("Categories").and_then(Value::as_array) else {
        return Vec::new();
    };
    categories
        .iter()
        .filter_map(Value::as_array)
        .map(|keys| {
            keys.iter()
                .filter_map(|k| {
                    Some((
                        k.get("Value").and_then(Value::as_f32)?,
                        k.get("Time").and_then(Value::as_f32)?,
                    ))
                })
                .collect()
        })
        .collect()
}

pub(super) fn int_list(v: Option<&Value>) -> Vec<i32> {
    v.and_then(Value::as_array)
        .map(|items| items.iter().filter_map(Value::as_i32).collect())
        .unwrap_or_default()
}

pub(super) fn tree_of(c: &opensh_formats::scene::Controller) -> Option<PropertyTree> {
    match controllers::decode(c).ok()? {
        controllers::ControllerBody::Tree(t) => Some(t),
        _ => None,
    }
}

/// An `rgba` colour as linear RGB (the bytes read as sRGB).
pub(super) fn rgba_linear(v: Option<&Value>) -> Option<Vec3> {
    let [r, g, b, _] = v?.as_rgba()?.components();
    Some(Vec3::new(
        srgb_u8_to_linear(r),
        srgb_u8_to_linear(g),
        srgb_u8_to_linear(b),
    ))
}

/// A scene file that may be missing or empty (mods): `None` instead of an error.
/// The texture of material `m` of a lamp's glow: the room file's own material, else the
/// material library's (`$mat_int_halo` in all three sets).
pub(super) fn glow_texture(
    vfs: &Vfs,
    cache: &mut AssetCache,
    room: &Scene,
    room_path: &str,
    m: ObjectId,
) -> Option<std::sync::Arc<crate::TextureAsset>> {
    if let Some(t) = room.material(m).and_then(|m| m.texture.as_ref()) {
        return cache
            .textures
            .resolve(vfs, &t.name, room_path, t.embedded.as_deref());
    }
    let lib = cache
        .scene(vfs, crate::particle_gen::MATERIAL_LIBRARY)
        .ok()?;
    let t = lib.material(m)?.texture.as_ref()?;
    cache.textures.resolve(
        vfs,
        &t.name,
        crate::particle_gen::MATERIAL_LIBRARY,
        t.embedded.as_deref(),
    )
}

pub(super) fn optional_scene(
    vfs: &Vfs,
    cache: &mut AssetCache,
    path: &str,
) -> Option<std::sync::Arc<Scene>> {
    if vfs.entry(path).is_none_or(|e| e.size == 0) {
        return None;
    }
    match cache.scene(vfs, path) {
        Ok(s) => Some(s),
        Err(e) => {
            tracing::warn!("{path}: {e}");
            None
        }
    }
}

/// Interior materials: glass and glows with an alpha texture and a blend field of 5 or 9
/// blend (`interior.md`, "Materials"); billboard glows and untextured lamp glass glow.
pub(super) fn mark_materials(model: &mut Model, billboards: &[usize]) {
    let glow: Vec<usize> = billboards
        .iter()
        .filter_map(|&p| model.parts.get(p))
        .flat_map(|p| p.mesh.submeshes.iter().map(|s| s.material))
        .collect();
    for (i, m) in model.materials.iter_mut().enumerate() {
        let blend = (m.texture_flags >> 8) & 0xF;
        let has_alpha = m.texture_flags & 1 != 0;
        if m.base_texture.is_some() && has_alpha && matches!(blend, 5 | 9) {
            m.alpha = AlphaMode::Blend;
        }
        if glow.contains(&i) {
            m.emissive = Vec3::splat(GLOW_EMISSIVE);
        } else if m.base_texture.is_none() && m.name.to_ascii_lowercase().contains("lamp") {
            m.emissive = Vec3::splat(LAMP_GLASS_EMISSIVE);
        }
    }
}

/// The switched parts of the room: per part of a bulb's node a variant of each of its
/// materials per colour (glowing in it, untinted by the room light), per part of a glass
/// node an intact and a cracked one (the base texture moved by the controller's offset).
/// Variants are shared between parts of the same material and look.
pub(super) fn material_switches(
    model: &mut Model,
    bulbs: &[(usize, crate::statetex::SelfColor)],
    glass: &[(usize, crate::statetex::TextureChange)],
) -> Vec<MaterialSwitch> {
    let mut made: Vec<(usize, [u32; 3], [u32; 2], usize)> = Vec::new();
    // A bulb's colour (black: off), or `None` (glass).
    let mut variant = |model: &mut Model, base: usize, glow: Option<Vec3>, offset: Vec2| -> usize {
        let key = (
            glow.unwrap_or(Vec3::NEG_ONE).to_array().map(f32::to_bits),
            offset.to_array().map(f32::to_bits),
        );
        if let Some(&(_, _, _, i)) = made
            .iter()
            .find(|(b, g, o, _)| *b == base && (*g, *o) == key)
        {
            return i;
        }
        let mut m = model.materials[base].clone();
        if let Some(glow) = glow {
            m.emissive = glow;
            m.emissive_untinted = true;
        }
        m.uv_offset = offset;
        model.materials.push(m);
        let i = model.materials.len() - 1;
        made.push((base, key.0, key.1, i));
        i
    };
    let materials_of = |model: &Model, part: usize| -> Vec<usize> {
        let mut v: Vec<usize> = model.parts[part]
            .mesh
            .submeshes
            .iter()
            .map(|s| s.material)
            .filter(|&m| m < model.materials.len())
            .collect();
        v.sort_unstable();
        v.dedup();
        v
    };
    let parts_of = |model: &Model, node: usize| -> Vec<usize> {
        (0..model.parts.len())
            .filter(|&p| model.parts[p].node == node)
            .collect()
    };
    let mut switches = Vec::new();
    for (node, bulb) in bulbs {
        for part in parts_of(model, *node) {
            let bases = materials_of(model, part);
            let states = bulb
                .colors
                .iter()
                .map(|c| {
                    let glow = c.glow() * BULB_GLOW;
                    bases
                        .iter()
                        .map(|&b| (b, variant(model, b, Some(glow), Vec2::ZERO)))
                        .collect()
                })
                .collect();
            switches.push(MaterialSwitch {
                part,
                drive: SwitchDrive::Lamp(bulb.variable),
                states,
            });
        }
    }
    for (node, change) in glass {
        for part in parts_of(model, *node) {
            let bases = materials_of(model, part);
            let intact = bases.iter().map(|&b| (b, b)).collect();
            let cracked = bases
                .iter()
                .map(|&b| (b, variant(model, b, None, change.offset)))
                .collect();
            switches.push(MaterialSwitch {
                part,
                drive: SwitchDrive::Glass,
                states: vec![intact, cracked],
            });
        }
    }
    switches
}

/// Emissive strength of light glows (relative to the room light; our choice).
const GLOW_EMISSIVE: f32 = 2.0;
/// Emissive strength of lamp glass (our choice).
const LAMP_GLASS_EMISSIVE: f32 = 6.0;

/// Helper meshes of the mods' rooms that are not drawn: mouse pick volumes
/// (`Dummy_Pick_*`) and proxies (`Proxy_*`), untextured pure green in the data.
pub(super) fn is_helper(name: &str) -> bool {
    let n = name.trim().to_ascii_lowercase();
    n.contains("pick") || n.starts_with("proxy") || n.starts_with("dummy") || n.starts_with("dmy")
}

/// Moves every root, part and mount point by `-origin`.
pub(super) fn rebase(model: &mut Model, origin: Vec3) {
    let shift = Mat4::from_translation(-origin);
    for n in model.nodes.iter_mut().filter(|n| n.parent.is_none()) {
        n.local = shift * n.local;
    }
    for p in &mut model.parts {
        p.transform = shift * p.transform;
    }
    for m in &mut model.mount_points {
        m.transform = shift * m.transform;
    }
}
