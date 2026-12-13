//! Typed controller bodies (`notes/formats/controllers/README.md`, with the per-extension schemas in
//! `notes/formats/sim/README.md zon.md dsd.md val.md cam.md` and the tracks in `anm.md`).
//!
//! [`scene::Controller`](crate::scene::Controller) keeps type-6 bodies raw; [`decode`] turns
//! them into a [`ControllerBody`]:
//!
//! - **property trees** (159 classes) decoded with the schemas transcribed from the notes
//!   ([`PropertyTree`], typed access via [`PropertyTree::get`] and the `Value::as_*`
//!   accessors). The encoding is not self-describing, so the schema drives the decoding;
//!   anything the schema does not cover (unknown class, unknown property, unexpected size)
//!   is decoded heuristically and reported in [`PropertyTree::diagnostics`], never fatal;
//! - `LipsSyncMng` lip-sync keys, `AnimationObject` and keyframe tracks (layouts from the
//!   notes; tracks are recognised by subtype 0/1/2/4/5 when the body is not a property tree,
//!   which also covers the few mod tracks that carry a class name);
//! - `StateMachineClass` and other non-tree bodies, kept raw (layout Unknown).
//!
//! Value meanings are not interpreted here: names are the file's, units are only those the
//! notes confirm (see the notes per class).

mod schema;
mod schema_table;
mod special;
mod tree;
mod value;

pub use special::{
    AnimationBinding, AnimationObject, LipSyncKey, LipSyncPhrase, MorphFrame, MorphFrames,
    MorphKey, MorphTrack, PositionKey, RotationKey, ScalarKey, Track, TrackKeys, TransformTrack,
};
pub use value::{Diagnostic, DiagnosticKind, Property, PropertyTree, Rgba, Value};

use crate::FormatError;
use crate::scene::Controller;

/// Class name of the lip-sync key controller.
pub const LIP_SYNC_CLASS: &str = "LipsSyncMng";
/// Class name of the animation (track list) controller.
pub const ANIMATION_OBJECT_CLASS: &str = "AnimationObject";
/// Class name of the state-machine graph controller (layout Unknown).
pub const STATE_MACHINE_CLASS: &str = "StateMachineClass";

/// Type-10 subtypes of keyframe tracks (`anm.md`; 0 = scalar track, `notes/formats/controllers/README.md`).
pub const TRACK_SUBTYPES: [u32; 5] = [0, 1, 2, 4, 5];

/// A decoded controller body.
#[derive(Debug, Clone, PartialEq)]
pub enum ControllerBody {
    /// The controller has no data record (the marker classes such as `Sun` or
    /// `GlobalWind`, and a few mod controllers).
    NoData,
    /// A property tree (possibly with diagnostics).
    Tree(PropertyTree),
    /// `LipsSyncMng`: one phrase per data record.
    LipSync(Vec<LipSyncPhrase>),
    /// `AnimationObject`.
    AnimationObject(AnimationObject),
    /// Keyframe track (subtype 0/1/2/4/5, usually with an empty class name).
    Track(Track),
    /// `StateMachineClass` body, layout Unknown.
    StateMachine(Vec<u8>),
    /// A body without the property-tree framing that is not a track either (broken mod
    /// bodies); kept as is.
    Raw(Vec<u8>),
}

impl ControllerBody {
    /// The property tree, if this is one.
    pub fn tree(&self) -> Option<&PropertyTree> {
        match self {
            ControllerBody::Tree(t) => Some(t),
            _ => None,
        }
    }
}

/// Decodes the data records of a controller.
///
/// Property trees never fail (deviations become diagnostics). Errors are reserved for
/// lip-sync, animation-object and track bodies that break their documented layout, and for
/// such controllers with an unexpected number of data records.
pub fn decode(c: &Controller) -> Result<ControllerBody, FormatError> {
    let Some(first) = c.data.first() else {
        return Ok(ControllerBody::NoData);
    };
    if c.class == LIP_SYNC_CLASS {
        return c
            .data
            .iter()
            .map(|d| special::decode_lip_sync(&d.body))
            .collect::<Result<_, _>>()
            .map(ControllerBody::LipSync);
    }
    let single = || {
        if c.data.len() > 1 {
            return Err(FormatError::invalid(
                0,
                format!(
                    "class `{}`: {} data records, expected 1",
                    c.class,
                    c.data.len()
                ),
            ));
        }
        Ok(&first.body[..])
    };
    match c.class.as_str() {
        ANIMATION_OBJECT_CLASS => {
            special::decode_animation_object(single()?).map(ControllerBody::AnimationObject)
        }
        STATE_MACHINE_CLASS => Ok(ControllerBody::StateMachine(single()?.to_vec())),
        class => {
            if let Some(mut t) = tree::decode_tree(class, &first.body) {
                if c.data.len() > 1 {
                    t.diagnostics.push(Diagnostic {
                        path: String::new(),
                        offset: 0,
                        kind: DiagnosticKind::ExtraRecords(c.data.len() - 1),
                    });
                }
                return Ok(ControllerBody::Tree(t));
            }
            // Tracks: empty class name, or a track subtype (mods name some tracks, e.g.
            // `PositionKeyFrames` with subtype 1).
            if class.is_empty() || TRACK_SUBTYPES.contains(&c.sub) {
                return special::decode_track(single()?).map(ControllerBody::Track);
            }
            tracing::debug!(class, "controller body without property-tree framing");
            Ok(ControllerBody::Raw(first.body.clone()))
        }
    }
}

/// True if the notes give a property-tree schema for `class`.
pub fn has_schema(class: &str) -> bool {
    schema::schemas().get(class).is_some()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::container::ObjectId;
    use crate::scene::ControllerData;

    fn controller(class: &str, sub: u32, bodies: Vec<Vec<u8>>) -> Controller {
        Controller {
            id: ObjectId(1),
            sub,
            target: ObjectId(2),
            unknown16: 0,
            class: class.into(),
            data: bodies
                .into_iter()
                .map(|body| ControllerData { sub: 0, body })
                .collect(),
        }
    }

    #[test]
    fn dispatch() {
        assert_eq!(
            decode(&controller("Sun", u32::MAX, vec![])).unwrap(),
            ControllerBody::NoData
        );
        let lip = [b"a\0".as_slice(), &[0; 4], &8i32.to_le_bytes()].concat();
        let ControllerBody::LipSync(p) = decode(&controller(
            LIP_SYNC_CLASS,
            u32::MAX,
            vec![lip.clone(), lip],
        ))
        .unwrap() else {
            panic!()
        };
        assert_eq!(p.len(), 2);
        assert!(matches!(
            decode(&controller(STATE_MACHINE_CLASS, u32::MAX, vec![vec![1, 2]])).unwrap(),
            ControllerBody::StateMachine(_)
        ));
        let track = [4u16.to_le_bytes(), 0u16.to_le_bytes()].concat();
        let track = [track, vec![0; 72]].concat();
        assert!(matches!(
            decode(&controller("", 4, vec![track.clone()])).unwrap(),
            ControllerBody::Track(_)
        ));
        assert!(decode(&controller("", 4, vec![track.clone(), track])).is_err());

        let body = tree::tests::body("VisibleUnderWater", &[tree::tests::prop("Under", &[1])]);
        let c = controller("VisibleUnderWater", u32::MAX, vec![body.clone(), body]);
        let t = decode(&c).unwrap();
        let t = t.tree().unwrap();
        assert_eq!(t.get("Under").and_then(Value::as_bool), Some(true));
        assert_eq!(t.diagnostics[0].kind, DiagnosticKind::ExtraRecords(1));
        assert_eq!(
            decode(&controller("Caustics", u32::MAX, vec![vec![1, 2, 3]])).unwrap(),
            ControllerBody::Raw(vec![1, 2, 3])
        );
        assert!(has_schema("Caustics"));
        assert!(!has_schema("NoSuchClass"));
    }
}
