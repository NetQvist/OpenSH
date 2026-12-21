//! The steps at which the chief engineer reports a supply on its own: the battery, the
//! fuel, the compressed air and the breathing air (`documentation/game/event-log.md`).

/// Percent of a supply said as it falls to them (*reference*).
const FALLING: [u32; 3] = [50, 25, 10];
/// Percent from which a falling supply counts as gone (*reference*).
const OUT: u32 = 5;
/// Percent of a supply said as it rises to them, one percent early (*reference*).
const RISING: [u32; 3] = [50, 75, 100];
/// A step said is said again only after the supply was this far (percent) on its other
/// side (*ours*: a supply hovering at a step is not repeated).
const AGAIN: f64 = 5.0;

/// A step passed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Step {
    /// Down to this many percent.
    Down(u32),
    /// Gone.
    Out,
    /// Restored to this many percent.
    Up(u32),
}

/// Follows one supply over the looks at the boat.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub(super) struct StepWatch {
    /// The supply was looked at before: the first look only tells where it stands.
    seen: bool,
    /// The lowest step said falling, and the highest rising, since the supply was last well
    /// on their other side.
    down: Option<u32>,
    up: Option<u32>,
}

impl StepWatch {
    /// The step passed since the last look, the supply now at `share` (0..1): of several
    /// passed at once the last.
    pub(super) fn look(&mut self, share: f64) -> Option<Step> {
        // Rounded far below a percent: 0.29 × 100 lies just under 29.
        let p = (share.clamp(0.0, 1.0) * 1e8).round() / 1e6;
        let at = |step: u32| f64::from(step);
        let down = |slack: f64| {
            let steps = FALLING.into_iter().chain([OUT]);
            steps.filter(|&s| p <= at(s) + slack).min()
        };
        let up = |slack: f64| {
            let steps = RISING.into_iter();
            steps.filter(|&s| p >= at(s) - 1.0 - slack).max()
        };
        let (fell, rose) = (down(0.0), up(0.0));
        if !self.seen {
            *self = Self {
                seen: true,
                down: fell,
                up: rose,
            };
            return None;
        }
        // Well past a step on its other side: it may be said again.
        if self.down.is_some_and(|d| p > at(d) + AGAIN) {
            self.down = down(AGAIN);
        }
        if self.up.is_some_and(|u| p < at(u) - 1.0 - AGAIN) {
            self.up = up(AGAIN);
        }
        if let Some(step) = fell
            && self.down.is_none_or(|d| step < d)
        {
            self.down = Some(step);
            return Some(if step == OUT {
                Step::Out
            } else {
                Step::Down(step)
            });
        }
        if let Some(step) = rose
            && self.up.is_none_or(|u| step > u)
        {
            self.up = Some(step);
            return Some(Step::Up(step));
        }
        None
    }
}

/// Whether a supply falling from `before` to `now` (0..1) passed one of its last steps, 10
/// percent or gone: the time compression drops then (`opensh::compression_watch`).
pub fn runs_out(before: f64, now: f64) -> bool {
    [FALLING[2], OUT].into_iter().any(|s| {
        let s = f64::from(s) / 100.0;
        before > s && now <= s
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn said(shares: &[f64]) -> Vec<Step> {
        let mut w = StepWatch::default();
        shares.iter().filter_map(|&s| w.look(s)).collect()
    }

    #[test]
    fn falling_and_rising_steps() {
        assert_eq!(
            said(&[1.0, 0.51, 0.5, 0.3, 0.25, 0.11, 0.1, 0.06, 0.05, 0.01, 0.0]),
            [Step::Down(50), Step::Down(25), Step::Down(10), Step::Out]
        );
        assert_eq!(
            said(&[0.2, 0.48, 0.49, 0.6, 0.74, 0.98, 0.99, 1.0]),
            [Step::Up(50), Step::Up(75), Step::Up(100)]
        );
        // Several at once: the last one passed.
        assert_eq!(said(&[1.0, 0.2]), [Step::Down(25)]);
        assert_eq!(said(&[0.1, 1.0]), [Step::Up(100)]);
    }

    #[test]
    fn the_first_look_says_nothing_and_a_hovering_supply_is_not_repeated() {
        assert_eq!(said(&[0.22, 0.21]), []);
        assert_eq!(said(&[0.22, 0.1]), [Step::Down(10)]);
        assert_eq!(said(&[0.6, 0.5, 0.52, 0.5, 0.52, 0.499]), [Step::Down(50)]);
        assert_eq!(
            said(&[0.6, 0.5, 0.6, 0.5]),
            [Step::Down(50), Step::Down(50)]
        );
    }

    #[test]
    fn the_last_steps_of_a_supply() {
        assert!(runs_out(0.101, 0.1) && runs_out(0.06, 0.05) && runs_out(0.3, 0.0));
        assert!(!runs_out(0.3, 0.2) && !runs_out(0.1, 0.09) && !runs_out(0.05, 0.2));
    }
}
