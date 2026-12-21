use super::*;

/// The window drawn from the layout for a `width`×`height` screen: its draw list (border
/// and close button, without the picture), the picture's rectangle and the close
/// button's. `None` when the layout has no such page.
#[derive(Debug, Clone)]
pub struct WindowLayout {
    /// Border and close button.
    pub list: DrawList,
    /// Where the picture goes (the frame's rectangle, [`BORDER`]; the group's without one).
    pub picture: Rect,
    /// The close button.
    pub close: Option<Rect>,
}

/// The layout nodes of the window ([`PAGE`], [`GROUP`] and its items), found by name.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WindowNodes {
    pub(super) page: NodeIndex,
    pub(super) hud: Option<NodeIndex>,
    pub(super) group: NodeIndex,
    pub(super) close: Option<NodeIndex>,
    pub(super) border: Option<NodeIndex>,
}

impl WindowNodes {
    /// The window's nodes in `ui`'s layout (`None` without the page or its group).
    pub fn find(ui: &Ui) -> Option<WindowNodes> {
        let page = ui.tree.find_page(PAGE)?;
        let group = opensh_ui::hud::find::node(&ui.tree, page, GROUP)?;
        Some(WindowNodes {
            page,
            hud: ui.tree.find_page(HUD_PAGE),
            group,
            close: opensh_ui::hud::find::node(&ui.tree, group, CLOSE),
            border: opensh_ui::hud::find::node(&ui.tree, group, BORDER),
        })
    }

    /// Draws the window for `viewport` (the HUD's: its HUD scale sizes the window as the
    /// rest of the HUD, `GameHud::viewport`).
    pub fn draw(self, ui: &mut Ui, viewport: Viewport) -> Option<WindowLayout> {
        let WindowNodes {
            page,
            hud,
            group,
            close,
            border,
        } = self;
        // The window is a piece of the HUD: its page is authored on the HUD's canvas (the
        // layout's one canvas; kept should the HUD page be put on another one). On a
        // 768-high canvas OAE's frame and button would run off the top (y-up tops 883 and
        // 872).
        if let Some(hud) = hud {
            let canvas = ui.tree.canvas(hud);
            ui.tree.set_canvas(page, canvas);
        }
        let list = ui.draw(&[page], viewport, &UiState::default(), &Default::default());
        let rect_of = |n| {
            list.placed
                .iter()
                .rev()
                .find(|p| p.node == n)
                .map(|p| p.rect)
        };
        let group_rect = rect_of(group)?;
        let picture = border
            .and_then(|b| frame_rect(ui, b, rect_of(b)?, group_rect, group))
            .unwrap_or(group_rect);
        let close = close.and_then(rect_of);
        Some(WindowLayout {
            list,
            picture,
            close,
        })
    }
}

impl WindowLayout {
    /// The focused window: the picture over the whole `width`×`height` screen, no frame
    /// and no button.
    pub fn full_screen(width: u32, height: u32) -> WindowLayout {
        WindowLayout {
            list: DrawList::default(),
            picture: Rect {
                x: 0.0,
                y: 0.0,
                w: width as f32,
                h: height as f32,
            },
            close: None,
        }
    }

    /// Draws the layout's event camera page for `viewport` (finding its nodes by name;
    /// [`EventCam::window`] finds them once per torpedo).
    pub fn draw(ui: &mut Ui, viewport: Viewport) -> Option<WindowLayout> {
        WindowNodes::find(ui)?.draw(ui, viewport)
    }

    /// The picture's size in whole pixels (at least 1×1).
    pub fn picture_size(&self) -> (u32, u32) {
        (
            self.picture.w.round().max(1.0) as u32,
            self.picture.h.round().max(1.0) as u32,
        )
    }
}

/// Where the frame art of the `Border` item (`node`, placed at `placed`) is drawn: the
/// picture fills it and the frame's opaque edge covers the picture's rim. Stock stretches
/// its 240×180-texel crop over the item (= the group, 228×150); the mods draw a larger
/// frame 1:1 (`No stretch`) from the crop origin: OAE's crop is 340×255 texels in a
/// 363×258 item (the rest of the item is transparent), GWX's 356×265 fills its item.
/// The crop may reach past the frame's art (GWX's by 2 texels at the right and 1 at the
/// foot): the picture ends with the art ([`opensh_ui::assets::TextureStore::art_bounds`]), or it would show beside the frame.
/// The frame's transparent opening lies 8–9 texels inside the crop on every side in all
/// three sets (read from the texture's alpha). `None` without a usable item.
pub(super) fn frame_rect(
    ui: &mut Ui,
    node: opensh_ui::tree::NodeIndex,
    placed: Rect,
    group_placed: Rect,
    group: opensh_ui::tree::NodeIndex,
) -> Option<Rect> {
    let item = &ui.tree.layout.items[node];
    if placed.w <= 0.0 || placed.h <= 0.0 {
        return None;
    }
    if opensh_ui::widgets::Display::of(item) != opensh_ui::widgets::Display::NoStretch {
        return Some(placed);
    }
    let mat = item.materials.first()?.as_ref()?;
    let crop = mat.crop.unwrap_or([0.0, 0.0, 1.0, 1.0]);
    let path = mat.path.clone();
    let texture = ui.textures.load(&ui.vfs, &path)?;
    let (tw, th) = ui
        .textures
        .get(texture)
        .map(|t| (t.width() as f32, t.height() as f32))?;
    let art = ui.textures.art_bounds(&ui.vfs, &path, crop);
    // Canvas pixels to screen pixels for this page.
    let canvas_w = ui.tree.nodes[group].rect?.w;
    let s = if canvas_w > 0.0 {
        group_placed.w / canvas_w
    } else {
        1.0
    };
    let w = placed.w.min(crop[2] * tw * s);
    let h = placed.h.min(crop[3] * th * s);
    let Some(art) = art else {
        return Some(Rect::new(placed.x, placed.y, w, h));
    };
    let (x0, y0) = (art.x * s, art.y * s);
    let (x1, y1) = (w.min((art.x + art.w) * s), h.min((art.y + art.h) * s));
    Some(Rect::new(placed.x + x0, placed.y + y0, x1 - x0, y1 - y0))
}

/// The layout's own launched-torpedo icons (the optics pages' `Launched torp` group) are
/// among the drawn items of `list`: the event camera's icons then stay off. On stock the
/// group's first icon is where the original showed the icon (canvas 52,7; observed x
/// 60–175, y 10–20), and the mods move it (OAE to canvas 285,18), so drawing both shows
/// two icons per torpedo.
pub fn layout_shows_icons(ui: &Ui, list: &DrawList) -> bool {
    list.placed.iter().any(|p| {
        ui.tree
            .layout
            .items
            .get(p.node)
            .and_then(|i| i.name.as_deref())
            .is_some_and(|n| n.trim().eq_ignore_ascii_case(LAYOUT_ICONS))
    })
}

/// The optics pages' group of launched-torpedo icons (`Torp1`..`Torp6`).
pub const LAYOUT_ICONS: &str = "Launched torp";

/// Torpedo icons at the top left of a screen `height` lines high, one per entry of
/// `steam` (true: a steam torpedo's row, false: an electric one's), sized and spaced by the
/// HUD scale `ui_scale` (1: the data's look) as the rest of the HUD.
pub fn icons(ui: &mut Ui, steam: &[bool], height: u32, ui_scale: f32) -> Vec<DrawCmd> {
    if steam.is_empty() {
        return Vec::new();
    }
    let Some(texture) = ui.textures.load(&ui.vfs, ICON) else {
        return Vec::new();
    };
    let Some((tw, th)) = ui
        .textures
        .get(texture)
        .map(|t| (t.width() as f32, t.height() as f32))
    else {
        return Vec::new();
    };
    let s = height as f32 / 768.0 * ui_scale.max(0.1);
    let icon_row = icon_row(&ui.tree.layout);
    let row_h = (icon_row * th).round();
    steam
        .iter()
        .enumerate()
        .map(|(i, &steam)| {
            let row = if steam { ICON_ROWS.0 } else { ICON_ROWS.1 };
            DrawCmd::Image {
                texture,
                src: Rect::new(0.0, (icon_row * th * row as f32).round(), tw, row_h),
                dst: Rect::new(
                    ICON_AT.0 * s,
                    (ICON_AT.1 + ICON_STEP * i as f32) * s,
                    tw * s,
                    row_h * s,
                ),
                tint: [255; 4],
                clip: None,
            }
        })
        .collect()
}
