//! The crew part files of a data set, props and the assembled figure model.

use super::*;

/// The crew part files of a data set.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct CrewParts {
    /// Body `.dat` files (`Body/<dir>/<file>.dat`, sorted).
    pub bodies: Vec<String>,
    /// Head `.dat` files of the officer and sailor sets (sorted).
    pub heads: [Vec<String>; 2],
    /// Headgear of the officer and sailor sets.
    pub helmets: [Option<String>; 2],
    /// The headset.
    pub headset: Option<String>,
}

impl CrewParts {
    /// Finds the parts under [`CREW_DIR`].
    pub fn find(vfs: &Vfs) -> Self {
        let dats = |dir: &str| -> Vec<String> {
            vfs.files_in(&format!("{CREW_DIR}/{dir}"))
                .into_iter()
                .filter(|e| e.extension() == "dat")
                .map(|e| e.path.clone())
                .collect()
        };
        // Only `Body/<dir>/<file>.dat`: one mod also leaves a loose copy in `Body/`.
        let bodies = dats("Body")
            .into_iter()
            .filter(|p| p.matches('/').count() == 4)
            .collect();
        let set = |s: FigureSet| s as usize;
        let mut parts = CrewParts {
            bodies,
            headset: dats("HPhones").into_iter().next(),
            ..CrewParts::default()
        };
        for s in [FigureSet::Officer, FigureSet::Sailor] {
            parts.heads[set(s)] = dats(&format!("Head/{}", s.folder()));
            parts.helmets[set(s)] = dats(&format!("Helmet/{}", s.folder())).into_iter().next();
        }
        parts
    }

    /// The body file of a look (wrapping).
    pub fn body(&self, look: &CrewLook) -> Option<&str> {
        pick(&self.bodies, look.body)
    }

    /// The head file of a look (wrapping within the set).
    pub fn head(&self, look: &CrewLook) -> Option<&str> {
        pick(&self.heads[look.set as usize], look.head)
    }

    /// The skin texture of a look: the `_D` textures of `<body>/<set>_TGA/` sorted, the
    /// one numbered `BodyTgaIdx + 1` if present, else by position (wrapping).
    pub fn skin(&self, vfs: &Vfs, look: &CrewLook) -> Option<String> {
        let body = self.body(look)?;
        let dir = body.rsplit_once('/')?.0;
        let skins: Vec<String> = vfs
            .files_in(&format!("{dir}/{}_TGA", look.set.folder()))
            .into_iter()
            .filter(|e| e.path.to_ascii_lowercase().ends_with("_d.tga"))
            .map(|e| e.path.clone())
            .collect();
        let numbered = format!("{:02}_", look.skin + 1);
        skins
            .iter()
            .find(|p| file_name(p).starts_with(&numbered))
            .or_else(|| pick_ref(&skins, look.skin))
            .cloned()
    }
}

/// What a body's socket is, without the number of its body: every body file has the same
/// sockets under its own number, in front (`02_DMY_Head`) or behind (`DMY_Binocular02`).
pub fn socket_key(node: &str) -> &str {
    let key = binding_key(node);
    let key = key
        .split_once('_')
        .filter(|(n, _)| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
        .map_or(key, |(_, rest)| rest);
    key.trim_end_matches(|c: char| c.is_ascii_digit())
}

pub(super) fn pick(list: &[String], i: u32) -> Option<&str> {
    pick_ref(list, i).map(String::as_str)
}

pub(super) fn pick_ref(list: &[String], i: u32) -> Option<&String> {
    (!list.is_empty()).then(|| &list[i as usize % list.len()])
}

pub(super) fn file_name(path: &str) -> &str {
    path.rsplit_once('/').map_or(path, |(_, f)| f)
}

/// Props a figure carries (decided by its station and clips).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, PartialOrd, Ord)]
pub struct Gear {
    /// The headset instead of the headgear.
    pub headset: bool,
    /// Binoculars in the hands (the clips drive [`BINOCULAR_SOCKET`]).
    pub binoculars: bool,
    /// Binoculars hanging on the chest (the clips drive [`HANGING_BINOCULAR_SOCKET`]).
    pub hanging_binoculars: bool,
}

/// An assembled figure: body, head, headgear and props in one model whose root is the body
/// file's root dummy.
#[derive(Debug, Clone)]
pub struct FigureModel {
    /// The model (parts, nodes; materials with the look's skin).
    pub model: Model,
    /// Tangent-space detail in material order, sampled with the diffuse UVs.
    pub normal_maps: Vec<Option<Arc<crate::TextureAsset>>>,
    /// The body part (index into `model.parts`), replaced by the baked frames.
    pub body: Option<usize>,
    /// The head part (the face mesh; index into `model.parts`), replaced by the posed face.
    pub head: Option<usize>,
    /// The head's face morphs.
    pub face: Option<Arc<FaceRig>>,
    /// The eye nodes (index into `model.nodes`) and their limits.
    pub eyes: Vec<(usize, eyes::EyeBall)>,
    /// Figure model space → socket space: the inverse of the root dummy's own transform,
    /// which the socket replaces when the figure is placed (as mounted equipment's root,
    /// `notes/formats/dat/unit-assembly.md`, "Assembling a unit").
    pub base: Mat4,
}
