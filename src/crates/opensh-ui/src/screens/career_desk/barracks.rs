use super::*;
// A press on a man becomes a drag by the interface's shared rule, in layout pixels at the
// page's scale.
use crate::placement::drag_started;

mod actions;
mod show;

// ---------------------------------------------------------------------------------------
// Barracks.

/// The awards mode's tabs (`Page barracks` radios, strings 1750..1752).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum AwardTab {
    Promotions,
    Medals,
    Qualifications,
}

impl AwardTab {
    const ALL: [AwardTab; 3] = [
        AwardTab::Promotions,
        AwardTab::Medals,
        AwardTab::Qualifications,
    ];
}

/// A man being dragged in the compartment pictures.
#[derive(Debug, Clone, Copy)]
struct ManDrag {
    /// (model compartment, man) as [`Crew::man_at`] gives.
    man: (usize, usize),
    /// His figure or seat.
    item: ItemId,
    /// Where the press was (screen pixels).
    start: (f32, f32),
    /// Canvas → screen scale of the page.
    scale: f32,
    /// Moved far enough to be a drag rather than a click.
    moved: bool,
}

/// CREW (`Page barracks`): the boat's compartment pictures filled with the career's men
/// (the crew page's binding, `hud::pages::Crew`; officers' portraits from the data) where a
/// man is dragged to another compartment for the next patrol; the groups (radios), the men
/// of the group (the boat's, then the recruits, in the bottom list; a click moves to the
/// next man), his file, ENLIST, DISMISS and AWARDS. AWARDS opens the awards mode: the
/// promotions, medals and qualifications tabs with the medal and qualification choices;
/// a click on a man (his figure, or his file for the selected one) gives him the chosen one.
#[derive(Debug)]
pub struct BarracksPage {
    career: PathBuf,
    view: BarracksView,
    group: usize,
    /// The man whose file shows (none at first: observed an empty panel).
    chosen: Option<u32>,
    /// First row shown of the list.
    top: usize,
    crew: Option<Crew>,
    model: CrewModel,
    /// Per model compartment, the men's ids in figure order.
    berth_men: Vec<Vec<u32>>,
    /// Seats showing a portrait (reset before each show).
    portrayed: Vec<ItemId>,
    drag: Option<ManDrag>,
    awards: Option<AwardTab>,
    medal: Option<u8>,
    qualification: Option<u32>,
}

/// The CREWMAN IN BASE list (`Page barracks`; observed three rows with a scroll bar): per
/// row the name and rank texts, the rank board (the sailors' grades and the higher
/// grades' arrays), the figure (a portrait for officers), three qualification badges.
const ROWS: usize = 3;
const ROW_NAME: [u32; ROWS] = [0x6700_B001, 0x6700_B002, 0x6700_B003];
const ROW_RANK: [u32; ROWS] = [0x6700_B004, 0x6700_B005, 0x6700_B006];
const ROW_GRADE_LOW: [u32; ROWS] = [0x2710_0001, 0x2710_0002, 0x2710_0003];
const ROW_GRADE_HIGH: [u32; ROWS] = [0x6700_1001, 0x6700_1002, 0x6700_1003];
const ROW_FIGURE: [u32; ROWS] = [0x2730_0001, 0x2730_0002, 0x2730_0003];
const ROW_BADGES: [[u32; 3]; ROWS] = [
    [0x2706_6001, 0x2706_6002, 0x2706_6003],
    [0x2706_6004, 0x2706_6005, 0x2706_6006],
    [0x2706_6007, 0x2706_6008, 0x2706_6009],
];
/// The rows' renown values: the layout has no item under RENOWN VALUE, so the awards
/// mode's first three count texts (the renown's font) are moved there (*ours*).
const ROW_VALUE: [u32; ROWS] = [0x6700_061B, 0x6700_061C, 0x6700_061D];
/// A row's value: right edge (canvas x; observed `400` ending at about x 478), width.
const ROW_VALUE_RIGHT: f32 = 480.0;
const ROW_VALUE_W: f32 = 60.0;
/// First grade of the higher-grade boards (`0x6700_100k`: grades 3..7; the sailors'
/// arrays grades 0..2).
const GRADE_HIGH_FIRST: usize = 3;
/// First rank string (160 Seaman .. 168 Lieutenant Sr.).
const RANK_STRING: u32 = 160;
/// The list's scroll buttons (up, down) and bar.
const LIST_UP: u32 = 0x6700_0004;
const LIST_DOWN: u32 = 0x6700_0005;
const LIST_BAR: u32 = 0x6700_0006;
/// The layout's list columns (scroll texts over the compartments; not shown: observed
/// nothing there).
const LIST_COLUMNS: [u32; 3] = [0x6700_0389, 0x6700_038A, 0x6700_038B];
/// The chosen man's file (the panel at the right; empty until a man is chosen, observed):
/// name, rank, experience and patrols values, renown value, the wounded line, the
/// qualification icons and names.
const FILE_NAME: u32 = 0x6700_0031;
const FILE_RANK: u32 = 0x6700_0032;
const FILE_EXPERIENCE: u32 = 0x6700_0030;
const FILE_PATROLS: u32 = 0x6700_0034;
const FILE_RENOWN: u32 = 0x6700_001F;
/// "Was wounded on last patrol" (string 1766).
const FILE_WOUNDED: u32 = 0x6700_0630;
const FILE_QUALS: [(u32, u32); 3] = [
    (0x2706_0001, 0x6700_000C),
    (0x2706_0002, 0x6700_000D),
    (0x2706_0003, 0x6700_000E),
];
/// The file's pictures ([`BarracksPage::show_file_pictures`]): the officer's photograph,
/// the large figure, the rank boards of the first and of the higher grades.
const FILE_PHOTO: u32 = 0x2707_0001;
pub(super) const FILE_FIGURE: u32 = 0x2750_0001;
const FILE_BOARD_LOW: u32 = 0x2708_0001;
const FILE_BOARD_HIGH: u32 = 0x2755_0001;
/// The file's labels (Qualifications, Skills, Patrols, Renown, Experience, CREWMAN
/// DESCRIPTION): shown with a chosen man.
const FILE_LABELS: [u32; 6] = [
    0x6700_0007,
    0x6700_0009,
    0x6700_000A,
    0x6700_000B,
    0x6700_AAAF,
    0x6700_0023,
];
/// The file's items nothing fills in the barracks, always hidden: the boat's emblem (it
/// belongs to the conning tower's picture) and the line the file leaves empty.
const FILE_UNFILLED: [u32; 2] = [0x6700_0024, 0x6700_0033];
/// The file's "Decorations" label and the nine decoration pictures (the crosses, the
/// Knight's Cross and its two higher grades, the clasp, the badges): cell 0 shows the
/// medal a man holds, cell 1 the empty place.
const FILE_DECORATIONS_LABEL: u32 = 0x6700_0008;
const FILE_DECORATIONS: [u32; 9] = [
    0x6700_0012,
    0x6700_0013,
    0x6700_0014,
    0x6700_0015,
    0x6700_0016,
    0x6700_0017,
    0x6700_0018,
    0x6700_0019,
    0x6700_001A,
];
/// The decoration pictures of the three grades of one cross: a man holds one grade, the
/// others of the three stay out.
const FILE_DECORATION_GRADES: [usize; 3] = [3, 4, 5];
/// The file's labels (Morale, Endurance, Resilience) and their bars: morale, endurance,
/// resilience, then the experience bar (210 wide) toward the next rank.
const FILE_BAR_LABELS: [u32; 3] = [0x6700_0027, 0x6700_0028, 0x6700_0029];
const FILE_BARS: [u32; 4] = [0x6700_0073, 0x6700_00A3, 0x6700_0131, 0x6700_0130];
/// Items of the page's use at sea (the crew and damage screen), not in the barracks
/// (observed): the damage-control team's box (title, bar, panel, seat, icon), the top
/// left panel's dark swatch, "assigned to" and its target, the hammer, Validate, the
/// repair silhouette, the hull integrity text, the dockyard's Confirm, the selection mark,
/// the status picture (`CBS03`), the dark panels below the row and the dive-state icons
/// (`crewicon`).
const SEA_ONLY: [u32; 23] = [
    0x2780_0001,
    0x6700_0043,
    0x6700_0044,
    0x6700_0300,
    0x6700_0301,
    0x6700_0302,
    0x6700_0303,
    0x6700_0304,
    0x6700_0305,
    0x6700_0061,
    0x6700_00D1,
    0x6700_0041,
    0x6700_0051,
    0x6700_031B,
    0x6700_0042,
    0x6700_0326,
    0x6700_0328,
    0x6700_0325,
    0x6700_0416,
    0x6700_0329,
    0x6700_0404,
    0x6700_001B,
    0x6700_0020,
];
/// The damage overlays' id groups over the cutaway (`hud::damage`; low byte the
/// compartment or slot + 1), hidden in base.
const SEA_OVERLAYS: [u32; 4] = [0x27A5_0000, 0x27A6_0000, 0x27A7_0000, 0x27A8_0000];
/// The header (top left; observed `U-2 TypeIIA`, then OFFICERS, PETTYOFFICERS, SAILORS,
/// each over a bar with `aboard/maximum`): the boat line (`%s %s%s`, string 80), the
/// labels (the `TOTAL CREW` text), the counts (the `Min Max Crt` text) and the three
/// bars, officers first.
const HEADER_BOAT: u32 = 0x6700_000F;
const HEADER_LABELS: u32 = 0x6700_0010;
const HEADER_COUNTS: u32 = 0x6700_001C;
const HEADER_BARS: [u32; 3] = [0x6700_0900, 0x6700_0901, 0x6700_0902];
/// Where the counts go (canvas, top-down; right of the bars as observed, *ours* to the
/// pixel).
const HEADER_COUNTS_RECT: Rect = Rect {
    x: 302.0,
    y: 98.0,
    w: 60.0,
    h: 100.0,
};
/// The backdrop (`BackPap2` at sea, `Baracs` in base, `Baracs01` in the awards mode:
/// read from the pictures, Likely).
const BACKDROP: u32 = 0x6700_0415;
const BACKDROP_BASE: usize = 1;
const BACKDROP_AWARDS: usize = 2;
/// The date (the page's `Info`).
const INFO: u32 = 0x6700_0021;
/// The renown value under CURRENT RENOWN (`Page barracks`) and its format (string 86
/// `%.02f`; observed `500.00`).
const RENOWN_ITEM: u32 = 0x6700_001E;
const RENOWN_FORMAT: u32 = 86;
/// The boat line's format (string 80 `%s %s%s`: name, `Type`, version; observed
/// `U-2 TypeIIA`).
const BOAT_FORMAT: u32 = 80;
/// The awards mode's medal pictures, the qualification choices' icons and the insignia:
/// shown only in it.
const AWARD_PICTURES: [u32; 17] = [
    0x6700_0612,
    0x6700_0613,
    0x6700_0614,
    0x6700_0615,
    0x6700_0616,
    0x6700_0617,
    0x6700_0618,
    0x6700_0640,
    0x6700_0642,
    0x6700_0643,
    0x6700_0644,
    0x6700_0645,
    0x6700_0646,
    0x6700_0647,
    0x6700_0648,
    0x6700_0649,
    0x6700_064A,
];
/// The damage-control team's compartment id (its box is not in the barracks, observed).
const DAMAGE_CONTROL: usize = 11;
/// The awards mode's tab radios (Promotions 1750, Medals 1751, Qualifications 1752).
const AWARD_TABS: [u32; 3] = [0x6700_0541, 0x6700_0542, 0x6700_0543];
/// The medal choices (strings 330..333, 336..338), top to bottom.
const MEDAL_CHOICES: std::ops::RangeInclusive<u32> = 0x6700_1613..=0x6700_1619;
/// The 32 × 32 texts beside the medal choices (*ours*: the number of each to give).
const MEDAL_COUNTS: std::ops::RangeInclusive<u32> = 0x6700_061B..=0x6700_0621;
/// The qualification choices (strings 365..373), top to bottom.
const QUALIFICATION_CHOICES: std::ops::RangeInclusive<u32> = 0x6700_1642..=0x6700_164A;
/// First qualification string (365 Watchman).
const QUALIFICATION_STRING: u32 = 365;
/// The text beside the tabs (*ours*: the promotions to give).
const PROMOTIONS_COUNT: u32 = 0x6700_0641;
/// First compartment title string (245 `bridge`; the crew page's check boxes).
const COMPARTMENT_STRING: u32 = 245;
/// `Select a crewman to assign a medal`.
const SELECT_FOR_MEDAL: u32 = 1761;
/// A seat portrait's cell in the strip (32 × 40 of 256 × 64).
const SEAT_CELL: (f32, f32) = (32.0 / 256.0, 40.0 / 64.0);

/// Which of the file's decoration places show for a man holding the pictures `held`:
/// all but the three grades of the Knight's Cross, of which only the grade he holds shows
/// (the first when he holds none).
fn decoration_places(held: &[usize]) -> [bool; 9] {
    let grade = FILE_DECORATION_GRADES
        .iter()
        .position(|g| held.contains(g))
        .unwrap_or(0);
    std::array::from_fn(|k| {
        FILE_DECORATION_GRADES
            .iter()
            .position(|&g| g == k)
            .is_none_or(|i| i == grade)
    })
}

impl BarracksPage {
    /// The barracks of a career save.
    pub fn new(career: PathBuf) -> Self {
        BarracksPage {
            career,
            view: BarracksView::default(),
            group: 2,
            chosen: None,
            top: 0,
            crew: None,
            model: CrewModel::default(),
            berth_men: Vec::new(),
            portrayed: Vec::new(),
            drag: None,
            awards: None,
            medal: None,
            qualification: None,
        }
    }

    fn reload(&mut self, cx: &ScreenCtx<'_>) {
        if let Some(v) = career_desk(cx.data).and_then(|d| d.barracks(&self.career)) {
            self.view = v;
        }
        self.build_model(cx);
    }

    /// The crew page's model of the barracks: a box per compartment of the boat, a figure
    /// per man (officer or sailor, the wounded marked), the bar the share of places filled
    /// (*ours*: in base no crew works).
    fn build_model(&mut self, cx: &ScreenCtx<'_>) {
        let v = &self.view;
        let man = |id: u32| v.men.iter().find(|m| m.id == id);
        // The damage-control team's box belongs to the page at sea (observed).
        let berths: Vec<&BerthView> = v
            .berths
            .iter()
            .filter(|b| b.compartment != DAMAGE_CONTROL)
            .collect();
        self.berth_men = berths.iter().map(|b| b.men.clone()).collect();
        self.model = CrewModel {
            date: date_text(cx, v.date),
            boat: v.boat.clone(),
            hull_integrity: 1.0,
            boat_type: v.boat_type,
            tower: None,
            guns: Vec::new(),
            labels: Vec::new(),
            compartments: berths
                .iter()
                .map(|b| {
                    let n = b.men.len();
                    CompartmentModel {
                        name: cx
                            .string(COMPARTMENT_STRING + b.compartment as u32)
                            .to_ascii_lowercase(),
                        efficiency: (n as f32 / b.capacity.max(1) as f32).min(1.0),
                        crew: b
                            .men
                            .iter()
                            .map(|&id| {
                                let m = man(id);
                                // Petty officers and officers in the brown figure
                                // (observed); officers take the portrait seats.
                                crew_look(
                                    m.is_some_and(|m| m.group >= 1),
                                    m.is_some_and(|m| m.wounded),
                                    false,
                                )
                            })
                            .collect(),
                        officers: b
                            .men
                            .iter()
                            .map(|&id| man(id).is_some_and(|m| m.group == 2))
                            .collect(),
                        members: (0..n.min(usize::from(u16::MAX)) as u16).collect(),
                        dead: vec![false; n],
                        badges: b
                            .men
                            .iter()
                            .map(|&id| {
                                man(id)?
                                    .badge
                                    .map(|q| q.saturating_sub(QUALIFICATION_STRING) as usize)
                            })
                            .collect(),
                        capacity: b.capacity,
                        ..CompartmentModel::default()
                    }
                })
                .collect(),
        };
    }

    /// The men of the CREWMAN IN BASE list in the chosen group: the men ashore and the
    /// recruits (observed: the boat's men are in the pictures, not in the list).
    fn listed(&self) -> Vec<&ManView> {
        self.view
            .men
            .iter()
            .filter(|m| !m.aboard)
            .chain(self.view.recruits.iter())
            .filter(|m| m.group == self.group)
            .collect()
    }

    fn selected(&self) -> Option<&ManView> {
        let id = self.chosen?;
        self.view
            .men
            .iter()
            .chain(self.view.recruits.iter())
            .find(|m| m.id == id)
    }

    /// Where man `id` is in the pictures ((model compartment, man)).
    fn place_of(&self, id: u32) -> Option<(usize, usize)> {
        self.berth_men
            .iter()
            .enumerate()
            .find_map(|(c, v)| v.iter().position(|&m| m == id).map(|k| (c, k)))
    }

    /// The berth of model compartment `k` (the damage-control team's left out).
    fn berth(&self, k: usize) -> Option<&BerthView> {
        self.view
            .berths
            .iter()
            .filter(|b| b.compartment != DAMAGE_CONTROL)
            .nth(k)
    }

    fn man_at(&self, place: (usize, usize)) -> Option<&ManView> {
        let id = *self.berth_men.get(place.0)?.get(place.1)?;
        self.view.men.iter().find(|m| m.id == id)
    }

    /// Chooses man `id`: his file shows (his group's list too when he is in it).
    fn select(&mut self, id: u32) {
        let Some(g) = self
            .view
            .men
            .iter()
            .chain(self.view.recruits.iter())
            .find(|m| m.id == id)
            .map(|m| m.group)
        else {
            return;
        };
        self.chosen = Some(id);
        // His group's list when he is in it (a man of the boat is not).
        let old = self.group;
        self.group = g;
        match self.listed().iter().position(|m| m.id == id) {
            Some(i) if i < self.top || i >= self.top + ROWS => {
                self.top = i.saturating_sub(ROWS - 1);
            }
            Some(_) => {}
            None => self.group = old,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_cross_shows_only_the_grade_held() {
        // None held: every place but the higher two grades.
        let none = decoration_places(&[]);
        assert_eq!(
            none,
            [true, true, true, true, false, false, true, true, true]
        );
        // The second grade held: it takes the first grade's place in the row.
        let second = decoration_places(&[0, 4]);
        assert_eq!(
            second,
            [true, true, true, false, true, false, true, true, true]
        );
        let third = decoration_places(&[5]);
        assert!(!third[3] && !third[4] && third[5]);
    }

    /// The chosen man's file: his medals' pictures (cell 0 held, 1 the empty place), one
    /// grade of the cross, the bars at his values; nothing of it with nobody chosen.
    #[test]
    fn the_file_shows_the_mans_medals_and_bars() {
        use crate::Ui;
        use crate::assets::{FontStore, TextureStore};
        use crate::state::UiState;
        use crate::tree::{CanvasPolicy, UiTree};
        use opensh_formats::menu::{MenuLayout, StringTable};
        let mut layout = String::from(
            "[G67 I0]\r\nType=1027\r\nItemID=0x67000000\r\nParentID=0x0\r\nPos=0,0,0,0\r\n",
        );
        let items = std::iter::once(FILE_DECORATIONS_LABEL)
            .chain(FILE_DECORATIONS)
            .chain(FILE_BAR_LABELS)
            .chain(FILE_BARS);
        for (k, id) in items.enumerate() {
            layout.push_str(&format!(
                "[G67 I{}]\r\nType=1031\r\nItemID=0x{id:08X}\r\nParentID=0x67000000\r\nPos=0,{},10,10\r\n",
                k + 1,
                700 - 12 * k
            ));
        }
        let mut ui = Ui {
            vfs: opensh_vfs::Vfs::default(),
            tree: UiTree::new(MenuLayout::parse(layout.as_bytes()), CanvasPolicy::Auto),
            strings: StringTable::default(),
            own: StringTable::default(),
            textures: TextureStore::default(),
            fonts: FontStore::default(),
            help: Default::default(),
        };
        let page = ui.tree.node(ItemId(0x6700_0000)).expect("page");
        let mut state = UiState::default();
        let mut data = FrontEndData::default();
        let mut actions = Vec::new();
        let pages = [page];
        let mut cx = ScreenCtx {
            ui: &mut ui,
            state: &mut state,
            data: &mut data,
            pages: &pages,
            actions: &mut actions,
        };
        let barracks = BarracksPage::new(PathBuf::new());
        // The Iron Cross second class, the Knight's Cross' second grade, the wound badge.
        let man = ManView {
            medal_icons: vec![0, 4, 8],
            bars: [0.5, 1.0, 0.25, 0.75],
            ..ManView::default()
        };
        barracks.show_file_decorations(&mut cx, Some(&man));
        let id = ItemId;
        assert!(cx.state.is_visible(id(FILE_DECORATIONS_LABEL)));
        let shown: Vec<bool> = FILE_DECORATIONS
            .iter()
            .map(|&k| cx.state.is_visible(id(k)))
            .collect();
        assert_eq!(
            shown,
            [true, true, true, false, true, false, true, true, true]
        );
        let cells: Vec<usize> = FILE_DECORATIONS
            .iter()
            .map(|&k| cx.state.value(id(k)))
            .collect();
        assert_eq!(cells, [0, 1, 1, 1, 0, 1, 1, 1, 0]);
        for (k, want) in FILE_BARS.into_iter().zip([0.5, 1.0, 0.25, 0.75]) {
            assert!(cx.state.is_visible(id(k)));
            assert_eq!(cx.state.slider(id(k)), Some(want));
        }
        assert!(FILE_BAR_LABELS.iter().all(|&k| cx.state.is_visible(id(k))));
        // Nobody chosen: the whole of it hidden.
        barracks.show_file_decorations(&mut cx, None);
        let all = std::iter::once(FILE_DECORATIONS_LABEL)
            .chain(FILE_DECORATIONS)
            .chain(FILE_BAR_LABELS)
            .chain(FILE_BARS);
        for k in all {
            assert!(!cx.state.is_visible(id(k)), "{k:#x}");
        }
    }

    #[test]
    fn the_unfilled_items_stay_out_of_the_filled_ones() {
        for k in FILE_UNFILLED {
            assert!(!FILE_DECORATIONS.contains(&k) && !FILE_BARS.contains(&k));
            assert!(!FILE_BAR_LABELS.contains(&k) && k != FILE_DECORATIONS_LABEL);
        }
    }
}
