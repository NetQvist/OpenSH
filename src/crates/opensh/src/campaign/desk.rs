//! The game's career desk (`documentation/game/patrols.md`, "Between patrols"): the
//! interface's [`CareerDesk`] over `opensh-campaign`. The menus' lists (career starts, saved
//! careers) come from [`super::listing`]; each call on a career reads its save, works on it
//! with the data set's [`CareerData`] (loaded once, on first use) and writes it back.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use opensh_campaign::barracks::{BarracksRules, CrewRefusal, Crewman, Group, Medal};
use opensh_campaign::career::{Career, CareerData, LogEvent, TORPEDO_CARD_STRING};
use opensh_campaign::refit::{
    GUN_CATEGORY_STRINGS, GunPos, Item, Offer, Refusal, describe, parse_item, ym_parts,
};
use opensh_campaign::save::SaveProfile;
use opensh_sim::crew::data::BoatLayout;
use opensh_sim::crew::{Compartment, Qualification};
use opensh_ui::screens::career::{CareerStart, SavedCareer};
use opensh_ui::screens::career_desk::{
    BarracksView, BerthView, CareerDesk, CrewOrder, DockCategory, DockRow, DockyardView,
    FlotillaView, LogLine, LogsView, ManView, MedalView, Said, Word, WordArg,
};
use opensh_vfs::Vfs;

use super::career::{read_save, write_save};

/// `Request approved` (`Page_Transfer`; 91 is its `No request`, 92 `Request denied`).
const TRANSFER_APPROVED: u32 = 93;
/// First menu string of the qualifications (365 Watchman .. 373 Repair).
const QUALIFICATION_STRING: u32 = 365;
/// The officer faces of the data (`Off0<a><b>`: three faces, each with the peaked cap in
/// two jackets).
const PORTRAITS: u32 = 6;
/// The awards mode's medal choices (`Page barracks` radios): the menu string of each crew
/// medal's choice (330 Iron Cross Second Class .. 337 U-Boat War Badge, 338 Wound Badge).
fn medal_choice(m: Medal) -> u32 {
    match m {
        Medal::IronCross2 => 330,
        Medal::IronCross1 => 331,
        Medal::GermanCross => 332,
        Medal::KnightsCross => 333,
        Medal::FrontClasp => 336,
        Medal::Badge => 337,
        Medal::Wound => 338,
    }
}
/// The boat types' pictures in `Page Uboat` (II, VII, IX, XXI), by `[SUBMARINE]` type.
const PICTURE_OF_TYPE: [usize; 4] = [0, 1, 2, 3];

/// The desk of one data set.
pub struct GameDesk {
    vfs: Vfs,
    profile: SaveProfile,
    data: Mutex<Option<Arc<CareerData>>>,
    chart: Option<opensh_ui::screens::career::ChartProjection>,
}

impl std::fmt::Debug for GameDesk {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("GameDesk").finish_non_exhaustive()
    }
}

impl GameDesk {
    /// A desk over the data roots of `vfs`, saving with the running `profile`.
    pub fn new(vfs: &Vfs, profile: opensh_app::profile::ProfileId) -> anyhow::Result<GameDesk> {
        let chart = chart_projection(&opensh_app::profile::ProfileSettings::built_in(profile));
        let profile = super::career::save_profile(vfs, profile);
        Ok(GameDesk {
            vfs: Vfs::shared(vfs.roots().iter().cloned())?,
            profile,
            data: Mutex::new(None),
            chart,
        })
    }

    fn data(&self) -> Arc<CareerData> {
        let mut d = self.data.lock().unwrap_or_else(|e| e.into_inner());
        d.get_or_insert_with(|| Arc::new(CareerData::load(&self.vfs)))
            .clone()
    }

    fn read(&self, path: &Path) -> Option<(Arc<CareerData>, Career)> {
        let data = self.data();
        match read_save(path, &self.profile) {
            Ok(mut c) => {
                data.complete(&mut c);
                Some((data, c))
            }
            Err(e) => {
                tracing::warn!("career desk: {e:#}");
                None
            }
        }
    }

    fn write(&self, path: &Path, c: &Career) {
        if let Err(e) = write_save(path, c, &self.profile) {
            tracing::warn!("career desk: {e:#}");
        }
    }
}

fn said(string: Option<u32>, text: impl std::fmt::Display) -> Said {
    Said {
        string,
        text: text.to_string(),
    }
}

fn refusal(r: &Refusal) -> Said {
    said(r.string(), r)
}

fn ym_text(ym: i32) -> String {
    let (y, m) = ym_parts(ym);
    format!("{m:02}/{y}")
}

/// The dockyard's tabs of a career's offers.
pub fn dockyard(data: &CareerData, c: &Career) -> DockyardView {
    let cat = &data.catalogue;
    let offers = data.offers(c);
    let mut tabs: [Vec<DockCategory>; 6] = Default::default();
    for Offer {
        item,
        price,
        fitted,
        status,
    } in offers
    {
        let mut row = DockRow {
            key: describe(item),
            price,
            fitted,
            refusal: status.as_ref().err().map(refusal),
            ..DockRow::default()
        };
        let (tab, k) = place_row(cat, c, item, &mut row, &mut tabs);
        tabs[tab][k].rows.push(row);
    }
    DockyardView {
        renown: c.renown,
        picture: PICTURE_OF_TYPE.get(c.boat.0).copied().unwrap_or(1),
        tabs,
        tower: c.fit.tower,
        emblem: c.fit.emblem.clone(),
        guns: c
            .fit
            .guns
            .iter()
            .map(|(p, g)| (p.key().to_string(), *g))
            .collect(),
        hull: c.hull.clone(),
        boat: c.boat_name.clone(),
        captain: c.captain.clone(),
        rank: c.rank,
        date: {
            let (y, m, d, ..) = c.date.ymd_hm();
            (y, m, d)
        },
    }
}

/// The index of the category `name` of a dockyard tab, added when the tab lacks it.
fn category(tab: &mut Vec<DockCategory>, string: Option<u32>, name: String) -> usize {
    match tab
        .iter()
        .position(|k| k.name_string == string && k.name == name)
    {
        Some(i) => i,
        None => {
            tab.push(DockCategory {
                name_string: string,
                name,
                rows: Vec::new(),
            });
            tab.len() - 1
        }
    }
}

/// Describes an offer's row (name, sheet and picture) and finds its tab and category.
fn place_row(
    cat: &opensh_campaign::refit::Catalogue,
    c: &Career,
    item: Item,
    row: &mut DockRow,
    tabs: &mut [Vec<DockCategory>; 6],
) -> (usize, usize) {
    match item {
        Item::Boat(b) => {
            let o = cat.boat(b);
            row.name = o.map_or_else(|| format!("{}/{}", b.0, b.1), |o| o.name.clone());
            if let Some(o) = o {
                row.sheet.push(ym_text(o.from));
            }
            let k = category(&mut tabs[0], None, format!("Type {}", type_name(b.0)));
            (0, k)
        }
        Item::Tower(t) => {
            let o = cat.tower(t);
            row.name_string = o.map(|o| o.name_string());
            row.name = format!("tower {t}");
            if let Some(o) = o {
                row.sheet.push(ym_text(o.from));
            }
            (1, category(&mut tabs[1], Some(73), String::new()))
        }
        Item::Gun(p, g) => {
            let o = cat.gun(g);
            row.name_string = o.map(|o| o.name_string());
            row.name = format!("gun {g}");
            if let Some(o) = o {
                row.sheet.push(ym_text(o.from));
            }
            let s = match p {
                GunPos::M01 => GUN_CATEGORY_STRINGS[0],
                GunPos::A01 | GunPos::A02 => GUN_CATEGORY_STRINGS[1],
                _ => GUN_CATEGORY_STRINGS[2],
            };
            (2, category(&mut tabs[2], Some(s), p.key().to_string()))
        }
        Item::Torpedo(t) => {
            row.name_string = Some(TORPEDO_CARD_STRING + t as u32);
            row.name = format!("type {t}");
            // A type loaded already can be bought again: the row is never "on the boat".
            row.fitted = false;
            row.count = Some(c.stock.of(t));
            if let Some(o) = cat.torpedo(t) {
                row.sheet.push(ym_text(o.from));
            }
            let n: u32 = c
                .torpedoes
                .iter()
                .filter(|(k, _)| *k == t)
                .map(|x| x.1)
                .sum();
            row.sheet.push(format!("x {n}"));
            (3, category(&mut tabs[3], Some(75), String::new()))
        }
        Item::Equip(s) => {
            let o = cat.equip(s);
            row.name_string = Some(s);
            let special = o.is_some_and(|o| o.section.starts_with("SPECIAL"));
            if let Some(o) = o {
                row.sheet.push(ym_text(o.from));
                if o.days > 0 {
                    row.sheet.push(format!("{} d", o.days));
                }
            }
            let tab = if special { 5 } else { 4 };
            let cs = o.map(|o| o.category_string());
            (tab, category(&mut tabs[tab], cs, String::new()))
        }
        // The emblems under `[SPECIAL2]`'s name (string 1302: "Side Emblem", GWX
        // "Conning Tower Emblem").
        Item::Emblem(e) => {
            if let Some(o) = cat.emblem(e) {
                row.name = o.name.clone();
                row.picture = Some(o.path.clone());
            }
            let cs = opensh_campaign::refit::category_string("SPECIAL2");
            (5, category(&mut tabs[5], cs, String::new()))
        }
    }
}

fn type_name(t: usize) -> &'static str {
    ["II", "VII", "IX", "XXI"].get(t).copied().unwrap_or("?")
}

/// A bar of the file never shows emptier than this share when it is not empty.
const BAR_LEAST: f64 = 0.0125;

/// The bars of a man's file: morale (a man with the German Cross or the Knight's Cross
/// has it full), endurance (in base nobody is tired), resilience (his hit points of the
/// highest rank's) and the experience toward the next rank (the highest rank's toward
/// itself).
fn file_bars(m: &Crewman, rules: &BarracksRules) -> [f64; 4] {
    let rank = rules.crew.rank(m.grade.min(8));
    let top = rules.crew.rank(8).hit_points;
    let next = rules.experience_of(if m.grade >= 8 { 8 } else { m.grade + 1 });
    let least = |v: f64| {
        if v > 0.0 && v < BAR_LEAST {
            BAR_LEAST
        } else {
            v
        }
    };
    let decorated =
        m.medals.contains(&Medal::GermanCross) || m.medals.contains(&Medal::KnightsCross);
    let morale = if decorated { 1.0 } else { rank.morale_max };
    [
        least(morale.clamp(0.0, 1.0)),
        1.0,
        if top > 0.0 {
            ((rank.hit_points + m.hp_bonus) / top).clamp(0.0, 1.0)
        } else {
            1.0
        },
        if next > 0.0 {
            (m.experience / next).clamp(0.0, 1.0)
        } else {
            1.0
        },
    ]
}

/// Man `m` of a career whose last patrol is number `patrol`.
fn man_view(
    m: &Crewman,
    patrol: u32,
    aboard: bool,
    price: Option<f64>,
    rules: &BarracksRules,
) -> ManView {
    let held: Vec<Qualification> = m
        .qualifications
        .iter()
        .filter_map(|q| Qualification::from_id(i64::from(*q)))
        .collect();
    ManView {
        id: m.id,
        name: m.name.clone(),
        rank_string: m.rank_string(),
        group: match m.group() {
            Group::Sailor => 0,
            Group::Petty => 1,
            Group::Officer => 2,
        },
        experience: m.experience,
        patrols: m.patrols,
        qualifications: m
            .qualifications
            .iter()
            .map(|q| QUALIFICATION_STRING + u32::from(*q))
            .collect(),
        badge: Qualification::badge(&held, Compartment::from_id(m.compartment))
            .map(|q| QUALIFICATION_STRING + q as u32),
        wounded_last_patrol: patrol > 0 && m.wounded_at == Some(patrol),
        medals: m.medals.iter().map(|x| x.string()).collect(),
        aboard,
        wounded: m.wounded,
        price,
        // Officers wear one of the data's officer faces, by career id (*ours*).
        portrait: (m.group() == Group::Officer).then_some((m.id % PORTRAITS) as usize),
        bonuses: [m.hp_bonus, m.morale_bonus, m.fatigue_bonus],
        // The file's pictures run in the order of the medals' strings.
        medal_icons: m
            .medals
            .iter()
            .map(|&x| (medal_choice(x) - medal_choice(Medal::IronCross2)) as usize)
            .collect(),
        bars: file_bars(m, rules),
    }
}

/// The barracks of a career.
pub fn barracks(data: &CareerData, c: &Career) -> BarracksView {
    let b = &c.barracks;
    let patrol = c.patrols.len() as u32;
    let counts = [Group::Sailor, Group::Petty, Group::Officer].map(|g| {
        let (min, max) = data.crew.size(c.boat.0, g);
        (b.count(g) as usize, min as usize, max as usize)
    });
    BarracksView {
        renown: c.renown,
        men: b
            .men
            .iter()
            .map(|m| man_view(m, patrol, true, None, &data.crew))
            .collect(),
        recruits: b
            .recruits
            .iter()
            .map(|m| man_view(m, patrol, false, Some(m.value()), &data.crew))
            .collect(),
        counts,
        promotions: b.tokens.promotions,
        medals: Medal::ALL
            .into_iter()
            .map(|m| MedalView {
                code: m.code(),
                string: m.string(),
                choice: medal_choice(m),
                pending: b.tokens.medals_of(m),
            })
            .collect(),
        berths: berths(c),
        boat_type: c.boat.0,
        boat: c.boat_name.clone(),
        hull: c.hull.clone(),
        date: {
            let (y, m, d, ..) = c.date.ymd_hm();
            (y, m, d)
        },
    }
}

/// The boat's compartments with the men placed in each (the barracks' pictures): the
/// boat type's full layout (`BoatLayout::full`).
fn berths(c: &Career) -> Vec<BerthView> {
    let layout = BoatLayout::full(c.boat.0);
    Compartment::ALL
        .into_iter()
        .filter(|&k| layout.has(k))
        .map(|k| BerthView {
            compartment: k.id(),
            capacity: layout.capacity(k) as usize,
            men: c
                .barracks
                .men
                .iter()
                .filter(|m| m.compartment == k.id() as i64)
                .map(|m| m.id)
                .collect(),
        })
        .collect()
}

/// The name of a bought item in the data's words.
fn item_word(data: &CareerData, key: &str) -> Word {
    let cat = &data.catalogue;
    let string = match parse_item(key) {
        Some(Item::Tower(t)) => cat.tower(t).map(|o| o.name_string()),
        Some(Item::Gun(_, g)) => cat.gun(g).map(|o| o.name_string()),
        Some(Item::Equip(s)) => Some(s),
        Some(Item::Boat(b)) => {
            return Word::Text(
                cat.boat(b)
                    .map_or_else(|| key.to_string(), |o| o.name.clone()),
            );
        }
        Some(Item::Torpedo(t)) => return Word::Title(TORPEDO_CARD_STRING + t as u32),
        Some(Item::Emblem(e)) => {
            return Word::Text(
                cat.emblem(e)
                    .map_or_else(|| key.to_string(), |o| o.name.clone()),
            );
        }
        None => None,
    };
    string.map_or_else(|| Word::Text(key.to_string()), |s| Word::Str(s, Vec::new()))
}

/// One line of the captain's log in the data's words (menu strings; the names and
/// numbers between them): patrols as string 98 (`Patrol: Start Date: ...`, the renown
/// last), the captain's rank and decorations after 1954 / 1953, the crew's ranks,
/// qualifications and medals by their names, enlisting and dismissing after 1983 / 1984,
/// losses with 153 (`Deceased`), what the crew earned after 1955, a transfer and a new boat
/// after 1606 / 1605 (*ours*: which strings; the data has no log format).
pub fn log_line(
    data: &CareerData,
    c: &Career,
    at: opensh_campaign::CampaignTime,
    e: &LogEvent,
) -> LogLine {
    let s = |id: u32| Word::Str(id, Vec::new());
    let t = |text: &str| Word::Text(text.to_string());
    let words = match e {
        LogEvent::Started => vec![s(1634), t(&c.captain)],
        LogEvent::PatrolEnded { number, renown } => {
            match c.patrols.iter().find(|p| p.number == *number) {
                Some(p) => {
                    let (sy, sm, sd, ..) = p.start.ymd_hm();
                    let (ey, em, ed, ..) = p.end.ymd_hm();
                    vec![Word::Str(
                        98,
                        vec![
                            WordArg::Month(sm),
                            WordArg::Int(i64::from(sd)),
                            WordArg::Int(i64::from(sy)),
                            WordArg::Month(em),
                            WordArg::Int(i64::from(ed)),
                            WordArg::Int(i64::from(ey)),
                            WordArg::Text(format!("{renown:.0}")),
                        ],
                    )]
                }
                None => vec![
                    Word::Str(95, vec![WordArg::Int(i64::from(*number))]),
                    s(1633),
                    t(&format!("{renown:.0}")),
                ],
            }
        }
        LogEvent::Rank { level } => vec![s(1954), s(170 + (*level).min(4) as u32)],
        LogEvent::Decorated { index } => vec![
            s(1953),
            s(opensh_campaign::awards::DECORATION_STRINGS
                .get(usize::from(*index))
                .copied()
                .unwrap_or(1991)),
        ],
        LogEvent::Bought { item, price } => {
            vec![item_word(data, item), t(&format!("(-{price:.0})"))]
        }
        LogEvent::Enlisted { name, price } => vec![s(1983), t(name), t(&format!("(-{price:.0})"))],
        LogEvent::Dismissed { name } => vec![s(1984), t(name)],
        LogEvent::Qualified {
            name,
            qualification,
        } => vec![t(name), s(QUALIFICATION_STRING + u32::from(*qualification))],
        LogEvent::Promoted { name, grade } => vec![t(name), s(160 + u32::from((*grade).min(8)))],
        LogEvent::Medal { name, medal } => vec![
            t(name),
            s(Medal::from_code(*medal).map_or(1988, Medal::string)),
        ],
        LogEvent::Lost { name } => vec![t(name), s(153)],
        LogEvent::CrewEarned { promotions, medals } => vec![
            s(1955),
            t(&promotions.to_string()),
            s(1750),
            t(&medals.to_string()),
            s(1751),
        ],
        LogEvent::Transferred { flotilla } => vec![s(1606), s(*flotilla)],
        LogEvent::NewBoat { name } => vec![s(1605), t(name)],
        // One line an entry on the history page.
        LogEvent::AtSea { text } => {
            let parts = text.split('|').map(str::trim).filter(|p| !p.is_empty());
            vec![t(&parts.collect::<Vec<_>>().join(", "))]
        }
    };
    let (y, m, d, ..) = at.ymd_hm();
    LogLine {
        date: (y, m, d),
        words,
    }
}

/// The log pages of a career.
pub fn logs(data: &CareerData, c: &Career) -> LogsView {
    let tonnage: f64 = c
        .patrols
        .iter()
        .map(|p| p.merchants().1 + p.warships().1)
        .sum();
    let held = |i: usize| c.decorations.iter().any(|d| usize::from(d.index) == i);
    let files = c
        .barracks
        .men
        .iter()
        .map(|m| man_view(m, c.patrols.len() as u32, true, None, &data.crew))
        .collect();
    let mut flotillas = vec![];
    if let Some(f) = data.flotillas.flotillas.get(c.flotilla) {
        flotillas.push(FlotillaView {
            index: f.index,
            name_string: f.string,
            current: true,
            refusal: None,
        });
    }
    for to in data.transfer_targets(c) {
        let Some(f) = data.flotillas.flotillas.iter().find(|f| f.index == to) else {
            continue;
        };
        flotillas.push(FlotillaView {
            index: to,
            name_string: f.string,
            current: false,
            refusal: data
                .check_transfer(c, to)
                .err()
                .map(|r| said(Some(r.string()), format!("{r:?}"))),
        });
    }
    LogsView {
        history: c
            .log
            .iter()
            .map(|e| log_line(data, c, e.at, &e.event))
            .collect(),
        decorations: (0..opensh_campaign::awards::DECORATION_STRINGS.len())
            .map(held)
            .collect(),
        aces: data
            .aces
            .standings(c.date, &c.captain, tonnage)
            .into_iter()
            .map(|a| (a.name, a.tonnage))
            .collect(),
        files,
        flotillas,
    }
}

/// The new-career chart's projection of a profile: `[CAREER CHART]` `Lon=<x at 0°>,<per
/// degree east>` and `Lat=<y at 0°>,<per degree north>` in the page's canvas units (the
/// data has no answer: fitted per set, `documentation/ui/screens/career.md`); `None` without them.
pub fn chart_projection(
    settings: &opensh_app::profile::ProfileSettings,
) -> Option<opensh_ui::screens::career::ChartProjection> {
    let pair = |key: &str| -> Option<(f32, f32)> {
        let v = settings.get("CAREER CHART", key)?.value;
        let (a, b) = v.split_once(',')?;
        Some((a.trim().parse().ok()?, b.trim().parse().ok()?))
    };
    Some(opensh_ui::screens::career::ChartProjection {
        lon: pair("Lon")?,
        lat: pair("Lat")?,
    })
}

impl CareerDesk for GameDesk {
    fn starts(&self) -> Vec<CareerStart> {
        super::listing::load_starts(&self.vfs)
    }

    fn chart(&self) -> Option<opensh_ui::screens::career::ChartProjection> {
        self.chart
    }

    fn saved_careers(&self, dir: &Path) -> Vec<SavedCareer> {
        super::listing::list_saved(dir, &self.profile)
    }

    fn saved_career(&self, path: &Path) -> Option<SavedCareer> {
        super::listing::read_saved(path, &self.profile)
    }

    fn new_career(
        &self,
        dir: &Path,
        start: &CareerStart,
        captain: &str,
        realism: &[bool],
        seed: u64,
    ) -> Option<PathBuf> {
        let data = self.data();
        let c = crate::menu::new_career(&data, start, captain, realism.to_vec(), seed)
            .map_err(|e| tracing::warn!("career desk: {e:#}"))
            .ok()?;
        if let Err(e) = std::fs::create_dir_all(dir) {
            tracing::warn!("career desk: {}: {e}", dir.display());
            return None;
        }
        let path = super::career::new_save_path(dir, &c);
        write_save(&path, &c, &self.profile)
            .map_err(|e| tracing::warn!("career desk: {e:#}"))
            .ok()?;
        Some(path)
    }

    fn dockyard(&self, career: &Path) -> Option<DockyardView> {
        let (data, c) = self.read(career)?;
        Some(dockyard(&data, &c))
    }

    fn buy(&self, career: &Path, key: &str) -> Result<(), Said> {
        let (data, mut c) = self.read(career).ok_or_else(|| said(None, "no career"))?;
        let item = parse_item(key).ok_or_else(|| said(None, "not offered"))?;
        let price = data.buy(&mut c, item).map_err(|r| refusal(&r))?;
        tracing::info!("career: bought {key} for {price:.0} renown");
        self.write(career, &c);
        Ok(())
    }

    fn barracks(&self, career: &Path) -> Option<BarracksView> {
        let (data, c) = self.read(career)?;
        Some(barracks(&data, &c))
    }

    fn crew(&self, career: &Path, order: CrewOrder) -> Result<(), Said> {
        let (data, mut c) = self.read(career).ok_or_else(|| said(None, "no career"))?;
        let rules = &data.crew;
        let r = match order {
            CrewOrder::Enlist(id) => c.enlist(rules, id).map(|_| ()),
            CrewOrder::Dismiss(id) => c.dismiss(rules, id),
            CrewOrder::Promote(id) => c.promote(rules, id),
            CrewOrder::Award(id, code) => match Medal::from_code(code) {
                Some(m) => c.award(rules, id, m),
                None => Err(CrewRefusal::NoneToAward),
            },
            CrewOrder::Qualify(id, string) => {
                let q = string
                    .checked_sub(QUALIFICATION_STRING)
                    .and_then(|q| Qualification::from_id(i64::from(q)));
                match q {
                    Some(q) => c.qualify(id, q),
                    None => Err(CrewRefusal::NoMan),
                }
            }
            // The starting crew layout of the next patrol (`Crewman::compartment`).
            CrewOrder::Assign(id, to) => match Compartment::ALL.get(to) {
                Some(&k) => c.assign(id, k),
                None => Err(CrewRefusal::CompartmentFull),
            },
        };
        r.map_err(|e| said(e.string(), e))?;
        self.write(career, &c);
        Ok(())
    }

    fn may_sail(&self, career: &Path) -> Result<(), Said> {
        let Some((data, c)) = self.read(career) else {
            return Ok(());
        };
        c.crew_can_sail(&data.crew).map_err(|e| said(e.string(), e))
    }

    fn logs(&self, career: &Path) -> Option<LogsView> {
        let (data, c) = self.read(career)?;
        Some(logs(&data, &c))
    }

    fn transfer(&self, career: &Path, flotilla: usize) -> Result<Said, Said> {
        let (data, mut c) = self.read(career).ok_or_else(|| said(None, "no career"))?;
        data.request_transfer(&mut c, flotilla)
            .map_err(|r| said(Some(r.string()), format!("{r:?}")))?;
        self.write(career, &c);
        Ok(said(Some(TRANSFER_APPROVED), "approved"))
    }
    fn original_careers(&self) -> Vec<PathBuf> {
        super::import::original_careers()
    }

    fn import_career(
        &self,
        dir: &Path,
        folder: &Path,
        realism: &[bool],
    ) -> Result<(PathBuf, Vec<String>), String> {
        let data = self.data();
        let (path, report) =
            super::import::import_into(&data, &self.profile, folder, dir, realism.to_vec())
                .map_err(|e| {
                    tracing::warn!("career import: {e:#}");
                    format!("{e:#}")
                })?;
        tracing::info!(
            "career imported from {} to {}",
            folder.display(),
            path.display()
        );
        Ok((path, report.lines()))
    }
}

#[cfg(test)]
mod file_tests {
    use super::{BAR_LEAST, Crewman, Medal, file_bars, man_view};
    use opensh_campaign::barracks::BarracksRules;
    use opensh_sim::crew::data::RankParams;

    fn man(grade: u8, medals: Vec<Medal>) -> Crewman {
        Crewman {
            id: 1,
            name: "A".into(),
            grade,
            experience: 50.0,
            patrols: 0,
            qualifications: vec![],
            medals,
            compartment: 0,
            wounded: false,
            wounded_at: None,
            hp_bonus: 0.0,
            morale_bonus: 0.0,
            fatigue_bonus: 0.0,
            qualified_at: None,
            head: 0,
        }
    }

    fn rules() -> BarracksRules {
        let mut r = BarracksRules::default();
        let rank = |hp: f64, exp: f64, morale: f64| RankParams {
            hit_points: hp,
            experience: exp,
            morale_max: morale,
            ..RankParams::default()
        };
        r.crew.ranks = (0..9u32)
            .map(|g| rank(10.0 + f64::from(g) * 10.0, 100.0 * f64::from(g), 0.5))
            .collect();
        r
    }

    #[test]
    fn bars_follow_the_rank_and_the_medals() {
        let r = rules();
        // Seaman: hit points 10 of the top 90, 50 of the next rank's 100 experience.
        let b = file_bars(&man(0, vec![]), &r);
        assert_eq!(b[0], 0.5);
        assert_eq!(b[1], 1.0);
        assert!((b[2] - 10.0 / 90.0).abs() < 1e-9);
        assert_eq!(b[3], 0.5);
        // The two highest crosses give full morale; the top rank's progress is its own.
        let b = file_bars(&man(8, vec![Medal::KnightsCross]), &r);
        assert_eq!(b[0], 1.0);
        assert_eq!(b[2], 1.0);
        assert_eq!(b[3], 50.0 / 800.0);
    }

    #[test]
    fn a_nearly_empty_bar_keeps_a_sliver() {
        let mut r = rules();
        r.crew.ranks[0].morale_max = 0.001;
        assert_eq!(file_bars(&man(0, vec![]), &r)[0], BAR_LEAST);
    }

    #[test]
    fn medals_pick_their_picture() {
        let v = man_view(
            &man(0, vec![Medal::IronCross2, Medal::Badge, Medal::Wound]),
            0,
            true,
            None,
            &rules(),
        );
        assert_eq!(v.medal_icons, vec![0, 7, 8]);
    }
}

#[cfg(test)]
mod chart_tests {
    use opensh_app::profile::{ProfileId, ProfileSettings};

    #[test]
    fn every_profile_carries_its_chart_projection() {
        for id in [ProfileId::Stock, ProfileId::Oae, ProfileId::Gwx] {
            let p = super::chart_projection(&ProfileSettings::built_in(id))
                .unwrap_or_else(|| panic!("{id:?}: [CAREER CHART]"));
            assert!(
                p.lon.1 > 0.0 && p.lat.1 < 0.0,
                "{id:?}: east right, north up"
            );
        }
        let stock = super::chart_projection(&ProfileSettings::built_in(ProfileId::Stock)).unwrap();
        // Kiel's departure point near the observed circle (919, 348).
        let (x, y) = stock.place(10.3, 54.2);
        assert!(
            (x - 919.0).abs() < 15.0 && (y - 348.0).abs() < 15.0,
            "{x} {y}"
        );
    }
}
