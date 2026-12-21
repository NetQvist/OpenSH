//! Which of its own marks the engine draws over an optic's view, per data set
//! (`documentation/game/periscope-and-tdc.md`, "Engine-drawn reticle"): the centre cross,
//! the graduations, the relative-bearing scale, the lock marker and the stadimeter line.
//! A data set whose optic pages carry their own reticle art hides some or all of them
//! (profile `[OPTICS] EngineReticle`, read by `opensh::profile::engine_reticle`). Both
//! the layout HUD ([`super::Hud::set_engine_reticle`]) and the overlay HUD
//! (`opensh_hud::periscope::draw_optic`) honour it.

/// The engine-drawn marks an optic shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EngineReticle {
    /// The centre cross: the horizontal line across the view and the vertical post.
    pub centre: bool,
    /// The graduation ticks and their numbers along both rulers.
    pub graduations: bool,
    /// The relative-bearing scale along the top of the view and its pointer.
    pub bearing_scale: bool,
    /// The brackets round the locked target.
    pub lock: bool,
    /// The stadimeter line and its reading while measuring.
    pub stadimeter: bool,
}

/// The part names of [`EngineReticle::from_names`], in its field order.
pub const PART_NAMES: [&str; 5] = ["centre", "graduations", "bearing", "lock", "stadimeter"];

impl EngineReticle {
    /// Every mark.
    pub const ALL: EngineReticle = EngineReticle {
        centre: true,
        graduations: true,
        bearing_scale: true,
        lock: true,
        stadimeter: true,
    };
    /// No mark.
    pub const NONE: EngineReticle = EngineReticle {
        centre: false,
        graduations: false,
        bearing_scale: false,
        lock: false,
        stadimeter: false,
    };

    /// The marks a profile list names: `all`, `none`, or any of [`PART_NAMES`] (case
    /// ignored; an empty list is `none`). An unknown name is an error naming it, so the
    /// caller keeps its default rather than drop marks on a typing slip.
    pub fn from_names<'a>(names: impl IntoIterator<Item = &'a str>) -> Result<Self, String> {
        let mut out = EngineReticle::NONE;
        for name in names {
            let name = name.trim().to_ascii_lowercase();
            match name.as_str() {
                "" | "none" => {}
                "all" => out = EngineReticle::ALL,
                "centre" => out.centre = true,
                "graduations" => out.graduations = true,
                "bearing" => out.bearing_scale = true,
                "lock" => out.lock = true,
                "stadimeter" => out.stadimeter = true,
                other => return Err(other.to_string()),
            }
        }
        Ok(out)
    }

    /// Whether any mark shows.
    pub fn any(self) -> bool {
        self != EngineReticle::NONE
    }
}

impl Default for EngineReticle {
    /// Every mark (the stock look).
    fn default() -> Self {
        EngineReticle::ALL
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn profile_lists_name_the_parts() {
        assert_eq!(EngineReticle::from_names(["all"]), Ok(EngineReticle::ALL));
        assert_eq!(EngineReticle::from_names(["None"]), Ok(EngineReticle::NONE));
        assert_eq!(
            EngineReticle::from_names(std::iter::empty()),
            Ok(EngineReticle::NONE)
        );
        let gwx_like = EngineReticle::from_names(["centre", " Stadimeter "]).unwrap();
        assert_eq!(
            gwx_like,
            EngineReticle {
                centre: true,
                stadimeter: true,
                ..EngineReticle::NONE
            }
        );
        assert!(gwx_like.any() && !EngineReticle::NONE.any());
        for (i, name) in PART_NAMES.iter().enumerate() {
            let one = EngineReticle::from_names([*name]).unwrap();
            let set = [
                one.centre,
                one.graduations,
                one.bearing_scale,
                one.lock,
                one.stadimeter,
            ];
            assert_eq!(set.iter().filter(|b| **b).count(), 1, "{name}");
            assert!(set[i], "{name}");
        }
        assert_eq!(
            EngineReticle::from_names(["centre", "crosshair"]),
            Err("crosshair".to_string())
        );
        assert_eq!(EngineReticle::default(), EngineReticle::ALL);
    }
}
