use super::*;

/// Most foam frames kept (the data names twelve).
pub(crate) const MAX_FOAM_FRAMES: usize = 16;

/// The procedural foam pattern as one frame.
pub(super) fn procedural_foam() -> TextureData {
    TextureData {
        label: "wake foam (procedural)".into(),
        width: FOAM_SIZE,
        height: FOAM_SIZE,
        pixels: foam_pattern(),
        color_space: ColorSpace::Linear,
    }
}

/// Uploads the wake foam frames (one size, checked by the caller) as the layers of an array
/// with their mip chains (`Rgba8Unorm`, or `…Srgb` for sRGB data).
pub(super) fn upload_foam(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    frames: &[TextureData],
) -> wgpu::TextureView {
    let t = &frames[0];
    let format = match t.color_space {
        ColorSpace::Srgb => wgpu::TextureFormat::Rgba8UnormSrgb,
        ColorSpace::Linear => wgpu::TextureFormat::Rgba8Unorm,
    };
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some(&t.label),
        size: wgpu::Extent3d {
            width: t.width,
            height: t.height,
            depth_or_array_layers: frames.len() as u32,
        },
        mip_level_count: mipmap::mip_count(t.width, t.height),
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
        texture_binding_view_dimension: None,
    });
    for (layer, t) in frames.iter().enumerate() {
        let mips = mipmap::generate(t.width, t.height, &t.pixels, t.color_space);
        let levels = std::iter::once((t.width, t.height, t.pixels.as_slice())).chain(
            mips.iter()
                .map(|m| (m.width, m.height, m.pixels.as_slice())),
        );
        for (level, (w, h, data)) in levels.enumerate() {
            queue.write_texture(
                wgpu::TexelCopyTextureInfo {
                    texture: &texture,
                    mip_level: level as u32,
                    origin: wgpu::Origin3d {
                        x: 0,
                        y: 0,
                        z: layer as u32,
                    },
                    aspect: wgpu::TextureAspect::All,
                },
                data,
                wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(w * 4),
                    rows_per_image: Some(h),
                },
                wgpu::Extent3d {
                    width: w,
                    height: h,
                    depth_or_array_layers: 1,
                },
            );
        }
    }
    texture.create_view(&wgpu::TextureViewDescriptor {
        dimension: Some(wgpu::TextureViewDimension::D2Array),
        ..Default::default()
    })
}
