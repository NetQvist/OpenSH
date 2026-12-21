use super::*;
use crate::tree::Canvas;

// ---------------------------------------------------------------------------------------
// Dockyard.

/// UBOAT (`Page Uboat`): the tabs (radios), the categories (`List`), what is on sale in
/// the selected one (`ListWeapons`), its data sheet (`RdScroll`), renown and CONFIRM.
#[derive(Debug)]
pub struct Dockyard {
    career: PathBuf,
    view: DockyardView,
    tab: usize,
    category: usize,
    row: Option<usize>,
}

/// The U-boat tab (its list shows the boats on offer themselves, observed).
pub(super) const BOAT_TAB: usize = 0;
/// The boats' data sheets: menu strings from 850 whose second alternative names the
/// type (`...;Type IIA`), searched over this range.
pub(super) const BOAT_SHEETS: std::ops::Range<u32> = 850..865;
/// The small boat pictures of the item header (`Typ<n>_2`, by picture index; read from
/// the files, Likely).
pub(super) const BOAT_ICONS: [&str; 4] = [
    "data/menu/data/Typ2_2.tga",
    "data/menu/data/Typ7_2.tga",
    "data/menu/data/Typ9_2.tga",
    "data/menu/data/Typ21_2.tga",
];
/// The gun pictures' items over the boat by gun position (`[M01]`.. of the tower's file):
/// the gun and its silhouette item (`<name>s`, not drawn: the file's fourth material "for
/// shadow"; where the original shows it is not observed). Read from the item names
/// (`M1`, `A01`, `A01_1`, `37`, `37_1`, `37_2`; Likely).
pub(super) const GUN_ITEMS: [(&str, &str); 6] = [
    ("M01", "M1"),
    ("A01", "A01"),
    ("A02", "A01_1"),
    ("S01", "37"),
    ("S02", "37_1"),
    ("S03", "37_2"),
];

impl Dockyard {
    /// The dockyard of a career save.
    pub fn new(career: PathBuf) -> Self {
        Dockyard {
            career,
            view: DockyardView::default(),
            tab: 0,
            category: 0,
            row: None,
        }
    }

    pub(super) fn reload(&mut self, data: &FrontEndData) {
        if let Some(v) = career_desk(data).and_then(|d| d.dockyard(&self.career)) {
            self.view = v;
        }
    }

    pub(super) fn categories(&self) -> &[DockCategory] {
        &self.view.tabs[self.tab]
    }

    /// The rows the page lists: on the U-boat tab the boats the player has or can buy
    /// (observed: only the flotilla's `IIA` in 1939), else the chosen category's.
    pub(super) fn rows(&self) -> Vec<&DockRow> {
        if self.tab == BOAT_TAB {
            self.categories()
                .iter()
                .flat_map(|c| &c.rows)
                .filter(|r| r.fitted || r.refusal.is_none())
                .collect()
        } else {
            self.categories()
                .get(self.category)
                .map(|c| c.rows.iter().collect())
                .unwrap_or_default()
        }
    }

    pub(super) fn selected(&self) -> Option<&DockRow> {
        self.rows().get(self.row?).copied()
    }

    /// Chooses the fitted row when none is chosen (observed: the own boat shown).
    pub(super) fn default_row(&mut self) {
        if self.row.is_none() {
            self.row = self.rows().iter().position(|r| r.fitted);
        }
    }

    /// The tabs, the info box, the date and the boat line, and the boat picture.
    fn show_header(&self, cx: &mut ScreenCtx<'_>) {
        for (i, text) in desk_strings::TABS.iter().enumerate() {
            // The tab radio, by its text (its panel's group has the same name).
            if let Some(id) = cx.item_by_text(*text, Some(ItemKind::Radio)) {
                cx.state.set_selected(id, i == self.tab);
            }
        }
        let v = &self.view;
        // The info box (observed: captain, rank, renown) and the date under it.
        let desc = format!(
            "{}|{}||{}|{}||{}|{:.2}",
            cx.string(super::super::career::strings::CAPTAIN),
            v.captain,
            cx.string(super::super::career::office_labels::RANK),
            super::super::career::rank_name(cx, v.rank),
            cx.string(super::super::career::office_labels::RENOWN),
            v.renown,
        );
        set_named(cx, "Desc", desc);
        set_named(cx, "Info", date_text(cx, v.date));
        let line = format!("{} Type{}", v.hull, v.boat);
        set_named(cx, "Nume", line.trim().to_string());
        // Not on the page in the observed dockyard: the close box, the marker dots.
        let close = cx.item_named("Close");
        cx.show(close, false);
        for k in 2..=9 {
            let dot = cx.item_named(&format!("Pct{k}"));
            cx.show(dot, false);
        }
        if let Some(id) = cx.item_named("Uboat") {
            cx.state.set_value(id, v.picture);
        }
    }

    /// The fitted conning tower, guns and emblem over the boat.
    fn show_pictures(&self, cx: &mut ScreenCtx<'_>) {
        let v = &self.view;
        // The fitted conning tower over the boat.
        let tower = cx.item_named("ConningT");
        // The files' positions are y-up on the page's canvas (stock 768, the packs' own).
        let canvas_h = tower
            .and_then(|id| cx.ui.tree.node(id))
            .map_or(Canvas::STOCK.height, |n| cx.ui.tree.canvas(n).height);
        let pic = v
            .tower
            .and_then(|t| tower_picture_on(&cx.ui.vfs, t, canvas_h));
        cx.show(tower, pic.is_some());
        if let (Some(id), Some((path, crop, rect))) = (tower, pic) {
            cx.state.set_image(id, Some(path));
            cx.state.set_image_crop(id, Some(crop));
            cx.state.set_canvas_rect(id, Some(rect));
        }
        // The fitted guns over the boat (observed: the 1939 IIA's flak on its tower).
        for (name, pic) in gun_pictures_on(&cx.ui.vfs, v.tower, &v.guns, canvas_h) {
            let item = cx.item_named(name);
            let shadow = cx.item_named(&format!("{name}s"));
            cx.show(shadow, false);
            cx.show(item, pic.is_some());
            if let (Some(id), Some((path, crop, rect))) = (item, pic) {
                cx.state.set_image(id, Some(path));
                cx.state.set_image_crop(id, Some(crop));
                cx.state.set_canvas_rect(id, Some(rect));
            }
        }
        // The emblem on the tower picture (`EMblema`, at the tower's `PozEmblem`): the chosen
        // emblem row's picture while it is chosen, else the boat's.
        let emblem = cx.item_named("EMblema");
        let picture = self
            .selected()
            .and_then(|r| r.picture.clone())
            .or_else(|| v.emblem.clone());
        let place = v.tower.and_then(|t| emblem_place(&cx.ui.vfs, t));
        let size = emblem
            .and_then(|id| cx.ui.tree.node(id))
            .and_then(|n| cx.ui.tree.nodes[n].rect.map(|r| (n, r)));
        let drawn = match (emblem, picture, place, size) {
            (Some(id), Some(path), Some((x, y)), Some((node, r))) => {
                cx.state.set_image(id, Some(path));
                cx.state.set_image_crop(id, None);
                cx.state
                    .set_canvas_rect(id, Some(Rect::new(x, canvas_h - y, r.w, r.h)));
                // The layout lists it before the tower picture: on top of it.
                cx.state.raise(node);
                true
            }
            _ => false,
        };
        cx.show(emblem, drawn);
    }

    pub(super) fn show(&self, cx: &mut ScreenCtx<'_>) {
        self.show_header(cx);
        self.show_pictures(cx);
        let v = &self.view;
        let boats = self.tab == BOAT_TAB;
        let names: Vec<String> = self
            .rows()
            .iter()
            .map(|r| {
                let mark = if r.fitted && !boats { "* " } else { "" };
                let count = r.count.map_or(String::new(), |n| format!("  {n}"));
                format!("{mark}{}{count}", name_of(cx, r.name_string, &r.name))
            })
            .collect();
        let cats: Vec<String> = self
            .categories()
            .iter()
            .map(|c| name_of(cx, c.name_string, &c.name))
            .collect();
        let (left, right) = if boats {
            (names, Vec::new())
        } else {
            (cats, names)
        };
        if let Some(list) = cx.item_named("List") {
            let n = left.len();
            cx.state.set_rows(list, left);
            let sel = if boats {
                self.row
            } else {
                (n > 0).then_some(self.category)
            };
            cx.state.select_row(list, sel, 1);
        }
        if let Some(list) = cx.item_named("ListWeapons") {
            cx.state.set_visible(list, !boats);
            cx.state.set_rows(list, right);
            cx.state
                .select_row(list, if boats { None } else { self.row }, 1);
        }
        let selected = self.selected();
        let header = match selected {
            Some(r) if boats => format!("Type{}", r.name),
            Some(r) => name_of(cx, r.name_string, &r.name),
            None => cx.string(desk_strings::TABS[self.tab]),
        };
        set_named(cx, "RdType", header);
        let icon = cx.item_named("RdPict");
        let shown = boats && selected.is_some();
        cx.show(icon, shown);
        if let (Some(id), true) = (icon, shown) {
            let path = BOAT_ICONS.get(v.picture).unwrap_or(&BOAT_ICONS[0]);
            cx.state.set_image(id, Some(path.to_string()));
            // The picture is 256 × 32: drawn at that shape at the item's left.
            let rect = cx.ui.tree.node(id).and_then(|n| cx.ui.tree.nodes[n].rect);
            cx.state.set_canvas_rect(
                id,
                rect.map(|r| Rect::new(r.x + 59.0, r.y + 14.0, 88.0, 16.0)),
            );
        }
        let sheet = selected.map_or(String::new(), |r| {
            let mut lines = Vec::new();
            match boats.then(|| boat_sheet(cx, &r.name)).flatten() {
                Some(s) => lines.push(s),
                None => {
                    lines.push(name_of(cx, r.name_string, &r.name));
                    lines.extend(r.sheet.iter().cloned());
                }
            }
            if let Some(s) = &r.refusal {
                lines.push(s.show(cx));
            }
            lines.join("|")
        });
        set_named(cx, "RdScroll", sheet);
        // Renown: the chosen item's price (observed `Renown 0` for the own boat; *ours*:
        // what is already fitted costs nothing).
        let price = selected.map_or(0.0, |r| if r.fitted { 0.0 } else { r.price });
        let renown = format(&cx.string(desk_strings::RENOWN_VALUE), &[Arg::from(price)]);
        set_named(cx, "Renown", renown);
        // CONFIRM only with something to buy (observed absent with the own boat chosen).
        let buy = selected.is_some_and(|r| !r.fitted && r.refusal.is_none());
        let validate = cx.item_named("Validate");
        cx.show(validate, buy);
    }
}

/// A boat's data sheet (the menu string whose second alternative is `Type <name>`), its
/// first alternative with the `|` line breaks.
pub(super) fn boat_sheet(cx: &ScreenCtx<'_>, name: &str) -> Option<String> {
    let want = format!("Type {name}");
    BOAT_SHEETS.into_iter().find_map(|k| {
        let s = cx.ui.strings.get(k)?;
        let (sheet, title) = s.split_once(';')?;
        title
            .trim()
            .eq_ignore_ascii_case(&want)
            .then(|| sheet.to_string())
    })
}

impl Screen for Dockyard {
    fn name(&self) -> &'static str {
        "uboat"
    }

    fn pages(&self) -> Vec<&'static str> {
        vec!["Uboat"]
    }

    fn enter(&mut self, cx: &mut ScreenCtx<'_>, _again: bool) {
        if career_desk(cx.data).is_none() {
            cx.emit(Action::NotAvailable("uboat"));
        }
        self.reload(cx.data);
        self.default_row();
        self.show(cx);
    }

    fn event(&mut self, cx: &mut ScreenCtx<'_>, event: &UiEvent) -> Nav {
        match *event {
            UiEvent::Clicked(id) => {
                let tab = (0..6).find(|&i| {
                    cx.item_by_text(desk_strings::TABS[i], Some(ItemKind::Radio)) == Some(id)
                });
                if let Some(t) = tab {
                    self.tab = t;
                    self.category = 0;
                    self.row = None;
                    self.default_row();
                    self.show(cx);
                } else if cx.is_named(id, "Validate") {
                    let Some(r) = self.selected().cloned() else {
                        return Nav::Stay;
                    };
                    let Some(desk) = career_desk(cx.data) else {
                        return Nav::Stay;
                    };
                    if let Err(s) = desk.buy(&self.career, &r.key) {
                        return refuse(cx, &s);
                    }
                    self.reload(cx.data);
                    self.show(cx);
                }
            }
            UiEvent::Selected { item, row } => {
                if cx.is_named(item, "List") {
                    if self.tab == BOAT_TAB {
                        self.row = Some(row);
                    } else {
                        self.category = row;
                        self.row = None;
                    }
                    self.show(cx);
                } else if cx.is_named(item, "ListWeapons") {
                    self.row = Some(row);
                    self.show(cx);
                }
            }
            _ => {}
        }
        Nav::Stay
    }
}
