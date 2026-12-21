//! The mod options page's rules (no interface): turning options on and off within their
//! exclusive groups, the layer order and its moves, a set's choice, set names.

use super::ModOptionRow;
use crate::format::Arg;

/// `chosen` with `name` turned on or off: on turns the others of its group off (returned
/// as the second value); the result keeps the options' order. An option not installed or
/// unknown is never turned on.
pub fn toggle(
    options: &[ModOptionRow],
    chosen: &[String],
    name: &str,
) -> (Vec<String>, Vec<String>) {
    let is = |a: &str, b: &str| a.eq_ignore_ascii_case(b);
    let mut on: Vec<String> = chosen.to_vec();
    let mut off = Vec::new();
    if on.iter().any(|c| is(c, name)) {
        on.retain(|c| !is(c, name));
    } else if let Some(o) = options.iter().find(|o| is(&o.name, name) && o.installed) {
        if let Some(g) = &o.group {
            let rivals: Vec<String> = options
                .iter()
                .filter(|r| r.group.as_ref() == Some(g) && !is(&r.name, name))
                .map(|r| r.name.clone())
                .collect();
            on.retain(|c| {
                let rival = rivals.iter().any(|r| is(r, c));
                if rival {
                    off.push(c.clone());
                }
                !rival
            });
        }
        on.push(o.name.clone());
    }
    let rank = |c: &String| options.iter().position(|o| is(&o.name, c));
    on.sort_by_key(rank);
    (on, off)
}

/// Whether option `later` must be laid above option `earlier`.
pub(super) fn must_follow(options: &[ModOptionRow], later: &str, earlier: &str) -> bool {
    options
        .iter()
        .find(|o| o.name.eq_ignore_ascii_case(later))
        .is_some_and(|o| o.after.iter().any(|a| a.eq_ignore_ascii_case(earlier)))
}

/// The layer order of every option, bottom first: the names of `saved` the catalogue
/// knows (its spelling, each once) in their order, then the others in catalogue order;
/// then every option that must be laid above others moves just above the last of them (a
/// circle of such rules is left as it stands).
pub fn layer_order(options: &[ModOptionRow], saved: &[String]) -> Vec<String> {
    let mut order: Vec<String> = Vec::with_capacity(options.len());
    for name in saved {
        if let Some(o) = options.iter().find(|o| o.name.eq_ignore_ascii_case(name))
            && !order.contains(&o.name)
        {
            order.push(o.name.clone());
        }
    }
    for o in options {
        if !order.contains(&o.name) {
            order.push(o.name.clone());
        }
    }
    for _ in 0..order.len() {
        let mut moved = false;
        for i in 0..order.len() {
            let last = (0..order.len())
                .rev()
                .find(|&j| must_follow(options, &order[i], &order[j]));
            if let Some(j) = last.filter(|&j| j > i) {
                let name = order.remove(i);
                order.insert(j, name);
                moved = true;
                break;
            }
        }
        if !moved {
            break;
        }
    }
    order
}

/// Why a layer cannot move ([`step`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Blocked {
    /// Already the first (bottom) or last (top) layer, or not in the order.
    Edge,
    /// `later` must stay above `earlier`.
    Requires {
        /// The option that must be laid above.
        later: String,
        /// The option it must be laid above.
        earlier: String,
    },
}

/// `order` with option `name` moved one place towards the bottom layer (`down` false,
/// Previous) or the top (`down` true, Next), unless that would put an option below one it
/// must be laid above. Exclusive groups are untouched: a move changes no choice.
pub fn step(
    options: &[ModOptionRow],
    order: &[String],
    name: &str,
    down: bool,
) -> Result<Vec<String>, Blocked> {
    let i = order
        .iter()
        .position(|n| n.eq_ignore_ascii_case(name))
        .ok_or(Blocked::Edge)?;
    let j = if down {
        i + 1
    } else {
        i.checked_sub(1).ok_or(Blocked::Edge)?
    };
    if j >= order.len() {
        return Err(Blocked::Edge);
    }
    // The pair after the move: the lower one and the upper one.
    let (lower, upper) = if down { (j, i) } else { (i, j) };
    if must_follow(options, &order[lower], &order[upper]) {
        return Err(Blocked::Requires {
            later: order[lower].clone(),
            earlier: order[upper].clone(),
        });
    }
    let mut out = order.to_vec();
    out.swap(i, j);
    Ok(out)
}

/// The names of `chosen` in the layer order `order` (bottom first; names it lacks are
/// dropped).
pub fn layered(order: &[String], chosen: &[String]) -> Vec<String> {
    order
        .iter()
        .filter(|n| chosen.iter().any(|c| c.eq_ignore_ascii_case(n)))
        .cloned()
        .collect()
}

/// The installed options of `names` in that order, at most one per exclusive group (the
/// first named), in the catalogue's spelling; the second value counts those left out
/// because they are not installed or unknown.
pub(super) fn installed_choice(options: &[ModOptionRow], names: &[String]) -> (Vec<String>, usize) {
    let mut on: Vec<&ModOptionRow> = Vec::new();
    let mut missing = 0;
    for n in names {
        let Some(o) = options
            .iter()
            .find(|o| o.name.eq_ignore_ascii_case(n) && o.installed)
        else {
            missing += 1;
            continue;
        };
        let taken = on
            .iter()
            .any(|p| p.name == o.name || (o.group.is_some() && p.group == o.group));
        if !taken {
            on.push(o);
        }
    }
    (on.into_iter().map(|o| o.name.clone()).collect(), missing)
}

/// A set name as the settings file can hold it: the characters that separate keys,
/// values and names dropped, trimmed.
pub(super) fn clean_set_name(name: &str) -> String {
    name.chars()
        .filter(|c| !matches!(c, '=' | ';' | '|' | '[' | ']'))
        .collect::<String>()
        .trim()
        .to_string()
}

/// A fingerprint as the page writes it (16 hex digits).
pub(super) fn fingerprint_text(f: u64) -> String {
    format!("{f:016X}")
}

/// A count as a `%d` field.
pub(super) fn count(n: usize) -> Arg<'static> {
    Arg::from(i64::try_from(n).unwrap_or(i64::MAX))
}
