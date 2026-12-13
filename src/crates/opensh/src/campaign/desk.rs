//! The game's career desk (`documentation/game/README.md`, "Career between patrols"): the
//! interface's [`CareerDesk`] over `opensh-campaign`. Each call reads the career save, works
//! on it with the data set's [`CareerData`] (loaded once, on first use) and writes it back.

use std::path::Path;
use std::sync::{Arc, Mutex};

use opensh_campaign::barracks::{Crewman, Group, Medal};
use opensh_campaign::career::{Career, CareerData, LogEvent, torpedo_name};
use opensh_campaign::refit::{
    GUN_CATEGORY_STRINGS, GunPos, Item, Offer, Refusal, describe, parse_item, ym_parts,
};
use opensh_campaign::save::SaveProfile;
use opensh_ui::screens::career_desk::{
    BarracksView, CareerDesk, CrewOrder, DockCategory, DockRow, DockyardView, FlotillaView,
    LogsView, ManView, Said,
};
use opensh_vfs::Vfs;

use super::career::{read_save, write_save};

/// `Request approved` (`Page_Transfer`).
const TRANSFER_APPROVED: u32 = 91;
/// First menu string of the qualifications (365 Watchman .. 373 Repair).
const QUALIFICATION_STRING: u32 = 365;
/// The boat types' pictures in `Page Uboat` (II, VII, IX, XXI), by `[SUBMARINE]` type.
const PICTURE_OF_TYPE: [usize; 4] = [0, 1, 2, 3];

/// The desk of one data set.
pub struct GameDesk {
    vfs: Vfs,
    profile: SaveProfile,
    data: Mutex<Option<Arc<CareerData>>>,
}

impl std::fmt::Debug for GameDesk {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("GameDesk").finish_non_exhaustive()
    }
}

impl GameDesk {
    /// A desk over the data roots of `vfs`.
    pub fn new(vfs: &Vfs) -> anyhow::Result<GameDesk> {
        let profile = super::career::save_profile(vfs);
        Ok(GameDesk {
            vfs: Vfs::new(vfs.roots().iter().cloned())?,
            profile,
            data: Mutex::new(None),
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
    let category = |tab: &mut Vec<DockCategory>, string: Option<u32>, name: String| match tab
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
    };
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
        let (tab, k) = match item {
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
                row.name = torpedo_name(t);
                if let Some(o) = cat.torpedo(t) {
                    row.sheet.push(ym_text(o.earliest()));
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
        };
        tabs[tab][k].rows.push(row);
    }
    DockyardView {
        renown: c.renown,
        picture: PICTURE_OF_TYPE.get(c.boat.0).copied().unwrap_or(1),
        tabs,
    }
}

fn type_name(t: usize) -> &'static str {
    ["II", "VII", "IX", "XXI"].get(t).copied().unwrap_or("?")
}

fn man_view(m: &Crewman, aboard: bool, price: Option<f64>) -> ManView {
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
        medals: m.medals.iter().map(|x| x.string()).collect(),
        aboard,
        wounded: m.wounded,
        price,
    }
}

/// The barracks of a career.
pub fn barracks(data: &CareerData, c: &Career) -> BarracksView {
    let b = &c.barracks;
    let counts = [Group::Sailor, Group::Petty, Group::Officer].map(|g| {
        let (min, max) = data.crew.size(c.boat.0, g);
        (b.count(g) as usize, min as usize, max as usize)
    });
    BarracksView {
        renown: c.renown,
        men: b.men.iter().map(|m| man_view(m, true, None)).collect(),
        recruits: b
            .recruits
            .iter()
            .map(|m| man_view(m, false, Some(m.value())))
            .collect(),
        counts,
        promotions: b.tokens.promotions,
        medals: b
            .tokens
            .medals
            .iter()
            .map(|(m, n)| (m.string(), *n))
            .collect(),
    }
}

/// One line of the captain's log.
pub fn log_line(at: opensh_campaign::CampaignTime, e: &LogEvent) -> String {
    let (y, m, d, ..) = at.ymd_hm();
    let what = match e {
        LogEvent::Started => "career started".to_string(),
        LogEvent::PatrolEnded { number, renown } => {
            format!("patrol {number} ended, renown {renown:.0}")
        }
        LogEvent::Rank { level } => format!("rank {level}"),
        LogEvent::Decorated { index } => format!("decorated ({index})"),
        LogEvent::Bought { item, price } => format!("bought {item} for {price:.0}"),
        LogEvent::Enlisted { name, price } => format!("enlisted {name} for {price:.0}"),
        LogEvent::Dismissed { name } => format!("dismissed {name}"),
        LogEvent::Qualified {
            name,
            qualification,
        } => format!("{name} qualified ({qualification})"),
        LogEvent::Promoted { name, grade } => format!("{name} promoted ({grade})"),
        LogEvent::Medal { name, medal } => format!("{name} decorated ({medal})"),
        LogEvent::Lost { name } => format!("{name} lost"),
        LogEvent::CrewEarned { promotions, medals } => {
            format!("crew earned {promotions} promotions, {medals} medals")
        }
        LogEvent::Transferred { flotilla } => format!("transferred to flotilla {flotilla}"),
        LogEvent::NewBoat { name } => format!("new boat {name}"),
    };
    format!("{d:02}.{m:02}.{y}  {what}")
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
        .map(|m| {
            format!(
                "{}|{}|{:.0} / {} patrols|{:?}|{:?}",
                m.name, m.grade, m.experience, m.patrols, m.qualifications, m.medals
            )
        })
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
        history: c.log.iter().map(|e| log_line(e.at, &e.event)).collect(),
        decorations: (0..7).map(held).collect(),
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

impl CareerDesk for GameDesk {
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
            CrewOrder::Decorate(id) => {
                let pending: Vec<Medal> = c
                    .barracks
                    .tokens
                    .medals
                    .iter()
                    .filter(|(_, n)| *n > 0)
                    .map(|(m, _)| *m)
                    .collect();
                let mut r = Err(opensh_campaign::barracks::CrewRefusal::NoneToAward);
                for m in pending {
                    r = c.award(rules, id, m);
                    if r.is_ok() {
                        break;
                    }
                }
                r
            }
        };
        r.map_err(|e| said(e.string(), e))?;
        self.write(career, &c);
        Ok(())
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
}
