//! The lesson panel and the "what is this" line, drawn into the HUD's draw list in the data's
//! tooltip font and colour (the layout's `Tool tip` group, `opensh_ui::tooltip::TipLook`). The
//! panel sits at the top centre, takes no input but its close mark, and never covers the
//! stations column.

use opensh_ui::Ui;
use opensh_ui::draw::{DrawCmd, TEXT_RIGHT, TEXT_WRAP, TextStyle, layout_text, wrap_lines};
use opensh_ui::format::{Arg, format};
use opensh_ui::tooltip::TipLook;
use opensh_ui::tree::Rect;

use super::Teacher;
use super::lessons::{COMPLETE, KEYS, NO_KEY, PROGRESS, TITLE, Title};

/// The panel's width in layout pixels (*ours*: about a third of the 1024-pixel canvas).
const WIDTH: f32 = 380.0;
/// The panel's inner margin, layout pixels (*ours*).
const PAD: f32 = 6.0;
/// The panel's top edge below the screen's, layout pixels (*ours*: clear of the station
/// title).
const TOP: f32 = 48.0;
/// The panel's background (*ours*: the controls list's dark blue, a little lighter).
const BACK: [u8; 4] = [8, 12, 18, 200];
/// The highlight frame's colour (*ours*: amber, apart from every HUD colour).
const MARK: [u8; 4] = [255, 200, 40, 255];
/// The highlight frame's thickness, layout pixels (*ours*).
const FRAME: f32 = 2.0;
/// The close mark drawn on the panel's title line.
const CLOSE_MARK: &str = "X";

/// What the panel says for the current step.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PanelText {
    /// "Lesson: <name>".
    pub title: String,
    /// "Step n of m" (`None` on the closing step).
    pub progress: Option<String>,
    /// The step's text.
    pub body: String,
    /// "Keys: ..." with the keys bound now (`None`: the step names no command).
    pub keys: Option<String>,
}

/// The panel's text for `t`: `line` gives a string id's text (the data's menu strings, then
/// OpenSH's own), `keys_of` the names of the keys bound now to a key-table command.
pub fn panel_text(
    t: &Teacher,
    line: &dyn Fn(u32) -> String,
    keys_of: &dyn Fn(&str) -> Vec<String>,
) -> PanelText {
    let name = match t.lesson().title {
        Title::Menu(id) | Title::Own(id) => line(id),
    };
    let step = t.step();
    let progress = (!t.complete()).then(|| {
        format(
            &line(PROGRESS),
            &[
                Arg::from((t.step_index() + 1) as i64),
                Arg::from(t.working_steps() as i64),
            ],
        )
    });
    let keys = (!step.keys.is_empty()).then(|| {
        let list: Vec<String> = step
            .keys
            .iter()
            .map(|c| {
                let k = keys_of(c);
                if k.is_empty() {
                    line(NO_KEY)
                } else {
                    k.join(" / ")
                }
            })
            .collect();
        format(&line(KEYS), &[Arg::from(&list.join(", "))])
    });
    PanelText {
        title: format(&line(TITLE), &[Arg::from(&name)]),
        progress,
        body: line(if t.complete() { COMPLETE } else { step.text }),
        keys,
    }
}

/// Where the panel landed on screen: its rectangle and its close mark's.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PanelPlace {
    /// The whole panel.
    pub rect: Rect,
    /// The close mark (a click there closes the lesson).
    pub close: Rect,
}

/// The data's tooltip font and text colour (font 1 and white without the `Tool tip` group).
fn tip_style(ui: &Ui) -> (u32, [u8; 4]) {
    TipLook::read(&ui.tree).map_or((1, [255; 4]), |l| (l.font, l.text_color))
}

/// Draws the panel for `text` on a `screen` (w, h) whose HUD pages are drawn at `scale`
/// (canvas → screen); `None` when the font cannot be loaded.
pub fn draw_panel(
    ui: &mut Ui,
    text: &PanelText,
    screen: (f32, f32),
    scale: f32,
    out: &mut Vec<DrawCmd>,
) -> Option<PanelPlace> {
    let (font_id, colour) = tip_style(ui);
    let font = ui
        .fonts
        .load(&ui.vfs, &ui.tree.layout, &mut ui.textures, font_id)
        .cloned()?;
    let scale = scale.max(0.1);
    let width = WIDTH.min(screen.0 / scale);
    let inner = width - 2.0 * PAD;
    let lh = font.line_height.max(1.0);
    let blocks: Vec<&str> = [
        text.progress.as_deref(),
        Some(text.body.as_str()),
        text.keys.as_deref(),
    ]
    .into_iter()
    .flatten()
    .collect();
    let rows: Vec<usize> = blocks
        .iter()
        .map(|b| wrap_lines(&font, b, inner, true).len().max(1))
        .collect();
    let lines = 1 + rows.iter().sum::<usize>();
    let w = width * scale;
    let h = (2.0 * PAD + lines as f32 * lh) * scale;
    let rect = Rect::new(((screen.0 - w) * 0.5).max(0.0), TOP * scale, w, h);
    out.push(DrawCmd::Fill {
        dst: rect,
        color: BACK,
    });
    let (x, mut y) = (rect.x + PAD * scale, rect.y + PAD * scale);
    let line_h = lh * scale;
    let close = Rect::new(rect.right() - (PAD + lh) * scale, y, line_h, line_h);
    let style = |flags| TextStyle::new(flags, scale, colour);
    let title_w = (inner - lh) * scale;
    layout_text(
        &font,
        &text.title,
        Rect::new(x, y, title_w, line_h),
        &style(0),
        out,
    );
    layout_text(&font, CLOSE_MARK, close, &style(TEXT_RIGHT), out);
    y += line_h;
    for (b, n) in blocks.iter().zip(&rows) {
        let bh = *n as f32 * line_h;
        layout_text(
            &font,
            b,
            Rect::new(x, y, inner * scale, bh),
            &style(TEXT_WRAP),
            out,
        );
        y += bh;
    }
    Some(PanelPlace { rect, close })
}

/// Draws a frame round `rect` (screen pixels), the step's highlight.
pub fn draw_frame(rect: Rect, scale: f32, out: &mut Vec<DrawCmd>) {
    let t = (FRAME * scale).max(1.0);
    let (x, y, w, h) = (rect.x - t, rect.y - t, rect.w + 2.0 * t, rect.h + 2.0 * t);
    for dst in [
        Rect::new(x, y, w, t),
        Rect::new(x, y + h - t, w, t),
        Rect::new(x, y, t, h),
        Rect::new(x + w - t, y, t, h),
    ] {
        out.push(DrawCmd::Fill { dst, color: MARK });
    }
}

/// Draws the "what is this" line as a second tooltip right under the data's: the data's
/// tooltip shows for the pointer at `at` (where it appeared) with opacity `alpha`; this box
/// is the same `Tool tip` group one box height lower.
pub fn draw_note(
    ui: &mut Ui,
    note: &str,
    at: (f32, f32),
    scale: f32,
    screen: (f32, f32),
    alpha: f32,
    out: &mut Vec<DrawCmd>,
) {
    let Some(look) = TipLook::read(&ui.tree) else {
        return;
    };
    let below = (at.0, at.1 + look.box_height.max(look.text_height) * scale);
    ui.cursor_tooltip(note, below, scale, screen, alpha, out);
}
