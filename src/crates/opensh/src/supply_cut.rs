//! The time compression drops to 1 once as a supply of the player's boat runs out: the
//! battery, the fuel, the compressed air or the breathing air down to 10 percent, then gone
//! (*reference*; `documentation/simulation/attention.md`, "Game-side triggers"). Nothing is
//! held: the player may raise it again at once.

use opensh_sim::{SimState, TICKS_PER_SECOND};

/// The compression the cut brings.
pub(crate) const SUPPLY_CUT: u32 = 1;

/// Follows the player's supplies (0..1), looked at once a second; the first look only tells
/// where they stand.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub(crate) struct SupplyCut {
    last: Option<[f64; 4]>,
}

impl SupplyCut {
    /// Whether a supply passed one of its last steps since the last look.
    pub(crate) fn passed(&mut self, state: &SimState) -> bool {
        if !state.tick.0.is_multiple_of(u64::from(TICKS_PER_SECOND)) {
            return false;
        }
        let now = state.player().and_then(|p| {
            let s = opensh_sim::supplies::view(state, p)?;
            Some([
                state.physics.battery(p),
                s.fuel,
                s.compressed_air,
                s.oxygen_reserve,
            ])
        });
        self.look(now)
    }

    fn look(&mut self, now: Option<[f64; 4]>) -> bool {
        let last = std::mem::replace(&mut self.last, now);
        let (Some(last), Some(now)) = (last, now) else {
            return false;
        };
        last.into_iter()
            .zip(now)
            .any(|(before, now)| opensh_gamesound::events::runs_out(before, now))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_supply_running_out_cuts_the_compression_once() {
        let mut w = SupplyCut::default();
        let full = [1.0; 4];
        assert!(!w.look(Some([0.08, 1.0, 1.0, 1.0])), "the first look");
        assert!(!w.look(Some(full)));
        for i in 0..4 {
            let at = |v: f64| {
                let mut s = full;
                s[i] = v;
                Some(s)
            };
            assert!(!w.look(at(0.11)));
            assert!(w.look(at(0.1)), "supply {i} down to 10 %");
            assert!(!w.look(at(0.09)));
            assert!(w.look(at(0.05)), "supply {i} gone");
            assert!(!w.look(at(0.0)));
            assert!(!w.look(Some(full)), "restored");
        }
        assert!(!w.look(None), "no boat");
    }
}
