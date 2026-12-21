use super::*;

/// A progress bar (`1039`) at `fraction`: `RGB=<fill>, <background>` (colours as
/// `0xRRGGBBAA`), filled left to right when `Horizontal` (bottom up otherwise), from the
/// other end when `Dir=false` (Likely: the crew screen's green efficiency bars).
pub(super) fn progress_bar(item: &Item, rect: Rect, fraction: f32, out: &mut Vec<DrawCmd>) {
    let colours: Vec<[u8; 4]> = item
        .get("RGB")
        .map(|v| {
            v.split(',')
                .filter_map(|c| {
                    let c = c.trim();
                    let hex = c.strip_prefix("0x").or_else(|| c.strip_prefix("0X"))?;
                    u32::from_str_radix(hex, 16).ok().map(u32::to_be_bytes)
                })
                .collect()
        })
        .unwrap_or_default();
    let fill = colours
        .first()
        .copied()
        .unwrap_or(item.color.unwrap_or(Rgba::WHITE).to_bytes());
    if let Some(&bg) = colours.get(1) {
        out.push(DrawCmd::Fill {
            dst: rect,
            color: bg,
        });
    }
    let f = fraction.clamp(0.0, 1.0);
    let flag = |k: &str| {
        item.get(k)
            .is_none_or(|v| v.trim().eq_ignore_ascii_case("true"))
    };
    let forward = flag("Dir");
    let dst = if flag("Horizontal") {
        let w = rect.w * f;
        let x = if forward { rect.x } else { rect.right() - w };
        Rect::new(x, rect.y, w, rect.h)
    } else {
        let h = rect.h * f;
        let y = if forward { rect.bottom() - h } else { rect.y };
        Rect::new(rect.x, y, rect.w, h)
    };
    if dst.w > 0.0 && dst.h > 0.0 {
        out.push(DrawCmd::Fill { dst, color: fill });
    }
}

/// Cuts the commands from `first` on to a screen page's canvas rectangle `content`: what
/// lies off the canvas was off the original's screen (its screen was the canvas), but a
/// screen wider or taller than the canvas would show it beside the centred page. The mods'
/// draggable chart sheets on the periscope pages lie mostly left of the canvas with only
/// their tabs on it (OAE: `Speed Chart VgII`, `Range Height Chart`, ... at x −1244 to
/// −67); on 21:9 their off-canvas parts showed as a pale band left of the page. Ours.
pub(super) fn clip_to_page(cmds: &mut Vec<DrawCmd>, first: usize, content: Rect) {
    let mut page = cmds.split_off(first.min(cmds.len()));
    page.retain_mut(|cmd| match cmd {
        DrawCmd::Image { clip, dst, .. } => {
            *clip = clip.unwrap_or(content).intersect(&content);
            clip.is_some_and(|c| dst.intersect(&c).is_some())
        }
        // The turned quad may reach beyond `dst`: kept unless the clip is empty.
        DrawCmd::Rotated { clip, .. } => {
            *clip = clip.unwrap_or(content).intersect(&content);
            clip.is_some()
        }
        DrawCmd::Fill { dst, .. } => dst.intersect(&content).map(|r| *dst = r).is_some(),
        DrawCmd::ExtendEdges { .. } => true,
    });
    cmds.append(&mut page);
}

/// `r` moved by `(dx, dy)`.
pub(super) fn shifted(r: Rect, (dx, dy): (f32, f32)) -> Rect {
    Rect::new(r.x + dx, r.y + dy, r.w, r.h)
}

/// Where one item is drawn.
#[derive(Debug, Clone, Copy)]
pub(super) struct ItemPlace {
    pub(super) node: NodeIndex,
    /// Screen rectangle.
    pub(super) rect: Rect,
    /// Canvas → screen.
    pub(super) scale: f32,
    /// The page's screen rectangle (ticker clip).
    pub(super) content: Rect,
}

impl Ui {
    /// Lays out and draws `pages` (bottom to top) for `viewport`, loading textures and
    /// fonts on first use. `overrides` replace derived anchors of HUD pieces.
    pub fn draw(
        &mut self,
        pages: &[NodeIndex],
        viewport: Viewport,
        state: &UiState,
        overrides: &HashMap<ItemId, Anchor>,
    ) -> DrawList {
        let mut list = DrawList::default();
        // The last full page below: a ticker page on a smaller canvas sits in its corner.
        let mut stage: Option<PagePlacement> = None;
        for &page in pages {
            let mut placement = PagePlacement::new(&self.tree, page, viewport, overrides);
            if let Some(st) = stage.as_ref().filter(|st| {
                placement.mode == PageMode::Screen
                    && placement.canvas.width < st.canvas.width
                    && placement.canvas.height < st.canvas.height
                    && self.has_ticker(page)
            }) {
                placement = PagePlacement::in_corner_of(&self.tree, page, st);
            } else if placement.mode == PageMode::Screen {
                stage = Some(placement.clone());
            }
            let backdrop = (placement.mode == PageMode::Screen)
                .then(|| backdrop(&self.tree, page))
                .flatten();
            let first_cmd = list.cmds.len();
            let mut order = front_order(&self.tree, page, state.front());
            lower_in_order(&self.tree, &mut order, page, state.back());
            let mut hidden: Vec<bool> = vec![false; self.tree.nodes.len()];
            // Accumulated shifts (`UiState::set_offset`) of each node's subtree.
            let mut shift: Vec<(f32, f32)> = vec![(0.0, 0.0); self.tree.nodes.len()];
            // Alpha of each node's subtree while it fades (`UiState::show`).
            let mut alpha: Vec<f32> = vec![1.0; self.tree.nodes.len()];
            // Markers drawn over another item, after the page (`UiState::set_follow`).
            let mut markers: Vec<(NodeIndex, NodeIndex)> = Vec::new();
            for node in order {
                let parent_hidden = self.tree.nodes[node].parent.is_some_and(|p| hidden[p]);
                let id = self.tree.layout.items[node].id;
                if parent_hidden || !state.is_visible(id) {
                    hidden[node] = true;
                    continue;
                }
                let inherited = self.tree.nodes[node]
                    .parent
                    .map_or((0.0, 0.0), |p| shift[p]);
                let own = state.offset(id).unwrap_or((0.0, 0.0));
                let own = state
                    .node_offset(node)
                    .map_or(own, |n| (own.0 + n.0, own.1 + n.1));
                shift[node] = (inherited.0 + own.0, inherited.1 + own.1);
                alpha[node] =
                    self.tree.nodes[node].parent.map_or(1.0, |p| alpha[p]) * state.alpha(id);
                if let Some(target) = state.follow(id).and_then(|t| self.tree.node(t))
                    && self.tree.nodes[target].root == self.tree.nodes[node].root
                {
                    markers.push((node, target));
                    continue;
                }
                let Some(canvas_rect) = state.canvas_rect(id).or(self.tree.nodes[node].rect) else {
                    continue;
                };
                let canvas_rect = shifted(canvas_rect, shift[node]);
                let anchor = placement.anchor_of(&self.tree, node);
                let rect = placement.to_screen(&canvas_rect, anchor);
                list.placed.push(Placed {
                    node,
                    rect,
                    scale: placement.scale,
                });
                let place = ItemPlace {
                    node,
                    rect,
                    scale: placement.scale,
                    content: placement.content,
                };
                let first = list.cmds.len();
                self.draw_item(&place, state, &mut list.cmds);
                widgets::fade_cmds(&mut list.cmds[first..], alpha[node]);
                if Some(node) == backdrop {
                    list.cmds.push(DrawCmd::ExtendEdges {
                        content: placement.content,
                    });
                }
            }
            // Markers over their (visible) targets, on top of the page.
            for (marker, target) in markers {
                if hidden[target] {
                    continue;
                }
                let tid = self.tree.layout.items[target].id;
                let Some(r) = state.canvas_rect(tid).or(self.tree.nodes[target].rect) else {
                    continue;
                };
                let r = shifted(r, shift[target]);
                let rect = placement.to_screen(&r, placement.anchor_of(&self.tree, target));
                let place = ItemPlace {
                    node: marker,
                    rect,
                    scale: placement.scale,
                    content: placement.content,
                };
                let first = list.cmds.len();
                self.draw_item(&place, state, &mut list.cmds);
                widgets::fade_cmds(&mut list.cmds[first..], alpha[marker]);
            }
            if placement.mode == PageMode::Screen {
                clip_to_page(&mut list.cmds, first_cmd, placement.content);
            }
        }
        list
    }

    /// True if the page is the ticker page ([`TICKER_PAGE`]) and has a text.
    pub(super) fn has_ticker(&self, page: NodeIndex) -> bool {
        self.is_ticker_page(page)
            && self
                .tree
                .subtree(page)
                .into_iter()
                .any(|n| self.tree.layout.items[n].kind == ItemKind::StaticText)
    }

    /// True if `page` is the main menu's ticker page ([`TICKER_PAGE`]).
    pub(super) fn is_ticker_page(&self, page: NodeIndex) -> bool {
        self.tree.layout.items[page]
            .name
            .as_deref()
            .is_some_and(|n| crate::placement::normalise_page_name(n) == TICKER_PAGE)
    }

    /// Text colour: `Color` times the state colour (`StatesColors`, for interactive
    /// items falling back to `CmdStatesColors`). Bitmaps use `Color` alone: the state
    /// colours of icon buttons are black for "selectable" (`0xFF`), which only makes
    /// sense for text on paper; the original shows those icons untinted (observed HUD).
    pub(super) fn text_tint(&self, item: &Item, slot: usize, stateful: bool) -> [u8; 4] {
        let base = item.color.unwrap_or(Rgba::WHITE).to_bytes();
        let states = item.states_colors.or(if stateful {
            self.tree.layout.cmd_states_colors
        } else {
            None
        });
        match states {
            // A text button with no bitmap shown (`Display=0`), a fully transparent `Color`
            // and its own state colours: the colour hides only the bitmap. The optics'
            // notepad labels (`Ship`, `Range`, ... over the card's rows) are such buttons
            // and show their text (observed by an agent playing the original stock game,
            // 2026-12-12: SHIP:, RANGE:, ANGLE ON BOW:, SPEED: on the UZO card).
            //
            // More generally a button or scroll text with its own state colours keeps their
            // opacity for its text: `Color`'s alpha fades the bitmap only. The contact
            // dialog's answer lines (`Color` alpha 0x32 over a dark bar) and its title
            // (a transparent scroll text) are such items, and so are the HUD's
            // compression buttons `+`, `-`, `P` (observed legible on the time panel).
            Some(s)
                if base[3] < 255
                    && matches!(item.kind, ItemKind::Button | ItemKind::ScrollText)
                    && item.states_colors.is_some() =>
            {
                let s = s[slot.min(3)].to_bytes();
                let rgb = if base[3] == 0 { s } else { mul(base, s) };
                [rgb[0], rgb[1], rgb[2], s[3]]
            }
            Some(s) => mul(base, s[slot.min(3)].to_bytes()),
            None => base,
        }
    }

    /// The text an item shows: the run-time text, else its `Text` string (of
    /// `;`-separated alternatives the first: `Kts;knots`, `0;min`; our choice, open).
    /// A typed or counted text shows its part (`UiState::shown_text`).
    pub(super) fn item_text(&self, item: &Item, state: &UiState) -> Option<String> {
        if let Some(t) = state.text(item.id) {
            return Some(state.shown_text(item.id, t).into_owned());
        }
        item.text
            .and_then(|id| self.strings.get(id))
            .map(crate::format::first_alternative)
            .filter(|s| !s.trim().is_empty())
            .map(|s| state.shown_text(item.id, s).into_owned())
    }

    /// Width of `text` on one line in font `font_id`, in the font's pixels (canvas units);
    /// 0 when the layout has no such font.
    pub fn text_width(&mut self, font_id: u32, text: &str) -> f32 {
        let codes = cp1252(text);
        self.fonts
            .load(&self.vfs, &self.tree.layout, &mut self.textures, font_id)
            .map_or(0.0, |f| f.line_width(&codes))
    }

    /// The pointer tooltip's font: `Tip text` of the layout's `Tool tip` group
    /// ([`crate::tooltip::TipLook`]), else font 1.
    pub fn tooltip_font(&self) -> u32 {
        crate::tooltip::TipLook::read(&self.tree).map_or(1, |l| l.font)
    }

    /// The pointer tooltip of a control (the HUD's and every screen's controls without a
    /// tooltip box, the office's hotspots): the layout's `Tool tip` group
    /// ([`crate::tooltip::TipLook`]) for the pointer at `at` (screen pixels). The `Tip box`
    /// picture in its `Display` mode and colour, as wide as the text plus
    /// [`crate::tooltip::TIP_BOX_MARGIN`]; the text in the `Tip text` font, colour and
    /// `TextFlags`; `scale` is canvas → screen. Kept inside `screen` (w, h). `alpha` (0..1)
    /// fades the whole group ([`crate::tooltip::tip_alpha`]). Nothing without the group.
    pub fn cursor_tooltip(
        &mut self,
        text: &str,
        at: (f32, f32),
        scale: f32,
        screen: (f32, f32),
        alpha: f32,
        out: &mut Vec<DrawCmd>,
    ) {
        let Some(look) = crate::tooltip::TipLook::read(&self.tree) else {
            return;
        };
        let alpha = alpha.clamp(0.0, 1.0);
        let fade = |c: [u8; 4]| [c[0], c[1], c[2], (f32::from(c[3]) * alpha).round() as u8];
        let width = self.text_width(look.font, text);
        let (frame, line) = look.rects(width, at, scale, screen);
        if let Some(node) = look.box_node {
            let start = out.len();
            self.draw_bitmap(node, 0, frame, scale, 0.0, out);
            for c in &mut out[start..] {
                if let DrawCmd::Image { tint, .. } | DrawCmd::Rotated { tint, .. } = c {
                    *tint = fade(*tint);
                }
            }
        }
        let style = TextStyle::new(look.text_flags, scale, fade(look.text_color));
        if let Some(f) =
            self.fonts
                .load(&self.vfs, &self.tree.layout, &mut self.textures, look.font)
        {
            layout_text(f, text, line, &style, out);
        }
    }

    /// The pointer tooltip boxes in a draw list: each one's screen rectangle's top-left
    /// corner piece and its colour (the `Tip box` picture's first piece; for tests and
    /// headless renders). Empty when the layout has no tooltip box.
    pub fn tooltip_boxes(&mut self, list: &DrawList) -> Vec<(Rect, [u8; 4])> {
        let Some(node) = crate::tooltip::TipLook::read(&self.tree).and_then(|l| l.box_node) else {
            return Vec::new();
        };
        let Some(path) = self.tree.layout.items[node]
            .materials
            .first()
            .and_then(Option::as_ref)
            .map(|m| m.path.clone())
        else {
            return Vec::new();
        };
        let Some(texture) = self.textures.load(&self.vfs, &path) else {
            return Vec::new();
        };
        list.cmds
            .iter()
            .filter_map(|c| match *c {
                DrawCmd::Image {
                    texture: t,
                    src,
                    dst,
                    tint,
                    ..
                } if t == texture && src.x == 0.0 && src.y == 0.0 => Some((dst, tint)),
                _ => None,
            })
            .collect()
    }
}
