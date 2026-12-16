use super::*;

/// The fixed indoor exposure: the stock command room's walls, gauges and dark corners then
/// reach the screen at the levels of the original's (observer's screenshots, three views;
/// `notes/observed/presentation/interior-look.md`).
pub(super) const INTERIOR_EXPOSURE: f32 = 0.85;

/// The crew's light as a multiple of the room's mean baked light level (*our choice*).
pub(super) const CREW_LIGHT: f32 = 4.0;

/// Edge of the procedural glow texture in pixels.
const HALO_TEXELS: u32 = 64;
/// The procedural glow's warm tint (an incandescent bulb, about 2700 K; *our choice* for
/// lamps the data gives no glow) and brightness relative to the room light.
const HALO_EMISSIVE: Vec3 = Vec3::new(3.0, 2.2, 1.3);
/// Brightness of the data's glow sprites relative to the room light, per unit of their
/// colour × opacity (*our fit* to the observer's command room by day and by night: the data
/// adds display colours; the sprites are blended by their texture, not added).
pub const HALO_DATA_GAIN: f32 = 1.0;

/// One glow sprite of a lamp ([`add_halos`]).
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct HaloSprite {
    /// The quad's instance.
    pub(super) instance: usize,
    /// The lamp (index into `Interior::lamps`).
    pub(super) lamp: usize,
    /// Width (m) from the data; `None`: [`InteriorLook::halo_size`].
    pub(super) width: Option<f32>,
    /// Its place among the lamp's sprites, largest first (drawn over the larger ones).
    pub(super) rank: usize,
}

/// The sprite texture of a data glow: white, its coverage the texture's brightness (decoded
/// to linear) × alpha (the data adds these sprites; drawn blended, the dark texels cover
/// nothing).
fn glow_texture_data(t: &opensh_assets::TextureAsset) -> crate::scene::TextureData {
    let pixels = t
        .rgba
        .chunks_exact(4)
        .flat_map(|p| {
            let lum = luminance_rgb([0, 1, 2].map(|c| f32::from(p[c]))) / 255.0;
            let a = opensh_core::color::srgb_to_linear(lum) * f32::from(p[3]) / 255.0;
            [255, 255, 255, (a * 255.0).round().clamp(0.0, 255.0) as u8]
        })
        .collect();
    crate::scene::TextureData {
        label: format!("lamp glow {}", t.name),
        width: t.width,
        height: t.height,
        pixels,
        color_space: crate::scene::ColorSpace::Linear,
    }
}

/// Adds the lamps' glow sprites (unit quads facing +Z, blended and self-lit): each lamp's
/// data sprites (`Halo_*` nodes' `ParticleGenerator` bitmaps, `Lamp::glow`: their texture,
/// width and colour), or one procedural soft glow where the data gives none
/// (`notes/formats/interior.md`, "Light").
pub(super) fn add_halos(
    scene: &mut SceneDesc,
    lamps: &[opensh_assets::interior::Lamp],
) -> Vec<HaloSprite> {
    use crate::scene::{AlphaMode, ColorSpace, MaterialDesc, MeshData, TextureData, TextureRef};
    if lamps.is_empty() {
        return Vec::new();
    }
    let corners = [(-0.5, -0.5), (0.5, -0.5), (0.5, 0.5), (-0.5, 0.5)];
    let mesh = scene.add_mesh(MeshData {
        label: "lamp glow".into(),
        positions: corners.iter().map(|&(x, y)| Vec3::new(x, y, 0.0)).collect(),
        normals: vec![Vec3::Z; 4],
        uv0: corners
            .iter()
            .map(|&(x, y)| glam::Vec2::new(x + 0.5, 0.5 - y))
            .collect(),
        uv1: None,
        indices: vec![0, 1, 2, 0, 2, 3],
    });
    let glow_material = |scene: &mut SceneDesc, texture: usize, emissive: Vec3, label: &str| {
        scene.add_material(MaterialDesc {
            label: label.into(),
            base_color_texture: Some(TextureRef::clamp(texture)),
            alpha_mode: AlphaMode::Blend,
            double_sided: true,
            roughness: 1.0,
            emissive,
            ..MaterialDesc::default()
        })
    };
    // The procedural glow, made only when a lamp needs it.
    let mut procedural = None;
    // Data textures (by their asset) and materials (by texture and colour), made once.
    let mut textures: Vec<(*const opensh_assets::TextureAsset, usize)> = Vec::new();
    let mut materials: Vec<((usize, [u32; 3]), usize)> = Vec::new();
    let mut out = Vec::new();
    for (lamp, l) in lamps.iter().enumerate() {
        let data: Vec<_> = l.glow.iter().filter(|s| s.texture.is_some()).collect();
        if data.is_empty() {
            let material = *procedural.get_or_insert_with(|| {
                let n = HALO_TEXELS;
                let mut pixels = Vec::with_capacity((n * n * 4) as usize);
                for y in 0..n {
                    for x in 0..n {
                        let u = (x as f32 + 0.5) / n as f32 * 2.0 - 1.0;
                        let v = (y as f32 + 0.5) / n as f32 * 2.0 - 1.0;
                        let r = (u * u + v * v).sqrt();
                        // A bright core and a wide soft skirt, zero at the quad's edge.
                        let fall = (1.0 - r).clamp(0.0, 1.0);
                        let a = 0.55 * fall.powi(4) + 0.25 * fall.powi(2) * (1.0 - r * r).max(0.0);
                        pixels.extend_from_slice(&[
                            255,
                            255,
                            255,
                            (a.clamp(0.0, 1.0) * 255.0).round() as u8,
                        ]);
                    }
                }
                let texture = scene.add_texture(TextureData {
                    label: "lamp glow".into(),
                    width: n,
                    height: n,
                    pixels,
                    color_space: ColorSpace::Srgb,
                });
                glow_material(scene, texture, HALO_EMISSIVE, "lamp glow")
            });
            let instance = scene.instances.len();
            scene.add_instance(mesh, material, Mat4::from_scale(Vec3::ZERO));
            out.push(HaloSprite {
                instance,
                lamp,
                width: None,
                rank: 0,
            });
            continue;
        }
        for (rank, s) in data.into_iter().enumerate() {
            let Some(asset) = &s.texture else { continue };
            let key = std::sync::Arc::as_ptr(asset);
            let texture = match textures.iter().find(|(k, _)| *k == key) {
                Some(&(_, t)) => t,
                None => {
                    let t = scene.add_texture(glow_texture_data(asset));
                    textures.push((key, t));
                    t
                }
            };
            let emissive = s.colour * HALO_DATA_GAIN;
            let mkey = (texture, emissive.to_array().map(f32::to_bits));
            let material = match materials.iter().find(|(k, _)| *k == mkey) {
                Some(&(_, m)) => m,
                None => {
                    let m = glow_material(scene, texture, emissive, "lamp glow (data)");
                    materials.push((mkey, m));
                    m
                }
            };
            let instance = scene.instances.len();
            scene.add_instance(mesh, material, Mat4::from_scale(Vec3::ZERO));
            out.push(HaloSprite {
                instance,
                lamp,
                width: Some(s.size_m),
                rank,
            });
        }
    }
    out
}
