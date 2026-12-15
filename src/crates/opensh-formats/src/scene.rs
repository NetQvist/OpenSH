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

use std::collections::HashMap;

use crate::FormatError;
use crate::container::{Container, ObjectId, Record, kind};
use crate::reader::{Reader, u16x3s, vec3s};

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
    /// Bit 0: the texture has an alpha channel (Likely).
    pub fn has_alpha(&self) -> bool {
        self.texture_flags & 1 != 0
    }

    /// Bit 1 set and bit 15 clear: the texture alpha is a cut-out mask (Likely).
    pub fn alpha_cutout(&self) -> bool {
        self.texture_flags & 0x2 != 0 && !self.alpha_is_gloss()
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
    /// About the heap bytes the parsed scene holds (its vectors, strings and maps; not the
    /// allocator's overhead): what a cache of parsed scenes charges for it.
    pub fn heap_bytes(&self) -> usize {
        use std::mem::size_of;
        fn vec<T>(v: &[T]) -> usize {
            std::mem::size_of_val(v)
        }
        let texture = |t: &TextureRef| t.name.len() + t.embedded.as_ref().map_or(0, Vec::len);
        let meshes: usize = self
            .meshes
            .iter()
            .map(|m| {
                size_of::<Mesh>()
                    + vec(&m.positions)
                    + vec(&m.faces)
                    + vec(&m.uvs)
                    + m.uv_channels
                        .iter()
                        .map(|c| size_of::<UvChannel>() + vec(&c.faces))
                        .sum::<usize>()
                    + m.normals.as_ref().map_or(0, |n| vec(n))
            })
            .sum();
        let materials: usize = self
            .materials
            .iter()
            .map(|m| size_of::<Material>() + m.texture.as_ref().map_or(0, texture))
            .sum();
        let maps: usize = self
            .texture_maps
            .iter()
            .map(|t| size_of::<TextureMap>() + t.kind.len() + texture(&t.texture))
            .sum();
        let nodes: usize = self
            .nodes
            .iter()
            .map(|n| {
                size_of::<Node>()
                    + vec(&n.materials)
                    + vec(&n.vertex_colors)
                    + match &n.kind {
                        NodeKind::Other { tail } => tail.len(),
                        _ => 0,
                    }
            })
            .sum();
        let controllers: usize = self
            .controllers
            .iter()
            .map(|c| {
                size_of::<Controller>()
                    + c.class.len()
                    + c.data
                        .iter()
                        .map(|d| size_of::<ControllerData>() + d.body.len())
                        .sum::<usize>()
            })
            .sum();
        let names: usize = self
            .names
            .values()
            .map(|n| size_of::<(ObjectId, String)>() + n.len())
            .sum();
        let lookup = self.lookup.len() * size_of::<(ObjectId, ObjectRef)>();
        size_of::<Scene>()
            + meshes
            + materials
            + maps
            + nodes
            + vec(&self.instances)
            + controllers
            + names
            + lookup
            + self.warnings.iter().map(|w| w.message.len()).sum::<usize>()
    }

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

    /// Where `id` is defined in this file.
    pub fn find(&self, id: ObjectId) -> Option<ObjectRef> {
        self.lookup.get(&id).copied()
    }

    /// Name of `id` (type 8), if any.
    pub fn name(&self, id: ObjectId) -> Option<&str> {
        self.names.get(&id).map(String::as_str)
    }

    /// The node with this id.
    pub fn node(&self, id: ObjectId) -> Option<&Node> {
        match self.find(id)? {
            ObjectRef::Node(i) => Some(&self.nodes[i]),
            _ => None,
        }
    }

    /// The mesh with this id.
    pub fn mesh(&self, id: ObjectId) -> Option<&Mesh> {
        match self.find(id)? {
            ObjectRef::Mesh(i) => Some(&self.meshes[i]),
            _ => None,
        }
    }

    /// The material with this id.
    pub fn material(&self, id: ObjectId) -> Option<&Material> {
        match self.find(id)? {
            ObjectRef::Material(i) => Some(&self.materials[i]),
            _ => None,
        }
    }

    /// Extra texture maps (light, specular, bump) of a material, in file order.
    pub fn texture_maps_of(&self, material: ObjectId) -> impl Iterator<Item = &TextureMap> {
        self.texture_maps
            .iter()
            .filter(move |t| t.material == material)
    }

    /// Controllers whose target is `id`, in file order.
    pub fn controllers_of(&self, id: ObjectId) -> impl Iterator<Item = &Controller> {
        self.controllers.iter().filter(move |c| c.target == id)
    }

    /// The first node with this name (case-insensitive).
    pub fn node_by_name(&self, name: &str) -> Option<&Node> {
        self.nodes.iter().find(|n| {
            self.name(n.id)
                .is_some_and(|s| s.eq_ignore_ascii_case(name))
        })
    }

    /// Nodes without a parent in this file, in file order.
    pub fn roots(&self) -> impl Iterator<Item = &Node> {
        self.nodes
            .iter()
            .filter(|n| n.parent.is_none() || self.node(n.parent).is_none())
    }

    /// Direct child nodes of `id`, in file order.
    pub fn children(&self, id: ObjectId) -> impl Iterator<Item = &Node> {
        self.nodes.iter().filter(move |n| n.parent == id)
    }

    fn id_of(&self, at: ObjectRef) -> ObjectId {
        match at {
            ObjectRef::Mesh(i) => self.meshes[i].id,
            ObjectRef::Material(i) => self.materials[i].id,
            ObjectRef::Node(i) => self.nodes[i].id,
            ObjectRef::Instance(i) => self.instances[i].id,
        }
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

fn parse_mesh(r: &mut Reader<'_>) -> Result<Mesh, FormatError> {
    let id = ObjectId(r.u64()?);
    let unknown8 = r.u8()?;
    let nv = r.u32()? as usize;
    let positions = vec3s(r.array(nv, 12)?);
    let nf = r.u32()? as usize;
    let faces = r
        .array(nf, 13)?
        .chunks_exact(13)
        .map(|c| {
            let u = |i: usize| u16::from_le_bytes([c[i], c[i + 1]]);
            Face {
                positions: [u(0), u(2), u(4)],
                uvs: [u(6), u(8), u(10)],
                material: c[12],
            }
        })
        .collect();
    let nt = r.u32()? as usize;
    let uvs = r
        .array(nt, 8)?
        .chunks_exact(8)
        .map(|c| {
            [
                f32::from_le_bytes([c[0], c[1], c[2], c[3]]),
                f32::from_le_bytes([c[4], c[5], c[6], c[7]]),
            ]
        })
        .collect();
    let mut uv_channels = Vec::new();
    let mut normals = None;
    while !r.is_empty() {
        let at = r.offset();
        match r.bytes(4)? {
            b"TMAP" => {
                let count = r.u8()?;
                for _ in 0..count {
                    let channel = r.u8()?;
                    uv_channels.push(UvChannel {
                        channel,
                        faces: u16x3s(r.array(nf, 6)?),
                    });
                }
            }
            b"NORM" => normals = Some(vec3s(r.array(nv, 12)?)),
            tag => {
                return Err(FormatError::invalid(
                    at,
                    format!("unknown mesh section {:?}", String::from_utf8_lossy(tag)),
                ));
            }
        }
    }
    Ok(Mesh {
        id,
        unknown8,
        positions,
        faces,
        uvs,
        uv_channels,
        normals,
    })
}

fn parse_material(r: &mut Reader<'_>) -> Result<Material, FormatError> {
    let id = ObjectId(r.u64()?);
    let opacity = r.u8()?;
    let d = r.bytes(3)?;
    let unknown12 = r.u8()?;
    let s = r.bytes(3)?;
    let specular_level = r.u8()?;
    let glossiness = r.u8()?;
    let unknown18 = r.u8()?;
    let _zero19 = r.u8()?;
    let texture_flags = r.u32()?;
    let file_size = r.u32()?;
    let texture = if r.is_empty() {
        None
    } else {
        Some(parse_texture_tail(r, file_size)?)
    };
    Ok(Material {
        id,
        opacity,
        diffuse: [d[0], d[1], d[2]],
        unknown12,
        specular: [s[0], s[1], s[2]],
        specular_level,
        glossiness,
        unknown18,
        texture_flags,
        texture,
    })
}

/// Hash, a zero word and the file name, after the file size.
fn parse_texture_tail(r: &mut Reader<'_>, file_size: u32) -> Result<TextureRef, FormatError> {
    let hash = r.u32()?;
    let _zero = r.u32()?;
    let name = r.last_string();
    Ok(TextureRef {
        name,
        file_size,
        hash,
        embedded: None,
    })
}

fn parse_texture_map(r: &mut Reader<'_>) -> Result<TextureMap, FormatError> {
    let id = ObjectId(r.u64()?);
    let material = ObjectId(r.u64()?);
    let k = r.bytes(8)?;
    let kind = crate::text::decode_cp1252(&k[..k.iter().position(|&b| b == 0).unwrap_or(8)]);
    let channel = r.u32()?;
    let texture_flags = r.u32()?;
    let file_size = r.u32()?;
    let texture = parse_texture_tail(r, file_size)?;
    Ok(TextureMap {
        id,
        material,
        kind,
        channel,
        texture_flags,
        texture,
    })
}

fn parse_node(r: &mut Reader<'_>, sub: u32) -> Result<Node, FormatError> {
    let id = ObjectId(r.u64()?);
    let parent = ObjectId(r.u64()?);
    let mesh = ObjectId(r.u64()?);
    let flags = r.u8()?;
    let visible = r.u8()? != 0;
    let translation = r.vec3()?;
    let rotation = r.vec3()?;
    let count = r.u32()? as usize;
    let ids = r.array(count.max(1), 8)?;
    let materials = ids
        .chunks_exact(8)
        .take(count)
        .map(|c| {
            let mut a = [0u8; 8];
            a.copy_from_slice(c);
            ObjectId(u64::from_le_bytes(a))
        })
        .collect();
    let k = r.u32()? as usize;
    let vertex_colors = r
        .array(k, 4)?
        .chunks_exact(4)
        .map(|c| u32::from_le_bytes([c[0], c[1], c[2], c[3]]))
        .collect();
    let tail = r.rest();
    let kind = parse_node_tail(sub, tail);
    Ok(Node {
        id,
        sub,
        parent,
        mesh,
        flags,
        visible,
        translation,
        rotation,
        materials,
        vertex_colors,
        kind,
    })
}

/// Interprets the subtype tail; anything that does not fit exactly is kept raw.
fn parse_node_tail(sub: u32, tail: &[u8]) -> NodeKind {
    let mut r = Reader::new(tail, 0);
    let parsed = match sub {
        100 if tail.is_empty() => Some(NodeKind::Plain),
        2 => (|| {
            let kind = r.u32().ok()?;
            let c = r.bytes(4).ok()?;
            let intensity = r.f32().ok()?;
            let range = if kind == 2 { Some(r.f32().ok()?) } else { None };
            Some(NodeKind::Light(Light {
                kind,
                color: [c[0], c[1], c[2], c[3]],
                intensity,
                range,
            }))
        })(),
        3 => (|| {
            r.u8().ok()?;
            let min = r.vec3().ok()?;
            let max = r.vec3().ok()?;
            r.u32().ok()?;
            Some(NodeKind::Room { min, max })
        })(),
        _ => None,
    };
    match parsed {
        Some(k) if r.is_empty() => k,
        _ => NodeKind::Other {
            tail: tail.to_vec(),
        },
    }
}

fn parse_controller(r: &mut Reader<'_>, sub: u32) -> Result<Controller, FormatError> {
    Ok(Controller {
        id: ObjectId(r.u64()?),
        sub,
        target: ObjectId(r.u64()?),
        unknown16: r.u8()?,
        // Animation-track controllers (subtypes 0/4/5) end here: no name, no NUL.
        class: r.last_string(),
        data: Vec::new(),
    })
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::container::SIGNATURE;
    use crate::container::tests::push;

    pub(crate) fn le32(v: u32) -> [u8; 4] {
        v.to_le_bytes()
    }

    pub(crate) fn id(v: u64) -> [u8; 8] {
        v.to_le_bytes()
    }

    pub(crate) fn f(v: f32) -> [u8; 4] {
        v.to_le_bytes()
    }

    /// A one-triangle mesh with a TMAP channel 2.
    pub(crate) fn mesh_payload() -> Vec<u8> {
        let mut p = Vec::new();
        p.extend_from_slice(&id(0x10));
        p.push(4);
        p.extend_from_slice(&le32(3));
        for v in [[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]] {
            for c in v {
                p.extend_from_slice(&f(c));
            }
        }
        p.extend_from_slice(&le32(1));
        for i in [0u16, 1, 2, 0, 1, 2] {
            p.extend_from_slice(&i.to_le_bytes());
        }
        p.push(0);
        p.extend_from_slice(&le32(3));
        for uv in [[0.0, 0.0], [1.0, 0.0], [0.0, 1.0]] {
            for c in uv {
                p.extend_from_slice(&f(c));
            }
        }
        p.extend_from_slice(b"TMAP");
        p.push(1);
        p.push(2);
        for i in [2u16, 1, 0] {
            p.extend_from_slice(&i.to_le_bytes());
        }
        p
    }

    pub(crate) fn material_payload(name: &str) -> Vec<u8> {
        let mut p = Vec::new();
        p.extend_from_slice(&id(0x20));
        p.extend_from_slice(&[255, 95, 95, 95, 0, 0xE5, 0xE5, 0xE5, 38, 25, 0, 0]);
        p.extend_from_slice(&le32(0x8002));
        p.extend_from_slice(&le32(4));
        p.extend_from_slice(&le32(0xABCD));
        p.extend_from_slice(&le32(0));
        p.extend_from_slice(name.as_bytes());
        p.push(0);
        p
    }

    pub(crate) fn node_payload(node: u64, parent: u64, mesh: u64, materials: &[u64]) -> Vec<u8> {
        let mut p = Vec::new();
        p.extend_from_slice(&id(node));
        p.extend_from_slice(&id(parent));
        p.extend_from_slice(&id(mesh));
        p.extend_from_slice(&[0, 1]);
        for c in [1.0, 2.0, 3.0, 0.0, 0.5, 0.0] {
            p.extend_from_slice(&f(c));
        }
        p.extend_from_slice(&le32(materials.len() as u32));
        if materials.is_empty() {
            p.extend_from_slice(&id(0));
        }
        for m in materials {
            p.extend_from_slice(&id(*m));
        }
        p.extend_from_slice(&le32(0));
        p
    }

    pub(crate) fn name_payload(obj: u64, name: &str) -> Vec<u8> {
        let mut p = id(obj).to_vec();
        p.extend_from_slice(name.as_bytes());
        p.push(0);
        p
    }

    #[test]
    fn parses_synthetic_scene() {
        let mut file = Vec::new();
        push(&mut file, SIGNATURE, 2, &[]);
        push(&mut file, kind::MARKER, 0, &[]);
        push(&mut file, kind::MESH, 101, &mesh_payload());
        push(&mut file, kind::MATERIAL, 0, &material_payload("hull.tga"));
        push(&mut file, kind::TEXTURE, 0, b"TGA!");
        push(&mut file, kind::NAME, 0, &name_payload(0x20, "HullMat"));
        push(
            &mut file,
            kind::NODE,
            100,
            &node_payload(0x30, 0, 0x10, &[0x20]),
        );
        push(&mut file, kind::NAME, 0, &name_payload(0x30, "Hull"));
        push(
            &mut file,
            kind::NODE,
            100,
            &node_payload(0x31, 0x30, 0, &[]),
        );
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
        data.extend_from_slice(&[7, 7]);
        push(&mut file, kind::CONTROLLER_DATA, 0, &data);
        push(&mut file, 999, 0, &[1, 2, 3]);
        push(&mut file, kind::MARKER, 1, &[]);
        let mut cam = Vec::new();
        for c in [1.0, 2.0, 3.0, 0.1, 0.2, 0.0] {
            cam.extend_from_slice(&f(c));
        }
        push(&mut file, kind::CAMERA, 0, &cam);

        let s = Scene::parse(&file).unwrap();
        assert_eq!(s.variant, 2);
        let mesh = s.mesh(ObjectId(0x10)).unwrap();
        assert_eq!(mesh.positions.len(), 3);
        assert_eq!(mesh.faces[0].uvs, [0, 1, 2]);
        assert_eq!(mesh.uv_channels[0].channel, 2);
        assert_eq!(mesh.uv_channels[0].faces[0], [2, 1, 0]);
        let mat = s.material(ObjectId(0x20)).unwrap();
        assert_eq!(mat.diffuse, [95, 95, 95]);
        assert!(mat.alpha_is_gloss() && !mat.alpha_cutout());
        let tex = mat.texture.as_ref().unwrap();
        assert_eq!(tex.name, "hull.tga");
        assert_eq!(tex.embedded.as_deref(), Some(&b"TGA!"[..]));
        let hull = s.node_by_name("HULL").unwrap();
        assert_eq!(hull.translation, [1.0, 2.0, 3.0]);
        assert_eq!(hull.materials, [ObjectId(0x20)]);
        assert_eq!(s.roots().count(), 1);
        assert_eq!(s.children(ObjectId(0x30)).count(), 2);
        assert!(s.node(ObjectId(0x31)).unwrap().materials.is_empty());
        match s.node(ObjectId(0x32)).unwrap().kind {
            NodeKind::Light(l) => assert_eq!(l.range, Some(20.0)),
            ref k => panic!("expected light, got {k:?}"),
        }
        assert_eq!(s.controllers[0].class, "WaterReflection");
        assert_eq!(s.controllers[0].data[0].body, [7, 7]);
        assert_eq!(s.camera.unwrap()[0], 1.0);
        assert_eq!(s.warnings.len(), 1); // the unknown type 999

        // The names alone, the same as the whole parse's.
        let names = Scene::parse_names(&file).unwrap();
        assert_eq!(names.names, s.names);
        assert!(names.nodes.is_empty() && names.meshes.is_empty());
        assert_eq!(names.name(ObjectId(0x30)), Some("Hull"));
    }

    #[test]
    fn rejects_malformed_known_records() {
        let mut file = Vec::new();
        push(&mut file, SIGNATURE, 2, &[]);
        let mut m = mesh_payload();
        m.extend_from_slice(b"XXXX");
        push(&mut file, kind::MESH, 101, &m);
        assert!(Scene::parse(&file).is_err());

        let mut file = Vec::new();
        push(&mut file, SIGNATURE, 2, &[]);
        let mut n = name_payload(1, "a");
        n.push(5);
        push(&mut file, kind::NAME, 0, &n);
        assert!(Scene::parse(&file).is_err());
    }
}
