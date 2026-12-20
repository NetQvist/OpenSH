use super::*;

/// A gun page (`Page deckgun`, `Page 37mm gun`, `Page 20mm gun`): the shells, the sight's
/// frame and the loading bar's place.
#[derive(Debug, Default)]
pub(crate) struct GunPage {
    pub(super) page: Option<ItemId>,
    /// The 3.7 cm flak page.
    pub(super) heavy: bool,
    /// A flak page (shown only for its calibre).
    pub(super) flak: bool,
    /// AP, HE, AA, SS shell sheets.
    pub(super) shells: [Option<ItemId>; 4],
    /// The deck gun's full-screen frame (the sight's).
    pub(super) frame: Option<ItemId>,
    /// The invisible box under the shells where the loading bar and the counts go.
    pub(super) bar: Option<ItemId>,
    /// The deck gun page's `Range` box (left edge, tooltip "Range"): the laid range.
    pub(super) range: Option<ItemId>,
}

/// Top of the deck gun's range scale (m): our choice, the original's scale is not observed
/// (the crews' own ranges are the data's, `opensh_sim::guns::CrewGunnery`).
pub(super) const RANGE_SCALE_MAX: f32 = 5000.0;
/// The range scale's colours: ticks light grey, the laid range orange (the layout's
/// highlight orange).
pub(super) const RANGE_TICK: [u8; 4] = [210, 210, 210, 200];
pub(super) const RANGE_MARK: [u8; 4] = [0xE2, 0x65, 0x22, 0xFF];

/// The loading bar's white (observed: a light grey bar across the shells).
pub(super) const BAR_COLOUR: [u8; 4] = [228, 228, 228, 255];
/// The ready count's white and the stock count's grey (observed).
pub(super) const READY_COLOUR: [u8; 4] = [236, 236, 236, 255];
pub(super) const STOCK_COLOUR: [u8; 4] = [150, 150, 150, 255];
/// The deck gun page's range scale in the `Range` box: a vertical rule from 0 m at the
/// bottom to [`RANGE_SCALE_MAX`] at the top, a tick every 500 m (long every 1000 m), and
/// the laid range as an orange bar from the bottom (our drawing: the layout gives only
/// the box and its "Range" tooltip).
pub(super) fn range_scale(r: Rect, range: Option<f32>, out: &mut Vec<DrawCmd>) {
    let x = r.x + r.w * 0.5;
    let w = (r.w / 64.0).max(1.0);
    out.push(DrawCmd::Fill {
        dst: Rect::new(x - w * 0.5, r.y, w, r.h),
        color: RANGE_TICK,
    });
    for k in 0..=10 {
        let y = r.bottom() - r.h * k as f32 / 10.0;
        let len = if k % 2 == 0 { r.w * 0.35 } else { r.w * 0.18 };
        out.push(DrawCmd::Fill {
            dst: Rect::new(x - len, y - w * 0.5, len, w),
            color: RANGE_TICK,
        });
    }
    if let Some(m) = range {
        let h = r.h * (m / RANGE_SCALE_MAX).clamp(0.0, 1.0);
        out.push(DrawCmd::Fill {
            dst: Rect::new(x + w, r.bottom() - h, (r.w * 0.12).max(2.0), h),
            color: RANGE_MARK,
        });
    }
}

/// The range a press at screen height `y` sets on the range dial's box `r` (m, to 50 m;
/// the scale of [`range_scale`]: 0 at the bottom).
pub(crate) fn range_at(r: Rect, y: f32) -> f32 {
    let k = ((r.bottom() - y) / r.h.max(1.0)).clamp(0.0, 1.0);
    (k * RANGE_SCALE_MAX / 50.0).round() * 50.0
}

/// The deck gun's centre mark (observed: a thin translucent red cross).
pub(super) const AIM_COLOUR: [u8; 4] = [235, 60, 70, 180];

impl GunPage {
    pub(super) fn bind(
        tree: &UiTree,
        page: NodeIndex,
        name: &str,
        hot: &mut HashMap<ItemId, Hot>,
    ) -> GunPage {
        let flak = !name.contains("deckgun");
        let page = GunPage::bind_items(tree, page, name, flak);
        for (i, id) in page.shells.iter().enumerate() {
            if let Some(id) = id {
                hot.insert(
                    *id,
                    Hot::Page(PageCommand::GunShell {
                        flak,
                        shell: i as u8,
                    }),
                );
            }
        }
        if let Some(id) = page.range {
            hot.insert(id, Hot::GunRange(flak));
        }
        page
    }

    pub(super) fn bind_items(tree: &UiTree, page: NodeIndex, name: &str, flak: bool) -> GunPage {
        let f = |n: &str| find::id(tree, page, n);
        GunPage {
            page: Some(tree.layout.items[page].id),
            heavy: name.contains("37mm"),
            flak,
            shells: [f("AP_shell"), f("HE_shell"), f("AA_shell"), f("SS_shell")],
            frame: (!name.contains("37mm") && !name.contains("20mm"))
                .then(|| f("Background"))
                .flatten(),
            bar: f("Bkgr Tooltip Loading bar"),
            range: (!name.contains("37mm") && !name.contains("20mm"))
                .then(|| f("Range"))
                .flatten(),
        }
    }

    pub(super) fn update(&self, state: &mut UiState, gun: Option<&GunPanel>) {
        if self.flak
            && let Some(p) = self.page
        {
            state.set_visible(p, gun.is_none_or(|g| g.heavy == self.heavy));
        }
        if let Some(f) = self.frame {
            state.set_visible(f, gun.is_some_and(|g| g.sight));
        }
        if let Some(g) = gun {
            for (id, &cell) in self.shells.iter().zip(&g.shells) {
                if let Some(id) = id {
                    state.set_value(*id, usize::from(cell.min(2)));
                }
            }
        }
    }

    /// The loading bar, the two counts and the aim mark, drawn over the page (the layout
    /// has only an invisible box for them). Placed in the box: the bar along its top
    /// 5/47 under the shells' span (x 5..101 of 109), the counts below it (left: ready,
    /// white; right: aboard, grey), in the layout's shell-number font (`ShellsNr`) (fitted
    /// to the observed 1024 × 768 screen).
    pub(super) fn overlay(
        &self,
        ui: &mut Ui,
        placed: &[crate::state::Placed],
        gun: &GunPanel,
        out: &mut Vec<DrawCmd>,
    ) {
        let rect_of = |id: ItemId| {
            placed
                .iter()
                .rev()
                .find(|p| ui.tree.layout.items[p.node].id == id)
                .map(|p| p.rect)
        };
        if self.flak && gun.heavy != self.heavy {
            return;
        }
        // The deck gun's scale only in its sight: the observed open view at 1x shows
        // nothing but the red aim mark.
        if let Some(r) = self
            .range
            .and_then(rect_of)
            .filter(|_| self.flak || gun.sight)
        {
            range_scale(r, gun.range, out);
        }
        let Some(r) = self.bar.and_then(rect_of) else {
            return;
        };
        let sx = r.w / 109.0;
        let sy = r.h / 47.0;
        let (x0, x1) = (r.x + 5.0 * sx, r.x + 101.0 * sx);
        let bar_h = (8.0 * sy).max(2.0);
        out.push(DrawCmd::Fill {
            dst: Rect::new(x0, r.y, (x1 - x0) * gun.loaded.clamp(0.0, 1.0), bar_h),
            color: BAR_COLOUR,
        });
        let font_id = ui
            .tree
            .layout
            .fonts
            .iter()
            .find(|f| f.path.to_ascii_lowercase().contains("shellsnr"))
            .map(|f| f.id);
        let Some(font) = font_id.and_then(|id| {
            ui.fonts
                .load(&ui.vfs, &ui.tree.layout, &mut ui.textures, id)
                .cloned()
        }) else {
            return;
        };
        let text = Rect::new(x0, r.y + bar_h + 1.0 * sy, x1 - x0, r.h - bar_h - 1.0 * sy);
        let scale = sy.max(0.25);
        if let (Some(range), Some(rr)) = (gun.range, self.range.and_then(rect_of)) {
            // The laid range in metres above the scale.
            let t = Rect::new(rr.x, rr.y - 14.0 * sy, rr.w, 12.0 * sy);
            crate::draw::layout_text(
                &font,
                &format!("{range:.0}"),
                t,
                &crate::draw::TextStyle::new(0x1 | crate::draw::TEXT_NO_CLIP, scale, RANGE_MARK),
                out,
            );
        }
        // Left / right aligned, top.
        for (value, flags, colour) in [
            (gun.ready, 0x0, READY_COLOUR),
            (gun.stock, 0x2, STOCK_COLOUR),
        ] {
            crate::draw::layout_text(
                &font,
                &value.to_string(),
                text,
                &crate::draw::TextStyle::new(flags | crate::draw::TEXT_NO_CLIP, scale, colour),
                out,
            );
        }
    }
}

/// The deck gun's aim mark at the centre of a `width` × `height` screen: four 1-pixel arms
/// 12 px long starting 8 px from the centre at 768 lines (observed), scaled with the height.
pub(crate) fn aim_mark(width: f32, height: f32, out: &mut Vec<DrawCmd>) {
    let k = height / 768.0;
    let (cx, cy) = ((width * 0.5).floor(), (height * 0.5).floor());
    let (gap, len, t) = (8.0 * k, 12.0 * k, k.max(1.0).round());
    for dst in [
        Rect::new(cx, cy - gap - len, t, len),
        Rect::new(cx, cy + gap, t, len),
        Rect::new(cx - gap - len, cy, len, t),
        Rect::new(cx + gap, cy, len, t),
    ] {
        out.push(DrawCmd::Fill {
            dst,
            color: AIM_COLOUR,
        });
    }
}
