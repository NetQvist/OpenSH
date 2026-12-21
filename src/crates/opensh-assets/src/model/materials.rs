//! The materials of a model under construction: slots, paint schemes, light maps and variants.

use super::*;

impl ModelBuilder<'_> {
    /// The variant of material `index` (scene material `id`) for meshes without light-map
    /// UVs: no light map, the base colour scaled by the map's mean level where the file's
    /// other meshes place it. `index` itself when the material has no light map.
    pub(super) fn unmapped_material(&mut self, scene: &Scene, id: ObjectId, index: usize) -> usize {
        if let Some(&i) = self.unmapped.get(&index) {
            return i;
        }
        let Some(light_map) = self.model.materials[index].light_map.clone() else {
            return index;
        };
        // Lit windows that cannot be placed are left out; they light nothing by day.
        if self.model.materials[index].city_lights.is_some() {
            let mut variant = self.model.materials[index].clone();
            variant.light_map = None;
            variant.city_lights = None;
            self.model.materials.push(variant);
            let i = self.model.materials.len() - 1;
            self.unmapped.insert(index, i);
            return i;
        }
        let placed = scene
            .texture_maps_of(id)
            .find(|t| t.kind.eq_ignore_ascii_case("selfillu"))
            .and_then(|t| placed_light_level(scene, id, t.channel, &light_map));
        let level = placed.unwrap_or_else(|| mean_light_level(&light_map));
        tracing::debug!(
            "material {:?}: meshes without light-map UVs lit at {level:.3} ({})",
            self.model.materials[index].name,
            if placed.is_some() {
                "where the map is placed"
            } else {
                "the map's mean"
            }
        );
        let mut variant = self.model.materials[index].clone();
        variant.light_map = None;
        variant.base_color = (variant.base_color.truncate() * level).extend(variant.base_color.w);
        self.model.materials.push(variant);
        let i = self.model.materials.len() - 1;
        self.unmapped.insert(index, i);
        i
    }

    /// The variant of material `index` that plays `animation`; `index` itself when the
    /// material has no texture on the animated unit.
    pub(super) fn animated_material(&mut self, index: usize, animation: TextureAnimation) -> usize {
        let m = &self.model.materials[index];
        let texture = match animation.unit {
            crate::texanim::TexUnit::Base => m.base_texture.as_ref(),
            crate::texanim::TexUnit::Second => m.light_map.as_ref(),
        };
        if texture.is_none() {
            tracing::debug!(
                "material {:?}: AnimatedTexture {:?} not played (no texture on its unit)",
                m.name,
                animation.tiles
            );
            return index;
        }
        if let Some(&(_, _, i)) = self
            .animated
            .iter()
            .find(|(m, a, _)| *m == index && *a == animation)
        {
            return i;
        }
        let mut variant = self.model.materials[index].clone();
        variant.animation = Some(animation);
        self.model.materials.push(variant);
        let i = self.model.materials.len() - 1;
        self.animated.push((index, animation, i));
        i
    }

    /// The variant of material `index` whose light map shows lit windows (`city`); `index`
    /// itself without a light map or when it already does.
    pub(super) fn city_material(
        &mut self,
        index: usize,
        city: crate::statetex::CityLights,
    ) -> usize {
        let m = &self.model.materials[index];
        if m.light_map.is_none() || m.city_lights == Some(city) {
            return index;
        }
        if let Some(&(_, _, i)) = self.city.iter().find(|(m, c, _)| *m == index && *c == city) {
            return i;
        }
        let mut variant = self.model.materials[index].clone();
        variant.city_lights = Some(city);
        self.model.materials.push(variant);
        let i = self.model.materials.len() - 1;
        self.city.push((index, city, i));
        i
    }

    /// The variant of material `index` lit by the under-water light pattern `caustics`.
    pub(super) fn caustic_material(
        &mut self,
        index: usize,
        caustics: crate::caustics::Caustics,
    ) -> usize {
        if let Some(&(_, _, i)) = self
            .caustic
            .iter()
            .find(|(m, c, _)| *m == index && *c == caustics)
        {
            return i;
        }
        let mut variant = self.model.materials[index].clone();
        variant.caustics = Some(caustics);
        self.model.materials.push(variant);
        let i = self.model.materials.len() - 1;
        self.caustic.push((index, caustics, i));
        i
    }

    pub(super) fn fallback_material(&mut self) -> usize {
        let key = (String::new(), ObjectId::NONE);
        if let Some(&i) = self.materials.get(&key) {
            return i;
        }
        self.model.materials.push(MaterialAsset::fallback());
        let i = self.model.materials.len() - 1;
        self.materials.insert(key, i);
        i
    }

    pub(super) fn material_index(&mut self, scene: &Scene, path: &str, id: ObjectId) -> usize {
        let key = (opensh_vfs::normalise(path), id);
        if let Some(&i) = self.materials.get(&key) {
            return i;
        }
        let Some(m) = scene.material(id) else {
            return self.fallback_material();
        };
        let name = scene.name(id).unwrap_or("");
        let is_host = self.host.as_deref() == Some(key.0.as_str());
        // A texture record with an empty file name (mod paint-scheme slots, `notes/formats/dat/unit-assembly.md`,
        // "Paint-scheme textures") names no texture: the slot is filled from the host or the unit folder.
        let texture = m.texture.as_ref().filter(|t| !t.name.trim().is_empty());
        if texture.is_none() && is_emblem_slot(name) {
            let i = self.emblem_material(name, m);
            self.materials.insert(key, i);
            return i;
        }
        if texture.is_none()
            && !is_host
            && let Some(i) = self.host_slot(name, m.diffuse)
        {
            self.materials.insert(key, i);
            return i;
        }
        let base_texture = match texture {
            _ if self.geometry_only => None,
            Some(t) => self.cache.textures.resolve_with_file_copy(
                self.vfs,
                &t.name,
                path,
                t.embedded.as_deref(),
                embedded_in_file(scene, &t.name),
            ),
            None => paint_scheme(self.vfs, name, path, self.texture_variant)
                .and_then(|file| self.cache.textures.resolve(self.vfs, &file, path, None)),
        };
        let light_map = scene
            .texture_maps_of(id)
            .filter(|_| !self.geometry_only)
            .find(|t| t.kind.eq_ignore_ascii_case("selfillu"))
            .filter(|t| !(self.no_bump_light_maps && is_bump_map(&t.texture.name)))
            .and_then(|t| {
                self.cache.textures.resolve_with_file_copy(
                    self.vfs,
                    &t.texture.name,
                    path,
                    t.texture.embedded.as_deref(),
                    embedded_in_file(scene, &t.texture.name),
                )
            });
        // A texture the material names (or a paint-scheme slot) that does not resolve: the
        // stored diffuse is the slot's grey code, near white (`notes/formats/dat/README.md`, "Material slots of
        // mounted equipment"), not the surface's colour, so the faces would come out blank
        // white. They get a neutral mid-grey instead (the miss is logged by the library).
        let wanted = texture.is_some()
            || name.to_lowercase().starts_with(PAINT_SCHEME_PREFIX)
            || is_slot_code(name, m.diffuse);
        let base_color = if base_texture.is_some() {
            Vec4::ONE
        } else if wanted && !self.geometry_only {
            tracing::warn!(
                "material {name:?} of {path}: texture {:?} not found; drawn mid-grey",
                m.texture.as_ref().map_or(name, |t| t.name.as_str())
            );
            MISSING_TEXTURE_GREY
        } else {
            let c = |v: u8| srgb_to_linear(v as f32 / 255.0);
            Vec4::new(c(m.diffuse[0]), c(m.diffuse[1]), c(m.diffuse[2]), 1.0)
        };
        // `CityLights` on the material or on its self-illumination map: the map is a
        // picture of lit windows (`crate::statetex`).
        let city_lights = light_map.as_ref().and_then(|_| {
            std::iter::once(id)
                .chain(scene.texture_maps_of(id).map(|t| t.id))
                .find_map(|target| {
                    scene
                        .controllers_of(target)
                        .find_map(crate::statetex::CityLights::from_controller)
                })
        });
        let alpha = if base_texture.is_some() && (m.alpha_cutout() || is_emblem_slot(name)) {
            AlphaMode::Mask(0.5)
        } else {
            AlphaMode::Opaque
        };
        // A cut-out whose texture keeps no alpha (the vegetation leaf textures: one alpha
        // bit, clear everywhere, on a flat background colour) is cut out by that colour.
        let base_texture = match (&alpha, base_texture) {
            (AlphaMode::Mask(_), Some(t)) => Some(crate::textures::keyed_cut_out(&t)),
            (_, t) => t,
        };
        let asset = MaterialAsset {
            name: name.to_string(),
            base_color,
            // An emblem picture (the packs' `cfg#E02` front emblems) is cut out by its
            // alpha too: GWX's shipped one is fully transparent.
            alpha,
            base_texture,
            light_map,
            clamp: m.uv_clamp(),
            opacity: m.opacity as f32 / 255.0,
            emissive: Vec3::ZERO,
            texture_flags: m.texture_flags,
            animation: None,
            caustics: None,
            uv_offset: Vec2::ZERO,
            emissive_untinted: false,
            city_lights,
        };
        let textured = asset.base_texture.is_some();
        self.model.materials.push(asset);
        let i = self.model.materials.len() - 1;
        if is_host && textured {
            self.host_slots.push(HostSlot {
                name: name.to_lowercase(),
                diffuse: m.diffuse,
                material: i,
            });
        }
        self.materials.insert(key, i);
        i
    }

    /// The host material for a texture-less equipment material: same name, else the same
    /// stored diffuse grey (the slot convention 255 / 245 / 235 = normal / complete /
    /// two-sided).
    pub(super) fn host_slot(&self, name: &str, diffuse: [u8; 3]) -> Option<usize> {
        let lower = name.to_lowercase();
        self.host_slots
            .iter()
            .find(|h| h.name == lower)
            .or_else(|| self.host_slots.iter().find(|h| h.diffuse == diffuse))
            .map(|h| h.material)
    }
}

/// True for a tower's emblem slot: a texture-less material `cfg#E<nn>` (every tower of
/// every set has `cfg#E01` on two quads, one each side, their UVs spanning 0..1; the
/// packs' textured `cfg#E02` are fixed pictures; `notes/formats/dat/emblems.md`,
/// "Emblem slots").
pub fn is_emblem_slot(name: &str) -> bool {
    let lower = name.trim().to_ascii_lowercase();
    lower
        .strip_prefix("cfg#e")
        .is_some_and(|rest| rest.len() >= 2 && rest.bytes().take(2).all(|b| b.is_ascii_digit()))
}

/// Material-name prefix of paint-scheme materials (`notes/formats/dat/unit-assembly.md`, "Paint-scheme textures").
pub(super) const PAINT_SCHEME_PREFIX: &str = "cfg#txr_";

/// Linear base colour of a material whose texture does not resolve: a neutral mid-grey
/// (sRGB 128; OpenSH choice).
pub const MISSING_TEXTURE_GREY: Vec4 = Vec4::new(0.22, 0.22, 0.22, 1.0);

/// The texture file name for a texture-less paint-scheme material `name` of the `.dat` at
/// `path`: `<file stem>_T<nn>.tga` next to it, scheme `variant`, else scheme 1; `None` if
/// the material is not a paint-scheme slot or no such file exists.
pub(super) fn paint_scheme(vfs: &Vfs, name: &str, path: &str, variant: u32) -> Option<String> {
    if !name.to_lowercase().starts_with(PAINT_SCHEME_PREFIX) {
        return None;
    }
    let (dir, file) = path.rsplit_once(['/', '\\']).unwrap_or(("", path));
    let stem = opensh_vfs::without_extension(file);
    [variant, 1].into_iter().find_map(|n| {
        let candidate = format!("{stem}_T{n:02}.tga");
        vfs.exists(&format!("{dir}/{candidate}"))
            .then_some(candidate)
    })
}

/// True for a texture-less equipment slot material (`normal`, `complete`, `2 sided`,
/// `shadow`) whose stored diffuse is the slot's grey code (255 / 245 / 235 / 225), not a
/// colour (`notes/formats/dat/unit-assembly.md`, "Material slots of mounted equipment").
pub(super) fn is_slot_code(name: &str, diffuse: [u8; 3]) -> bool {
    let lower = name.trim().to_lowercase();
    let slot = matches!(
        lower.as_str(),
        "normal" | "complete" | "2 sided" | "2sided" | "shadow"
    );
    slot && diffuse[0] == diffuse[1]
        && diffuse[1] == diffuse[2]
        && [255, 245, 235, 225].contains(&diffuse[0])
}

/// Mean linear level of `map` at the corners of the faces of `material` in the meshes of
/// `scene` that carry UV channel `channel` (nearest texel, repeat); `None` if no mesh does.
pub(super) fn placed_light_level(
    scene: &Scene,
    material: ObjectId,
    channel: u32,
    map: &TextureAsset,
) -> Option<Vec3> {
    let mut sum = Vec3::ZERO;
    let mut n = 0u32;
    for node in &scene.nodes {
        if !node.materials.contains(&material) {
            continue;
        }
        let Some(mesh) = scene.mesh(node.mesh) else {
            continue;
        };
        let Some(uv) = mesh
            .uv_channels
            .iter()
            .find(|c| u32::from(c.channel) == channel)
        else {
            continue;
        };
        for (face, corners) in mesh.faces.iter().zip(&uv.faces) {
            // A face's index past the node's list takes the listed material at the index
            // modulo the list's length, as it is drawn (`subtree::wrap_slots`).
            let slot = face.material as usize % node.materials.len();
            if node.materials[slot] != material {
                continue;
            }
            for &t in corners {
                if let Some(&[u, v]) = mesh.uvs.get(t as usize) {
                    sum += texel_linear(map, u, v);
                    n += 1;
                }
            }
        }
    }
    (n > 0).then(|| sum / n as f32)
}

/// Mean linear level of the lit texels of `map` (black atlas gaps left out); white for an
/// empty or black map.
/// A copy of the texture `name` embedded elsewhere in the same file (another material or
/// texture map embeds it; this one only names it). The interiors embed their textures and
/// light maps at 512×512 once and name them again from other materials, while the low-res
/// texture folder has 256×256 copies under the same names
/// ([`crate::TextureLibrary::resolve_with_file_copy`]).
/// What material texture `t` of `scene` (the `.dat` at `path`) asks the library for.
pub(super) fn texture_request<'a>(
    scene: &'a Scene,
    path: &'a str,
    t: &'a TextureRef,
) -> TextureRequest<'a> {
    TextureRequest {
        name: &t.name,
        dat_path: path,
        embedded: t.embedded.as_deref(),
        file_copy: embedded_in_file(scene, &t.name),
    }
}

pub(super) fn embedded_in_file<'a>(scene: &'a Scene, name: &str) -> Option<&'a [u8]> {
    let materials = scene.materials.iter().filter_map(|m| m.texture.as_ref());
    let maps = scene.texture_maps.iter().map(|t| &t.texture);
    materials
        .chain(maps)
        .filter(|t| t.name.eq_ignore_ascii_case(name))
        .find_map(|t| t.embedded.as_deref().filter(|b| !b.is_empty()))
}

pub(super) fn mean_light_level(map: &TextureAsset) -> Vec3 {
    let mut sum = Vec3::ZERO;
    let mut n = 0u32;
    for px in map.rgba.chunks_exact(4) {
        if px[..3].iter().any(|&c| c > 0) {
            sum += Vec3::new(px[0] as f32, px[1] as f32, px[2] as f32)
                .map(|c| srgb_to_linear(c / 255.0));
            n += 1;
        }
    }
    if n == 0 { Vec3::ONE } else { sum / n as f32 }
}

/// The texel of `map` at (`u`, `v`) (nearest, repeat), linear.
pub(super) fn texel_linear(map: &TextureAsset, u: f32, v: f32) -> Vec3 {
    if map.width == 0 || map.height == 0 {
        return Vec3::ONE;
    }
    let wrap = |c: f32, size: u32| ((c.rem_euclid(1.0) * size as f32) as u32).min(size - 1);
    let (x, y) = (wrap(u, map.width), wrap(v, map.height));
    let i = ((y * map.width + x) * 4) as usize;
    match map.rgba.get(i..i + 3) {
        Some(px) => {
            Vec3::new(px[0] as f32, px[1] as f32, px[2] as f32).map(|c| srgb_to_linear(c / 255.0))
        }
        None => Vec3::ONE,
    }
}
