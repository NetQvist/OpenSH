//! What is drawn: one uploaded model per distinct unit model (loaded once, with equipment
//! for the mission date), one instance per unit at its pose, a placeholder for torpedoes
//! and surface markers over submerged torpedoes and boats. The sea itself is the
//! renderer's ocean pass (`crate::sea`).
//!
//! Poses are in the mission frame, which has the engine axes (`documentation/simulation.md`),
//! so a unit's transform is its heading/pitch/roll rotation and its position relative to the
//! frame's `f64` origin (ADR 0013). Models face −Z (bow) in the engine frame (ADR 0011).

use std::collections::HashMap;
use std::time::Instant;

use anyhow::{Context, Result, bail};
use glam::{DVec2, DVec3, Mat4, Quat, Vec3, Vec4};
use opensh_assets::{AssetCache, UnitOptions, load_unit};
use opensh_render::import::SceneImporter;
use opensh_render::primitives::cuboid;
use opensh_render::{DrawInstance, MaterialDesc, Renderer, SceneDesc, UploadedScene};
use opensh_sim::UnitKind;
use opensh_sim::snapshot::UnitView;
use opensh_vfs::Vfs;

use crate::interp::UnitPose;
use crate::sea::SeaGrids;
use crate::view::ViewFrame;

/// Torpedo placeholder half extents (metres): about 7 m long, 0.53 m across.
const TORPEDO_HALF: Vec3 = Vec3::new(0.27, 0.27, 3.6);
/// Placeholder for a unit whose model failed to load.
const FALLBACK_HALF: Vec3 = Vec3::new(4.0, 4.0, 35.0);
/// Surface marker over a running torpedo: a pole 5 m tall (stands in for its wake).
const TORPEDO_MARKER_HALF: Vec3 = Vec3::new(0.3, 2.5, 0.3);
/// Surface marker over a submerged boat: a pole 10 m tall.
const BOAT_MARKER_HALF: Vec3 = Vec3::new(0.75, 5.0, 0.75);
/// Reference-point depth (metres) below which a boat gets a surface marker (at periscope
/// depth the hull is under water).
pub const MARKER_DEPTH: f64 = 4.0;

/// Rotation of a unit pose: heading about +Y (compass sense), then pitch (bow up) and roll
/// (starboard down) about the unit's own axes.
pub fn pose_rotation(heading: f64, pitch: f64, roll: f64) -> Quat {
    Quat::from_rotation_y(-heading as f32)
        * Quat::from_rotation_x(pitch as f32)
        * Quat::from_rotation_z(-roll as f32)
}

/// Object → render transform of a pose for a frame with `origin`.
pub fn pose_transform(pose: &UnitPose, origin: DVec3) -> Mat4 {
    Mat4::from_rotation_translation(
        pose_rotation(pose.heading, pose.pitch, pose.roll),
        (pose.position - origin).as_vec3(),
    )
}

/// Loads unit models and builds the draw list.
#[derive(Debug)]
pub struct World {
    /// Uploaded model per `.dat` path; `None` when loading failed (the placeholder is drawn).
    models: HashMap<String, Option<UploadedScene>>,
    torpedo: UploadedScene,
    fallback: UploadedScene,
    torpedo_marker: UploadedScene,
    boat_marker: UploadedScene,
    cache: AssetCache,
    options: UnitOptions,
}

fn placeholder(label: &str, half: Vec3, color: Vec4) -> SceneDesc {
    let mut scene = SceneDesc::default();
    let mut mesh = cuboid(half);
    mesh.label = label.into();
    let mesh = scene.add_mesh(mesh);
    let material = scene.add_material(MaterialDesc {
        label: label.into(),
        base_color_factor: color,
        roughness: 0.4,
        metallic: 0.3,
        ..MaterialDesc::default()
    });
    scene.add_instance(mesh, material, Mat4::IDENTITY);
    scene
}

/// Builds a unit model (equipment mounted per `options`) as a render scene.
pub fn load_model(
    vfs: &Vfs,
    cache: &mut AssetCache,
    path: &str,
    options: &UnitOptions,
) -> Result<SceneDesc> {
    let start = Instant::now();
    let model = load_unit(vfs, cache, path, options).with_context(|| format!("loading {path}"))?;
    if model.parts.is_empty() {
        bail!("{path} has no visible geometry");
    }
    let mut importer = SceneImporter::new();
    importer.add_model(&model, Mat4::IDENTITY);
    let scene = importer.finish();
    tracing::info!(
        "loaded {path}: {} parts, {} triangles in {:.2?}",
        model.parts.len(),
        model.triangle_count(),
        start.elapsed()
    );
    Ok(scene)
}

impl World {
    /// Uploads the placeholders and markers. `date` (`YYYYMMDD`) selects unit equipment.
    pub fn new(renderer: &mut Renderer, date: u32) -> Result<Self> {
        let torpedo = renderer.upload_scene(&placeholder(
            "torpedo placeholder",
            TORPEDO_HALF,
            Vec4::new(0.25, 0.27, 0.28, 1.0),
        ))?;
        let fallback = renderer.upload_scene(&placeholder(
            "missing model",
            FALLBACK_HALF,
            Vec4::new(0.6, 0.2, 0.6, 1.0),
        ))?;
        Ok(Self {
            models: HashMap::new(),
            torpedo,
            fallback,
            torpedo_marker: renderer.upload_scene(&placeholder(
                "torpedo marker",
                TORPEDO_MARKER_HALF,
                Vec4::new(1.0, 0.45, 0.05, 1.0),
            ))?,
            boat_marker: renderer.upload_scene(&placeholder(
                "submerged boat marker",
                BOAT_MARKER_HALF,
                Vec4::new(1.0, 0.85, 0.1, 1.0),
            ))?,
            cache: AssetCache::new(),
            options: UnitOptions {
                date: Some(date),
                ..UnitOptions::default()
            },
        })
    }

    /// Loads and uploads every model of `units` not loaded yet (torpedoes use the
    /// placeholder). Failures are logged once and drawn as a placeholder.
    pub fn prepare(&mut self, renderer: &mut Renderer, vfs: &Vfs, units: &[UnitView]) {
        for u in units {
            if u.kind == UnitKind::Torpedo
                || u.model.is_empty()
                || self.models.contains_key(&u.model)
            {
                continue;
            }
            let uploaded = load_model(vfs, &mut self.cache, &u.model, &self.options)
                .and_then(|desc| Ok(renderer.upload_scene(&desc)?));
            let entry = match uploaded {
                Ok(scene) => Some(scene),
                Err(e) => {
                    tracing::warn!("{e:#}; drawing a placeholder");
                    None
                }
            };
            self.models.insert(u.model.clone(), entry);
        }
        let missing = self.cache.textures.missing();
        if !missing.is_empty() {
            tracing::debug!("missing textures: {missing:?}");
        }
    }

    /// Number of distinct models loaded successfully.
    pub fn model_count(&self) -> usize {
        self.models.values().filter(|m| m.is_some()).count()
    }

    /// The draw list for a frame: every unit of `units` at its pose in `poses` (live
    /// torpedoes only; ships stay as wrecks), plus a marker pole standing on the waves of
    /// `sea` (flat sea level without) over every running torpedo and every live submarine
    /// deeper than [`MARKER_DEPTH`], so they can be found under the opaque sea.
    pub fn draw_list(
        &self,
        units: &[UnitView],
        poses: &[UnitPose],
        frame: &ViewFrame,
        sea: Option<&SeaGrids>,
        out: &mut Vec<DrawInstance>,
    ) {
        out.clear();
        for pose in poses {
            let Some(unit) = units.get(pose.id.index()).filter(|u| u.id == pose.id) else {
                continue;
            };
            if frame.hidden == Some(unit.id) {
                continue;
            }
            let scene = match unit.kind {
                UnitKind::Torpedo if !unit.alive => continue,
                UnitKind::Torpedo => &self.torpedo,
                _ => match self.models.get(&unit.model) {
                    Some(Some(scene)) => scene,
                    _ => &self.fallback,
                },
            };
            let transform = pose_transform(pose, frame.origin);
            out.extend(scene.instances.iter().map(|i| DrawInstance {
                transform: transform * i.transform,
                ..*i
            }));
            let marker = match unit.kind {
                UnitKind::Torpedo if pose.position.y < 0.0 => {
                    Some((&self.torpedo_marker, TORPEDO_MARKER_HALF.y))
                }
                UnitKind::Submarine if unit.alive && pose.position.y < -MARKER_DEPTH => {
                    Some((&self.boat_marker, BOAT_MARKER_HALF.y))
                }
                _ => None,
            };
            if let Some((scene, half_height)) = marker {
                let wave = sea.map_or(0.0, |s| {
                    s.height(DVec2::new(pose.position.x, pose.position.z))
                });
                // A third of the pole below the local surface.
                let foot = DVec3::new(
                    pose.position.x,
                    wave + f64::from(half_height) / 3.0,
                    pose.position.z,
                );
                let transform = Mat4::from_translation((foot - frame.origin).as_vec3());
                out.extend(scene.instances.iter().map(|i| DrawInstance {
                    transform: transform * i.transform,
                    ..*i
                }));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn heading_turns_the_bow() {
        // Bow is −Z in the model; heading 90° (east) points it to +X.
        let bow = pose_rotation(90f64.to_radians(), 0.0, 0.0) * Vec3::NEG_Z;
        assert!((bow - Vec3::X).length() < 1e-6, "{bow}");
        let up = pose_rotation(0.0, 10f64.to_radians(), 0.0) * Vec3::NEG_Z;
        assert!(up.y > 0.1, "bow up: {up}");
        let starboard = pose_rotation(0.0, 0.0, 10f64.to_radians()) * Vec3::X;
        assert!(starboard.y < -0.1, "starboard down: {starboard}");
    }

    #[test]
    fn transforms_are_origin_relative() {
        let pose = UnitPose {
            id: opensh_sim::UnitId(0),
            position: DVec3::new(2.0e7 + 0.25, 0.0, 0.0),
            heading: 0.0,
            pitch: 0.0,
            roll: 0.0,
        };
        let m = pose_transform(&pose, DVec3::new(2.0e7, 0.0, 0.0));
        assert_eq!(m.w_axis.x, 0.25);
    }
}
