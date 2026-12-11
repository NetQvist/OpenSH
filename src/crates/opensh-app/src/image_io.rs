//! Writing rendered images.

use std::path::Path;

use anyhow::{Context, Result, bail};
use opensh_render::RgbaImage;

/// Writes an image as PNG or JPEG (by extension), creating the folder.
pub fn save_image(path: &Path, img: &RgbaImage) -> Result<()> {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    if let Some(dir) = path.parent().filter(|d| !d.as_os_str().is_empty()) {
        std::fs::create_dir_all(dir).with_context(|| format!("creating {}", dir.display()))?;
    }
    match ext.as_str() {
        "png" => image::save_buffer_with_format(
            path,
            &img.pixels,
            img.width,
            img.height,
            image::ExtendedColorType::Rgba8,
            image::ImageFormat::Png,
        ),
        "jpg" | "jpeg" => {
            let rgb: Vec<u8> = img
                .pixels
                .chunks_exact(4)
                .flat_map(|p| [p[0], p[1], p[2]])
                .collect();
            image::save_buffer_with_format(
                path,
                &rgb,
                img.width,
                img.height,
                image::ExtendedColorType::Rgb8,
                image::ImageFormat::Jpeg,
            )
        }
        other => bail!("unsupported image extension {other:?} (use .png or .jpg)"),
    }
    .with_context(|| format!("writing {}", path.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tiny() -> RgbaImage {
        RgbaImage {
            width: 2,
            height: 2,
            pixels: vec![255; 16],
        }
    }

    #[test]
    fn writes_png_and_jpg_and_rejects_other() {
        let dir = std::env::temp_dir().join("opensh-app-image-io-test");
        let png = dir.join("sub").join("a.png");
        save_image(&png, &tiny()).unwrap();
        assert!(std::fs::metadata(&png).unwrap().len() > 0);
        let jpg = dir.join("a.JPG");
        save_image(&jpg, &tiny()).unwrap();
        assert!(std::fs::metadata(&jpg).unwrap().len() > 0);
        assert!(save_image(&dir.join("a.bmp"), &tiny()).is_err());
        std::fs::remove_dir_all(&dir).ok();
    }
}
