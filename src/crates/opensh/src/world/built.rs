use super::*;

/// What a scene instance is to a sinking ship.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum Role {
    /// The whole hull: hidden when the ship is in two.
    WholeHull,
    /// A hull half: shown only when the ship is in two.
    Half(HullHalf),
    /// Anything else: follows its half when broken (the half it hangs under, else the one
    /// its origin's z lies in).
    Body { half: Option<HullHalf>, z: f32 },
}

/// A model ready to draw.
#[derive(Debug)]
pub(super) struct LoadedModel {
    pub(super) scene: UploadedScene,
    pub(super) shape: HullShape,
    pub(super) propellers: Vec<Propeller>,
    /// Gun mounts that train and elevate.
    pub(super) guns: Vec<guns::GunRig>,
    /// Periscope masts that rise and lower.
    pub(super) masts: Vec<masts::MastRig>,
    /// Rudders and diving planes that turn.
    pub(super) surfaces: Vec<surfaces::SurfaceRig>,
    /// Torpedo-tube doors that open ([`doors`]).
    pub(super) doors: Vec<doors::DoorRig>,
    /// Radar aerials that turn ([`aerials`]).
    pub(super) aerials: Vec<aerials::AerialRig>,
    /// The radio aerial, flag and deck crew that the fittings move ([`fittings`]).
    pub(super) fittings: fittings::FittingRigs,
    /// Meshes that morph: flags, pennants, sails, figures ([`morphs`]).
    pub(super) morphs: morphs::MorphRigs,
    /// The pennant points: node and rest model-space transform ([`pennants`]).
    pub(super) pennant_points: Vec<(usize, Mat4)>,
    /// Per scene instance (empty: every instance is drawn as is).
    pub(super) roles: Vec<Role>,
    pub(super) sink: SinkModel,
    /// Crew sockets of the model ([`crew`]).
    pub(super) crew: Arc<crew::CrewSockets>,
}

/// A loaded model before upload: its scene as built (`SceneDesc`), or with the CPU half of
/// the upload done on a worker (`SceneUpload`: mip chains, interleaved vertices;
/// [`BuiltModel::prepared`]).
#[derive(Debug)]
pub(super) struct BuiltModel<S = SceneDesc> {
    pub(super) scene: S,
    pub(super) shape: HullShape,
    pub(super) propellers: Vec<Propeller>,
    pub(super) guns: Vec<guns::GunRig>,
    pub(super) masts: Vec<masts::MastRig>,
    pub(super) surfaces: Vec<surfaces::SurfaceRig>,
    pub(super) doors: Vec<doors::DoorRig>,
    pub(super) aerials: Vec<aerials::AerialRig>,
    pub(super) fittings: fittings::FittingRigs,
    pub(super) morphs: morphs::MorphRigs,
    pub(super) pennant_points: Vec<(usize, Mat4)>,
    pub(super) roles: Vec<Role>,
    pub(super) sink: SinkModel,
    pub(super) crew: Arc<crew::CrewSockets>,
}
