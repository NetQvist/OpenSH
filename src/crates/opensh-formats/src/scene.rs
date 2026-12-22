//! Scene records of the shared container (`notes/formats/dat/README.md`): meshes, materials,
//! embedded textures, texture maps, nodes, names, controllers and instances.
//!
//! This is the raw, file-level model: values are kept as stored (ids, Euler angles in the
//! file's convention, the left-handed frame with 1 unit = 10 m). Interpreting them —
//! transforms, normals, texture lookup, assembling units from several files — belongs to
//! higher layers.
//!
//! Parse policy: every known record must parse exactly (a malformed known record fails the
//! whole file); unknown record types and structural oddities are skipped and reported in
//! [`Scene::warnings`]. The id → offset index (type 1001) is not used: mod-edited files have
//! stale indexes.

mod lookup;
mod records;
mod size;

use std::collections::HashMap;

use crate::FormatError;
use crate::container::{Container, ObjectId, Record, kind};
use crate::reader::{Reader, u16x3s, vec3s};

use records::*;

/// A parsed scene file.
#[derive(Debug, Clone, Default)]
pub struct Scene {
    /// Signature subtype (container variant).
    pub variant: u32,
    /// Meshes (type 1).
    pub meshes: Vec<Mesh>,
    /// Materials (type 2), with their embedded textures (type 3).
    pub materials: Vec<Material>,
    /// Extra texture maps of materials (type 13).
    pub texture_maps: Vec<TextureMap>,
    /// Scene-graph nodes (type 4), in file order.
    pub nodes: Vec<Node>,
    /// Instances of nodes defined in other files (type 11).
    pub instances: Vec<Instance>,
    /// Controllers (type 10) with their data records (type 6).
    pub controllers: Vec<Controller>,
    /// Names of objects (type 8).
    pub names: HashMap<ObjectId, String>,
    /// Saved viewer camera of the authoring tool (type 102): position, yaw, pitch, roll.
    pub camera: Option<[f32; 6]>,
    /// Records skipped or oddities found while parsing.
    pub warnings: Vec<SceneWarning>,
    lookup: HashMap<ObjectId, ObjectRef>,
}

/// Something the parser skipped or could not attach.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SceneWarning {
    /// File offset of the record concerned.
    pub offset: usize,
    /// What happened.
    pub message: String,
}

/// Where an object id is defined within a [`Scene`].
///
/// Only meshes, materials, nodes and instances have file-unique ids. Texture-map ids name
/// the map definition, which is repeated under every material that uses it, and copied
/// controller blocks keep their ids (stock: 13 and 2 files), so those are reached through
/// their material ([`Scene::texture_maps_of`]) or target ([`Scene::controllers_of`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ObjectRef {
    /// Index into [`Scene::meshes`].
    Mesh(usize),
    /// Index into [`Scene::materials`].
    Material(usize),
    /// Index into [`Scene::nodes`].
    Node(usize),
    /// Index into [`Scene::instances`].
    Instance(usize),
}

/// The record a following type-3 embedded texture belongs to.
#[derive(Debug, Clone, Copy)]
enum TextureOwner {
    Material(usize),
    TextureMap(usize),
}

/// A triangle mesh (type 1) in its node's local frame.
#[derive(Debug, Clone, PartialEq)]
pub struct Mesh {
    /// Mesh id.
    pub id: ObjectId,
    /// Byte 8, meaning unknown (0 on shadow meshes, 6 on reflection meshes).
    pub unknown8: u8,
    /// Vertex positions.
    pub positions: Vec<[f32; 3]>,
    /// Triangles.
    pub faces: Vec<Face>,
    /// UV coordinates, indexed by [`Face::uvs`] and [`UvChannel::faces`]; (0,0) = top-left.
    pub uvs: Vec<[f32; 2]>,
    /// Additional UV channels (`TMAP` section).
    pub uv_channels: Vec<UvChannel>,
    /// Per-vertex normals (`NORM` section; mod files only — stock meshes have none).
    pub normals: Option<Vec<[f32; 3]>>,
}

/// A triangle. Outward normal: `(v2 − v0) × (v1 − v0)`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Face {
    /// Indices into [`Mesh::positions`].
    pub positions: [u16; 3],
    /// Indices into [`Mesh::uvs`] (UV channel 1).
    pub uvs: [u16; 3],
    /// Index into the owning node's material list.
    pub material: u8,
}

/// An additional UV channel: per-face UV indices into [`Mesh::uvs`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UvChannel {
    /// Channel number (2, 3 or 4 seen; matches [`TextureMap::channel`]).
    pub channel: u8,
    /// One entry per face.
    pub faces: Vec<[u16; 3]>,
}

/// A texture file referenced by a material or texture map.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TextureRef {
    /// File name (`.tga`), a bare name to resolve case-insensitively (`notes/formats/dat/README.md`, "External
    /// texture lookup").
    pub name: String,
    /// Stored file size (equals the embedded size in stock; stale in mod files).
    pub file_size: u32,
    /// Checksum-like value, same for the same file name (Likely).
    pub hash: u32,
    /// The complete embedded TGA file, if the next record embedded it (type 3).
    pub embedded: Option<Vec<u8>>,
}

/// A material (type 2). Colour semantics are Likely (`notes/formats/dat/README.md`).
#[derive(Debug, Clone, PartialEq)]
pub struct Material {
    /// Material id.
    pub id: ObjectId,
    /// Opacity, 255 = opaque.
    pub opacity: u8,
    /// Diffuse colour R, G, B (colour of untextured faces).
    pub diffuse: [u8; 3],
    /// Byte 12, unknown flag.
    pub unknown12: u8,
    /// Specular colour.
    pub specular: [u8; 3],
    /// Specular level.
    pub specular_level: u8,
    /// Glossiness.
    pub glossiness: u8,
    /// Byte 18, unknown (0 or 255).
    pub unknown18: u8,
    /// Texture flag bits (see the accessors).
    pub texture_flags: u32,
    /// The base texture, if any.
    pub texture: Option<TextureRef>,
}

impl Material {
    /// Bit 0: drawn blended, by the texture's alpha (*reference*).
    pub fn blended(&self) -> bool {
        self.texture_flags & 1 != 0
    }

    /// Bit 1: both sides of the faces are drawn (*reference*).
    pub fn two_sided(&self) -> bool {
        self.texture_flags & 0x2 != 0
    }

    /// Bit 6: the pixels in the colour of the picture's first stored pixel are cut away, the
    /// alpha is tested (*reference*).
    pub fn colour_keyed(&self) -> bool {
        self.texture_flags & 0x40 != 0
    }

    /// Whether the surface has holes: colour keyed, or a two-sided one that is blended (by
    /// its flag or its opacity), whose alpha is no gloss mask: panes, nets, propeller discs
    /// (*ours*: cut out by the alpha, not blended). Any other surface is solid whatever its
    /// texture's alpha holds.
    pub fn alpha_cutout(&self) -> bool {
        self.colour_keyed()
            || (self.two_sided()
                && (self.blended() || self.opacity < 255)
                && !self.alpha_is_gloss())
    }

    /// Bit 15: the texture alpha is a gloss/specular mask, not transparency (Likely).
    pub fn alpha_is_gloss(&self) -> bool {
        self.texture_flags & 0x8000 != 0
    }

    /// Bit 5: clamp UVs instead of repeating (Likely).
    pub fn uv_clamp(&self) -> bool {
        self.texture_flags & 0x20 != 0
    }

    /// Bits 8–11: blend mode field (2 = opaque; others Unknown).
    pub fn blend_field(&self) -> u8 {
        ((self.texture_flags >> 8) & 0xF) as u8
    }
}

/// An extra texture map of a material (type 13): light map, specular or bump map.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TextureMap {
    /// Own id.
    pub id: ObjectId,
    /// The material it belongs to.
    pub material: ObjectId,
    /// Map kind: `selfillu`, `specular`, `bump`, …
    pub kind: String,
    /// UV channel to sample with (matches [`UvChannel::channel`]).
    pub channel: u32,
    /// Texture flag bits (as in [`Material::texture_flags`]).
    pub texture_flags: u32,
    /// The texture.
    pub texture: TextureRef,
}

/// A scene-graph node (type 4). Transform: `p_parent = R · p_local + translation` with
/// `R = Rz(−rz) · Ry(−ry) · Rx(−rx)` (`notes/formats/dat/rendering.md`, "Node transform").
#[derive(Debug, Clone, PartialEq)]
pub struct Node {
    /// Node id.
    pub id: ObjectId,
    /// Record subtype: 100 plain, 2 light, 3 room box.
    pub sub: u32,
    /// Parent node, [`ObjectId::NONE`] for roots.
    pub parent: ObjectId,
    /// Mesh drawn by this node, if any.
    pub mesh: ObjectId,
    /// Byte 24, unknown special-object flags.
    pub flags: u8,
    /// Byte 25: drawn initially (false for shadow volumes, reflection proxies and runtime
    /// alternatives).
    pub visible: bool,
    /// Translation relative to the parent.
    pub translation: [f32; 3],
    /// Euler angles (rx, ry, rz) in radians.
    pub rotation: [f32; 3],
    /// Material list, indexed by [`Face::material`].
    pub materials: Vec<ObjectId>,
    /// Per-vertex colours (empty or one per mesh vertex; byte order Unknown).
    pub vertex_colors: Vec<u32>,
    /// Subtype-specific data.
    pub kind: NodeKind,
}

/// Subtype-specific part of a node.
#[derive(Debug, Clone, PartialEq)]
pub enum NodeKind {
    /// Subtype 100: plain node.
    Plain,
    /// Subtype 2: light (Likely).
    Light(Light),
    /// Subtype 3: room/area box (Likely).
    Room {
        /// Minimum corner.
        min: [f32; 3],
        /// Maximum corner.
        max: [f32; 3],
    },
    /// Any other subtype or tail layout, kept raw.
    Other {
        /// Bytes after the vertex colours.
        tail: Vec<u8>,
    },
}

/// A light node's parameters (Likely).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Light {
    /// 0 ambient, 1 directional, 2 point.
    pub kind: u32,
    /// Colour bytes as stored (order Unknown).
    pub color: [u8; 4],
    /// Intensity.
    pub intensity: f32,
    /// Range (point lights only).
    pub range: Option<f32>,
}

/// A placement of a node defined in another file (type 11).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Instance {
    /// Own id.
    pub id: ObjectId,
    /// Parent node in this file.
    pub parent: ObjectId,
    /// The instanced node (defined in another file).
    pub target: ObjectId,
    /// Translation relative to the parent.
    pub translation: [f32; 3],
    /// Euler angles (rx, ry, rz) in radians, node convention.
    pub rotation: [f32; 3],
}

/// A controller (type 10) with its data records (type 6).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Controller {
    /// Controller id.
    pub id: ObjectId,
    /// Record subtype: `0xFFFFFFFF` named behaviour controller, 1/2/4/5 animation tracks,
    /// 1000/1001/0 rare.
    pub sub: u32,
    /// Target object (node, material, mesh, controller) or none. May be in another file.
    pub target: ObjectId,
    /// Byte 16 (always 0 in stock).
    pub unknown16: u8,
    /// Class name (empty for animation tracks).
    pub class: String,
    /// Data records, in file order.
    pub data: Vec<ControllerData>,
}

/// One controller data record (type 6). The body is class-specific (`notes/formats/controllers/README.md`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ControllerData {
    /// Record subtype (0 or `0xFFFFFFFF`).
    pub sub: u32,
    /// Bytes after the owner id and the 8 reserved bytes.
    pub body: Vec<u8>,
}

impl Scene {
    /// Parses a container file as a scene.
    pub fn parse(data: &[u8]) -> Result<Scene, FormatError> {
        let container = Container::parse(data)?;
        let mut scene = Scene {
            variant: container.variant,
            ..Scene::default()
        };
        // Material or texture map that a following type-3 record embeds into.
        let mut texture_owner: Option<TextureOwner> = None;

        for rec in &container.records {
            scene.parse_record(rec, &mut texture_owner).map_err(|e| {
                FormatError::invalid(
                    rec.offset,
                    format!("record type {} sub {}: {e}", rec.kind, rec.sub),
                )
            })?;
        }
        Ok(scene)
    }

    /// Reads only the names of a container file (a scene with [`Scene::names`] filled and
    /// nothing else): for looking up the node names of a model file without its geometry.
    pub fn parse_names(data: &[u8]) -> Result<Scene, FormatError> {
        let container = Container::parse(data)?;
        let mut scene = Scene {
            variant: container.variant,
            ..Scene::default()
        };
        for rec in container.records.iter().filter(|r| r.kind == kind::NAME) {
            let mut r = Reader::new(rec.payload, rec.payload_offset());
            let id = ObjectId(r.u64()?);
            scene.names.insert(id, r.last_string());
        }
        Ok(scene)
    }

    /// Parses one record into the scene.
    fn parse_record(
        &mut self,
        rec: &Record<'_>,
        texture_owner: &mut Option<TextureOwner>,
    ) -> Result<(), FormatError> {
        let scene = self;
        {
            let mut r = Reader::new(rec.payload, rec.payload_offset());
            let defined = match rec.kind {
                kind::MESH => {
                    scene.meshes.push(parse_mesh(&mut r)?);
                    Some(ObjectRef::Mesh(scene.meshes.len() - 1))
                }
                kind::MATERIAL => {
                    scene.materials.push(parse_material(&mut r)?);
                    let i = scene.materials.len() - 1;
                    *texture_owner = Some(TextureOwner::Material(i));
                    Some(ObjectRef::Material(i))
                }
                kind::TEXTURE_MAP => {
                    scene.texture_maps.push(parse_texture_map(&mut r)?);
                    *texture_owner = Some(TextureOwner::TextureMap(scene.texture_maps.len() - 1));
                    None
                }
                kind::TEXTURE => {
                    scene.attach_texture(texture_owner.take(), rec);
                    r.rest();
                    None
                }
                kind::NODE => {
                    scene.nodes.push(parse_node(&mut r, rec.sub)?);
                    Some(ObjectRef::Node(scene.nodes.len() - 1))
                }
                kind::NAME => {
                    let id = ObjectId(r.u64()?);
                    let name = r.last_string();
                    scene.names.insert(id, name);
                    None
                }
                kind::CONTROLLER => {
                    scene.controllers.push(parse_controller(&mut r, rec.sub)?);
                    None
                }
                kind::CONTROLLER_DATA => {
                    let owner = ObjectId(r.u64()?);
                    r.bytes(8)?;
                    let body = r.rest().to_vec();
                    // The owner is the latest controller header with this id (ids of copied
                    // controller blocks repeat; the data follows its header).
                    match scene.controllers.iter_mut().rev().find(|c| c.id == owner) {
                        Some(c) => c.data.push(ControllerData { sub: rec.sub, body }),
                        None => scene.warn(
                            rec.offset,
                            format!("controller data for unknown controller {owner}"),
                        ),
                    }
                    None
                }
                kind::INSTANCE => {
                    scene.instances.push(Instance {
                        id: ObjectId(r.u64()?),
                        parent: ObjectId(r.u64()?),
                        target: ObjectId(r.u64()?),
                        translation: r.vec3()?,
                        rotation: r.vec3()?,
                    });
                    Some(ObjectRef::Instance(scene.instances.len() - 1))
                }
                kind::CAMERA => {
                    let mut c = [0f32; 6];
                    for v in &mut c {
                        *v = r.f32()?;
                    }
                    scene.camera = Some(c);
                    None
                }
                kind::MARKER
                | kind::FLAG
                | kind::HEADER
                | kind::INDEX
                | kind::INDEX_END
                | kind::MOD_TRAILER => {
                    r.rest();
                    None
                }
                other => {
                    scene.warn(
                        rec.offset,
                        format!("skipped unknown record type {other} (sub {})", rec.sub),
                    );
                    r.rest();
                    None
                }
            };
            if !r.is_empty() {
                return Err(FormatError::invalid(
                    r.offset(),
                    format!(
                        "record type {} has {} unparsed bytes at its end",
                        rec.kind,
                        r.remaining()
                    ),
                ));
            }
            if let Some(at) = defined {
                let id = scene.id_of(at);
                if let Some(previous) = scene.lookup.insert(id, at) {
                    scene.warn(
                        rec.offset,
                        format!("object id {id} defined twice ({previous:?}, then {at:?})"),
                    );
                }
            }
        }
        Ok(())
    }

    fn attach_texture(&mut self, owner: Option<TextureOwner>, rec: &Record<'_>) {
        let slot = match owner {
            Some(TextureOwner::Material(i)) => self.materials[i].texture.as_mut(),
            Some(TextureOwner::TextureMap(i)) => Some(&mut self.texture_maps[i].texture),
            None => None,
        };
        match slot {
            Some(t) if t.embedded.is_none() => t.embedded = Some(rec.payload.to_vec()),
            _ => self.warn(
                rec.offset,
                "embedded texture without a preceding textured material".to_string(),
            ),
        }
    }

    fn warn(&mut self, offset: usize, message: String) {
        self.warnings.push(SceneWarning { offset, message });
    }
}

/// Names and bytes of the textures embedded in a container file (type-3 records following a
/// textured material or texture map), without building a [`Scene`]. Used to index the
/// global "embedded under the same name" texture lookup (`notes/formats/dat/README.md`) cheaply.
pub fn embedded_textures(data: &[u8]) -> Result<Vec<(String, &[u8])>, FormatError> {
    let container = Container::parse(data)?;
    let mut out = Vec::new();
    let mut pending: Option<String> = None;
    for rec in &container.records {
        let mut r = Reader::new(rec.payload, rec.payload_offset());
        match rec.kind {
            kind::MATERIAL => pending = parse_material(&mut r)?.texture.map(|t| t.name),
            kind::TEXTURE_MAP => pending = Some(parse_texture_map(&mut r)?.texture.name),
            kind::TEXTURE => {
                if let Some(name) = pending.take()
                    && !rec.payload.is_empty()
                {
                    out.push((name, rec.payload));
                }
            }
            _ => {}
        }
    }
    Ok(out)
}

#[cfg(test)]
pub(crate) mod tests;
