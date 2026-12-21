use super::*;

impl Ui {
    /// Draws `text` with the item's font.
    pub(super) fn draw_text(
        &mut self,
        font_id: u32,
        text: &str,
        rect: Rect,
        style: &TextStyle,
        out: &mut Vec<DrawCmd>,
    ) -> usize {
        match self
            .fonts
            .load(&self.vfs, &self.tree.layout, &mut self.textures, font_id)
        {
            Some(font) => layout_text(font, text, rect, style, out),
            None => 0,
        }
    }

    /// Draws material `slot` of the item over `dst` with its `Display` mode.
    pub(super) fn draw_bitmap(
        &mut self,
        item_node: NodeIndex,
        slot: usize,
        dst: Rect,
        scale: f32,
        angle: f32,
        out: &mut Vec<DrawCmd>,
    ) {
        let item = &self.tree.layout.items[item_node];
        let Some(mat) = item.materials.get(slot).and_then(Option::as_ref) else {
            return;
        };
        if item.kind == ItemKind::Movie || mat.path.to_ascii_lowercase().ends_with(".bik") {
            // Videos are not decoded: leave the area to what lies beneath.
            return;
        }
        let tint = item.color.unwrap_or(Rgba::WHITE).to_bytes();
        let display = Display::of(item);
        let (path, crop) = (mat.path.clone(), mat.crop);
        let Some(tex) = self.textures.load(&self.vfs, &path) else {
            return;
        };
        let Some(t) = self.textures.get(tex) else {
            return;
        };
        let (tw, th) = (t.width() as f32, t.height() as f32);
        let (u, v, w, h) = crop.map_or((0.0, 0.0, 1.0, 1.0), |c| (c[0], c[1], c[2], c[3]));
        let crop_px = Rect::new(u * tw, v * th, w * tw, h * th);
        // A crop of several whole images from the origin (`0,0,4,4`, `0,0,8,8`) repeats
        // the image. Every such crop in the three data sets is on a one-colour swatch of
        // 2×2 to 8×8 texels (`bkgr`, `bb00`, `bgr00`, GWX `bg-d`): the message boxes' dark
        // panels and button bars. Repeating a swatch is stretching it over the rect
        // (Likely; cut at the image edge instead, the contact dialog's panel showed as a
        // small square in its corner).
        //
        // A swatch drawn whole without stretching (`Display=0`, no crop) over a larger item
        // is the same panel: the HUD strip's backings (`Bkgr` of `Group officers`, `Group
        // messages`, `Group feedback`, `bkgr.tga` 4×4 at alpha 0x80) cover the whole bar
        // in the original (observed: one dark translucent panel from x 0 to 1024 with light
        // gaps between the groups), not a 4×4 corner.
        let tiny = tw <= SWATCH_MAX && th <= SWATCH_MAX;
        let swatch = u == 0.0
            && v == 0.0
            && ((w > 1.0 && h > 1.0)
                || (display == Display::NoStretch && tiny && w >= 1.0 && h >= 1.0));
        let image = |texture, src: Rect, dst: Rect, out: &mut Vec<DrawCmd>| {
            if let Some((src, dst)) = clip_source(src, dst, tw, th) {
                let dst = snap_to_pixels(dst);
                out.push(DrawCmd::Image {
                    texture,
                    src,
                    dst,
                    tint,
                    clip: None,
                });
            }
        };
        // A sliced mode whose crop runs past the texture from an inner origin (`u,v,1,1`)
        // names a cell by its corner as `No stretch` does: the sonar man's order buttons
        // (stock and OAE `&>SO Report`, `&>SO Hydrophone`, `&>SO Sonar`, `Display=3` on the
        // order-icon sheet) are the only such items in the three sets, and the original
        // draws them as 1:1 cells like every other order button (observed).
        let overruns = (u > 0.0 || v > 0.0) && (u + w > 1.0 + 1e-4 || v + h > 1.0 + 1e-4);
        let display = match display {
            Display::Middle | Display::AllDirections if overruns => Display::NoStretch,
            d => d,
        };
        match display {
            Display::NoStretch | Display::Linear if swatch => {
                image(tex, Rect::new(0.0, 0.0, tw, th), dst, out);
            }
            Display::NoStretch => {
                // Texels 1:1 with canvas pixels from the crop origin; the crop's size
                // fields are then mostly 1.0 (`documentation/ui/README.md`).
                // A source running off the right or bottom edge from inside the texture
                // continues at the opposite edge (Likely: the HUD's gauge panel starts at
                // u 0.79 of a 512-wide sheet and is 512 wide; wrapped, it shows the fuel
                // column followed by the three round gauges, as observed).
                let src = Rect::new(crop_px.x, crop_px.y, dst.w / scale, dst.h / scale);
                for (s, d) in wrap_pieces(src, dst, tw, th) {
                    image(tex, s, d, out);
                }
            }
            Display::Centered => {
                if let Some(s) = widgets::centered(crop_px, dst, scale) {
                    image(tex, s.src, s.dst, out);
                }
            }
            Display::Middle | Display::AllDirections if crop_px.w > 0.0 && crop_px.h > 0.0 => {
                let slices = if display == Display::Middle {
                    widgets::three_slice(crop_px, dst)
                } else {
                    widgets::nine_slice(crop_px, dst, scale)
                };
                for s in slices {
                    image(tex, s.src, s.dst, out);
                }
            }
            Display::Rotation | Display::Linear if angle.rem_euclid(360.0) > 1e-3 => {
                // The crop stretched over the item, turned about the item's centre (the
                // layout has no other pivot; the needles' art is centred on its hub).
                // Stretched pictures turn by `UiState::set_turn` (a protractor disc).
                // Cut like the unturned image, so 0 and 0.01 degrees look the same.
                if let Some((src, cut)) = clip_source(crop_px, dst, tw, th) {
                    out.push(DrawCmd::Rotated {
                        texture: tex,
                        src,
                        dst: cut,
                        pivot: rotation_pivot(dst),
                        degrees: angle.rem_euclid(360.0),
                        tint,
                        clip: None,
                    });
                }
            }
            _ => image(tex, crop_px, dst, out),
        }
    }

    pub(super) fn draw_item(&mut self, at: &ItemPlace, state: &UiState, out: &mut Vec<DrawCmd>) {
        let node = at.node;
        let (rect, scale) = (at.rect, at.scale);
        let item = &self.tree.layout.items[node];
        let id = item.id;
        let kind = item.kind;
        let interactive = is_interactive(&self.tree, node);
        let interaction = if interactive {
            state.interaction(id)
        } else {
            Interaction::Normal
        };
        let has = |i: usize| item.materials.get(i).is_some_and(Option::is_some);
        let font = item.font;
        let flags = item.text_flags.unwrap_or(0);
        let text = self.item_text(item, state);
        match kind {
            ItemKind::Group | ItemKind::Page => {}
            ItemKind::CheckBox => {
                let layout = widgets::check_box(item, rect, scale);
                let checked = usize::from(state.is_selected(id));
                // Eight slots: (state, checked) pairs in the four-state order, e.g.
                // `nc_squarecheck0`/`ch_squarecheck0`, ... (file names: Likely).
                let slot = if has(4) || has(5) {
                    interaction as usize * 2 + checked
                } else {
                    checked
                };
                self.draw_bitmap(node, slot, layout.check, scale, 0.0, out);
                if let (Some(text), Some(f)) = (text, font) {
                    // The tick shows the check; the label keeps the normal colour when
                    // ticked and lights only under the pointer (observed difficulty page).
                    let label = match interaction {
                        Interaction::Selected => Interaction::Normal,
                        i => i,
                    };
                    let tint = self.text_tint(&self.tree.layout.items[node], label as usize, true);
                    self.draw_text(
                        f,
                        &text,
                        layout.label,
                        &TextStyle::new(flags, scale, tint),
                        out,
                    );
                }
            }
            ItemKind::ListBox => self.draw_list(at, state, out),
            ItemKind::ProgressBar => {
                // Only bars the game sets (`UiState::set_slider`): the menus' bars are
                // filled by screens OpenSH does not drive yet.
                if let Some(f) = state.slider(id) {
                    progress_bar(item, rect, f, out);
                }
            }
            ItemKind::HorizListBox => self.draw_selector(at, interaction, state, out),
            ItemKind::Slider => {
                let (steps, initial) = widgets::slider_steps(item);
                let f = state.slider(id).unwrap_or(initial as f32 / steps as f32);
                let layout = widgets::slider(item, rect, f);
                let i = interaction as usize;
                let track = if has(i) { i } else { 0 };
                let thumb = if has(4 + i) { 4 + i } else { 4 };
                self.draw_bitmap(node, track, layout.track, scale, 0.0, out);
                self.draw_thumb(node, thumb, layout.thumb, scale, out);
            }
            ItemKind::EditBox => {
                self.draw_bitmap(node, interaction as usize, rect, scale, 0.0, out);
                let shown = edit_text(state, id);
                if let Some(f) = font
                    && !shown.is_empty()
                {
                    let tint =
                        self.text_tint(&self.tree.layout.items[node], interaction as usize, true);
                    let mut style = TextStyle::new(flags, scale, tint);
                    style.clip = Some(rect);
                    self.draw_text(f, &shown, rect, &style, out);
                }
            }
            _ if state.image(id).is_some() => {
                let path = state.image(id).unwrap_or_default().to_string();
                let tint = state
                    .tint(id)
                    .unwrap_or_else(|| item.color.unwrap_or(Rgba::WHITE).to_bytes());
                if let Some(tex) = self.textures.load(&self.vfs, &path)
                    && let Some(t) = self.textures.get(tex)
                {
                    let (tw, th) = (t.width() as f32, t.height() as f32);
                    let src = state
                        .image_crop(id)
                        .map_or(Rect::new(0.0, 0.0, tw, th), |c| {
                            Rect::new(c[0] * tw, c[1] * th, c[2] * tw, c[3] * th)
                        });
                    out.push(DrawCmd::Image {
                        texture: tex,
                        src,
                        dst: rect,
                        tint,
                        clip: None,
                    });
                }
            }
            _ => self.draw_plain(at, state, text, out),
        }
    }

    /// The plain items (pictures, buttons, static texts): the material slot's picture, then
    /// the item's text.
    fn draw_plain(
        &mut self,
        at: &ItemPlace,
        state: &UiState,
        text: Option<String>,
        out: &mut Vec<DrawCmd>,
    ) {
        let node = at.node;
        let (rect, scale) = (at.rect, at.scale);
        let item = &self.tree.layout.items[node];
        let id = item.id;
        let kind = item.kind;
        let interactive = is_interactive(&self.tree, node);
        let interaction = if interactive {
            state.interaction(id)
        } else {
            Interaction::Normal
        };
        let has = |i: usize| item.materials.get(i).is_some_and(Option::is_some);
        let font = item.font;
        let flags = item.text_flags.unwrap_or(0);
        // Which material slot shows.
        let slot = match kind {
            ItemKind::BitmapArray => Some(state.value(id)),
            ItemKind::Button => {
                let look = if interactive {
                    state.button_look(id)
                } else {
                    ButtonLook::Normal
                };
                look.slots().iter().copied().find(|&i| has(i))
            }
            ItemKind::Radio => Some(usize::from(state.is_selected(id))),
            _ => Some(0),
        };
        if let Some(slot) = slot {
            let first = out.len();
            let angle = if Display::of(&self.tree.layout.items[node]) == Display::Rotation {
                state.angle(id)
            } else {
                state.turn(node)
            };
            self.draw_bitmap(node, slot, rect, scale, angle, out);
            // A second cell over part of the picture, from its left edge
            // (`UiState::set_fill`).
            if kind == ItemKind::BitmapArray
                && let Some((cell, f)) = state.fill(id)
                && f > 0.0
            {
                let over = out.len();
                self.draw_bitmap(node, cell, rect, scale, angle, out);
                let shown = Rect::new(rect.x, rect.y, rect.w * f, rect.h);
                for c in &mut out[over..] {
                    if let DrawCmd::Image { clip, .. } | DrawCmd::Rotated { clip, .. } = c {
                        *clip = Some(shown);
                    }
                }
            }
            if let Some(t) = state.tint(id) {
                // A clear tint draws nothing; the item stays placed.
                if t[3] == 0 {
                    out.truncate(first);
                }
                for c in &mut out[first..] {
                    if let DrawCmd::Image { tint, .. } | DrawCmd::Rotated { tint, .. } = c {
                        *tint = t;
                    }
                }
            }
        }
        let (Some(text), Some(f)) = (text, font) else {
            return;
        };
        let item = &self.tree.layout.items[node];
        let tint = self.text_tint(item, interaction as usize, interactive);
        // The item's text size (`UiState::set_text_scale`): the glyphs and the wrap width.
        let mut style = TextStyle::new(flags, scale * state.text_scale(id), tint);
        // The text's own box inside the item's (`UiState::set_text_inset`).
        let rect = state.text_inset(id).map_or(rect, |(dx, dy)| {
            let (dx, dy) = (dx * scale, dy * scale);
            Rect::new(
                rect.x + dx,
                rect.y + dy,
                (rect.w - 2.0 * dx).max(0.0),
                (rect.h - 2.0 * dy).max(0.0),
            )
        });
        if kind == ItemKind::StaticText && self.is_ticker_page(self.tree.nodes[node].root) {
            // The ticker page's text: scroll in from the right and start again when it has
            // left the page (observed main menu), unbroken and unclipped by its zero-width
            // box (ours).
            let width = self
                .fonts
                .load(&self.vfs, &self.tree.layout, &mut self.textures, f)
                .map_or(0.0, |font| font.line_width(&cp1252(&text)));
            let period = (at.content.w / scale + width) / TICKER_SPEED;
            let t = state.ticker_time().rem_euclid(period.max(1e-3));
            style.shift_x = -t * TICKER_SPEED * scale;
            // The strip: the page's width, the line's own height.
            style.clip = Some(Rect::new(at.content.x, at.rect.y, at.content.w, at.rect.h));
            style.flags = (style.flags & !(TEXT_CENTRE | TEXT_RIGHT)) | TEXT_NO_CLIP;
        } else if kind == ItemKind::AnimScroll {
            // Rolls up from below the box through its top, then again (ours).
            let lines = self
                .fonts
                .load(&self.vfs, &self.tree.layout, &mut self.textures, f)
                .map_or(0.0, |font| {
                    wrap_lines(font, &text, rect.w / scale.max(1e-3), true).len() as f32
                        * font.line_height
                });
            let line = self
                .fonts
                .load(&self.vfs, &self.tree.layout, &mut self.textures, f)
                .map_or(0.0, |font| font.line_height);
            let speed = line / ANIM_SCROLL_LINE_SECONDS;
            let period = (rect.h / scale.max(1e-3) + lines) / speed.max(1e-3);
            let t = state.ticker_time().rem_euclid(period.max(1e-3));
            let top = rect.bottom() - t * speed * scale;
            style.flags |= TEXT_WRAP;
            style.clip = Some(rect);
            let rolled = Rect::new(rect.x, top, rect.w, lines * scale);
            let first = out.len();
            self.draw_text(f, &text, rolled, &style, out);
            // Fade at both edges of the box, over one line height.
            for c in &mut out[first..] {
                if let DrawCmd::Image { dst, tint, .. } = c {
                    let a = scroll_fade(dst.y + dst.h * 0.5, rect.y, rect.bottom(), line * scale);
                    tint[3] = (f32::from(tint[3]) * a).round() as u8;
                }
            }
            return;
        } else if flags & TEXT_WRAP != 0 || kind == ItemKind::ScrollText {
            style.flags |= TEXT_WRAP;
            style.clip = Some(rect);
            style.first_line = state.scroll(id);
        }
        style.highlight = state.text_highlight(id);
        style.tab = state.text_tab(id);
        style.tab_second = state.text_tab_second(id);
        self.draw_text(f, &text, rect, &style, out);
    }

    /// The thumb of a slider: drawn 1:1 (scaled with the canvas) centred on the thumb
    /// position (the `S_slide` bitmap is a small square).
    pub(super) fn draw_thumb(
        &mut self,
        node: NodeIndex,
        slot: usize,
        thumb: Rect,
        scale: f32,
        out: &mut Vec<DrawCmd>,
    ) {
        let item = &self.tree.layout.items[node];
        let Some(mat) = item.materials.get(slot).and_then(Option::as_ref) else {
            return;
        };
        let tint = item.color.unwrap_or(Rgba::WHITE).to_bytes();
        let path = mat.path.clone();
        let Some(tex) = self.textures.load(&self.vfs, &path) else {
            return;
        };
        let Some(t) = self.textures.get(tex) else {
            return;
        };
        let (w, h) = (t.width() as f32, t.height() as f32);
        let k = (thumb.h / (h * scale)).min(1.0) * scale;
        let (dw, dh) = (w * k, h * k);
        out.push(DrawCmd::Image {
            texture: tex,
            src: Rect::new(0.0, 0.0, w, h),
            dst: Rect::new(
                thumb.x + (thumb.w - dw) * 0.5,
                thumb.y + (thumb.h - dh) * 0.5,
                dw,
                dh,
            ),
            tint,
            clip: None,
        });
    }

    /// The rows of the list: run-time rows, else the item's own `TextID<n>` strings.
    pub(super) fn list_rows(
        &self,
        item: &Item,
        state: &UiState,
    ) -> (Vec<String>, Option<usize>, usize) {
        match state.list(item.id) {
            Some(l) => (l.rows.clone(), l.selected, l.first),
            None => (
                item.text_ids
                    .iter()
                    .map(|&t| self.strings.get(t).unwrap_or("").to_string())
                    .collect(),
                None,
                0,
            ),
        }
    }

    /// A vertical list box: rows (unselected rows in `StatesColors` slot 1, the selected
    /// row in slot 2, as for other items; the single-mission lists then write black on
    /// their paper and the selection orange, Likely) and the arrows at the right edge,
    /// shown when there is more to scroll to (ours).
    pub(super) fn draw_list(&mut self, at: &ItemPlace, state: &UiState, out: &mut Vec<DrawCmd>) {
        let item = self.tree.layout.items[at.node].clone();
        let layout = widgets::list(&item, at.rect, at.scale);
        let (rows, selected, first) = self.list_rows(&item, state);
        let flags = item.text_flags.unwrap_or(0);
        // Rows show late in the list's reveal, fading in (`UiState::reveal_list`).
        let reveal = state.list_alpha(item.id);
        if let Some(f) = item.font.filter(|_| reveal > 0.0) {
            for (i, r) in layout.rows.iter().enumerate() {
                let row = first + i;
                let Some(text) = rows.get(row) else { break };
                let slot = if selected == Some(row) { 2 } else { 1 };
                let mut tint = self.text_tint(&item, slot, true);
                tint[3] = (f32::from(tint[3]) * reveal).round() as u8;
                let mut style = TextStyle::new(flags & !TEXT_WRAP, at.scale, tint);
                style.clip = Some(*r);
                let pad = 4.0 * at.scale;
                let inner = Rect::new(r.x + pad, r.y, (r.w - 2.0 * pad).max(0.0), r.h);
                self.draw_text(f, text, inner, &style, out);
            }
        }
        let more_up = first > 0;
        let more_down = first + layout.rows.len() < rows.len();
        if let Some(r) = layout.prev
            && more_up
        {
            self.draw_bitmap(at.node, 8, r, at.scale, 0.0, out);
        }
        if let Some(r) = layout.next
            && more_down
        {
            self.draw_bitmap(at.node, 10, r, at.scale, 0.0, out);
        }
    }

    /// A horizontal list box (value selector): back (slots 4..7 by state) between the
    /// arrows (8, 10), the selected value centred.
    pub(super) fn draw_selector(
        &mut self,
        at: &ItemPlace,
        interaction: Interaction,
        state: &UiState,
        out: &mut Vec<DrawCmd>,
    ) {
        let item = self.tree.layout.items[at.node].clone();
        let layout = widgets::list(&item, at.rect, at.scale);
        let i = interaction as usize;
        let has = |k: usize| item.materials.get(k).is_some_and(Option::is_some);
        let back = if has(4 + i) { 4 + i } else { 4 };
        self.draw_bitmap(at.node, back, layout.body, at.scale, 0.0, out);
        if let Some(r) = layout.prev {
            self.draw_bitmap(at.node, 8, r, at.scale, 0.0, out);
        }
        if let Some(r) = layout.next {
            self.draw_bitmap(at.node, 10, r, at.scale, 0.0, out);
        }
        let (rows, selected, _) = self.list_rows(&item, state);
        if let (Some(f), Some(text)) = (item.font, selected.and_then(|s| rows.get(s))) {
            let tint = self.text_tint(&item, i, true);
            let mut style =
                TextStyle::new(item.text_flags.unwrap_or(0x5) & !TEXT_WRAP, at.scale, tint);
            style.clip = Some(layout.body);
            // A new value shows scrambled for a few steps (`UiState::scramble`).
            let text = state.selector_text(item.id, text);
            self.draw_text(f, &text, layout.body, &style, out);
        }
    }
}

/// What an edit box draws: its text (one `*` per character when masked) and the caret
/// while it has the focus.
pub(super) fn edit_text(state: &UiState, id: ItemId) -> String {
    let text = state.text(id).unwrap_or("");
    let mut shown = if state.is_masked(id) {
        "*".repeat(text.chars().count())
    } else {
        text.to_string()
    };
    if state.focus == Some(id) {
        shown.push('_');
    }
    shown
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_masked_edit_box_draws_stars_and_keeps_the_text() {
        let mut state = UiState::default();
        let id = ItemId(7);
        state.set_text(id, "wolf\u{e4}");
        assert_eq!(edit_text(&state, id), "wolf\u{e4}");
        state.set_masked(id, true);
        assert_eq!(edit_text(&state, id), "*****");
        assert_eq!(state.text(id), Some("wolf\u{e4}"));
        state.focus = Some(id);
        assert_eq!(edit_text(&state, id), "*****_");
        state.set_masked(id, false);
        assert_eq!(edit_text(&state, id), "wolf\u{e4}_");
    }
}
