//! What a depth charge going off shows over time (`documentation/rendering/effects/particles.md`,
//! "Effects from the data"): the data's blast and the sea's answer
//! (`opensh_fxdata::data_effects`), or OpenSH's own where the data set has none. Shared by
//! the game (`opensh_present::effects`) and the viewer's `--charge`.

use opensh_render::PointEffectKind;

use crate::data_effects::ChargeEffects;

/// Below this depth a depth charge makes a low boil instead of a column (metres).
/// *Guess* from period accounts of shallow and deep settings.
pub const COLUMN_DEPTH: f64 = 40.0;
/// Below this depth a depth charge raises no dome (metres). *Guess.*
pub const DOME_DEPTH: f64 = 90.0;
/// Charges deeper than this show nothing on the surface (metres). *Guess.*
pub const SILENT_DEPTH: f64 = 200.0;
/// A depth charge's strength relative to a torpedo warhead: 290 lb (about 130 kg) of
/// amatol against about 280 kg (historical, `notes/history/convoy-escort-practice.md`,
/// `torpedoes.md`). The event's data strength is not compared with the torpedo's (other
/// units per weapon file).
pub const DEPTH_CHARGE_STRENGTH: f32 = 0.5;
/// How far under its entry a launched charge's bubbles from the data start (metres).
/// *Our choice*: just under the splash.
pub const CHARGE_BUBBLES_DEPTH: f64 = 2.0;
/// One part of what a depth charge shows ([`depth_charge_bursts`]).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ChargeBurst {
    /// What.
    pub kind: PointEffectKind,
    /// Its strength (the renderer's scale grows with the cube root).
    pub strength: f32,
    /// Seconds after the charge went off.
    pub delay: f64,
    /// True: on the sea above the charge; false: at the charge, under water.
    pub on_surface: bool,
}

/// What a depth charge exploding at `depth` metres shows.
///
/// With the data's effects (`charges`): its `under_explosion` at the charge at once, and its
/// `water_explosion` on the sea above when the shock arrives (0.1 s + depth / 150 m/s),
/// at the data's size down to [`COLUMN_DEPTH`], shrinking to 0.4 of it at [`DOME_DEPTH`],
/// none deeper (*our rule*: the data has one effect for every depth).
///
/// Without them, OpenSH's own: the blast under water at once (flash, gas bubble, rising
/// bubbles; never a fireball), then on the sea above it a white dome (shallower than
/// [`DOME_DEPTH`]) and a column (shallower than [`COLUMN_DEPTH`]) or a low boil (down to
/// [`SILENT_DEPTH`]), lower and later the deeper the charge. Heights and delays are
/// *guesses* in the spirit of period films: a shallow charge throws a column some 40 m
/// high a second after the dome, a deep one only a boil seconds later. Dome 8 m ×
/// e^(−depth / 25 m) after 0.1 s + depth / 150 m/s; column 6 + 34 × (1 − depth / 40 m)² m
/// and boil 6 m → 1.2 m at 200 m, both after 0.4 s + depth / 12 m/s (the gas rising).
///
/// Either way, a charge down to [`COLUMN_DEPTH`] also rings the sea above it (OpenSH's own
/// shock ring at strength 0.5, with the dome's delay; the data links none).
pub fn depth_charge_bursts(depth: f64, charges: Option<&ChargeEffects>) -> Vec<ChargeBurst> {
    let d = depth.max(0.0);
    if let Some(c) = charges
        && let (Some(under), Some(water)) = (c.under_explosion, c.water_explosion)
    {
        let mut out = vec![ChargeBurst {
            kind: PointEffectKind::Data(under),
            strength: 1.0,
            delay: 0.0,
            on_surface: false,
        }];
        if d <= DOME_DEPTH {
            let fade = ((d - COLUMN_DEPTH) / (DOME_DEPTH - COLUMN_DEPTH)).clamp(0.0, 1.0);
            out.push(ChargeBurst {
                kind: PointEffectKind::Data(water),
                strength: (1.0 - 0.6 * fade) as f32,
                delay: 0.1 + d / 150.0,
                on_surface: true,
            });
        }
        push_ring(&mut out, d);
        return out;
    }
    let mut out = vec![ChargeBurst {
        kind: PointEffectKind::UnderwaterBlast,
        strength: DEPTH_CHARGE_STRENGTH,
        delay: 0.0,
        on_surface: false,
    }];
    // Strength for a height `h` m of an effect `reference` m high at strength 1.
    let of_height = |h: f64, reference: f64| (h / reference).powi(3) as f32;
    if d <= DOME_DEPTH {
        out.push(ChargeBurst {
            kind: PointEffectKind::Dome,
            strength: of_height(8.0 * (-d / 25.0).exp(), 10.0),
            delay: 0.1 + d / 150.0,
            on_surface: true,
        });
    }
    let rising = 0.4 + d / 12.0;
    if d <= COLUMN_DEPTH {
        let h = 6.0 + 34.0 * (1.0 - d / COLUMN_DEPTH).powi(2);
        out.push(ChargeBurst {
            kind: PointEffectKind::WaterColumn,
            strength: of_height(h, 45.0),
            delay: rising,
            on_surface: true,
        });
    } else if d <= SILENT_DEPTH {
        let fade = (SILENT_DEPTH - d) / (SILENT_DEPTH - COLUMN_DEPTH);
        out.push(ChargeBurst {
            kind: PointEffectKind::ShellSplash,
            strength: of_height(6.0 * (0.2 + 0.8 * fade), 18.0),
            delay: rising,
            on_surface: true,
        });
    }
    push_ring(&mut out, d);
    out
}

/// OpenSH's own shock ring on the sea above a charge down to [`COLUMN_DEPTH`], with the
/// sea's answer (same delay as the dome: 0.1 s + depth / 150 m/s). The data has no ring for
/// charges. Strength [`DEPTH_CHARGE_STRENGTH`].
fn push_ring(out: &mut Vec<ChargeBurst>, d: f64) {
    if d <= COLUMN_DEPTH {
        out.push(ChargeBurst {
            kind: PointEffectKind::ShockRing,
            strength: DEPTH_CHARGE_STRENGTH,
            delay: 0.1 + d / 150.0,
            on_surface: true,
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use opensh_render::DataEffectId;

    #[test]
    fn a_shallow_charge_rings_the_sea_once_with_or_without_the_data() {
        let c = ChargeEffects {
            under_explosion: Some(DataEffectId(3)),
            water_explosion: Some(DataEffectId(2)),
            ..ChargeEffects::default()
        };
        for charges in [None, Some(&c)] {
            let rings = |d: f64| {
                depth_charge_bursts(d, charges)
                    .into_iter()
                    .filter(|b| b.kind == PointEffectKind::ShockRing)
                    .collect::<Vec<_>>()
            };
            let r = rings(30.0);
            assert_eq!(r.len(), 1);
            assert!(r[0].on_surface);
            assert!((r[0].strength - DEPTH_CHARGE_STRENGTH).abs() < 1e-6);
            assert!((r[0].delay - (0.1 + 30.0 / 150.0)).abs() < 1e-9);
            assert_eq!(rings(COLUMN_DEPTH).len(), 1);
            assert!(rings(COLUMN_DEPTH + 1.0).is_empty());
        }
    }

    #[test]
    fn the_data_s_blast_and_answer_replace_our_own() {
        let c = ChargeEffects {
            under_explosion: Some(DataEffectId(3)),
            water_explosion: Some(DataEffectId(2)),
            ..ChargeEffects::default()
        };
        let shallow = depth_charge_bursts(20.0, Some(&c));
        assert_eq!(shallow.len(), 3);
        assert_eq!(shallow[2].kind, PointEffectKind::ShockRing);
        assert_eq!(shallow[0].kind, PointEffectKind::Data(DataEffectId(3)));
        assert!(!shallow[0].on_surface && shallow[0].delay == 0.0);
        assert_eq!(shallow[1].kind, PointEffectKind::Data(DataEffectId(2)));
        assert!(shallow[1].on_surface && shallow[1].strength == 1.0);
        // Deeper the sea's answer shrinks, below the dome depth it is gone.
        assert!(depth_charge_bursts(70.0, Some(&c))[1].strength < 1.0);
        assert_eq!(depth_charge_bursts(150.0, Some(&c)).len(), 1);
        assert_eq!(depth_charge_bursts(70.0, Some(&c)).len(), 2);
        // Without the data's effects: our own.
        assert_eq!(
            depth_charge_bursts(20.0, None)[0].kind,
            PointEffectKind::UnderwaterBlast
        );
    }
}
