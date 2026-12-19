//! Tower emblems (`documentation/campaign/careers/dockyard.md`, "Emblems"): the dockyard's
//! `Specials` tab (`Basic.cfg` `[SPECIAL2]`, menu string 1302) offers the data's emblem
//! pictures, the chosen one goes into the boat's fit ([`crate::refit::BoatFit::emblem`]) and
//! is drawn on the tower's emblem faces (`cfg#E01`) and over the dockyard's tower picture.
//!
//! - The pictures: every `.tga` directly in `data/Emblems/SubEmblems` (the personal
//!   emblems; no file of any set names them, `notes/content/units/library.md`) and the
//!   flotillas' badges (`Flotilla.cfg` `Emblem<F>`, those that exist).
//! - Who may carry which (twoteam/behaviour_spec_two_team.md 4.21 (D for the values, A for
//!   the rule); `[RENOWN] FirstRankRenown` and `SecondRankRenown`, *data*; the renown is the
//!   career's earned renown, the running total of the positive items, which spending does
//!   not lower): below `FirstRankRenown` none is offered; from it the badge of the flotilla
//!   the boat now serves in; from `SecondRankRenown` also the personal pictures; the other
//!   flotillas' badges never ([`may_carry`]). No year is read from the pictures; the year
//!   rule belongs to dated `[SPECIAL2]` entries, which no set has.

use opensh_formats::ini::{Comments, Ini};
use opensh_vfs::Vfs;

use crate::career::{Career, CareerRules};
use crate::flotilla::FLOTILLA_CFG;

/// The folder of the personal emblems; the flotillas' badges lie in its `Flotillas` folder.
pub const SUB_EMBLEMS: &str = "data/Emblems/SubEmblems";

/// One emblem picture.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EmblemOffer {
    /// Virtual path of the picture (`data/Emblems/SubEmblems/<name>.tga`).
    pub path: String,
    /// Its name as shown: the file's stem (the data's titles).
    pub name: String,
    /// The flotilla whose badge it is (`Flotilla.cfg` `Emblem<F>`), `None` for a personal
    /// emblem.
    pub flotilla: Option<usize>,
}

/// The emblems of a data set: the personal ones in file order, then the flotillas' badges
/// by flotilla.
pub fn load(vfs: &Vfs) -> Vec<EmblemOffer> {
    let flotillas = vfs
        .read(FLOTILLA_CFG)
        .map(|b| Ini::parse(&b, Comments::Inline))
        .ok();
    list(vfs, flotillas.as_ref())
}

/// [`load`] with `Flotilla.cfg` already read (`None`: no badges).
pub fn list(vfs: &Vfs, flotillas: Option<&Ini>) -> Vec<EmblemOffer> {
    let prefix = format!("{SUB_EMBLEMS}/");
    let mut out: Vec<EmblemOffer> = vfs
        .files_in(SUB_EMBLEMS)
        .into_iter()
        .filter(|e| e.extension() == "tga")
        .filter(|e| {
            e.path
                .get(prefix.len()..)
                .is_some_and(|rest| !rest.contains('/'))
        })
        .map(|e| EmblemOffer {
            path: e.path.clone(),
            name: stem(&e.path),
            flotilla: None,
        })
        .collect();
    let section = flotillas.and_then(|ini| ini.section("Flotilla"));
    let count = section
        .and_then(|s| s.get("NbFlotilla"))
        .and_then(|v| v.trim().parse::<usize>().ok())
        .unwrap_or(0)
        .min(64);
    for f in 0..count {
        let Some(path) = section.and_then(|s| s.get(&format!("Emblem{f}"))) else {
            continue;
        };
        let path = path.trim().replace('\\', "/");
        // OAE names two badges it does not ship: left out.
        let Some(found) = vfs.entry(&path) else {
            tracing::debug!(flotilla = f, %path, "flotilla badge not in the data");
            continue;
        };
        if out.iter().any(|o| o.path.eq_ignore_ascii_case(&found.path)) {
            continue;
        }
        out.push(EmblemOffer {
            path: found.path.clone(),
            name: stem(&found.path),
            flotilla: Some(f),
        });
    }
    out
}

/// The file stem of a path, trimmed (`Die Steigende Sonne .tga` → `Die Steigende Sonne`).
fn stem(path: &str) -> String {
    let file = path.rsplit('/').next().unwrap_or(path);
    let stem = opensh_vfs::without_extension(file);
    stem.trim().to_string()
}

/// Whether `career` may carry `emblem` (the rule above): by the career's earned renown
/// ([`Career::renown_earned`], never lowered by spending), below `FirstRankRenown` none,
/// from it the badge of the flotilla the boat now serves in, from `SecondRankRenown` all
/// offered: that badge and the personal pictures. The other flotillas' badges are never
/// offered (twoteam/behaviour_spec_two_team.md 4.21 (A)).
pub fn may_carry(career: &Career, rules: &CareerRules, emblem: &EmblemOffer) -> bool {
    let earned = career.renown_earned;
    match emblem.flotilla {
        Some(f) => f == career.flotilla && earned >= rules.first_rank_renown,
        None => earned >= rules.second_rank_renown,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stems_are_the_names() {
        assert_eq!(
            stem("data/Emblems/SubEmblems/Die Steigende Sonne .tga"),
            "Die Steigende Sonne"
        );
        assert_eq!(stem("x/Flotillas/7th flotilla.tga"), "7th flotilla");
    }
}
