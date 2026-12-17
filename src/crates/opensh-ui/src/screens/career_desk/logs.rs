use super::*;

// ---------------------------------------------------------------------------------------
// Log pages.

/// Which log page.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LogPage {
    /// Career history (the captain's log).
    History,
    /// Decorations.
    Awards,
    /// The aces list.
    Aces,
    /// Personnel files.
    Files,
    /// Transfer request.
    Transfer,
}

impl LogPage {
    pub(super) fn page(self) -> &'static str {
        match self {
            LogPage::History => "Page_CareerHist",
            LogPage::Awards => "Page_Awards",
            LogPage::Aces => "Page_UboatAces",
            LogPage::Files => "Page_PersFiles",
            LogPage::Transfer => "Page_Transfer",
        }
    }
}

/// A log page of the desk (LOGS).
#[derive(Debug)]
pub struct LogPageScreen {
    career: PathBuf,
    which: LogPage,
    view: LogsView,
    page: usize,
    answer: Option<String>,
}

/// The personnel file's labels (menu strings): CREWMAN DESCRIPTION, NAME & RANK,
/// `Experience:`, `Patrols:`, Qualifications, Medals, Resilience, Morale, Endurance.
pub(super) mod file_strings {
    pub const TITLE: u32 = 1977;
    pub const NAME_RANK: u32 = 1978;
    pub const EXPERIENCE: u32 = 1951;
    pub const PATROLS: u32 = 233;
    pub const QUALIFICATIONS: u32 = 230;
    pub const MEDALS: u32 = 1751;
    pub const RESILIENCE: u32 = 1982;
    pub const MORALE: u32 = 1980;
    pub const ENDURANCE: u32 = 1981;
    pub const WOUNDED: u32 = 1766;
}

/// The photograph on a personnel file (canvas px): the face (64 × 80 texels of the
/// portrait) at the file's top right, inside the `Files` text's rectangle (*ours*: the page
/// has no picture item; the selection marker `Sel`, unused on this page, carries it).
pub(super) const PHOTO: (f32, f32) = (64.0, 80.0);
/// A petty officer's or a sailor's figure on his personnel file (canvas px: the barracks
/// file's large figure, 32 × 128), where an officer's photograph goes (*ours*).
pub(super) const FIGURE: (f32, f32) = (32.0, 128.0);
/// The photo's inset from the file's top right corner (canvas px, *ours*).
pub(super) const PHOTO_INSET: f32 = 12.0;

/// The award pictures (`Page_Awards`).
pub(super) const AWARD_ITEMS: [&str; 6] = ["M1", "M2", "M3", "M4", "M5", "M6"];

/// What an award picture shows of the captain's decorations ([`LogsView::decorations`],
/// `Basic.cfg [PLAYER_RENOWN] MedalScore0..6`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum AwardPicture {
    /// One decoration (its index).
    Decoration(usize),
    /// The Knight's Cross: its pictures are the grades from [`KNIGHT_FIRST`] on.
    Knight,
}

/// The first of the Knight's Cross grades among the decorations (`MedalScore2`, "knight";
/// then oak leaves, swords, diamonds, the top grade: `M6`'s five pictures).
pub(super) const KNIGHT_FIRST: usize = 2;

/// The first of the three further awards (badge, front clasp, German Cross) among the
/// decorations: after the seven `MedalScore` ones.
pub(super) const FURTHER_FIRST: usize = 7;

/// The decoration of each award picture, read from the pictures the layout crops from
/// `insigne.tga` (Likely): `M1` the U-boat badge, `M2` the front clasp, `M3` the
/// German Cross (the three further awards, decorations 7 to 9), `M4` the Iron Cross
/// second class, `M5` first class, `M6` the Knight's Cross and its grades.
pub(super) const AWARD_OF_ITEM: [Option<AwardPicture>; 6] = [
    Some(AwardPicture::Decoration(FURTHER_FIRST)),
    Some(AwardPicture::Decoration(FURTHER_FIRST + 1)),
    Some(AwardPicture::Decoration(FURTHER_FIRST + 2)),
    Some(AwardPicture::Decoration(0)),
    Some(AwardPicture::Decoration(1)),
    Some(AwardPicture::Knight),
];

/// Per award picture ([`AWARD_ITEMS`]): shown with which of its pictures (`None`: hidden),
/// for the captain's decorations held (`decorations[k]`: `MedalScore<k>` reached, from
/// [`FURTHER_FIRST`] the badge, the front clasp and the German Cross).
pub(super) fn award_pictures(decorations: &[bool]) -> [Option<usize>; 6] {
    let held = |k: usize| decorations.get(k).copied().unwrap_or(false);
    // The Knight's Cross grades: the highest held picks `M6`'s picture.
    let knight = (KNIGHT_FIRST..FURTHER_FIRST).rev().find(|&k| held(k));
    AWARD_OF_ITEM.map(|p| match p {
        Some(AwardPicture::Decoration(k)) => held(k).then_some(0),
        Some(AwardPicture::Knight) => knight.map(|k| k - KNIGHT_FIRST),
        None => None,
    })
}

impl LogPageScreen {
    /// Log page `which` of a career save.
    pub fn new(career: PathBuf, which: LogPage) -> Self {
        LogPageScreen {
            career,
            which,
            view: LogsView::default(),
            page: 0,
            answer: None,
        }
    }

    pub(super) fn show(&self, cx: &mut ScreenCtx<'_>) {
        match self.which {
            LogPage::History => {
                let lines: Vec<String> = self
                    .view
                    .history
                    .iter()
                    .map(|l| format!("{}  {}", date_text(cx, l.date), words_text(cx, &l.words)))
                    .collect();
                set_named(cx, "History", lines.join("|"));
            }
            LogPage::Awards => {
                let shown = award_pictures(&self.view.decorations);
                for (item, picture) in AWARD_ITEMS.iter().zip(shown) {
                    let id = cx.item_named(item);
                    cx.show(id, picture.is_some());
                    if let (Some(id), Some(v)) = (id, picture) {
                        cx.state.set_value(id, v);
                    }
                }
            }
            LogPage::Aces => {
                let names: Vec<&str> = self.view.aces.iter().map(|a| a.0.as_str()).collect();
                let tons: Vec<String> = self
                    .view
                    .aces
                    .iter()
                    .map(|a| format!("{:.0}", a.1))
                    .collect();
                set_named(cx, "FirstScroll", names.join("|"));
                set_named(cx, "Values(Tones)", tons.join("|"));
            }
            LogPage::Files => self.show_file(cx),
            LogPage::Transfer => {
                for k in 0..8 {
                    let f = self.view.flotillas.get(k);
                    let check = cx.item_named(&format!("FT{}", k + 1));
                    let status = cx
                        .item_named(&format!("Status{}", k + 1))
                        .or_else(|| cx.item_named(&format!("Status {}", k + 1)));
                    for n in [format!("F{}", k + 1), format!("BF{}", k + 1)] {
                        let id = cx.item_named(&n);
                        cx.show(id, f.is_some());
                    }
                    cx.show(check, f.is_some());
                    cx.show(status, f.is_some());
                    if let Some(f) = f {
                        let name = cx.string(f.name_string);
                        cx.set_text(check, name);
                        if let Some(c) = check {
                            cx.state.set_selected(c, f.current);
                        }
                        let s = f.refusal.as_ref().map(|s| s.show(cx)).unwrap_or_default();
                        cx.set_text(status, s);
                    }
                }
                set_named(cx, "Scroll", self.answer.clone().unwrap_or_default());
            }
        }
    }
}

impl LogPageScreen {
    /// A personnel file: the man's name and rank, experience and patrols, his
    /// qualifications and medals and what they give him, under the data's labels; his
    /// photograph (officers) at the top right.
    pub(super) fn show_file(&self, cx: &mut ScreenCtx<'_>) {
        use file_strings as f;
        let man = self.view.files.get(self.page);
        let text = man.map_or(String::new(), |m| {
            let list = |v: &[u32]| {
                v.iter()
                    .map(|q| cx.string(*q))
                    .collect::<Vec<_>>()
                    .join(", ")
            };
            let mut lines = vec![
                cx.string(f::TITLE),
                String::new(),
                cx.string(f::NAME_RANK),
                format!("{} {}", cx.string(m.rank_string), m.name),
                String::new(),
                format!("{} {:.0}", cx.string(f::EXPERIENCE), m.experience),
                format!("{} {}", cx.string(f::PATROLS), m.patrols),
                String::new(),
                cx.string(f::QUALIFICATIONS),
                list(&m.qualifications),
                String::new(),
                cx.string(f::MEDALS),
                list(&m.medals),
                String::new(),
                format!("{}: +{:.0}", cx.string(f::RESILIENCE), m.bonuses[0]),
                format!("{}: +{:.0}", cx.string(f::MORALE), m.bonuses[1]),
                format!("{}: +{:.0}", cx.string(f::ENDURANCE), m.bonuses[2]),
            ];
            if m.wounded {
                lines.push(String::new());
                lines.push(cx.string(f::WOUNDED));
            }
            lines.join("|")
        });
        set_named(cx, "Files", text);
        let photo = cx.item_named("Sel");
        let file = cx.item_named("Files");
        let rect = file.and_then(|id| {
            let n = cx.ui.tree.node(id)?;
            cx.ui.tree.nodes[n].rect
        });
        let Some(p) = photo else { return };
        match (man.and_then(|m| m.portrait), rect) {
            (Some(k), Some(r)) => {
                cx.state.set_image(p, Some(portrait_photo(k)));
                cx.state
                    .set_image_crop(p, Some([0.0, 0.0, 1.0, PHOTO.1 / 128.0]));
                cx.state.set_canvas_rect(
                    p,
                    Some(crate::tree::Rect::new(
                        r.right() - PHOTO.0 - PHOTO_INSET,
                        r.y + PHOTO_INSET,
                        PHOTO.0,
                        PHOTO.1,
                    )),
                );
                cx.state.set_visible(p, true);
            }
            // A petty officer or a sailor: his large figure as the barracks' file shows
            // it (the layout's `petsea00` cells, `FILE_FIGURE`).
            (None, Some(r)) if man.is_some() => {
                let cell = man.map_or(0, |m| usize::from(m.group == 0));
                let mat = cx
                    .ui
                    .tree
                    .node(ItemId(FILE_FIGURE))
                    .and_then(|n| cx.ui.tree.layout.items[n].materials.get(cell).cloned())
                    .flatten();
                let Some(mat) = mat else {
                    cx.state.set_visible(p, false);
                    return;
                };
                cx.state.set_image(p, Some(mat.path.clone()));
                cx.state.set_image_crop(p, mat.crop);
                cx.state.set_canvas_rect(
                    p,
                    Some(crate::tree::Rect::new(
                        r.right() - FIGURE.0 - PHOTO_INSET,
                        r.y + PHOTO_INSET,
                        FIGURE.0,
                        FIGURE.1,
                    )),
                );
                cx.state.set_visible(p, true);
            }
            _ => cx.state.set_visible(p, false),
        }
    }
}

impl Screen for LogPageScreen {
    fn name(&self) -> &'static str {
        match self.which {
            LogPage::History => "career history",
            LogPage::Awards => "awards",
            LogPage::Aces => "u-boat aces",
            LogPage::Files => "personal files",
            LogPage::Transfer => "transfer",
        }
    }

    fn pages(&self) -> Vec<&'static str> {
        vec![self.which.page()]
    }

    fn enter(&mut self, cx: &mut ScreenCtx<'_>, _again: bool) {
        match career_desk(cx.data).and_then(|d| d.logs(&self.career)) {
            Some(v) => self.view = v,
            None => cx.emit(Action::NotAvailable(self.name())),
        }
        self.show(cx);
    }

    fn event(&mut self, cx: &mut ScreenCtx<'_>, event: &UiEvent) -> Nav {
        let id = match *event {
            UiEvent::Clicked(id) | UiEvent::Toggled(id, _) => id,
            _ => return Nav::Stay,
        };
        match self.which {
            LogPage::Files => {
                let n = self.view.files.len().max(1);
                if cx.is_named(id, "Next") {
                    self.page = (self.page + 1) % n;
                } else if cx.is_named(id, "Prev") {
                    self.page = (self.page + n - 1) % n;
                }
                self.show(cx);
            }
            LogPage::Transfer => {
                if let Some(k) = (0..8).find(|k| cx.is_named(id, &format!("FT{}", k + 1))) {
                    self.page = k;
                    for j in 0..8 {
                        if let Some(c) = cx.item_named(&format!("FT{}", j + 1)) {
                            cx.state.set_selected(c, j == k);
                        }
                    }
                } else if cx.is_named(id, "Transfer")
                    && let Some(f) = self.view.flotillas.get(self.page).cloned()
                    && let Some(desk) = career_desk(cx.data)
                {
                    let s = match desk.transfer(&self.career, f.index) {
                        Ok(s) | Err(s) => s,
                    };
                    self.answer = Some(s.show(cx));
                    if let Some(v) = desk.logs(&self.career) {
                        self.view = v;
                    }
                    self.show(cx);
                }
            }
            _ => {}
        }
        Nav::Stay
    }
}

#[cfg(test)]
mod award_tests {
    use super::super::award_pictures;

    /// The Iron Cross second class is `M4` (not `M1`, the war badge); the Knight's Cross
    /// shows its highest grade held on `M6`.
    #[test]
    fn decorations_pick_their_pictures() {
        assert_eq!(award_pictures(&[]), [None; 6]);
        assert_eq!(
            award_pictures(&[true, false, false]),
            [None, None, None, Some(0), None, None]
        );
        assert_eq!(
            award_pictures(&[true, true, true, true, false, false, false]),
            [None, None, None, Some(0), Some(0), Some(1)]
        );
        assert_eq!(
            award_pictures(&[true; 7]),
            [None, None, None, Some(0), Some(0), Some(4)]
        );
        // The three further awards are the first three pictures.
        let mut held = [false; 10];
        held[8] = true;
        assert_eq!(
            award_pictures(&held),
            [None, Some(0), None, None, None, None]
        );
        assert_eq!(
            award_pictures(&[true; 10]),
            [Some(0), Some(0), Some(0), Some(0), Some(0), Some(4)]
        );
    }
}
