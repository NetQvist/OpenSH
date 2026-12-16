use super::*;

/// The room's baked light level: the mean linear colour of the lit texels of its light
/// maps (each map once); white without light maps.
pub(super) fn room_light_level(model: &opensh_assets::Model) -> Vec3 {
    let mut seen = Vec::new();
    let (mut sum, mut n) = (Vec3::ZERO, 0u32);
    for map in model.materials.iter().filter_map(|m| m.light_map.as_ref()) {
        if seen.iter().any(|s| std::sync::Arc::ptr_eq(s, map)) {
            continue;
        }
        seen.push(map.clone());
        for px in map.rgba.chunks_exact(4) {
            if px[..3].iter().any(|&c| c > 4) {
                sum += Vec3::new(px[0] as f32, px[1] as f32, px[2] as f32)
                    .map(|c| opensh_core::color::srgb_to_linear(c / 255.0));
                n += 1;
            }
        }
    }
    if n == 0 { Vec3::ONE } else { sum / n as f32 }
}

/// The crew has no light maps: their materials (from `first` on) are scaled to the room's
/// baked light level so the men are lit like the walls round them, not by the full
/// ambient (`documentation/rendering/interiors.md`, "Light").
/// The instances of the room's switched parts and, per state, the scene material each draws
/// with (its own where the state leaves it).
pub(super) fn switched_instances(
    interior: &Interior,
    instances: &ModelInstances,
    scene: &SceneDesc,
) -> Vec<SwitchedInstance> {
    let mut out = Vec::new();
    for (k, sw) in interior.switches.iter().enumerate() {
        let Some(range) = instances.parts.get(sw.part) else {
            continue;
        };
        for i in range.clone() {
            let Some(base) = scene.instances.get(i).map(|d| d.material) else {
                continue;
            };
            let materials = sw
                .states
                .iter()
                .map(|pairs| {
                    pairs
                        .iter()
                        .find(|(b, _)| *b == base)
                        .map_or(base, |&(_, v)| v)
                })
                .collect();
            out.push(SwitchedInstance {
                instance: i,
                switch: k,
                materials,
                handles: Vec::new(),
            });
        }
    }
    out
}

pub(super) fn light_crew_like_room(scene: &mut SceneDesc, first: usize, level: &Vec3) {
    // Grey (the maps' warm tint would turn the uniforms brown), and four times the mean:
    // the men stand in the lit middle of the room (matched to the original's crew,
    // `notes/observed/presentation/interior-look.md`).
    let grey = CREW_LIGHT * opensh_core::color::luminance(*level);
    for m in scene.materials.iter_mut().skip(first) {
        if m.light_map.is_none() && m.emissive == Vec3::ZERO {
            let a = m.base_color_factor.w;
            m.base_color_factor = (m.base_color_factor.truncate() * grey).extend(a);
        }
    }
}
