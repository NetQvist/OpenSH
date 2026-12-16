use super::*;

impl Ui2dPass {
    /// Uploads a texture with its mip chain (level 0 first; RGBA8 sRGB, straight alpha;
    /// each level half the previous, rounded down, at least 1).
    pub fn add_texture(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        levels: &[MipLevel],
    ) -> Result<UiTextureHandle, RenderError> {
        let bad = |l: &MipLevel| SceneError::TextureSize {
            label: "ui texture".into(),
            width: l.width,
            height: l.height,
            len: l.pixels.len(),
        };
        let Some(first) = levels.first() else {
            return Err(SceneError::TextureSize {
                label: "ui texture (no levels)".into(),
                width: 0,
                height: 0,
                len: 0,
            }
            .into());
        };
        let (w, h) = (first.width, first.height);
        if w == 0 || h == 0 || w > MAX_TEXTURE_SIZE || h > MAX_TEXTURE_SIZE {
            return Err(bad(first).into());
        }
        for (i, l) in levels.iter().enumerate() {
            let expect = ((w >> i).max(1), (h >> i).max(1));
            if (l.width, l.height) != expect
                || l.pixels.len() != l.width as usize * l.height as usize * 4
            {
                return Err(bad(l).into());
            }
        }
        let texture = make_texture(
            device,
            "ui2d texture",
            (w, h),
            wgpu::TextureFormat::Rgba8UnormSrgb,
            levels.len() as u32,
            wgpu::TextureUsages::TEXTURE_BINDING
                | wgpu::TextureUsages::COPY_DST
                | wgpu::TextureUsages::COPY_SRC,
        );
        for (i, l) in levels.iter().enumerate() {
            queue.write_texture(
                wgpu::TexelCopyTextureInfo {
                    texture: &texture,
                    mip_level: i as u32,
                    origin: wgpu::Origin3d::ZERO,
                    aspect: wgpu::TextureAspect::All,
                },
                &l.pixels,
                wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(l.width * 4),
                    rows_per_image: Some(l.height),
                },
                wgpu::Extent3d {
                    width: l.width,
                    height: l.height,
                    depth_or_array_layers: 1,
                },
            );
        }
        let group = texture_group(
            device,
            &self.texture_layout,
            "ui2d texture",
            &texture.create_view(&Default::default()),
            &self.no_field,
        );
        Ok(self.textures.insert(UiTexture {
            group,
            uploaded: Some(texture),
            text: false,
            field: None,
        }))
    }

    /// Writes new pixels into an uploaded single-level texture of the same size (no new
    /// texture or bind group) and redraws the layer on the next recording ([`Self::touch`]).
    /// `false` (nothing written) for a stale handle, a rendered view, a mip chain or another
    /// size: upload a new texture then.
    pub fn write_texture(
        &mut self,
        queue: &wgpu::Queue,
        handle: UiTextureHandle,
        size: (u32, u32),
        pixels: &[u8],
    ) -> bool {
        self.write_texture_rows(queue, handle, size, pixels, 0..size.1)
    }

    /// [`Self::write_texture`] of the rows `rows` only: `pixels` is the whole image, the
    /// rows outside the range are left as they are on the GPU (an empty range writes
    /// nothing and returns `true` for a matching texture).
    pub fn write_texture_rows(
        &mut self,
        queue: &wgpu::Queue,
        handle: UiTextureHandle,
        (width, height): (u32, u32),
        pixels: &[u8],
        rows: std::ops::Range<u32>,
    ) -> bool {
        let Some(texture) = self
            .textures
            .get(handle)
            .and_then(|t| t.uploaded.as_ref())
            .filter(|t| t.mip_level_count() == 1)
        else {
            return false;
        };
        let size = texture.size();
        if (size.width, size.height) != (width, height)
            || pixels.len() != width as usize * height as usize * 4
        {
            return false;
        }
        let rows = rows.start.min(height)..rows.end.min(height);
        if rows.is_empty() {
            return true;
        }
        let row_bytes = width as usize * 4;
        queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture,
                mip_level: 0,
                origin: wgpu::Origin3d {
                    x: 0,
                    y: rows.start,
                    z: 0,
                },
                aspect: wgpu::TextureAspect::All,
            },
            &pixels[rows.start as usize * row_bytes..rows.end as usize * row_bytes],
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(width * 4),
                rows_per_image: Some(rows.end - rows.start),
            },
            wgpu::Extent3d {
                width,
                height: rows.end - rows.start,
                depth_or_array_layers: 1,
            },
        );
        self.touch();
        true
    }

    /// Registers a texture the renderer draws into itself (the secondary view's picture:
    /// RGBA8 sRGB, one level) so interface commands can show it.
    pub fn add_view(&mut self, device: &wgpu::Device, view: &wgpu::TextureView) -> UiTextureHandle {
        let group = texture_group(
            device,
            &self.texture_layout,
            "ui2d rendered texture",
            view,
            &self.no_field,
        );
        self.textures.insert(UiTexture {
            group,
            uploaded: None,
            text: false,
            field: None,
        })
    }

    /// Gives an uploaded single-level texture its full mip chain, made on the GPU from level
    /// 0 (`ui2d_mips`): a new texture with the chain replaces it under the same handle.
    /// `false` (nothing done) for a stale handle, a rendered view or a texture with mips.
    pub fn add_mips(
        &mut self,
        device: &wgpu::Device,
        queue: &crate::frame_queue::FrameQueue,
        handle: UiTextureHandle,
    ) -> bool {
        let Some(t) = self.textures.get_mut(handle) else {
            return false;
        };
        let Some(old) = t.uploaded.as_ref().filter(|t| t.mip_level_count() == 1) else {
            return false;
        };
        let size = old.size();
        let levels = 32 - size.width.max(size.height).leading_zeros();
        if levels <= 1 {
            return false;
        }
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("ui2d texture"),
            size,
            mip_level_count: levels,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8UnormSrgb,
            usage: wgpu::TextureUsages::TEXTURE_BINDING
                | wgpu::TextureUsages::COPY_DST
                | wgpu::TextureUsages::RENDER_ATTACHMENT,
            view_formats: &[super::super::ui2d_mips::RAW_FORMAT],
            texture_binding_view_dimension: None,
        });
        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("ui2d mips"),
        });
        encoder.copy_texture_to_texture(old.as_image_copy(), texture.as_image_copy(), size);
        self.mips.record(device, &mut encoder, &texture);
        queue.submit([encoder.finish()]);
        t.group = texture_group(
            device,
            &self.texture_layout,
            "ui2d texture",
            &texture.create_view(&Default::default()),
            t.field.as_ref().unwrap_or(&self.no_field),
        );
        t.uploaded = Some(texture);
        // Draws of it bind the new group.
        self.touch();
        true
    }
}
