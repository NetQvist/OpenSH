use super::*;

impl Crew {
    /// The model compartment shown by box `c` (index into [`CrewModel::compartments`]).
    pub(super) fn model_of(crew: &CrewModel, c: &Compartment) -> Option<usize> {
        crew.compartments
            .iter()
            .position(|m| m.name.trim().eq_ignore_ascii_case(&c.name))
    }

    /// Where each box goes for `crew` (`None`: the boat has no such compartment or the
    /// layout no frame). The layout lays the boxes out for a boat without a stern torpedo
    /// room and parks the boxes the engine sizes at zero width: with a stern torpedo room
    /// the stern compartments share the lower row's left part with it in equal boxes
    /// (stern torpedo first; observed on a Type VIIC by an agent playing the original
    /// stock game); the flak and deck casing boxes are as wide as their places.
    pub(super) fn boxes(&self, crew: &CrewModel) -> Vec<Option<BoxPlace>> {
        let present = |c: &Compartment| Self::model_of(crew, c);
        let mut out: Vec<Option<BoxPlace>> = self
            .compartments
            .iter()
            .map(|c| {
                let m = &crew.compartments[present(c)?];
                let (_, fr) = c.frame?;
                if fr.w >= 1.0 {
                    return Some(BoxPlace {
                        frame: fr,
                        moved: false,
                        shift: false,
                    });
                }
                if fr.h >= 100.0 {
                    // Placed with the row below.
                    return None;
                }
                let n = m.crew.len().max(m.capacity);
                Some(BoxPlace {
                    frame: Rect::new(fr.x, fr.y, GUN_BOX_MARGIN + FIGURE_STEP * n as f32, fr.h),
                    moved: true,
                    shift: false,
                })
            })
            .collect();
        if let Some(spans) = ROW_SPANS.get(crew.boat_type) {
            self.row_spans(crew, spans, &mut out);
            return out;
        }
        let find = |text: u32| self.compartments.iter().position(|c| c.text == text);
        let (Some(st), Some(cmd)) = (find(STERN_TORPEDO), find(COMMAND_ROOM)) else {
            return out;
        };
        let c = &self.compartments[st];
        let (Some(_), Some((_, fr))) = (present(c), c.frame) else {
            return out;
        };
        let Some(end) = out[cmd].map(|b| b.frame.x - BOX_GAP) else {
            return out;
        };
        let mut share: Vec<usize> = STERN_SHARE
            .iter()
            .filter_map(|&t| find(t))
            .filter(|&i| out[i].is_some_and(|b| !b.moved))
            .collect();
        let Some(row) = share.first().and_then(|&i| out[i]).map(|b| b.frame) else {
            return out;
        };
        share.sort_by(|&a, &b| {
            let x = |i: usize| out[i].map_or(0.0, |b| b.frame.x);
            x(a).total_cmp(&x(b))
        });
        share.insert(0, st);
        let k = share.len() as f32;
        let w = (end - fr.x - BOX_GAP * (k - 1.0)) / k;
        for (j, &i) in share.iter().enumerate() {
            out[i] = Some(BoxPlace {
                frame: Rect::new(fr.x + j as f32 * (w + BOX_GAP), row.y, w, row.h),
                moved: true,
                shift: false,
            });
        }
        out
    }

    /// Lays the lower row out as `spans` gives (title string, x, width) for the boat's
    /// type: a box with a leader seat and its figures in rows is as tall as its rows need
    /// (the layout's short or tall box), the command room and the radio room keep their
    /// height and move their own places with them.
    pub(super) fn row_spans(
        &self,
        crew: &CrewModel,
        spans: &[(u32, f32, f32)],
        out: &mut [Option<BoxPlace>],
    ) {
        let row: Vec<Rect> = self
            .compartments
            .iter()
            .filter_map(|c| c.frame.map(|f| f.1))
            .filter(|f| f.w >= 1.0 && f.h >= 100.0)
            .collect();
        let Some(top) = row.iter().map(|f| f.y).min_by(f32::total_cmp) else {
            return;
        };
        let short = row.iter().map(|f| f.h).fold(f32::MAX, f32::min);
        let tall = row.iter().map(|f| f.h).fold(0.0, f32::max);
        for (i, c) in self.compartments.iter().enumerate() {
            let Some(&(_, x, w)) = spans.iter().find(|s| s.0 == c.text) else {
                // A lower-row box the type does not show.
                if c.frame.is_some_and(|f| f.1.h >= 100.0) {
                    out[i] = None;
                }
                continue;
            };
            let Some(m) = Self::model_of(crew, c).map(|k| &crew.compartments[k]) else {
                continue;
            };
            let Some((_, fr)) = c.frame else { continue };
            let shift = c.leader.is_none() || c.seats.len() > 1;
            let h = if shift && fr.w >= 1.0 {
                fr.h
            } else {
                let places = m.crew.len().max(m.capacity).saturating_sub(c.seats.len());
                let flow = self.flow_positions(w, places, c.leader.is_some());
                let needed = flow.iter().map(|p| p.1).fold(0.0, f32::max);
                if flow.is_empty() || needed + FIGURE.1 <= short {
                    short
                } else {
                    tall
                }
            };
            let frame = Rect::new(x, top, w, h);
            let same = fr.w >= 1.0
                && (frame.x - fr.x).abs() < 0.5
                && (frame.w - fr.w).abs() < 0.5
                && (frame.h - fr.h).abs() < 0.5;
            out[i] = Some(BoxPlace {
                frame,
                moved: !same,
                shift: shift && !same,
            });
        }
    }

    /// Where `n` figures go in a box `w` wide (offsets from its top left): in rows, the
    /// first right of the leader seat (`leader`), wrapping at the box's right edge, by the
    /// layout's grid ([`Grid`]; without one the fixed steps).
    pub(super) fn flow_positions(&self, w: f32, n: usize, leader: bool) -> Vec<(f32, f32)> {
        let (first, rest, step, rows) = match (&self.grid, leader) {
            (Some(g), true) => (g.first, g.rest, g.step, g.rows.clone()),
            _ if leader => (9.0 + 34.0, 9.0, FIGURE_STEP, vec![8.0]),
            _ => (GUN_BOX_INSET, GUN_BOX_INSET, FIGURE_STEP, vec![8.0]),
        };
        let pitch = rows
            .windows(2)
            .last()
            .map_or(FIGURE.1 + 4.0, |p| p[1] - p[0]);
        let row_top = |k: usize| {
            rows.get(k)
                .copied()
                .unwrap_or_else(|| rows[rows.len() - 1] + pitch * (k + 1 - rows.len()) as f32)
        };
        let mut out = Vec::with_capacity(n);
        let (mut x, mut k) = (first, 0);
        while out.len() < n {
            if x + FIGURE.0 > w {
                if x <= rest {
                    break;
                }
                k += 1;
                x = rest;
                continue;
            }
            out.push((x, row_top(k)));
            x += step;
        }
        out
    }

    /// Where every figure of the page goes for `crew`: the layout's places of a box (men
    /// first, then empty places up to the box's capacity) or, for boxes the engine places
    /// and boxes without places, figures in rows from the leader's seat on (the box's own
    /// places first, then the parked pool, then places other boxes leave unused).
    pub(super) fn slots(&self, crew: &CrewModel) -> Vec<Slot> {
        let boxes = self.boxes(crew);
        let mut out = Vec::new();
        let mut flow = Vec::new();
        let mut used: Vec<ItemId> = Vec::new();
        for (c, b) in self.compartments.iter().zip(&boxes) {
            let (Some(mi), Some(b)) = (Self::model_of(crew, c), b) else {
                continue;
            };
            let m = &crew.compartments[mi];
            // The seats take the officers (without `officers`: the officer looks first,
            // then anyone), the small places the rest up to the box's capacity less the
            // seats (observed: a leader seat or the officers' posts and small places).
            let mut order: Vec<usize> = (0..m.crew.len()).collect();
            let seats_him = |k: usize| match m.officers.get(k) {
                Some(&o) => o,
                None if m.officers.is_empty() => is_officer(m.crew[k]),
                None => false,
            };
            order.sort_by_key(|&k| !seats_him(k));
            // Only officers sit in the seats; a room without one shows the empty seat
            // (observed: the working rooms' leader seats empty, the petty officers among
            // the figures).
            let seated = if m.officers.is_empty() {
                order.len()
            } else {
                order.iter().take_while(|&&k| seats_him(k)).count()
            }
            .min(c.seats.len());
            for (&seat, &k) in c.seats.iter().zip(&order[..seated]) {
                out.push(Slot {
                    item: seat,
                    compartment: mi,
                    man: Some(k),
                    rect: None,
                    seat: true,
                });
            }
            let mut rest: Vec<usize> = order[seated..].to_vec();
            rest.sort_unstable();
            let places = m.capacity.saturating_sub(c.seats.len());
            let count = rest.len().max(places);
            let men: Vec<Option<usize>> = (0..count).map(|j| rest.get(j).copied()).collect();
            if !c.places.is_empty() && (!b.moved || b.shift) {
                let from = c.frame.map(|f| f.1);
                for ((&p, &man), &r) in c.places.iter().zip(&men).zip(&c.place_rects) {
                    used.push(p);
                    out.push(Slot {
                        item: p,
                        compartment: mi,
                        man,
                        rect: from.filter(|_| b.shift).map(|f| map_into(r, f, b.frame)),
                        seat: false,
                    });
                }
                continue;
            }
            flow.push((c, mi, b.frame, men));
        }
        let mut spare: Vec<ItemId> = self
            .figures
            .iter()
            .copied()
            .chain(
                self.compartments
                    .iter()
                    .flat_map(|c| c.places.iter().copied())
                    .filter(|p| !used.contains(p)),
            )
            .collect();
        for (c, mi, fr, men) in flow {
            // Figures in rows from the leader's seat on, inside the box (the engine
            // places them at run time).
            let at = self.flow_positions(fr.w, men.len(), c.leader.is_some());
            for (man, (dx, dy)) in men.into_iter().zip(at) {
                let own = c.places.iter().position(|p| spare.contains(p));
                let Some(f) = own
                    .map(|i| c.places[i])
                    .or_else(|| (!spare.is_empty()).then(|| spare[0]))
                else {
                    break;
                };
                spare.retain(|&s| s != f);
                out.push(Slot {
                    item: f,
                    compartment: mi,
                    man,
                    rect: Some(Rect::new(fr.x + dx, fr.y + dy, FIGURE.0, FIGURE.1)),
                    seat: false,
                });
            }
        }
        out
    }
}
