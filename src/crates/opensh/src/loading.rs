//! The loading screen between the menus and a mission (`documentation/game.md`, "Front
//! end"): the mission's loading picture with the progress bar filling, drawn with the 2D
//! interface.
//!
//! The layout file has no loading page. The picture comes from the mission folder's
//! `Media.cfg` (`[Loading] Map=<file>` in `data/Menu/Loading/`, `notes/formats/cfg.md`).
//! The stock pictures are 1024×1024 textures whose top 1024×768 is the 4:3 screen, the
//! empty bar frame included (texels x 57–615, y 688–705; black inside x 59–613, y
//! 690–703), matching the observed loading screens (`notes/observed/loading-screens.md`:
//! a thin outlined bar at the lower left, dark red fill growing from the left, no text).
//! OpenSH fills the inside of that frame; the picture is placed like a stock screen page
//! (ADR 0008: uniform scale, centred, sides extended).

use opensh_formats::ini::{Comments, Ini};
use opensh_formats::tga;
use opensh_ui::Ui;
use opensh_ui::assets::{Texture, TextureId};
use opensh_ui::draw::{DrawCmd, DrawList};
use opensh_ui::tree::Rect;
use opensh_vfs::Vfs;

/// Folder of the loading pictures.
pub const LOADING_DIR: &str = "data/Menu/Loading";
/// The picture when a mission names none (the single missions' own choice in every data
/// set).
pub const DEFAULT_PICTURE: &str = "SingleMissions.tga";

/// The stock canvas the picture fills (4:3).
const CANVAS: (f32, f32) = (1024.0, 768.0);
/// The inside of the picture's bar frame on the 1024×768 canvas (data; module docs).
const BAR: (f32, f32, f32, f32) = (59.0, 690.0, 555.0, 14.0);
/// Fill colour (ours: the observed dark red, by eye).
const FILL: [u8; 4] = [122, 18, 14, 255];

/// The loading picture of a mission file (virtual path of the `.mis`): the `Map` of the
/// `Media.cfg` next to it, else [`DEFAULT_PICTURE`]; `None` when that file is missing too.
pub fn picture_for(vfs: &Vfs, mission: Option<&str>) -> Option<String> {
    let named = mission
        .and_then(|m| m.rsplit_once('/'))
        .and_then(|(dir, _)| vfs.read(&format!("{dir}/Media.cfg")).ok())
        .and_then(|bytes| {
            Ini::parse(&bytes, Comments::Inline)
                .get("Loading", "Map")
                .map(|m| m.trim().to_string())
        })
        .filter(|m| !m.is_empty());
    [named.as_deref(), Some(DEFAULT_PICTURE)]
        .into_iter()
        .flatten()
        .map(|m| format!("{LOADING_DIR}/{m}"))
        .find(|p| vfs.exists(p))
}

/// Loads a loading picture as an opaque texture: the 16-bit pictures carry a one-bit
/// alpha channel that is clear everywhere (stock `SingleMissions.tga`, `museum.tga`), so
/// alpha is ignored (ours). `None` (logged) when it does not load.
pub fn load_picture(ui: &mut Ui, path: &str) -> Option<TextureId> {
    let image = ui
        .vfs
        .read(path)
        .map_err(|e| e.to_string())
        .and_then(|b| tga::decode(&b).map_err(|e| e.to_string()));
    match image {
        Ok(mut img) => {
            for px in img.rgba.chunks_exact_mut(4) {
                px[3] = 255;
            }
            let texture = Texture::from_rgba(path, img.width, img.height, img.rgba);
            Some(ui.textures.insert(texture))
        }
        Err(e) => {
            tracing::warn!(path, error = %e, "loading picture not loaded");
            None
        }
    }
}

/// The screen rectangle of the 4:3 picture on a `w`×`h` screen.
pub fn picture_rect(w: f32, h: f32) -> Rect {
    let s = (h / CANVAS.1).min(w / CANVAS.0);
    let (pw, ph) = (CANVAS.0 * s, CANVAS.1 * s);
    Rect::new((w - pw) * 0.5, (h - ph) * 0.5, pw, ph)
}

/// The loading screen: `picture` (a texture from [`load_picture`]; black without one) and
/// the bar at `progress` (0..1), for a `w`×`h` screen.
pub fn draw(ui: &Ui, picture: Option<TextureId>, progress: f32, (w, h): (u32, u32)) -> DrawList {
    let (w, h) = (w as f32, h as f32);
    let page = picture_rect(w, h);
    let mut list = DrawList::default();
    list.cmds.push(DrawCmd::Fill {
        dst: Rect::new(0.0, 0.0, w, h),
        color: [0, 0, 0, 255],
    });
    if let Some(id) = picture
        && let Some(t) = ui.textures.get(id)
    {
        // The screen is the top 4:3 part of the texture.
        let (tw, th) = (t.width() as f32, t.height() as f32);
        list.cmds.push(DrawCmd::Image {
            texture: id,
            src: Rect::new(0.0, 0.0, tw, th.min(tw * CANVAS.1 / CANVAS.0)),
            dst: page,
            tint: [255; 4],
            clip: None,
        });
        list.cmds.push(DrawCmd::ExtendEdges { content: page });
    }
    let s = page.w / CANVAS.0;
    let p = progress.clamp(0.0, 1.0);
    if p > 0.0 {
        list.cmds.push(DrawCmd::Fill {
            dst: Rect::new(
                page.x + BAR.0 * s,
                page.y + BAR.1 * s,
                BAR.2 * s * p,
                BAR.3 * s,
            ),
            color: FILL,
        });
    }
    list
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn picture_fits_four_by_three() {
        let r = picture_rect(1920.0, 1080.0);
        assert_eq!((r.w, r.h), (1440.0, 1080.0));
        assert_eq!(r.x, 240.0);
        let r = picture_rect(1024.0, 1024.0);
        assert_eq!((r.w, r.h, r.y), (1024.0, 768.0, 128.0));
    }
}
