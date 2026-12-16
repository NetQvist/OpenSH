//! The heap size of a parsed scene.

use super::*;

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
}
