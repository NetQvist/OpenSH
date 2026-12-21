//! The animations of the items on screen (`documentation/ui/pipeline.md`, "Animations"):
//! show and hide fades, a list's reveal, a value selector's scrambled text, typed and
//! counted texts. The rules are in [`crate::widgets`] (`widgets/motion.rs`); this keeps
//! their clocks, advanced by [`UiState::tick`]. None of them holds input back:
//! [`UiState::finish_animations`] ends them all at once (a press or key does so).

use std::borrow::Cow;
use std::collections::HashMap;

use opensh_formats::menu::ItemId;

use super::UiState;
use crate::widgets;

/// An item fading in or out.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Fade {
    /// 0 (clear) ..= 1 (full).
    alpha: f32,
    /// Alpha per second: `1 / time`, negative for a hide.
    rate: f32,
}

/// A value selector's scrambled text.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Scramble {
    /// Steps still to show (the count running down).
    steps: u32,
    /// Seconds into the current step.
    since: f32,
    /// The current letter shift.
    shift: u8,
    /// The next draw's seed.
    seed: u64,
}

/// A text shown in part while it animates.
#[derive(Debug, Clone, Copy, PartialEq)]
enum TextAnim {
    /// Typed: its characters appear one by one; `chars` of them in all.
    Typed { elapsed: f32, chars: usize },
    /// Its first number counts up from `from` to its value.
    CountUp { elapsed: f32, from: i64 },
}

impl TextAnim {
    fn done(&self) -> bool {
        match *self {
            TextAnim::Typed { elapsed, chars } => widgets::typed_chars(elapsed) >= chars,
            TextAnim::CountUp { elapsed, .. } => elapsed >= widgets::COUNT_UP_SECONDS,
        }
    }
}

/// The animations running on a page set.
#[derive(Debug, Clone, Default)]
pub(super) struct Animations {
    fades: HashMap<ItemId, Fade>,
    /// Lists revealing their rows: (seconds in, length).
    reveals: HashMap<ItemId, (f32, f32)>,
    scrambles: HashMap<ItemId, Scramble>,
    texts: HashMap<ItemId, TextAnim>,
    /// Scrambles started so far (each draws from its own seed).
    scrambled: u64,
}

impl Animations {
    pub(super) fn is_empty(&self) -> bool {
        self.fades.is_empty()
            && self.reveals.is_empty()
            && self.scrambles.is_empty()
            && self.texts.is_empty()
    }
}

impl UiState {
    /// Shows or hides an item over `seconds`: its alpha moves at `1 / seconds` per second
    /// (negative for a hide) from where it is towards full or clear, and a hidden item is
    /// hidden once clear. `None` or no time switches at once ([`UiState::set_visible`]).
    pub fn show(&mut self, id: ItemId, on: bool, seconds: Option<f32>) {
        let Some(time) = seconds.filter(|&t| t > 0.0) else {
            self.set_visible(id, on);
            return;
        };
        let alpha = if self.hidden.contains(&id) {
            0.0
        } else {
            self.alpha(id)
        };
        if on {
            self.hidden.remove(&id);
            if alpha < 1.0 {
                self.anim.fades.insert(
                    id,
                    Fade {
                        alpha,
                        rate: 1.0 / time,
                    },
                );
            }
        } else if self.hidden.contains(&id) {
            self.anim.fades.remove(&id);
        } else {
            self.anim.fades.insert(
                id,
                Fade {
                    alpha,
                    rate: -1.0 / time,
                },
            );
        }
    }

    /// An item's own alpha (0..=1): below 1 while it fades in or out ([`UiState::show`]).
    /// Drawing multiplies it down the subtree.
    pub fn alpha(&self, id: ItemId) -> f32 {
        self.anim.fades.get(&id).map_or(1.0, |f| f.alpha)
    }

    /// Starts a list's reveal of `seconds`: its rows show only in the last part of it
    /// ([`widgets::list_reveal_alpha`]).
    pub fn reveal_list(&mut self, id: ItemId, seconds: f32) {
        if seconds > 0.0 {
            self.anim.reveals.insert(id, (0.0, seconds));
        }
    }

    /// The alpha of a list's rows (1 unless it is revealing them).
    pub fn list_alpha(&self, id: ItemId) -> f32 {
        self.anim
            .reveals
            .get(&id)
            .map_or(1.0, |&(t, len)| widgets::list_reveal_alpha(t, len))
    }

    /// Starts a value selector's scrambled text: [`widgets::SCRAMBLE_STEPS`] steps of
    /// [`widgets::SCRAMBLE_STEP_SECONDS`], each with a new letter shift.
    pub fn scramble(&mut self, id: ItemId) {
        self.anim.scrambled += 1;
        let seed = u64::from(id.0) << 32 | (self.anim.scrambled & 0xFFFF_FFFF);
        let (shift, seed) = widgets::scramble_shift(seed);
        self.anim.scrambles.insert(
            id,
            Scramble {
                steps: widgets::SCRAMBLE_STEPS,
                since: 0.0,
                shift,
                seed,
            },
        );
    }

    /// The scrambled steps a selector still shows (0 when its text is plain).
    pub fn scramble_steps(&self, id: ItemId) -> u32 {
        self.anim.scrambles.get(&id).map_or(0, |s| s.steps)
    }

    /// What a value selector shows for its value `text`: scrambled while it runs.
    pub fn selector_text<'a>(&self, id: ItemId, text: &'a str) -> Cow<'a, str> {
        match self.anim.scrambles.get(&id) {
            Some(s) => Cow::Owned(widgets::scrambled(text, s.shift)),
            None => Cow::Borrowed(text),
        }
    }

    /// Types an item's text in: its `chars` characters appear one by one
    /// ([`widgets::TYPED_CHARS_PER_SECOND`]).
    pub fn type_text(&mut self, id: ItemId, chars: usize) {
        if chars > 0 {
            self.anim.texts.insert(
                id,
                TextAnim::Typed {
                    elapsed: 0.0,
                    chars,
                },
            );
        }
    }

    /// Counts the first number of an item's text up from `from` to its value
    /// ([`widgets::COUNT_UP_SECONDS`]).
    pub fn count_up(&mut self, id: ItemId, from: i64) {
        self.anim
            .texts
            .insert(id, TextAnim::CountUp { elapsed: 0.0, from });
    }

    /// What an item shows for its text `full` while it is typed or counted.
    pub fn shown_text<'a>(&self, id: ItemId, full: &'a str) -> Cow<'a, str> {
        match self.anim.texts.get(&id) {
            Some(&TextAnim::Typed { elapsed, .. }) => Cow::Borrowed(widgets::typed(full, elapsed)),
            Some(&TextAnim::CountUp { elapsed, from }) => {
                Cow::Owned(widgets::counted_up(full, from, elapsed))
            }
            None => Cow::Borrowed(full),
        }
    }

    /// True while any animation runs.
    pub fn animating(&self) -> bool {
        !self.anim.is_empty()
    }

    /// Ends every animation at once, as at its end: faded-in items full, faded-out items
    /// hidden, lists revealed, texts plain and whole. Input during an animation does this
    /// and is taken as usual.
    pub fn finish_animations(&mut self) {
        for (id, f) in std::mem::take(&mut self.anim.fades) {
            if f.rate < 0.0 {
                self.hidden.insert(id);
            }
        }
        self.anim.reveals.clear();
        self.anim.scrambles.clear();
        self.anim.texts.clear();
    }

    /// Advances the animations by `dt` seconds; those at their end stop.
    pub(super) fn tick_animations(&mut self, dt: f32) {
        if self.anim.is_empty() {
            return;
        }
        let mut gone = Vec::new();
        self.anim.fades.retain(|&id, f| {
            f.alpha = (f.alpha + f.rate * dt).clamp(0.0, 1.0);
            if f.rate < 0.0 && f.alpha <= 0.0 {
                gone.push(id);
                return false;
            }
            !(f.rate > 0.0 && f.alpha >= 1.0)
        });
        self.hidden.extend(gone);
        self.anim.reveals.retain(|_, (t, len)| {
            *t += dt;
            *t < *len
        });
        self.anim.scrambles.retain(|_, s| {
            s.since += dt;
            while s.since >= widgets::SCRAMBLE_STEP_SECONDS && s.steps > 0 {
                s.since -= widgets::SCRAMBLE_STEP_SECONDS;
                s.steps -= 1;
                let (shift, seed) = widgets::scramble_shift(s.seed);
                s.shift = shift;
                s.seed = seed;
            }
            s.steps > 0
        });
        self.anim.texts.retain(|_, a| {
            match a {
                TextAnim::Typed { elapsed, .. } | TextAnim::CountUp { elapsed, .. } => {
                    *elapsed += dt;
                }
            }
            !a.done()
        });
    }

    /// Stops a fade of `id` (a switch at once replaces it).
    pub(super) fn stop_fade(&mut self, id: ItemId) {
        self.anim.fades.remove(&id);
    }
}
