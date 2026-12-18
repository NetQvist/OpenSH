//! The volumetric clouds in a frame (`documentation/rendering/clouds.md`): what a view's
//! cloud pass gets of the frame being prepared, and the shared maps read back for tests.

use super::*;

/// The volumetric clouds' maps as numbers ([`Renderer::read_cloud_maps`]).
#[derive(Debug, Clone, PartialEq)]
pub struct CloudMaps {
    /// The Beer shadow map's edge (texels) and the square it covers (m).
    pub shadow_size: u32,
    pub shadow_extent_m: f32,
    /// Per texel (row by row): the sun's share reaching a surface under the layer, and the
    /// light against its mean. Empty when no map is drawn (the light too low, flat clouds).
    pub shadow: Vec<[f32; 2]>,
    /// The panorama's size (bearing × height) and texels: rgb the clouds' light, a their
    /// transmittance.
    pub pano_size: (u32, u32),
    pub pano: Vec<[f32; 4]>,
    /// The main view's picture (half the 3D image) the same way; empty when not drawn.
    pub picture_size: (u32, u32),
    pub picture: Vec<[f32; 4]>,
}

impl Renderer {
    /// Prepares the view's volumetric clouds for the frame whose uniforms are `frame` (the
    /// data's sky block and cloud layer set, the camera's place against the water known):
    /// the cloud pass's work for the view, and the frame's block of the shared maps
    /// (`FrameUniforms::cloud_volume`). None outdoors without a sky or with the flat clouds.
    pub(super) fn prepare_clouds(
        &mut self,
        v: &prepare::FrameView<'_>,
        frame: &FrameUniforms,
    ) -> [[f32; 4]; 2] {
        let volumetric = !v.indoor
            && matches!(v.lighting.background, Background::Sky(_))
            && self.weather.settings.clouds == crate::weather::CloudQuality::Volumetric;
        let volume = self.weather.volume;
        self.clouds.prepare(
            &self.ctx.device,
            &self.ctx.queue,
            v.main,
            volumetric.then_some(crate::pass::clouds::CloudsInput {
                camera: v.camera,
                aspect: v.width as f32 / v.height as f32,
                origin: self.render_origin,
                size: (v.width, v.height),
                weather: &frame.weather,
                volume: &volume,
                layer: frame.weather.layer,
                data_sky: self.data_sky.uniforms(self.weather.sky_horizon, 1.0),
                under_water: self.camera_under_water,
            }),
        )
    }

    /// The volumetric clouds' shared maps and the main view's picture as numbers, read back
    /// from the GPU (tests and tools; slow). `None` before any frame with volumetric clouds.
    pub fn read_cloud_maps(&self) -> Result<Option<CloudMaps>, RenderError> {
        let t = self.clouds.debug_textures();
        let Some((picture, picture_size)) = t.picture else {
            return Ok(None);
        };
        let shadow = if t.shadow_on {
            self.read_half_texture(t.shadow.0, t.shadow.1, 2)?
                .chunks_exact(2)
                .map(|c| [c[0], c[1]])
                .collect()
        } else {
            Vec::new()
        };
        let rgba = |v: Vec<f32>| {
            v.chunks_exact(4)
                .map(|c| [c[0], c[1], c[2], c[3]])
                .collect()
        };
        Ok(Some(CloudMaps {
            shadow_size: t.shadow.1.0,
            shadow_extent_m: crate::pass::clouds::SHADOW_EXTENT_M as f32,
            shadow,
            pano_size: t.pano.1,
            pano: rgba(self.read_half_texture(t.pano.0, t.pano.1, 4)?),
            picture_size,
            picture: rgba(self.read_half_texture(picture, picture_size, 4)?),
        }))
    }

    /// The texels of a 16-bit float texture with `channels` channels, row by row.
    fn read_half_texture(
        &self,
        texture: &wgpu::Texture,
        (width, height): (u32, u32),
        channels: u32,
    ) -> Result<Vec<f32>, RenderError> {
        let row = width * channels * 2;
        let padded_row = row.next_multiple_of(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT);
        let device = &self.ctx.device;
        let buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("clouds readback"),
            size: u64::from(padded_row) * u64::from(height),
            usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("clouds readback"),
        });
        encoder.copy_texture_to_buffer(
            texture.as_image_copy(),
            wgpu::TexelCopyBufferInfo {
                buffer: &buffer,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(padded_row),
                    rows_per_image: Some(height),
                },
            },
            wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
        );
        self.ctx.queue.submit([encoder.finish()]);
        let (tx, rx) = std::sync::mpsc::channel();
        buffer.map_async(wgpu::MapMode::Read, .., move |r| {
            let _ = tx.send(r);
        });
        device
            .poll(wgpu::PollType::wait_indefinitely())
            .map_err(|e| RenderError::Readback(e.to_string()))?;
        rx.recv()
            .map_err(|e| RenderError::Readback(e.to_string()))?
            .map_err(|e| RenderError::Readback(e.to_string()))?;
        let mut out = Vec::with_capacity((width * height * channels) as usize);
        {
            let data = buffer
                .get_mapped_range(..)
                .map_err(|e| RenderError::Readback(e.to_string()))?;
            for line in data.chunks_exact(padded_row as usize) {
                out.extend(
                    line[..row as usize]
                        .chunks_exact(2)
                        .map(|b| half_to_f32(u16::from_le_bytes([b[0], b[1]]))),
                );
            }
        }
        buffer.unmap();
        Ok(out)
    }
}

/// An IEEE 754 half-precision value as `f32`.
fn half_to_f32(h: u16) -> f32 {
    let sign = if h & 0x8000 != 0 { -1.0 } else { 1.0 };
    let exp = i32::from((h >> 10) & 0x1f);
    let frac = f32::from(h & 0x3ff);
    sign * match exp {
        0 => frac * 2f32.powi(-24),
        31 => {
            if frac == 0.0 {
                f32::INFINITY
            } else {
                f32::NAN
            }
        }
        _ => (1.0 + frac / 1024.0) * 2f32.powi(exp - 15),
    }
}

#[cfg(test)]
mod tests {
    use super::half_to_f32;

    #[test]
    fn halves_decode() {
        assert_eq!(half_to_f32(0x3c00), 1.0);
        assert_eq!(half_to_f32(0xc000), -2.0);
        assert_eq!(half_to_f32(0x3800), 0.5);
        assert_eq!(half_to_f32(0x0001), 2f32.powi(-24));
        assert_eq!(half_to_f32(0x0000), 0.0);
    }
}
