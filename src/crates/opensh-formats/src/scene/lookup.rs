//! Finding objects of a scene by id and name.

use super::*;

impl Scene {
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

    pub(super) fn id_of(&self, at: ObjectRef) -> ObjectId {
        match at {
            ObjectRef::Mesh(i) => self.meshes[i].id,
            ObjectRef::Material(i) => self.materials[i].id,
            ObjectRef::Node(i) => self.nodes[i].id,
            ObjectRef::Instance(i) => self.instances[i].id,
        }
    }
}
