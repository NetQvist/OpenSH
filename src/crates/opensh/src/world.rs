//! What is drawn: one uploaded model per distinct unit model (loaded once, with equipment
//! for the mission date), one instance per unit at its pose with its propellers turning
//! and its rudders and diving planes at their simulated angles ([`surfaces`]),
//! the weapons' own models from the library ([`weapons`]: running torpedoes with their
//! screws turning, sinking depth charges and hedgehog bombs, falling aircraft stores; a
//! placeholder only where a model fails to load), and (debug only) surface markers over
//! submerged torpedoes and boats. The sea itself is the renderer's ocean pass (`crate::sea`).
//!
//! Ship models also carry their hidden hull halves (`opensh_fxdata::sinking::load_halves`): a
//! ship broken in two (`crate::sinking`) shows the halves instead of the whole hull, every
//! part following the half it hangs under. The debris library's pieces float where the
//! renderer's debris poses put them.
//!
//! Poses are in the mission frame, which has the engine axes (`documentation/simulation/README.md`),
//! so a unit's transform is its heading/pitch/roll rotation and its position relative to the
//! frame's `f64` origin. Models face −Z (bow) in the engine frame.
//!
//! The gull flock near land ([`gulls`]) is stepped every frame and drawn beside the units.
//!
//! Each model also yields its [`HullShape`] (size, funnel outlets, bridge and UZO eye points)
//! for the effects (`crate::effects`) and the bridge cameras (`crate::view`).

use std::collections::HashMap;
use std::ops::Range;
use std::sync::Arc;
use std::time::{Duration, Instant};

use anyhow::{Context, Result, bail};
use glam::{DVec2, DVec3, Mat4, Quat, Vec3, Vec4};
use opensh_assets::{AssetCache, Model, UnitOptions, load_unit};
use opensh_fxdata::sinking::{
    DataSprite, DebrisSwimmer, apply_sprites, break_z, data_sprites, debris_kinds, load_halves,
    node_transforms,
};
use opensh_render::import::SceneImporter;
use opensh_render::primitives::cuboid;
use opensh_render::sinking::{DebrisPiece, HullHalf};
use opensh_render::{
    DrawInstance, MaterialDesc, PropDisc, Renderer, SceneDesc, SceneUpload, UploadedScene,
};
use opensh_sim::snapshot::{UnitView, unit_in};
use opensh_sim::{UnitId, UnitKind};
use opensh_vfs::Vfs;

use crate::sea::SeaGrids;
use crate::sinking::{ShipsBuffers, SinkModel};
use crate::view::ViewFrame;
use opensh_sim::pose::{UnitPose, pose_point, pose_rotation};

pub mod aerials;
mod batch;
pub mod crew;
pub mod doors;
pub mod fitted;
pub mod fittings;
pub mod gulls;
pub mod guns;
mod loader;
pub mod masts;
pub mod morphs;
pub mod pennants;
pub mod surfaces;
pub mod weapons;

pub use opensh_present::shape::{HullShape, TORPEDO_HALF, pose_transform, uzo_bounds};
pub use weapons::{WeaponKind, WeaponPose, weapon_poses};

mod building;
mod built;
mod draw;
mod keys;
mod lifecycle;
mod propeller_phases;
mod propellers;
mod setup;
mod slot_impl;
mod slots;
mod streaming;
mod weapons_debris;
pub use building::*;
use built::*;
use keys::*;
pub use propeller_phases::*;
pub use propellers::*;
use slots::*;

/// Placeholder for a unit whose model failed to load.
const FALLBACK_HALF: Vec3 = Vec3::new(4.0, 4.0, 35.0);
/// Depth charge placeholder: a drum about 0.5 m across and 0.7 m long (*our estimate* for
/// a 290 lb charge).
const DEPTH_CHARGE_HALF: Vec3 = Vec3::new(0.25, 0.35, 0.25);
/// Surface marker over a running torpedo: a pole 5 m tall (debug aid).
const TORPEDO_MARKER_HALF: Vec3 = Vec3::new(0.3, 2.5, 0.3);
/// Surface marker over a submerged boat: a pole 10 m tall (debug aid).
const BOAT_MARKER_HALF: Vec3 = Vec3::new(0.75, 5.0, 0.75);
/// Reference-point depth (metres) below which a boat gets a surface marker (at periscope
/// depth the hull is under water).
pub const MARKER_DEPTH: f64 = 4.0;
/// Propeller turns per second of a flying aircraft. *Guess* (the era's propellers turned
/// about 1,200-1,500 rpm behind the reduction gear; the data gives none).
pub const AIRCRAFT_PROP_TURNS: f64 = 22.0;
/// Shaft turns per minute per knot of a running torpedo. *Guess* (about 1,500 rpm at
/// 44 kn; the data gives no shaft speed).
pub const TORPEDO_RPM_PER_KNOT: f64 = 34.0;

/// Per-frame drawing options.
#[derive(Debug, Clone, Copy)]
pub struct DrawOptions<'a> {
    /// The debug surface markers over submerged boats and running torpedoes.
    pub markers: bool,
    /// Propeller angles.
    pub propellers: &'a PropellerPhases,
    /// Weapons outside the unit table: charges sinking, stores falling ([`weapon_poses`]).
    pub weapons: &'a [WeaponPose<'a>],
    /// Damaged and sinking ships (broken ones show their halves).
    pub ships: Option<&'a ShipsBuffers>,
    /// Debris pieces (render frame), lifted onto the waves of the sea.
    pub debris: &'a [DebrisPiece],
    /// The gun mounts' lays ([`guns::GunAims`]; `None`: guns at rest).
    pub guns: Option<&'a guns::GunAims>,
    /// The player's fittings ([`fittings`]; `None`: every fitting at rest).
    pub fittings: Option<fittings::FittingsPose>,
    /// The pennants flown ([`pennants`]; `None`: none).
    pub pennants: Option<pennants::PennantsPose<'a>>,
    /// Where the player's periscopes point ([`masts::ScopeTurns`]; `None`: every mast at
    /// its rest train).
    pub scope_turns: Option<masts::ScopeTurns>,
}

/// Loads unit models and builds the draw list.
#[derive(Debug)]
pub struct World {
    /// Every distinct model (unit, torpedo class, charge) asked for.
    slots: Vec<ModelSlot>,
    /// Slot by key ([`ModelSlot::key`]).
    by_key: HashMap<String, ModelHandle>,
    /// Slot per unit index, resolved when the unit is first seen.
    units: Vec<Option<UnitModel>>,
    /// Slot per charge or store name (as the weapon poses give it).
    weapon_names: HashMap<String, ModelHandle>,
    /// The model loader for models first seen during the mission (started on first use).
    loader: Option<loader::Loader>,
    /// The loading screen's models building on workers ([`World::start_batch`]).
    batch: Option<batch::Batch>,
    /// The debris library is on its way from the loader.
    debris_pending: bool,
    /// Scratch for [`World::release_far`]: slots with a unit near the focus.
    keep: Vec<bool>,
    /// Shapes of the placeholders.
    torpedo_shape: HullShape,
    fallback_shape: HullShape,
    torpedo: UploadedScene,
    fallback: UploadedScene,
    depth_charge: UploadedScene,
    torpedo_marker: UploadedScene,
    boat_marker: UploadedScene,
    /// The debris library's pieces (loaded with the first ship).
    debris: Option<Vec<UploadedScene>>,
    /// The men in the water each debris kind puts out where it lands, and their models
    /// with their lifts (`crate::hazards::DebrisMen`; loaded with the debris).
    debris_men: (Vec<Vec<DebrisSwimmer>>, Vec<Option<ManModel>>),
    /// The data's particle sprites (handed to the renderer with the debris).
    sprites: Vec<DataSprite>,
    /// The victory pennants' models ([`pennants`]).
    pennants: pennants::PennantModels,
    cache: AssetCache,
    options: UnitOptions,
    /// Per model (`.dat` path) of a unit fitted for a date of its own: the days its
    /// equipment changes on ([`fit_day`]).
    fit_days: HashMap<Arc<str>, Vec<u32>>,
    /// The player's boat as the career fitted it ([`fitted`]); `None`: the class's dated
    /// equipment.
    player_fit: Option<fitted::PlayerFit>,
    /// Where models stream around (mission frame); `None`: every unit's model loads.
    focus: Option<DVec3>,
    /// Mines, net panels and survivors (`crate::hazards`).
    hazards: crate::hazards::HazardModels,
    /// The land defences' models (`crate::land::SiteModels`).
    land_sites: crate::land::SiteModels,
    /// The gull flock and its model ([`gulls`]).
    gulls: gulls::Gulls,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn units_fitted_in_one_stretch_share_a_day() {
        let days = [19380101, 19421232, 19430101];
        assert_eq!(fit_day(&days, 19390415), 19380101);
        assert_eq!(fit_day(&days, 19421231), 19380101);
        assert_eq!(fit_day(&days, 19430101), 19430101);
        assert_eq!(fit_day(&days, 19370101), 0);
        assert_eq!(fit_day(&[], 19410101), 0, "nothing dated");
    }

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
    fn propellers_spin_about_their_own_shaft() {
        // A toed-out shaft (3°) through a hub off the centre line, as the stock boats'.
        let hub = Vec3::new(0.93, -2.24, 27.73);
        let axis = Vec3::new(0.052, 0.0, 0.9986).normalize();
        let spin = propeller_spin(hub, axis, 1.3);
        // The hub and every point on the shaft line stay put.
        assert!((spin.transform_point3(hub) - hub).length() < 1e-4);
        let on_shaft = hub + axis * 2.0;
        assert!((spin.transform_point3(on_shaft) - on_shaft).length() < 1e-4);
        // A blade tip keeps its distance from the shaft and its place along it.
        let tip = hub + Vec3::Y * 0.75;
        let moved = spin.transform_point3(tip);
        assert!(((moved - hub).reject_from(axis).length() - 0.75).abs() < 1e-4);
        assert!((moved - hub).dot(axis).abs() < 1e-4);
        // Port screws turn the other way, whatever the name's spelling.
        for n in [
            "NSS_Uboat7c_propeller_L",
            "NSS_Uboat2A_PROPELLER L",
            " X_PROPELLER  L ",
        ] {
            let n = propeller_name(n);
            assert!(n.ends_with("_l"), "{n}");
        }
        assert!(is_propeller_node(&propeller_name(
            "NSS_Uboat21_PROPELLER R"
        )));
        assert!(!is_propeller_node("aud_propeller_ub7c"));
    }

    #[test]
    fn torpedo_screws_counter_rotate_about_the_body_axis() {
        use opensh_assets::{MeshAsset, ModelNode, Part};
        use std::sync::Arc;
        // A body along Z and two screws aft whose node origins lie off the shaft (as the
        // data's torpedo screws): the vertices sit on the shaft in model space.
        let shift = Vec3::new(-0.09, 0.09, 0.13);
        let disc = |z: f32| {
            let c = Vec3::new(0.0, 0.0, z) - shift;
            Arc::new(MeshAsset {
                positions: vec![
                    c + Vec3::X * 0.2,
                    c - Vec3::X * 0.2,
                    c + Vec3::Y * 0.2,
                    c - Vec3::Y * 0.2,
                ],
                bounds: opensh_core::bounds::Aabb::new(
                    c - Vec3::new(0.2, 0.2, 0.0),
                    c + Vec3::new(0.2, 0.2, 0.0),
                ),
                ..MeshAsset::default()
            })
        };
        let body = Arc::new(MeshAsset {
            positions: vec![Vec3::new(-0.27, -0.27, -3.5), Vec3::new(0.27, 0.27, 3.3)],
            bounds: opensh_core::bounds::Aabb::new(
                Vec3::new(-0.27, -0.27, -3.5),
                Vec3::new(0.27, 0.27, 3.3),
            ),
            ..MeshAsset::default()
        });
        let off = Mat4::from_translation(shift);
        let node = |name: &str, parent| ModelNode {
            name: name.into(),
            parent,
            local: if parent.is_some() {
                off
            } else {
                Mat4::IDENTITY
            },
        };
        let part = |name: &str, node, mesh: Arc<MeshAsset>, t| Part {
            name: name.into(),
            node,
            transform: t,
            mesh,
        };
        let model = Model {
            nodes: vec![
                node("T_Torpedo_X", None),
                node("T-X_propeller01", Some(0)),
                node("T-X_propeller02", Some(0)),
            ],
            parts: vec![
                part("T_Torpedo_X", 0, body, Mat4::IDENTITY),
                part("T-X_propeller01", 1, disc(3.47), off),
                part("T-X_propeller02", 2, disc(3.40), off),
            ],
            ..Model::default()
        };
        let parts = [0..1, 1..2, 2..3];
        let props = propellers(&model, &parts, true);
        assert_eq!(props.len(), 2);
        assert_eq!((props[0].sense, props[1].sense), (1.0, -1.0));
        for p in &props {
            assert_eq!(p.axis, Vec3::Z);
            // On the body's axis (the bounds' centre across), not at the node origin.
            assert!(p.hub.truncate().length() < 1e-5, "{}", p.hub);
            assert!(p.hub.z > 3.3 && p.hub.z < 3.6, "{}", p.hub);
        }
        // Without `contra` (boats and ships) the node gives the hub and both turn alike.
        let plain = propellers(&model, &parts, false);
        assert_eq!((plain[0].sense, plain[1].sense), (1.0, 1.0));
        // A running torpedo's screws turn.
        let u = UnitView {
            kind: UnitKind::Torpedo,
            speed: 15.0,
            ..UnitView::default()
        };
        assert!(PropellerPhases::turns_per_second(&u) > 10.0);
    }

    #[test]
    fn propellers_turn_with_the_shaft_not_the_hull() {
        let mut u = UnitView {
            id: UnitId(3),
            kind: UnitKind::Submarine,
            ..UnitView::default()
        };
        let mut p = PropellerPhases::default();
        // Gliding on at all stop: the screws stand.
        u.speed = 3.0;
        p.advance(std::slice::from_ref(&u), 1.0);
        assert_eq!(p.angle(u.id), 0.0, "stopped");
        // The engines answering ahead from rest: the screws already turn.
        u.speed = 0.0;
        u.shaft_rpm = 240.0;
        assert!((PropellerPhases::turns_per_second(&u) - 4.0).abs() < 1e-9);
        p.advance(std::slice::from_ref(&u), 0.01);
        assert!(p.angle(u.id) > 0.0);
        // Astern while still making way ahead.
        u.speed = 3.0;
        u.shaft_rpm = -120.0;
        assert!(PropellerPhases::turns_per_second(&u) < 0.0, "astern");
        u.alive = false;
        assert_eq!(PropellerPhases::turns_per_second(&u), 0.0, "lost");
    }
}
