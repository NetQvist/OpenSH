use super::*;

impl Crew {
    /// Moves a box's title, icon, bar, frame and leader seat where [`Crew::boxes`]
    /// puts it (back to the layout when it is not moved) and stretches the frame's dark
    /// swatch over it (the layout's `No stretch` frames are 2x2 texels; observed: dark
    /// boxes).
    pub(super) fn place_box(&self, state: &mut UiState, c: &Compartment, b: Option<BoxPlace>) {
        let mut items: Vec<ItemId> = vec![c.title.0];
        items.extend(c.icon.map(|i| i.0));
        items.extend(c.bar.map(|i| i.0));
        items.extend(c.frame.map(|i| i.0));
        items.extend(c.leader.map(|i| i.0));
        items.extend(c.seats.iter().copied());
        items.extend(c.inner.iter().map(|i| i.0));
        for i in items {
            state.set_canvas_rect(i, None);
        }
        let Some((fid, fr)) = c.frame else { return };
        state.set_image(fid, c.frame_image.clone());
        let Some(b) = b.filter(|b| b.moved) else {
            return;
        };
        let to = b.frame;
        state.set_canvas_rect(fid, Some(to));
        // A box the layout parks off the page takes its offsets from a placed box of
        // the row (the diesel engines' first); a laid-out box moves sideways.
        let reference = if fr.w >= 1.0 {
            Some((
                fr,
                c.title.1,
                c.icon.map(|i| i.1),
                c.bar.map(|i| i.1),
                c.leader.map(|i| i.1),
            ))
        } else {
            self.compartments
                .iter()
                .filter(|o| STERN_SHARE.contains(&o.text))
                .find_map(|o| {
                    let (_, of) = o.frame.filter(|f| f.1.w >= 1.0 && f.1.h >= 100.0)?;
                    Some((
                        of,
                        o.title.1,
                        o.icon.map(|i| i.1),
                        o.bar.map(|i| i.1),
                        o.leader.map(|i| i.1),
                    ))
                })
        };
        let moved =
            |r: Rect, from: Rect| Rect::new(to.x + r.x - from.x, to.y + r.y - from.y, r.w, r.h);
        match reference {
            // A gun box: its title and icon stay; the bar runs over the box.
            _ if fr.h < 100.0 => {
                if let Some((bar, r)) = c.bar {
                    let h = if r.h >= 1.0 { r.h } else { BAR_HEIGHT };
                    state.set_canvas_rect(bar, Some(Rect::new(to.x, r.y, to.w, h)));
                }
            }
            Some((rf, title, icon, bar, leader)) => {
                state.set_canvas_rect(
                    c.title.0,
                    Some(Rect::new(
                        to.x + title.x - rf.x,
                        to.y + title.y - rf.y,
                        c.title.1.w,
                        c.title.1.h,
                    )),
                );
                if let (Some((id, own)), Some(r)) = (c.icon, icon) {
                    state.set_canvas_rect(
                        id,
                        Some(Rect::new(
                            to.x + r.x - rf.x,
                            to.y + r.y - rf.y,
                            own.w,
                            own.h,
                        )),
                    );
                }
                if let (Some((id, _)), Some(r)) = (c.bar, bar) {
                    let r = moved(r, rf);
                    state.set_canvas_rect(id, Some(Rect::new(to.x, r.y, to.w, r.h)));
                }
                if let (Some((id, own)), Some(r)) = (c.leader, leader) {
                    state.set_canvas_rect(
                        id,
                        Some(Rect::new(
                            to.x + r.x - rf.x,
                            to.y + r.y - rf.y,
                            own.w,
                            own.h,
                        )),
                    );
                }
            }
            None => {}
        }
        // A laid-out box's seats and other items move into the new box.
        if fr.w >= 1.0 && fr.h >= 100.0 {
            for (&seat, &r) in c.seats.iter().zip(&c.seat_rects) {
                state.set_canvas_rect(seat, Some(map_into(r, fr, to)));
            }
            for &(id, r) in &c.inner {
                state.set_canvas_rect(id, Some(map_into(r, fr, to)));
            }
        }
    }

    /// The fitted tower and its guns over the cutaway (observed on the eight stock boats'
    /// crew screens: the tower and the guns of the boat's fit): the pictures of the tower's
    /// `conning_barracks_<i>.cfg` (`[CT]`, the guns' positions), as the dockyard draws them.
    pub(super) fn show_tower(&self, ui: &Ui, state: &mut UiState, crew: &CrewModel) {
        use crate::screens::career_desk::{gun_pictures, tower_picture_in};
        let key = (crew.tower, crew.guns.clone());
        let mut cache = self.tower_cache.borrow_mut();
        if cache.as_ref().is_none_or(|c| c.0 != key) {
            // Read once per fit (the files are not read every frame).
            let tower = crew.tower.and_then(|t| tower_picture_in(&ui.vfs, t));
            let guns = gun_pictures(&ui.vfs, crew.tower, &crew.guns);
            let pictures = std::iter::once(tower)
                .chain(guns.into_iter().map(|g| g.1))
                .collect();
            *cache = Some((key, pictures));
        }
        let pictures = cache.as_ref().map_or(&[][..], |c| &c.1[..]);
        // The files' positions are y-up on the 768-high canvas; a mod's page on a taller
        // canvas keeps them y-up (as `Tree::set_canvas` moves its items).
        let dy = self
            .tower_items
            .first()
            .and_then(|&id| ui.tree.node(id))
            .map_or(0.0, |n| {
                ui.tree.canvas(n).height - crate::tree::Canvas::STOCK.height
            });
        let mut items = self.tower_items.iter();
        for (pic, &id) in pictures.iter().cloned().zip(items.by_ref()) {
            state.set_visible(id, pic.is_some());
            if let Some((path, crop, mut rect)) = pic {
                rect.y += dy;
                state.set_image(id, Some(path));
                state.set_image_crop(id, Some(crop));
                state.set_canvas_rect(id, Some(rect));
            }
        }
        for &id in items {
            state.set_visible(id, false);
        }
    }

    /// Shows the crew at sea; `highlight` is the man under the pointer or being dragged
    /// ((compartment, man) as [`Crew::man_at`] gives); `selected` the room picked with a
    /// press on its title, whose title check box is ticked (the selected look; the
    /// highlighted look stays the pointer's).
    pub fn update(
        &self,
        ui: &Ui,
        state: &mut UiState,
        model: &HudModel,
        highlight: Option<(usize, usize)>,
        info: Option<usize>,
        selected: Option<usize>,
    ) {
        let Some(crew) = model.crew.as_ref() else {
            return;
        };
        self.show(ui, state, crew, highlight, info, true);
        for c in &self.compartments {
            let on = selected.is_some() && Self::model_of(crew, c) == selected;
            state.set_selected(c.title.0, on);
        }
        let surfaced = !model
            .unavailable
            .contains(&crate::hud::model::Station::Bridge);
        self.show_presets(state, surfaced);
    }

    /// The six squares at sea: the arrangements of the other state (surfaced or dived)
    /// disabled, the rest in their normal or, under the pointer, hover look (the layout's
    /// material slot by [`crate::state::ButtonLook`]). A click on an enabled one rearranges
    /// the crew ([`Hud::crew_preset_press`](crate::hud::Hud)).
    pub(super) fn show_presets(&self, state: &mut UiState, surfaced: bool) {
        for &(id, tip) in &self.presets {
            state.set_visible(id, true);
            state.set_enabled(id, Self::preset_enabled(tip, surfaced));
            state.set_value(id, state.button_look(id).slots()[0]);
        }
    }

    /// The portrait seats shown for `crew`: (seat item, model compartment, man).
    pub fn seats(&self, crew: &CrewModel) -> Vec<(ItemId, usize, usize)> {
        self.slots(crew)
            .into_iter()
            .filter(|s| s.seat)
            .filter_map(|s| Some((s.item, s.compartment, s.man?)))
            .collect()
    }

    /// Shows `crew` on the page: at sea ([`Crew::update`]) the base's items are hidden and
    /// the panel below the row describes compartment `info`; in base (the barracks,
    /// `screens::career_desk`) the base's items stay and the panel is left alone.
    pub fn show(
        &self,
        ui: &Ui,
        state: &mut UiState,
        crew: &CrewModel,
        highlight: Option<(usize, usize)>,
        info: Option<usize>,
        at_sea: bool,
    ) {
        for &h in &self.hidden {
            state.set_visible(h, false);
        }
        // In base the squares are not shown (observed on the barracks page).
        for &(id, _) in &self.presets {
            state.set_visible(id, at_sea);
        }
        self.show_tower(ui, state, crew);
        let lit = seat_highlight(ui);
        if at_sea {
            for &h in &self.base_only {
                state.set_visible(h, false);
            }
        }
        // The panel below the row: the title and description (strings 180.., in the
        // titles' order 245..) of the compartment last under the pointer.
        if let Some((d, r)) = self.description.filter(|_| at_sea) {
            let shown = info.and_then(|k| {
                self.compartments
                    .iter()
                    .find(|c| Self::model_of(crew, c) == Some(k))
            });
            state.set_visible(d, shown.is_some());
            if let Some(c) = shown {
                state.set_canvas_rect(d, Some(r));
                let text = ui.strings.get(c.text - DESCRIPTION_OFFSET).unwrap_or("");
                state.set_text(
                    d,
                    format!("{}||{}", ui.menu_string(c.text), text.trim_end()),
                );
            }
        }
        // The layout's `No stretch` dark swatches are 2x2 texels: stretched over their
        // items (observed: dark boxes and panels).
        for (id, path) in &self.swatches {
            state.set_image(*id, Some(path.clone()));
        }
        let boxes = self.boxes(crew);
        for (c, b) in self.compartments.iter().zip(&boxes) {
            let m = Self::model_of(crew, c).map(|i| &crew.compartments[i]);
            let shown = m.is_some() && b.is_some();
            for &i in &c.items {
                state.set_visible(i, shown);
            }
            // A compartment the boat lists without places: its title and icon alone.
            if !shown
                && crew
                    .labels
                    .iter()
                    .any(|l| l.trim().eq_ignore_ascii_case(&c.name))
            {
                state.set_visible(c.title.0, true);
                if let Some((icon, _)) = c.icon {
                    state.set_visible(icon, true);
                }
            }
            if let Some((bar, _)) = c.bar {
                state.set_visible(bar, shown);
                state.set_slider(bar, m.map_or(0.0, |m| m.efficiency));
            }
            for &p in &c.places {
                state.set_visible(p, false);
            }
            self.place_box(state, c, *b);
        }
        for &f in &self.figures {
            state.set_visible(f, false);
        }
        for &s in self.compartments.iter().flat_map(|c| &c.seats) {
            state.set_tint(s, None);
            if at_sea {
                state.set_image(s, None);
                state.set_image_crop(s, None);
            }
        }
        self.show_slots(state, crew, highlight, at_sea, lit);
        if let Some(i) = self.info {
            // At sea the boat line alone (observed `U-99 TypeVIIC`, no date).
            let text = if at_sea {
                crew.boat.clone()
            } else {
                format!("{}|{}", crew.date, crew.boat)
            };
            state.set_text(i, text);
        }
        if let Some(h) = self.hull {
            let pct = format!("{:.0}", crew.hull_integrity.clamp(0.0, 1.0) * 100.0);
            let s = ui.menu_string(589);
            state.set_text(h, s.replacen("%s", &pct, 1));
            let band = self
                .ring
                .map(|_| (0, hull_ring_colour(crew.hull_integrity)));
            state.set_text_highlight(h, band);
        }
        if let Some(c) = self.cutaway {
            state.set_value(c, crew.boat_type);
        }
    }

    /// The men's figures and portrait seats of every slot, with their badges.
    fn show_slots(
        &self,
        state: &mut UiState,
        crew: &CrewModel,
        highlight: Option<(usize, usize)>,
        at_sea: bool,
        lit: [u8; 4],
    ) {
        for slot in self.slots(crew) {
            let m = &crew.compartments[slot.compartment];
            if slot.seat && at_sea {
                // At sea the man's portrait: a cell of the data's portrait strips, lit
                // under the pointer, framed red when wounded, all red when dead.
                let k = slot.man.unwrap_or(0);
                let look = m.crew.get(k).copied().unwrap_or(LOOK_EMPTY);
                let id = m.members.get(k).map_or(k, |&i| usize::from(i));
                let cell = if m.dead.get(k).copied().unwrap_or(false) {
                    SEAT_CELL_DEAD
                } else if look < LOOK_EMPTY && look & LOOK_WOUNDED != 0 {
                    SEAT_CELL_WOUNDED
                } else {
                    0
                } + usize::from(highlight == Some((slot.compartment, k)));
                state.set_image(slot.item, Some(seat_portrait(id, is_officer(look))));
                state.set_image_crop(slot.item, Some(seat_cell(cell)));
                continue;
            }
            if slot.seat {
                // The seat's silhouette stays; the man under the pointer lights it, a dead
                // one shows red.
                let k = slot.man.unwrap_or(0);
                let tint = if highlight == Some((slot.compartment, k)) {
                    Some(lit)
                } else if m.dead.get(k).copied().unwrap_or(false) {
                    Some(SEAT_DEAD)
                } else {
                    None
                };
                state.set_tint(slot.item, tint);
                continue;
            }
            let look = match slot.man {
                Some(k) => {
                    let lit = highlight == Some((slot.compartment, k));
                    m.crew[k] + if lit { LOOK_HIGHLIGHT } else { 0 }
                }
                None => LOOK_EMPTY,
            };
            state.set_visible(slot.item, true);
            state.set_value(slot.item, look);
            state.set_canvas_rect(slot.item, slot.rect);
            // His qualification badge at his feet (hidden with the page's badges above).
            let badge = slot
                .man
                .and_then(|k| m.badges.get(k).copied().flatten())
                .zip(self.badges.iter().find(|b| b.0 == slot.item).map(|b| b.1));
            if let Some((cell, b)) = badge {
                state.set_visible(b, true);
                state.set_value(b, cell);
                state.set_canvas_rect(
                    b,
                    slot.rect.map(|r| {
                        Rect::new(
                            r.x + BADGE_OFFSET.0,
                            r.y + BADGE_OFFSET.1,
                            BADGE_SIZE,
                            BADGE_SIZE,
                        )
                    }),
                );
            }
        }
    }
}
