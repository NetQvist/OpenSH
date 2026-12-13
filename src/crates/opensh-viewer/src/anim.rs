//! Animation playback for the shown model (`documentation/rendering/animation.md`): the model's clips
//! grouped by name (a clip bound on two mounted guns plays on both), the current clip and
//! time, and writing the posed part transforms into the scene's instances through the
//! importer's part → instance map. Meshes are never re-uploaded.

use std::sync::Arc;

use anyhow::{Result, bail};
use opensh_assets::anim::Wrap;
use opensh_assets::{Model, Part, Pose};
use opensh_render::import::ModelInstances;
use opensh_render::{DrawInstance, InstanceDesc};

/// Bindings that share a clip name.
#[derive(Debug, Clone)]
struct ClipGroup {
    name: String,
    /// Indices into `Model::animations`.
    bindings: Vec<usize>,
    /// Longest duration of the group's clips (seconds).
    duration: f64,
}

/// Plays the clips of one model.
#[derive(Debug)]
pub struct Animator {
    /// The model's hierarchy and bindings (parts without mesh data).
    rig: Model,
    pose: Pose,
    instances: ModelInstances,
    clips: Vec<ClipGroup>,
    current: usize,
    /// Seconds into the current clip.
    time: f64,
    /// Advancing with the frame time.
    pub playing: bool,
}

impl Animator {
    /// Playback for `model`, whose parts went to `instances`. `None` without clips.
    pub fn new(model: &Model, instances: ModelInstances) -> Option<Self> {
        let mut clips: Vec<ClipGroup> = Vec::new();
        for (i, b) in model.animations.iter().enumerate() {
            let duration = b.clip.duration();
            match clips
                .iter_mut()
                .find(|g| g.name.eq_ignore_ascii_case(&b.clip.name))
            {
                Some(g) => {
                    g.bindings.push(i);
                    g.duration = g.duration.max(duration);
                }
                None => clips.push(ClipGroup {
                    name: b.clip.name.clone(),
                    bindings: vec![i],
                    duration,
                }),
            }
        }
        if clips.is_empty() {
            return None;
        }
        // Keep only what posing needs: no mesh data.
        let rig = Model {
            parts: model
                .parts
                .iter()
                .map(|p| Part {
                    name: p.name.clone(),
                    node: p.node,
                    transform: p.transform,
                    mesh: Arc::default(),
                })
                .collect(),
            nodes: model.nodes.clone(),
            animations: model.animations.clone(),
            ..Model::default()
        };
        Some(Self {
            pose: Pose::new(&rig),
            rig,
            instances,
            clips,
            current: 0,
            time: 0.0,
            playing: false,
        })
    }

    /// Clip names, in binding order.
    pub fn names(&self) -> impl Iterator<Item = &str> {
        self.clips.iter().map(|g| g.name.as_str())
    }

    /// Selects the clip named `name` (case-insensitive) and rewinds.
    pub fn select(&mut self, name: &str) -> Result<()> {
        match self
            .clips
            .iter()
            .position(|g| g.name.eq_ignore_ascii_case(name))
        {
            Some(i) => {
                self.current = i;
                self.time = 0.0;
                Ok(())
            }
            None => {
                let names: Vec<&str> = self.names().collect();
                bail!(
                    "no clip {name:?} on this model; clips: {}",
                    names.join(", ")
                )
            }
        }
    }

    /// Steps to the previous (`-1`) or next (`+1`) clip, wrapping, and rewinds.
    pub fn step_clip(&mut self, delta: isize) {
        let n = self.clips.len() as isize;
        self.current = (self.current as isize + delta).rem_euclid(n) as usize;
        self.time = 0.0;
    }

    /// Jumps to `seconds` into the current clip (clamped to the clip).
    pub fn set_time(&mut self, seconds: f64) {
        self.time = Wrap::Clamp.apply(seconds, self.clips[self.current].duration);
    }

    /// Advances by `dt` seconds when playing, looping at the clip's end.
    pub fn advance(&mut self, dt: f64) {
        if self.playing {
            self.time = Wrap::Loop.apply(self.time + dt, self.clips[self.current].duration);
        }
    }

    /// Poses the model: rest pose, then every binding of the current clip at the current
    /// time.
    fn pose(&mut self) {
        self.pose.reset(&self.rig);
        for &b in &self.clips[self.current].bindings {
            self.pose.apply(&self.rig.animations[b], self.time);
        }
        self.pose.compose(&self.rig);
    }

    /// Writes the current pose into uploaded instances.
    pub fn apply(&mut self, instances: &mut [DrawInstance]) {
        self.pose();
        self.instances
            .update(self.pose.part_transforms(&self.rig), instances);
    }

    /// Writes the current pose into a scene description (before upload).
    pub fn apply_desc(&mut self, instances: &mut [InstanceDesc]) {
        self.pose();
        self.instances
            .update_desc(self.pose.part_transforms(&self.rig), instances);
    }

    /// One status line: clip, time, state.
    pub fn describe(&self) -> String {
        let g = &self.clips[self.current];
        format!(
            "clip {}/{} {} {:.2} / {:.2} s {}",
            self.current + 1,
            self.clips.len(),
            g.name,
            self.time,
            g.duration,
            if self.playing { "playing" } else { "paused" }
        )
    }
}
