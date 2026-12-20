use super::*;

impl Hud {
    /// The pages drawn for the current station, bottom to top.
    pub fn pages(&self) -> Vec<NodeIndex> {
        let mut pages = self
            .stations
            .get(&self.model.station)
            .map(|s| s.pages.clone())
            .unwrap_or_default();
        if self.model.recognition_manual
            && let Some(m) = self.manual
        {
            pages.push(m);
        }
        if self.model.weapons.is_some()
            && let Some(w) = self.weapons_view.page
        {
            pages.push(w);
        }
        if self.model.hydrophone.is_some()
            && let Some(h) = self.hydrophone_view.page
        {
            pages.push(h);
        }
        pages.extend(self.layout);
        pages.extend(self.pause_page());
        if self.help.open
            && let Some(h) = self.help.page
        {
            pages.push(h);
        }
        if self.console.open
            && let Some(c) = self.console.page
        {
            pages.push(c);
        }
        pages
    }

    /// Every page the HUD can draw at `stations`: their pages, the HUD itself, the
    /// recognition manual and the weapons page (no duplicates).
    pub fn pages_of(&self, stations: &[Station]) -> Vec<NodeIndex> {
        let mut out: Vec<NodeIndex> = Vec::new();
        let station_pages = stations
            .iter()
            .filter_map(|s| self.stations.get(s))
            .flat_map(|v| v.pages.iter().copied());
        let rest = self
            .layout
            .into_iter()
            .chain(self.manual)
            .chain(self.weapons_view.page)
            .chain(self.hydrophone_view.page)
            .chain(self.help.page)
            .chain(self.console.page);
        for p in station_pages.chain(rest) {
            if !out.contains(&p) {
                out.push(p);
            }
        }
        out
    }

    /// The textures not loaded yet that the pages of `stations` show ([`Self::pages_of`],
    /// [`Ui::preload_paths`]), with the damage sprites of boat type `boat_type` when the
    /// crew page is among them (and its seat portraits, named by the man): once they are
    /// added ([`Ui::add_preloaded`]), drawing those stations loads nothing.
    pub fn preload_paths(&self, ui: &Ui, stations: &[Station], boat_type: usize) -> Vec<String> {
        let pages = self.pages_of(stations);
        let damage: Vec<_> = stations
            .iter()
            .filter_map(|s| self.stations.get(s))
            .filter_map(|v| v.damage.as_ref())
            .collect();
        // The crew page's seat portraits and the fitted tower's and guns' pictures.
        let portraits = if damage.is_empty() {
            Vec::new()
        } else {
            let mut p = pages::seat_portrait_paths();
            p.extend(crate::screens::career_desk::tower_picture_paths(&ui.vfs));
            p
        };
        let extra = damage
            .into_iter()
            .flat_map(|d| d.picture_paths(boat_type))
            .chain(portraits.iter().map(String::as_str));
        ui.preload_paths(&pages, extra)
    }

    /// The slide-out panels (tests and debugging).
    pub fn slides(&self) -> &Slides {
        &self.slides
    }

    /// The chart area and tool buttons of the map stations (navigation map; attack map:
    /// the whole page), from the last draw; `None` on other stations.
    pub fn map_view(&self, ui: &Ui) -> Option<MapView> {
        let viewport = self.viewport?;
        let view = self.stations.get(&self.model.station)?;
        let page = *view.pages.first()?;
        let tree = &ui.tree;
        let placement = crate::placement::PagePlacement::new(tree, page, viewport, &HashMap::new());
        let screen = |n: NodeIndex| {
            let r = tree.nodes[n].rect?;
            Some(placement.to_screen(&r, placement.anchor_of(tree, n)))
        };
        let drawn = |n: NodeIndex| {
            self.placed
                .iter()
                .rev()
                .find(|p| p.node == n)
                .map(|p| p.rect)
        };
        match self.model.station {
            Station::NavigationMap => {
                let nav = view.nav.as_ref()?;
                let mut chart = nav.chart.and_then(screen).unwrap_or(placement.content);
                if let Some(t) = nav.table.and_then(screen)
                    && t.y > chart.y
                {
                    chart.h = chart.h.min(t.y - chart.y);
                }
                let night_filter = nav.multiply.as_ref().filter(|_| self.model.night).and_then(
                    |(image, node, tint)| {
                        Some(NightFilter {
                            image: image.clone(),
                            rect: screen(*node)?,
                            tint: *tint,
                        })
                    },
                );
                Some(MapView {
                    chart,
                    night_filter,
                    tools: nav
                        .tools
                        .iter()
                        .map(|&n| (find::name(tree, n).to_string(), drawn(n)))
                        .collect(),
                })
            }
            Station::AttackMap => Some(MapView {
                chart: placement.content,
                night_filter: None,
                tools: find::node(tree, page, "Buttons")
                    .map(|b| {
                        find::children(tree, b)
                            .into_iter()
                            .filter(|c| self.hot.contains_key(&c.1))
                            .map(|c| (find::name(tree, c.0).to_string(), drawn(c.0)))
                            .collect()
                    })
                    .unwrap_or_default(),
            }),
            _ => None,
        }
    }

    /// Where the 3D view shows through the station page (optics), from the last draw;
    /// `None` when the station is the plain 3D view or a 2D screen.
    pub fn view_area(&self, ui: &Ui) -> Option<ViewArea> {
        self.stations
            .get(&self.model.station)?
            .view_area(ui, &self.placed)
    }

    /// An officer's portrait button in the bottom bar.
    pub fn officer_button(&self, officer: Officer) -> Option<ItemId> {
        self.items
            .officers
            .iter()
            .find(|e| e.0 == officer)
            .map(|e| e.1)
    }

    /// The buttons of the selected officer's category row (the layout's children of his
    /// `<officer> orders` group), empty with none selected.
    pub fn officer_orders(&self, ui: &Ui) -> Vec<ItemId> {
        let Some(menu) = self
            .officer
            .and_then(|o| self.items.officers.iter().find(|e| e.0 == o))
            .and_then(|e| e.2)
        else {
            return Vec::new();
        };
        let Some(n) = ui.tree.node(menu) else {
            return Vec::new();
        };
        find::children(&ui.tree, n)
            .into_iter()
            .map(|(_, id, _)| id)
            .collect()
    }

    /// The screen rectangle of an item from the last draw (scripted input, tests).
    pub fn item_rect(&self, ui: &Ui, id: ItemId) -> Option<Rect> {
        self.placed
            .iter()
            .rev()
            .find(|p| ui.tree.layout.items[p.node].id == id)
            .map(|p| p.rect)
    }

    /// An item of the drawn pages by layout name (first in page order), for scripted input.
    pub fn item_named(&self, ui: &Ui, name: &str) -> Option<ItemId> {
        self.pages.iter().find_map(|&p| find::id(&ui.tree, p, name))
    }
}
