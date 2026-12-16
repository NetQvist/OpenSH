use super::*;

/// OpenSH's crew screen as an image for under the HUD: right of the stations column,
/// between the title and the bottom strip (`notes/observed/ui/hud.md`: column 0.04 of the
/// 4:3 width, strip from 0.83 of the height); its buttons in screen pixels.
pub fn crew_image(
    player: &opensh_sim::snapshot::PlayerView,
    integrity: f64,
    screen: &crate::crew_ui::CrewScreen,
    messages: &opensh_gamesound::messages::Messages,
    width: u32,
    height: u32,
) -> (RgbaImage, Vec<crate::crew_ui::CrewButton>) {
    use opensh_render::overlay::OverlayCanvas;
    let left = ((f64::from(height) * 4.0 / 3.0 * 0.04).ceil() as u32 + 8).min(width / 4);
    let inner = width - left;
    let mut c = OverlayCanvas::new(inner, height);
    let scale = if height >= 700 && inner >= 1100 { 2 } else { 1 };
    let page = crate::crew_ui::CrewPage {
        player,
        integrity,
        screen,
        messages,
    };
    let mut buttons = crate::crew_ui::draw(
        &mut c,
        &page,
        scale,
        (f64::from(height) * 0.04) as i32,
        (f64::from(height) * 0.83) as i32,
    );
    let src = c.image();
    let mut pixels = vec![0u8; (width * height * 4) as usize];
    let row = (inner * 4) as usize;
    for y in 0..height as usize {
        let d = (y * width as usize + left as usize) * 4;
        pixels[d..d + row].copy_from_slice(&src.pixels[y * row..(y + 1) * row]);
    }
    for b in &mut buttons {
        b.x += left as i32;
    }
    (
        RgbaImage {
            width,
            height,
            pixels,
        },
        buttons,
    )
}

/// A square texture: transparent inside the inscribed circle, black outside (with a
/// one-pixel soft edge), to round off an optic's opening.
pub(super) fn circle_mask(size: u32) -> MipLevel {
    let c = size as f32 / 2.0;
    let mut pixels = Vec::with_capacity((size * size * 4) as usize);
    for y in 0..size {
        for x in 0..size {
            let dx = x as f32 + 0.5 - c;
            let dy = y as f32 + 0.5 - c;
            let d = (dx * dx + dy * dy).sqrt();
            let a = ((d - (c - 1.0)).clamp(0.0, 1.0) * 255.0) as u8;
            pixels.extend_from_slice(&[0, 0, 0, a]);
        }
    }
    MipLevel {
        width: size,
        height: size,
        pixels,
    }
}
