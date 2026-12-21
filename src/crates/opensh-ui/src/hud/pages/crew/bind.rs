//! Binding the crew screen (`Page barracks`): its compartment boxes (title check box, bar,
//! icon, frame, portrait seats, figure places), the figures the engine places, the items
//! not drawn at sea, the base-only items and the description panel below the row.

use opensh_formats::menu::{ItemId, ItemKind};

use super::{BADGE_ID_STEP, Compartment, Crew, DESCRIPTION_INSET};
use crate::Ui;
use crate::hud::find;
use crate::hud::pages::of_kind;
use crate::tree::{NodeIndex, Rect, UiTree};

/// The path of an item's first material.
fn mat_of(tree: &UiTree, n: NodeIndex) -> Option<String> {
    tree.layout.items[n]
        .materials
        .first()
        .and_then(|m| m.as_ref())
        .map(|m| m.path.clone())
}

/// [`mat_of`] in lower case, empty without a material.
fn mat(tree: &UiTree, n: NodeIndex) -> String {
    mat_of(tree, n)
        .map(|p| p.to_ascii_lowercase())
        .unwrap_or_default()
}

/// A node parked at zero size (placed by the engine).
fn parked(tree: &UiTree, n: NodeIndex) -> bool {
    tree.nodes[n].rect.is_some_and(|r| r.w < 1.0 || r.h < 1.0)
}

impl Crew {
    pub fn bind(ui: &Ui, page: NodeIndex) -> Crew {
        let tree = &ui.tree;
        let bars = of_kind(tree, page, ItemKind::ProgressBar);
        let frames = of_kind(tree, page, ItemKind::StaticBitmap);
        let mut compartments: Vec<Compartment> = of_kind(tree, page, ItemKind::CheckBox)
            .into_iter()
            .filter_map(|(n, id)| compartment(ui, page, n, id, &bars, &frames))
            .collect();
        give_parked_seats(tree, &frames, &mut compartments);
        // Figures: the `petsea01` arrays the engine places (parked at 0x0 size); each
        // figure's qualification badge (`QSmall`) shows with it.
        let arrays = of_kind(tree, page, ItemKind::BitmapArray);
        let mut figures: Vec<ItemId> = arrays
            .iter()
            .filter(|&&(n, _)| parked(tree, n) && mat(tree, n).ends_with("petsea01.tga"))
            .map(|a| a.1)
            .collect();
        figures.sort_by_key(|i| i.0);
        let hidden = hidden_at_sea(tree, page, &figures, &compartments);
        let badges = badges(tree, &figures, &compartments);
        let by_id = |low: u32| {
            let pid = tree.layout.items[page].id.0;
            let id = ItemId(pid & 0xFF00_0000 | low);
            tree.node(id).map(|_| id)
        };
        let row_bottom = compartments
            .iter()
            .filter_map(|c| c.frame.filter(|f| f.1.w >= 1.0).map(|f| f.1.bottom()))
            .fold(0.0f32, f32::max);
        let grid = grid(&compartments);
        // The pictures of the fitted tower and its guns over the cutaway: the arrays
        // without a picture the layout parks after it (the engine fills them; read from
        // the layout, Likely).
        let mut tower_items: Vec<ItemId> = arrays
            .iter()
            .filter(|&&(n, _)| {
                parked(tree, n)
                    && tree.layout.items[n]
                        .materials
                        .iter()
                        .all(|m| m.as_ref().is_none_or(|m| m.path.is_empty()))
            })
            .map(|a| a.1)
            .collect();
        tower_items.sort_by_key(|i| i.0);
        // OAE's layout lists some of them twice (the same ids).
        tower_items.dedup();
        // The six squares at the bottom right (`CrewIcon.tga`; stock only, the mods
        // dropped them).
        let presets: Vec<(ItemId, u32)> = arrays
            .iter()
            .filter(|&&(n, _)| mat(tree, n).ends_with("crewicon.tga"))
            .filter_map(|&(n, id)| Some((id, tree.layout.items[n].tooltip_text?)))
            .collect();
        let mut base_only = base_only(ui, page, &compartments, row_bottom);
        base_only.retain(|i| presets.iter().all(|p| p.0 != *i));
        Crew {
            presets,
            grid,
            tower_items,
            tower_cache: Default::default(),
            description: description_panel(tree, page, row_bottom),
            base_only,
            marks: super::Marks::bind(tree, page, &compartments),
            compartments,
            figures,
            badges,
            hidden,
            // The top right block (observed: date, boat, hull integrity): `Info` and the
            // unnamed text below it (Likely).
            info: find::id(tree, page, "Info"),
            hull: by_id(0x0000_0404),
            ring: by_id(0x0000_0406),
            swatches: swatches(tree, page),
            cutaway: arrays
                .iter()
                .find(|&&(n, _)| {
                    let m = mat(tree, n);
                    m.starts_with("typ") || m.contains("/typ")
                })
                .map(|a| a.1),
        }
    }
}

/// The compartment box whose title is check box `n` (`id`), when its string is one of the
/// compartment names (245 `bridge` .. 256 `damage control team`).
fn compartment(
    ui: &Ui,
    page: NodeIndex,
    n: NodeIndex,
    id: ItemId,
    bars: &[(NodeIndex, ItemId)],
    frames: &[(NodeIndex, ItemId)],
) -> Option<Compartment> {
    let tree = &ui.tree;
    let rect = |n: NodeIndex| tree.nodes[n].rect;
    let text = tree.layout.items[n].text?;
    if !(245..=256).contains(&text) {
        return None;
    }
    let cr = rect(n)?;
    // The bar under the title and the icon left of it share the box's left edge.
    // Bars the engine places are parked at zero size: the bar listed just before
    // the title.
    let bar = bars
        .iter()
        .filter_map(|&(b, bid)| Some((rect(b)?, bid)))
        .filter(|(r, _)| r.y > cr.y && r.y < cr.y + 40.0 && (r.x - cr.x).abs() < 30.0)
        .min_by(|a, b| a.0.y.total_cmp(&b.0.y))
        .or_else(|| {
            let parent = tree.nodes[n].parent?;
            let siblings = &tree.nodes[parent].children;
            let k = siblings.iter().position(|&c| c == n)?;
            let b = *siblings.get(k.checked_sub(1)?)?;
            (tree.layout.items[b].kind == ItemKind::ProgressBar)
                .then(|| Some((rect(b)?, tree.layout.items[b].id)))
                .flatten()
        });
    let left = bar.filter(|b| b.0.w >= 1.0).map_or(cr.x - 23.0, |b| b.0.x);
    let icon = frames
        .iter()
        .filter_map(|&(f, fid)| Some((rect(f)?, fid)))
        .find(|(r, _)| (r.x - left).abs() < 1.0 && (r.y - cr.y).abs() < 8.0 && r.w < 30.0)
        .map(|(r, fid)| (fid, r));
    // The frame: a box below the title at its left edge; zero wide where the
    // engine sizes it.
    let frame = frames
        .iter()
        .filter_map(|&(f, fid)| Some((rect(f)?, fid, f)))
        .find(|(r, _, _)| {
            (r.x - left).abs() < 1.0
                && r.y > cr.y + 20.0
                && (r.w > 60.0 || (r.w < 1.0 && r.h >= 40.0))
        })
        .map(|(r, fid, f)| (fid, r, f));
    let frame_image = frame.and_then(|f| mat_of(tree, f.2));
    let frame = frame.map(|(fid, r, _)| (fid, r));
    let mut seats: Vec<(ItemId, Rect)> = frame
        .filter(|f| f.1.w >= 1.0)
        .map(|(_, fr)| {
            frames
                .iter()
                .filter_map(|&(f, fid)| Some((rect(f)?, fid)))
                .filter(|(r, _)| {
                    (r.w - 32.0).abs() < 1.0
                        && (r.h - 40.0).abs() < 1.0
                        && fr.contains(r.x + 1.0, r.y + 1.0)
                })
                .map(|(r, fid)| (fid, r))
                .collect()
        })
        .unwrap_or_default();
    seats.sort_by(|a, b| a.1.x.total_cmp(&b.1.x));
    seats.dedup_by_key(|s| s.0);
    let leader = seats.first().copied();
    let places = box_places(tree, page, frame);
    let place_rects: Vec<Rect> = places.iter().map(|p| p.0).collect();
    let inner = box_inner(tree, page, frame, &seats, &places);
    let mut own = vec![id];
    own.extend(icon.map(|i| i.0));
    own.extend(frame.map(|f| f.0));
    own.extend(seats.iter().map(|l| l.0));
    Some(Compartment {
        name: ui.menu_string(text).to_ascii_lowercase(),
        text,
        items: own,
        title: (id, cr),
        icon,
        bar: bar.map(|(r, b)| (b, r)),
        frame,
        frame_image,
        leader,
        seats: seats.iter().map(|s| s.0).collect(),
        seat_rects: seats.iter().map(|s| s.1).collect(),
        places: places.into_iter().map(|p| p.1).collect(),
        place_rects,
        inner,
    })
}

/// The figures the layout places in a compartment's box, by position.
fn box_places(
    tree: &UiTree,
    page: NodeIndex,
    frame: Option<(ItemId, Rect)>,
) -> Vec<(Rect, ItemId)> {
    let rect = |n: NodeIndex| tree.nodes[n].rect;
    // The figures the layout places in the box (its largest arrangement).
    let mut places: Vec<(Rect, ItemId)> = frame
        .map(|(_, fr)| {
            of_kind(tree, page, ItemKind::BitmapArray)
                .into_iter()
                .filter_map(|(a, aid)| {
                    let r = rect(a)?;
                    let fig = tree.layout.items[a]
                        .materials
                        .first()
                        .and_then(|m| m.as_ref())
                        .is_some_and(|m| m.path.to_ascii_lowercase().contains("petsea"));
                    (fig && r.w >= 1.0 && fr.contains(r.x + r.w * 0.5, r.y + r.h * 0.5))
                        .then_some((r, aid))
                })
                .collect()
        })
        .unwrap_or_default();
    // The layout's second, shifted arrangement in a box (the electric engines' 8 places
    // a few px beside its 10) overlaps the first: the first by id stays.
    places.sort_by_key(|p| p.1.0);
    let mut kept: Vec<(Rect, ItemId)> = Vec::with_capacity(places.len());
    for p in places {
        let overlaps = kept
            .iter()
            .any(|k| (k.0.y - p.0.y).abs() < 1.0 && (k.0.x - p.0.x).abs() < p.0.w * 0.5);
        if !overlaps {
            kept.push(p);
        }
    }
    let mut places = kept;
    places.sort_by(|a, b| a.0.y.total_cmp(&b.0.y).then(a.0.x.total_cmp(&b.0.x)));
    places
}

/// The box's other items (they move with the box).
fn box_inner(
    tree: &UiTree,
    page: NodeIndex,
    frame: Option<(ItemId, Rect)>,
    seats: &[(ItemId, Rect)],
    places: &[(Rect, ItemId)],
) -> Vec<(ItemId, Rect)> {
    let rect = |n: NodeIndex| tree.nodes[n].rect;
    // The box's other items (the command room's CE / NO / WP labels, the radio room's
    // SONAR / RADIO labels and icons): they move with the box.
    frame
        .filter(|f| f.1.w >= 1.0)
        .map(|(fid, fr)| {
            tree.subtree(page)
                .into_iter()
                .filter_map(|k| {
                    let item = &tree.layout.items[k];
                    let r = rect(k)?;
                    let m = mat(tree, k);
                    let kind_ok = matches!(
                        item.kind,
                        ItemKind::StaticText | ItemKind::StaticBitmap | ItemKind::BitmapArray
                    );
                    let skip = item.id == fid
                        || seats.iter().any(|s| s.0 == item.id)
                        || places.iter().any(|p| p.1 == item.id)
                        || m.contains("petsea")
                        || m.contains("crew_sign")
                        || m.contains("qsmall")
                        || r.w < 1.0;
                    (kind_ok && !skip && fr.contains(r.x + r.w * 0.5, r.y + r.h * 0.5))
                        .then_some((item.id, r))
                })
                .collect()
        })
        .unwrap_or_default()
}

/// The figure grid of the lower row's boxes, from the layout's own places in the box with
/// a leader seat and the most rows (the bow torpedo room): the first row's first place
/// right of the seat, the later rows' first place, the step between places and the rows'
/// tops, all from the box's frame (stock: 47, 7, 19 and 8 / 56.3 / 107.7 px).
fn grid(compartments: &[Compartment]) -> Option<super::Grid> {
    let c = compartments
        .iter()
        .filter(|c| c.leader.is_some() && c.frame.is_some_and(|f| f.1.w >= 1.0))
        .max_by_key(|c| rows_of(&c.place_rects).len())?;
    let fr = c.frame?.1;
    let rows = rows_of(&c.place_rects);
    if rows.len() < 2 {
        return None;
    }
    let first_x = |y: f32| {
        c.place_rects
            .iter()
            .filter(|r| (r.y - y).abs() < 1.0)
            .map(|r| r.x)
            .fold(f32::MAX, f32::min)
    };
    let row0: Vec<f32> = c
        .place_rects
        .iter()
        .filter(|r| (r.y - rows[0]).abs() < 1.0)
        .map(|r| r.x)
        .collect();
    let step = row0
        .windows(2)
        .map(|w| (w[1] - w[0]).abs())
        .filter(|d| *d >= 1.0)
        .fold(f32::MAX, f32::min);
    (step < f32::MAX).then(|| super::Grid {
        first: first_x(rows[0]) - fr.x,
        rest: first_x(rows[1]) - fr.x,
        step,
        rows: rows.iter().map(|y| y - fr.y).collect(),
    })
}

/// The distinct tops of places (rows), top to bottom.
fn rows_of(places: &[Rect]) -> Vec<f32> {
    let mut ys: Vec<f32> = places.iter().map(|r| r.y).collect();
    ys.sort_by(f32::total_cmp);
    ys.dedup_by(|a, b| (*a - *b).abs() < 1.0);
    ys
}

/// A lower-row box the engine places (the stern torpedo room) takes the leader seat the
/// layout parks off the page: the last one no box holds (Likely: the seats follow the
/// boxes in the layout's id order, the stern torpedo room's after the stern quarters').
fn give_parked_seats(
    tree: &UiTree,
    frames: &[(NodeIndex, ItemId)],
    compartments: &mut [Compartment],
) {
    let rect = |n: NodeIndex| tree.nodes[n].rect;
    let claimed: Vec<ItemId> = compartments
        .iter()
        .flat_map(|c| c.seats.iter().copied())
        .collect();
    let mut parked_seats: Vec<(ItemId, Rect)> = frames
        .iter()
        .filter_map(|&(f, fid)| Some((rect(f)?, fid, f)))
        .filter(|(r, fid, f)| {
            (r.w - 32.0).abs() < 1.0
                && (r.h - 40.0).abs() < 1.0
                && !claimed.contains(fid)
                && mat_of(tree, *f).is_some_and(|m| m.to_ascii_lowercase().contains("off_sh"))
                && !compartments.iter().any(|c| {
                    c.frame
                        .is_some_and(|(_, fr)| fr.contains(r.x + 1.0, r.y + 1.0))
                })
        })
        .map(|(r, fid, _)| (fid, r))
        .collect();
    parked_seats.sort_by_key(|s| s.0.0);
    for c in compartments.iter_mut() {
        if c.leader.is_none() && c.frame.is_some_and(|f| f.1.w < 1.0 && f.1.h >= 100.0) {
            c.leader = parked_seats.pop();
            c.items.extend(c.leader.map(|l| l.0));
            c.seats.extend(c.leader.map(|l| l.0));
            c.seat_rects.extend(c.leader.map(|l| l.1));
        }
    }
}

/// Each figure's qualification badge: the `QSmall` array whose id is the figure's less
/// [`BADGE_ID_STEP`] (the layout pairs every figure `0x277…` with a badge `0x276…`, all
/// three sets).
fn badges(
    tree: &UiTree,
    figures: &[ItemId],
    compartments: &[Compartment],
) -> Vec<(ItemId, ItemId)> {
    figures
        .iter()
        .chain(compartments.iter().flat_map(|c| &c.places))
        .filter_map(|&f| {
            let b = ItemId(f.0.wrapping_sub(BADGE_ID_STEP));
            let n = tree.node(b)?;
            mat(tree, n).contains("qsmall").then_some((f, b))
        })
        .collect()
}

/// Not drawn at sea: parked arrays, the needs-rest marks (`crew_sign`; the tired men's
/// are shown again by `Crew::update_men`), the qualification badges (`QSmall`; the figures' own are shown with them), the compartment
/// overlays and figures outside a box the binding found.
fn hidden_at_sea(
    tree: &UiTree,
    page: NodeIndex,
    figures: &[ItemId],
    compartments: &[Compartment],
) -> Vec<ItemId> {
    let placed_figures: Vec<ItemId> = compartments
        .iter()
        .flat_map(|c| c.places.iter().copied())
        .collect();
    tree.subtree(page)
        .into_iter()
        .filter_map(|n| {
            let id = tree.layout.items[n].id;
            let m = mat(tree, n);
            let kind = tree.layout.items[n].kind;
            let parked = parked(tree, n);
            let hide = (kind == ItemKind::BitmapArray && parked && !figures.contains(&id))
                || m.contains("crew_sign")
                // The row of item squares over the cutaway (`icons.tga`, a layout
                // template, observed hidden on the crew page: the clock icons, which the
                // damage page shows at its cfg's places while a clock runs, `hud::damage`).
                || m.ends_with("icons.tga")
                || m.contains("qsmall")
                // Per-compartment overlays over the cutaways (damage states, Likely;
                // no data in the model yet).
                || m.contains("comp-")
                || m.contains("snorkel")
                || (m.contains("petsea") && !parked && !placed_figures.contains(&id));
            hide.then_some(id)
        })
        .collect()
}

/// The description panel: the scroll texts below the row (whose frames end at
/// `row_bottom`), left to right ([`Crew::description`](super::Crew)).
fn description_panel(tree: &UiTree, page: NodeIndex, row_bottom: f32) -> Option<(ItemId, Rect)> {
    let mut scrolls: Vec<(ItemId, Rect)> = of_kind(tree, page, ItemKind::ScrollText)
        .into_iter()
        .filter_map(|(n, id)| Some((id, tree.nodes[n].rect?)))
        .filter(|(_, r)| r.y >= row_bottom - 60.0 && r.w >= 1.0)
        .collect();
    scrolls.sort_by(|a, b| a.1.x.total_cmp(&b.1.x));
    scrolls.first().map(|&(id, r)| {
        let right = scrolls
            .get(1)
            .filter(|s| (s.1.y - r.y).abs() < 1.0)
            .map_or(r.right(), |s| s.1.right());
        (
            id,
            Rect {
                x: r.x + DESCRIPTION_INSET,
                w: right - r.x,
                ..r
            },
        )
    })
}

/// Base-only items (our reading of the observed crew screen at sea, Likely): buttons and
/// radio rows (none at sea), the page title, unfilled format texts, and everything below
/// the compartment row (ending at `row_bottom`) but the two panel images.
fn base_only(
    ui: &Ui,
    page: NodeIndex,
    compartments: &[Compartment],
    row_bottom: f32,
) -> Vec<ItemId> {
    let tree = &ui.tree;
    let rect = |n: NodeIndex| tree.nodes[n].rect;
    let panels: Vec<NodeIndex> = of_kind(tree, page, ItemKind::StaticBitmap)
        .into_iter()
        .filter(|&(n, _)| {
            rect(n).is_some_and(|r| r.y >= row_bottom - 60.0 && r.w >= 200.0 && r.h >= 100.0)
        })
        .map(|p| p.0)
        .collect();
    let owned: Vec<ItemId> = compartments
        .iter()
        .flat_map(|c| c.items.iter().chain(&c.places).copied())
        .collect();
    tree.nodes[page]
        .children
        .iter()
        .filter(|&&n| !panels.contains(&n))
        .filter_map(|&n| {
            let item = &tree.layout.items[n];
            let r = rect(n)?;
            if owned.contains(&item.id) || r.w < 1.0 || r.h < 1.0 {
                return None;
            }
            let base = match item.kind {
                ItemKind::Button | ItemKind::Radio | ItemKind::ScrollText => true,
                ItemKind::StaticText => {
                    // Format texts (the whole string: the crew counts' `TOTAL
                    // CREW;Sailors: %02d ...` shows its part before `;` unfilled).
                    item.text.is_some_and(|t| ui.strings.get(t).is_some_and(|s| s.contains('%')))
                        // The page title (string 18, `BARRACKS`) and the counts'
                        // header (89, `Min Max Crt`; observed absent at sea).
                        || item.text == Some(18)
                        || item.text == Some(89)
                        || r.y >= row_bottom - 60.0
                }
                _ => r.y >= row_bottom - 60.0 && r.x < 1000.0,
            };
            base.then_some(item.id)
        })
        .collect()
}

/// The page's dark panels (`bb00` swatches) with their picture.
fn swatches(tree: &UiTree, page: NodeIndex) -> Vec<(ItemId, String)> {
    of_kind(tree, page, ItemKind::StaticBitmap)
        .into_iter()
        .filter_map(|(n, id)| {
            let path = mat_of(tree, n)?;
            let file = path
                .rsplit(['/', '\\'])
                .next()
                .unwrap_or("")
                .to_ascii_lowercase();
            (file.starts_with("bb00") && tree.nodes[n].rect.is_some_and(|r| r.w >= 1.0))
                .then_some((id, path))
        })
        .collect()
}
