use super::*;

impl Ui2dPass {
    /// Prepares `frame` for drawing (or with `None` stops compositing), with the top
    /// commands ([`Self::set_top`]) after its own. Returns `true` when the layer texture
    /// was recreated (bind groups reading it must be rebuilt).
    pub fn set(
        &mut self,
        device: &wgpu::Device,
        queue: &crate::frame_queue::FrameQueue,
        frame: Option<&UiFrame<'_>>,
    ) -> Result<bool, RenderError> {
        match frame {
            Some(f) => match &mut self.base {
                Some((w, h, commands)) => {
                    (*w, *h) = (f.width, f.height);
                    commands.clear();
                    commands.extend_from_slice(f.commands);
                }
                None => self.base = Some((f.width, f.height, f.commands.to_vec())),
            },
            None => self.base = None,
        }
        self.prepare(device, queue)
    }

    /// Sets the commands drawn over every following frame's own (a `width`×`height`
    /// layer of them alone while no frame is set); empty removes them.
    pub fn set_top(
        &mut self,
        device: &wgpu::Device,
        queue: &crate::frame_queue::FrameQueue,
        (width, height): (u32, u32),
        top: &[UiCommand],
    ) -> Result<bool, RenderError> {
        self.top.clear();
        self.top.extend_from_slice(top);
        self.top_size = (width, height);
        self.prepare(device, queue)
    }

    /// The base frame with the top commands after it.
    fn prepare(
        &mut self,
        device: &wgpu::Device,
        queue: &crate::frame_queue::FrameQueue,
    ) -> Result<bool, RenderError> {
        let base = self.base.take();
        let result = match &base {
            Some((w, h, commands)) if self.top.is_empty() => self.set_frame(
                device,
                queue,
                Some(&UiFrame {
                    width: *w,
                    height: *h,
                    commands,
                }),
            ),
            Some((w, h, commands)) => {
                let merged: Vec<UiCommand> = commands.iter().chain(&self.top).copied().collect();
                self.set_frame(
                    device,
                    queue,
                    Some(&UiFrame {
                        width: *w,
                        height: *h,
                        commands: &merged,
                    }),
                )
            }
            None if !self.top.is_empty() => {
                let top = std::mem::take(&mut self.top);
                let r = self.set_frame(
                    device,
                    queue,
                    Some(&UiFrame {
                        width: self.top_size.0,
                        height: self.top_size.1,
                        commands: &top,
                    }),
                );
                self.top = top;
                r
            }
            None => self.set_frame(device, queue, None),
        };
        self.base = base;
        result
    }

    fn set_frame(
        &mut self,
        device: &wgpu::Device,
        queue: &crate::frame_queue::FrameQueue,
        frame: Option<&UiFrame<'_>>,
    ) -> Result<bool, RenderError> {
        let Some(frame) = frame else {
            self.active = false;
            self.dirty = false;
            self.steps.clear();
            self.quads.clear();
            self.edges.clear();
            return Ok(false);
        };
        let (width, height) = (frame.width, frame.height);
        if width == 0 || height == 0 || width > MAX_TEXTURE_SIZE || height > MAX_TEXTURE_SIZE {
            return Err(RenderError::InvalidSize { width, height });
        }
        let Packed {
            quads,
            edges,
            mut steps,
        } = crate::ui2d::pack(frame, |h| self.textures.get(h).map(|t| t.text));
        if width.max(height) > self.max_edge_len && !edges.is_empty() {
            tracing::warn!("ui2d: layer too large for side extension; sides left as drawn");
            steps.retain(|s| !matches!(s, Step::Edges { .. }));
        }
        let recreated = self
            .layer
            .as_ref()
            .is_none_or(|l| l.size != (width, height));
        if recreated {
            self.layer = Some(make_layer(device, (width, height), self.max_edge_len));
        }
        // The same packed frame on the same layer: the layer and buffers hold it already.
        if !recreated
            && self.active
            && steps == self.steps
            && quads == self.quads
            && edges == self.edges
        {
            return Ok(false);
        }
        queue.write_buffer(
            &self.screen_buffer,
            0,
            bytemuck::cast_slice(&[
                width as f32,
                height as f32,
                self.options[0],
                self.options[1],
            ]),
        );
        if !quads.is_empty() {
            let needed = (quads.len() * std::mem::size_of::<QuadRaw>()) as u64;
            if needed > self.instances.size() {
                self.instances =
                    Self::instance_buffer(device, (quads.len() as u64).next_power_of_two());
            }
            queue.write_buffer(&self.instances, 0, bytemuck::cast_slice(&quads));
        }
        self.write_edges(device, queue, &edges);
        self.steps = steps;
        self.quads = quads;
        self.edges = edges;
        self.active = true;
        self.dirty = true;
        Ok(recreated)
    }

    /// Writes the edge parameters (one per 256-byte slot) and, when the layer has none yet or
    /// the buffer grew, the bind groups over its picture and strips.
    fn write_edges(
        &mut self,
        device: &wgpu::Device,
        queue: &crate::frame_queue::FrameQueue,
        edges: &[EdgeParams],
    ) {
        let layer = self.layer.as_mut().expect("created above");
        if !edges.is_empty() {
            let needed = edges.len() as u64 * EDGE_STRIDE;
            if needed > self.edge_buffer.size() {
                self.edge_buffer =
                    Self::edge_buffer(device, (edges.len() as u64).next_power_of_two());
                layer.edge_groups = None;
            }
            let mut bytes = vec![0u8; needed as usize];
            for (i, e) in edges.iter().enumerate() {
                let at = i * EDGE_STRIDE as usize;
                bytes[at..at + std::mem::size_of::<EdgeParams>()]
                    .copy_from_slice(bytemuck::bytes_of(e));
            }
            queue.write_buffer(&self.edge_buffer, 0, &bytes);
            let group = |source: &wgpu::TextureView| {
                device.create_bind_group(&wgpu::BindGroupDescriptor {
                    label: Some("ui2d edges"),
                    layout: &self.edge_layout,
                    entries: &[
                        wgpu::BindGroupEntry {
                            binding: 1,
                            resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                                buffer: &self.edge_buffer,
                                offset: 0,
                                size: wgpu::BufferSize::new(
                                    std::mem::size_of::<EdgeParams>() as u64
                                ),
                            }),
                        },
                        wgpu::BindGroupEntry {
                            binding: 2,
                            resource: wgpu::BindingResource::TextureView(source),
                        },
                    ],
                })
            };
            if layer.edge_groups.is_none() {
                layer.edge_groups =
                    Some([group(&layer.view), group(&layer.band), group(&layer.blur)]);
            }
        }
    }

    /// Redraws the layer if [`Self::set`] changed it since the last recording.
    pub fn record(&mut self, encoder: &mut wgpu::CommandEncoder, stats: &mut FrameStats) {
        if !self.active || !self.dirty {
            return;
        }
        self.dirty = false;
        let Some(layer) = &self.layer else { return };
        let mut draw_calls = 0;
        let mut cleared = false;
        let mut i = 0;
        let steps = &self.steps;
        // At least one pass, so an empty frame clears the layer.
        while i < steps.len() || !cleared {
            // A run of draws in one pass.
            let start = i;
            while i < steps.len() && matches!(steps[i], Step::Draw { .. }) {
                i += 1;
            }
            if i > start || !cleared {
                let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some("ui2d"),
                    color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                        view: &layer.view,
                        depth_slice: None,
                        resolve_target: None,
                        ops: wgpu::Operations {
                            load: if cleared {
                                wgpu::LoadOp::Load
                            } else {
                                wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT)
                            },
                            store: wgpu::StoreOp::Store,
                        },
                    })],
                    ..Default::default()
                });
                cleared = true;
                pass.set_pipeline(&self.quad_pipeline);
                pass.set_bind_group(0, &self.screen_group, &[]);
                pass.set_vertex_buffer(0, self.instances.slice(..));
                for step in &steps[start..i] {
                    let Step::Draw { texture, instances } = step else {
                        continue;
                    };
                    let group = match texture {
                        Some(h) => match self.textures.get(*h) {
                            Some(t) => &t.group,
                            None => continue,
                        },
                        None => &self.blank,
                    };
                    pass.set_bind_group(1, group, &[]);
                    pass.draw(0..4, instances.clone());
                    draw_calls += 1;
                }
            }
            if let Some(Step::Edges { index }) = steps.get(i)
                && let Some(groups) = &layer.edge_groups
            {
                let offset = (u64::from(*index) * EDGE_STRIDE) as u32;
                let runs = [
                    (&self.band_pipeline, &layer.band, &groups[0]),
                    (&self.blur_pipeline, &layer.blur, &groups[1]),
                    (&self.sides_pipeline, &layer.view, &groups[2]),
                ];
                for (k, (pipeline, target, group)) in runs.into_iter().enumerate() {
                    let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                        label: Some("ui2d edges"),
                        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                            view: target,
                            depth_slice: None,
                            resolve_target: None,
                            ops: wgpu::Operations {
                                load: if k == 2 {
                                    wgpu::LoadOp::Load
                                } else {
                                    wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT)
                                },
                                store: wgpu::StoreOp::Store,
                            },
                        })],
                        ..Default::default()
                    });
                    pass.set_pipeline(pipeline);
                    pass.set_bind_group(0, group, &[offset]);
                    pass.draw(0..3, 0..1);
                    draw_calls += 1;
                }
            }
            if i < steps.len() && matches!(steps[i], Step::Edges { .. }) {
                i += 1;
            }
        }
        stats.ui_draw_calls = draw_calls;
    }
}

/// The layer picture of `(width, height)` with its edge-band and blur strips (at most
/// `max_edge_len` long).
fn make_layer(device: &wgpu::Device, (width, height): (u32, u32), max_edge_len: u32) -> Layer {
    let usage = wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING;
    let edge_len = width.max(height).min(max_edge_len);
    let view = |t: wgpu::Texture| t.create_view(&Default::default());
    Layer {
        size: (width, height),
        view: view(make_texture(
            device,
            "ui2d layer",
            (width, height),
            LAYER_FORMAT,
            1,
            usage,
        )),
        band: view(make_texture(
            device,
            "ui2d edge bands",
            (edge_len, 4),
            EDGE_FORMAT,
            1,
            usage,
        )),
        blur: view(make_texture(
            device,
            "ui2d edge blur",
            (edge_len, 4),
            EDGE_FORMAT,
            1,
            usage,
        )),
        edge_groups: None,
    }
}
