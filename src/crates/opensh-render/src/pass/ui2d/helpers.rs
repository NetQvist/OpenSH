use super::*;

pub(super) fn texture_entry(
    binding: u32,
    visibility: wgpu::ShaderStages,
) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility,
        ty: wgpu::BindingType::Texture {
            sample_type: wgpu::TextureSampleType::Float { filterable: false },
            view_dimension: wgpu::TextureViewDimension::D2,
            multisampled: false,
        },
        count: None,
    }
}

pub(super) fn make_texture(
    device: &wgpu::Device,
    label: &str,
    (width, height): (u32, u32),
    format: wgpu::TextureFormat,
    levels: u32,
    usage: wgpu::TextureUsages,
) -> wgpu::Texture {
    device.create_texture(&wgpu::TextureDescriptor {
        label: Some(label),
        size: wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
        mip_level_count: levels,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage,
        view_formats: &[],
        texture_binding_view_dimension: None,
    })
}

/// A texture's shape field as bound with it (`ui2d.wgsl`, group 1 bindings 1 and 2): the
/// field atlas and its table (`FieldTable`: count, scale, range; per rectangle its source
/// window, its field's atlas position and its layers block's, -1 for none); a 1×1 empty
/// atlas with no rectangles for textures without one.
#[derive(Debug, Clone)]
pub(super) struct FieldBinding {
    view: wgpu::TextureView,
    params: wgpu::Buffer,
}

impl FieldBinding {
    pub(super) fn new(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        size: (u32, u32),
        pixels: &[u8],
        table: &[[f32; 4]],
    ) -> FieldBinding {
        let texture = make_texture(
            device,
            "ui2d field",
            size,
            wgpu::TextureFormat::Rgba8Unorm,
            1,
            wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        );
        queue.write_texture(
            texture.as_image_copy(),
            pixels,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(size.0 * 4),
                rows_per_image: Some(size.1),
            },
            texture.size(),
        );
        let buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("ui2d field table"),
            size: FIELD_TABLE_BYTES,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let mut all = vec![[0.0f32; 4]; FIELD_TABLE_BYTES as usize / 16];
        for (slot, row) in all.iter_mut().zip(table) {
            *slot = *row;
        }
        queue.write_buffer(&buffer, 0, bytemuck::cast_slice(&all));
        FieldBinding {
            view: texture.create_view(&Default::default()),
            params: buffer,
        }
    }
}

/// Bytes of a field table: a header and two rows per rectangle (`ui2d.wgsl`, `FieldTable`).
const FIELD_TABLE_BYTES: u64 = 16 * (1 + 2 * MAX_UI_FIELD_RECTS as u64);

/// The bind group of an interface texture and its shape field.
pub(super) fn texture_group(
    device: &wgpu::Device,
    layout: &wgpu::BindGroupLayout,
    label: &str,
    view: &wgpu::TextureView,
    field: &FieldBinding,
) -> wgpu::BindGroup {
    device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some(label),
        layout,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::TextureView(view),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: wgpu::BindingResource::TextureView(&field.view),
            },
            wgpu::BindGroupEntry {
                binding: 2,
                resource: field.params.as_entire_binding(),
            },
        ],
    })
}
