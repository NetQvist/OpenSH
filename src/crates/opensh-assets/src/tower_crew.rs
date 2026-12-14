//! The conning towers' own gun crews (OAE and GWX: `<P_20mmGB_CT1>`, `_P_20mmGB_CT2_`, …;
//! `notes/formats/anm.md`, "Mesh morphs in `.dat` files"): figures modelled into the tower
//! with a `MeshAnimation` controller but no track of their own. Their morph is the gun crew
//! clip of their gun in the crew library (*our reading* of the names): the figure
//! `P_<gun>_CT<n>` plays clip `P_<gun>`, which the library's figure `<P_<gun>_AXA>` under
//! the root `DMY_<gun>` (`Weapon_CREW.dat`) plays, on the same 440-position mesh. The clip
//! is a gun-lay clip: the guns' `ExtAnimCtl` naming it maps the gun's elevation onto it
//! (20 mm: −5..75°).

use std::sync::Arc;

use opensh_vfs::Vfs;

use crate::anim::{Driver, binding_key};
use crate::model::{AssetCache, Model};
use crate::morph::MeshMorph;

/// A tower figure playing its gun's crew clip.
#[derive(Debug, Clone, PartialEq)]
pub struct TowerCrew {
    /// The morphing part (index into [`Model::morphs`]).
    pub part: usize,
    /// The clip's morph decoded against the part's mesh.
    pub morph: Arc<MeshMorph>,
    /// The gun, lower case (`20mmgb`): the boat's gun mounts whose library name starts with
    /// it lay the figure.
    pub gun: String,
    /// The clip's value range (the model's `ExtAnimCtl` naming it), if the model has one.
    pub driver: Option<Driver>,
}

impl TowerCrew {
    /// Clip time at the gun's elevation `degrees` (0° without a driver: the clip's start).
    pub fn time_at(&self, degrees: f32) -> f64 {
        let Some(d) = self.driver else { return 0.0 };
        let span = f64::from(d.max) - f64::from(d.min);
        if span == 0.0 {
            return 0.0;
        }
        let f = ((f64::from(degrees) - f64::from(d.min)) / span).clamp(0.0, 1.0);
        f * self.morph.duration()
    }
}

/// The gun of a tower figure's node name (`<P_20mmGB_CT1>`, `_P_20mmGB_CT1_` → `20mmGB`).
pub fn gun_of(name: &str) -> Option<&str> {
    let n = binding_key(name).trim_matches('_');
    let rest = n
        .get(..2)
        .filter(|p| p.eq_ignore_ascii_case("p_"))
        .map(|_| &n[2..])?;
    let at = rest.to_ascii_lowercase().rfind("_ct")?;
    let digits = &rest[at + 3..];
    (!digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit()) && at > 0)
        .then(|| &rest[..at])
}

/// The tower figures of `model` whose gun's crew clip is in the library and fits their
/// mesh. Needs the library index (a model from [`crate::load_unit`]); empty otherwise.
pub fn tower_crews(vfs: &Vfs, cache: &mut AssetCache, model: &Model) -> Vec<TowerCrew> {
    let mut out = Vec::new();
    for (part, pm) in model.morphs.iter().enumerate() {
        if pm.own.is_some() {
            continue;
        }
        let Some(gun) = gun_of(&model.nodes[pm.node].name) else {
            continue;
        };
        let Some((path, _)) = cache
            .library
            .as_ref()
            .and_then(|l| l.find(&format!("DMY_{gun}")).cloned())
        else {
            continue;
        };
        let name = format!("P_{gun}");
        let Some(clip) = cache.clips(vfs, &path).ok().and_then(|clips| {
            clips
                .iter()
                .find(|c| c.name.eq_ignore_ascii_case(&name) && !c.morphs.is_empty())
                .cloned()
        }) else {
            continue;
        };
        let track = &clip.morphs[0];
        let base = pm.base.clone();
        let key = format!(
            "{}|{}|{}|{}",
            clip.source,
            clip.name,
            track.node,
            base.count()
        );
        let decoded = (!cache.has_morph(&key))
            .then(|| {
                crate::crew::face::clip_morph(vfs, cache, &clip, &track.node, &base.raw.positions)
            })
            .flatten();
        let Some(data) = cache.morph_data(key, || {
            let d = decoded?;
            let keys = d.keys.iter().map(|&(t, f)| (t, f as u32)).collect();
            base.data(keys, &d.frames)
        }) else {
            tracing::debug!("{name}: its morph does not fit the tower figure");
            continue;
        };
        let driver = model
            .ext_drivers
            .iter()
            .find(|(n, _)| n.eq_ignore_ascii_case(&name))
            .map(|(_, d)| *d);
        out.push(TowerCrew {
            part,
            morph: Arc::new(base.with(&clip.name, data)),
            gun: gun.to_ascii_lowercase(),
            driver,
        });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_gun_is_read_from_the_figure_name() {
        assert_eq!(gun_of("<P_20mmGB_CT1>"), Some("20mmGB"));
        assert_eq!(gun_of("_P_20mmGB_CT4_"), Some("20mmGB"));
        assert_eq!(gun_of("<P_20mmGB_AXA>"), None);
        assert_eq!(gun_of("P__CT1"), None);
        assert_eq!(gun_of("pennant1"), None);
        assert_eq!(gun_of("P_20mmGB_CT"), None);
    }
}
