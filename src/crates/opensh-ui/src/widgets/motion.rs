//! The interface's small animations as pure rules (`documentation/ui/pipeline.md`,
//! "Animations"): a list's reveal, a value selector's scrambled text, the ease of moves,
//! a typed text and a number counting up. [`crate::state::UiState`] keeps their clocks;
//! drawing reads them. All are presentation only: input is never held back by them.

use crate::draw::DrawCmd;

/// Length of a list's reveal timer, seconds (*guess*: the front-end page fade's 0.2 s).
pub const LIST_REVEAL_SECONDS: f32 = 0.2;
/// Share of the reveal timer before a list's rows show (*reference*: the rows show only in
/// the last 20 % of it).
pub const LIST_REVEAL_HIDDEN: f32 = 0.8;
/// Steps of a value selector's scrambled text (*guess*).
pub const SCRAMBLE_STEPS: u32 = 6;
/// Seconds per step of the scrambled text, each with a new letter shift (*ours*: about
/// every third frame at 60 frames a second, written as time).
pub const SCRAMBLE_STEP_SECONDS: f32 = 0.05;
/// Characters per second of a typed title (*guess*).
pub const TYPED_CHARS_PER_SECOND: f32 = 30.0;
/// Seconds a number takes to count up to its value (the career calendar; *guess*).
pub const COUNT_UP_SECONDS: f32 = 1.0;

/// The alpha (0..=1) of a list's rows `elapsed` seconds into a reveal of `length` seconds:
/// none before [`LIST_REVEAL_HIDDEN`] of it, then rising to full at its end.
pub fn list_reveal_alpha(elapsed: f32, length: f32) -> f32 {
    if length <= 0.0 {
        return 1.0;
    }
    let p = (elapsed / length).clamp(0.0, 1.0);
    ((p - LIST_REVEAL_HIDDEN) / (1.0 - LIST_REVEAL_HIDDEN)).clamp(0.0, 1.0)
}

/// `text` as a scrambled step shows it: lower case, each letter moved `shift` places on
/// in the alphabet (wrapping); other characters stay.
pub fn scrambled(text: &str, shift: u8) -> String {
    let k = shift % 26;
    text.chars()
        .map(|c| {
            if c.is_ascii_alphabetic() {
                let i = c.to_ascii_lowercase() as u8 - b'a';
                char::from(b'a' + (i + k) % 26)
            } else {
                c.to_lowercase().next().unwrap_or(c)
            }
        })
        .collect()
}

/// A letter shift (1..=25) drawn from `seed`, and the seed for the next draw (a
/// SplitMix64 step: deterministic, no shared generator).
pub fn scramble_shift(seed: u64) -> (u8, u64) {
    let next = seed.wrapping_add(0x9E37_79B9_7F4A_7C15);
    let mut z = next;
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^= z >> 31;
    ((z % 25) as u8 + 1, next)
}

/// The ease of page and control moves: smoothstep of the share `t` (0..=1) of the move's
/// time (*guess*).
pub fn ease(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Characters of a typed text shown `elapsed` seconds in ([`TYPED_CHARS_PER_SECOND`]).
pub fn typed_chars(elapsed: f32) -> usize {
    (elapsed.max(0.0) * TYPED_CHARS_PER_SECOND) as usize
}

/// The first `typed_chars(elapsed)` characters of `text`.
pub fn typed(text: &str, elapsed: f32) -> &str {
    let n = typed_chars(elapsed);
    text.char_indices()
        .nth(n)
        .map_or(text, |(at, _)| &text[..at])
}

/// `text` with its first whole number counted up from `from` towards its value,
/// `elapsed` seconds into a count of [`COUNT_UP_SECONDS`] (the share of the way, rounded to
/// the nearest number, so time summed from short steps still ends on the value). Text without a number, or a number at or below `from`, stays as it is.
pub fn counted_up(text: &str, from: i64, elapsed: f32) -> String {
    let Some(start) = text.find(|c: char| c.is_ascii_digit()) else {
        return text.to_string();
    };
    let len = text[start..]
        .find(|c: char| !c.is_ascii_digit())
        .unwrap_or(text.len() - start);
    let Ok(to) = text[start..start + len].parse::<i64>() else {
        return text.to_string();
    };
    if to <= from {
        return text.to_string();
    }
    let share = (elapsed / COUNT_UP_SECONDS).clamp(0.0, 1.0);
    let now = from + ((to - from) as f32 * share).round() as i64;
    format!("{}{now}{}", &text[..start], &text[start + len..])
}

/// Multiplies the alpha of every command's colour by `alpha` (0..=1): an item fading in or
/// out ([`crate::state::UiState::alpha`]).
pub fn fade_cmds(cmds: &mut [DrawCmd], alpha: f32) {
    if alpha >= 1.0 {
        return;
    }
    let a = alpha.max(0.0);
    let fade = |c: &mut [u8; 4]| c[3] = (f32::from(c[3]) * a).round() as u8;
    for cmd in cmds {
        match cmd {
            DrawCmd::Image { tint, .. } | DrawCmd::Rotated { tint, .. } => fade(tint),
            DrawCmd::Fill { color, .. } => fade(color),
            DrawCmd::ExtendEdges { .. } => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tree::Rect;

    #[test]
    fn list_rows_show_only_in_the_last_fifth_of_the_reveal() {
        let l = LIST_REVEAL_SECONDS;
        assert_eq!(list_reveal_alpha(0.0, l), 0.0);
        assert_eq!(list_reveal_alpha(0.5 * l, l), 0.0);
        assert_eq!(list_reveal_alpha(0.79 * l, l), 0.0);
        assert!((list_reveal_alpha(0.9 * l, l) - 0.5).abs() < 1e-4);
        assert_eq!(list_reveal_alpha(l, l), 1.0);
        assert_eq!(list_reveal_alpha(2.0 * l, l), 1.0);
        assert_eq!(list_reveal_alpha(0.0, 0.0), 1.0);
    }

    #[test]
    fn scrambled_text_is_lower_case_and_shifted() {
        assert_eq!(scrambled("Hard", 0), "hard");
        assert_eq!(scrambled("Hard", 1), "ibse");
        assert_eq!(scrambled("Zz 1940", 2), "bb 1940");
        let (a, s1) = scramble_shift(7);
        let (b, _) = scramble_shift(s1);
        assert!((1..=25).contains(&a) && (1..=25).contains(&b));
        assert_eq!(scramble_shift(7).0, a, "the same seed draws the same shift");
    }

    #[test]
    fn ease_is_smoothstep() {
        assert_eq!(ease(0.0), 0.0);
        assert_eq!(ease(0.5), 0.5);
        assert_eq!(ease(1.0), 1.0);
        assert!(ease(0.1) < 0.1 && ease(0.9) > 0.9, "slow at both ends");
    }

    #[test]
    fn typed_text_and_count_up() {
        assert_eq!(typed("OPTIONS", 0.0), "");
        assert_eq!(typed("OPTIONS", 0.1), "OPT");
        assert_eq!(typed("OPTIONS", 1.0), "OPTIONS");
        assert_eq!(typed("\u{fc}ber", 2.0 / TYPED_CHARS_PER_SECOND), "\u{fc}b");
        assert_eq!(counted_up("17", 1, 0.0), "1");
        assert_eq!(counted_up("17", 1, 0.5 * COUNT_UP_SECONDS), "9");
        assert_eq!(counted_up("17", 1, COUNT_UP_SECONDS), "17");
        let summed: f32 = (0..10).map(|_| 0.1 * COUNT_UP_SECONDS).sum();
        assert_eq!(
            counted_up("17", 1, summed),
            "17",
            "short steps end on the value"
        );
        assert_eq!(counted_up("May 17, 1941", 1, 0.0), "May 1, 1941");
        assert_eq!(counted_up("none", 1, 0.0), "none");
    }

    #[test]
    fn fading_scales_every_colour() {
        let mut cmds = vec![
            DrawCmd::Fill {
                dst: Rect::new(0.0, 0.0, 1.0, 1.0),
                color: [10, 20, 30, 200],
            },
            DrawCmd::ExtendEdges {
                content: Rect::new(0.0, 0.0, 1.0, 1.0),
            },
        ];
        fade_cmds(&mut cmds, 0.5);
        assert!(matches!(
            cmds[0],
            DrawCmd::Fill {
                color: [10, 20, 30, 100],
                ..
            }
        ));
        fade_cmds(&mut cmds, 0.0);
        assert!(matches!(
            cmds[0],
            DrawCmd::Fill {
                color: [10, 20, 30, 0],
                ..
            }
        ));
    }
}
