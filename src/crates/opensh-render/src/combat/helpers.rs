use super::*;

/// The `cap` items nearest the camera, in their given order.
pub(super) fn nearest<T>(items: &[T], at: impl Fn(&T) -> Vec3, cap: usize, cam: Vec3) -> Vec<&T> {
    let mut v: Vec<(f32, usize)> = items
        .iter()
        .enumerate()
        .map(|(i, t)| (at(t).distance_squared(cam), i))
        .collect();
    if v.len() > cap {
        v.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
        v.truncate(cap);
        v.sort_by_key(|x| x.1);
    }
    v.into_iter().map(|(_, i)| &items[i]).collect()
}

pub(super) fn glow(pos: Vec3, size: f32, emissive: Vec3) -> Particle {
    let mut p = Particle::new(pos, size, SpriteLayer::Glow);
    p.albedo = Vec3::ZERO;
    p.emissive = emissive;
    p.occlusion = 0.0;
    p
}

/// A stretched glow along `half` (a half-length vector) `width` wide.
pub(super) fn streak(centre: Vec3, half: Vec3, width: f32, emissive: Vec3) -> Particle {
    let mut p = glow(centre, width, emissive);
    p.streak = half;
    p
}

pub(super) fn light(position: Vec3, colour: Vec3, intensity: f32) -> FireLight {
    FireLight {
        position,
        color: colour * intensity,
        soot_radius: 0.0,
    }
}

/// Muzzle flash colour (a hot yellow-white).
pub(super) const FLASH_COLOR: Vec3 = Vec3::new(1.0, 0.72, 0.38);
/// Tracer colour (red-orange, *guess*).
pub(super) const TRACER_COLOR: Vec3 = Vec3::new(1.0, 0.42, 0.12);

/// The particles of the data effect `id` at `age` (`false`: none registered).
pub(super) fn data_effect(
    v: &View,
    id: Option<crate::effects::DataEffectId>,
    at: (Vec3, glam::Quat),
    (age, seed): (f32, u32),
    density: f32,
    wind: Vec3,
    d: &mut Derived,
) -> bool {
    let Some(fx) = id.and_then(|id| v.data.get(id)) else {
        return false;
    };
    let mut g = Vec::new();
    crate::effects::data_effect::emit(
        &v.data,
        fx,
        crate::effects::data_effect::DataEmit {
            origin: at.0,
            age,
            scale: 1.0,
            rotation: at.1,
            seed,
            density,
            wind,
            ceiling: None,
            sea: v.sea_level,
            root_chosen: false,
        },
        &mut g,
    );
    d.groups.push(g);
    true
}
