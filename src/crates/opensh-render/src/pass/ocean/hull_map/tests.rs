use glam::Vec3;

use super::*;
use crate::hullwater::{
    HullCutStations, HullField, HullStation, HullWater, HullWaterFrame, HullWaterState, MAX_HULLS,
    STATIONS, build_maps,
};

fn f16_to_f32(h: u16) -> f32 {
    let sign = if h & 0x8000 != 0 { -1.0 } else { 1.0 };
    let exp = i32::from((h >> 10) & 0x1f);
    let man = f32::from(h & 0x3ff);
    sign * match exp {
        0 => man * 2f32.powi(-24),
        31 => f32::INFINITY,
        e => (1.0 + man / 1024.0) * 2f32.powi(e - 15),
    }
}

/// Every level of map (layer) `layer` of the texture, as f32 texels.
fn read_levels(
    ctx: &crate::context::GpuContext,
    texture: &wgpu::Texture,
    layer: u32,
) -> Vec<Vec<[f32; 4]>> {
    (0..MAP_LEVELS)
        .map(|level| {
            let n = (MAP_SIZE >> level) as u32;
            let row = (n * 8).div_ceil(256) * 256;
            let buffer = ctx.device.create_buffer(&wgpu::BufferDescriptor {
                label: None,
                size: u64::from(row * n),
                usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
            let mut encoder = ctx.device.create_command_encoder(&Default::default());
            encoder.copy_texture_to_buffer(
                wgpu::TexelCopyTextureInfo {
                    texture,
                    mip_level: level as u32,
                    origin: wgpu::Origin3d {
                        x: 0,
                        y: 0,
                        z: layer,
                    },
                    aspect: wgpu::TextureAspect::All,
                },
                wgpu::TexelCopyBufferInfo {
                    buffer: &buffer,
                    layout: wgpu::TexelCopyBufferLayout {
                        offset: 0,
                        bytes_per_row: Some(row),
                        rows_per_image: Some(n),
                    },
                },
                wgpu::Extent3d {
                    width: n,
                    height: n,
                    depth_or_array_layers: 1,
                },
            );
            ctx.queue.submit([encoder.finish()]);
            buffer.map_async(wgpu::MapMode::Read, .., |r| r.expect("map"));
            ctx.device
                .poll(wgpu::PollType::wait_indefinitely())
                .expect("poll");
            let data = buffer.get_mapped_range(..).expect("mapped");
            let mut out = Vec::with_capacity((n * n) as usize);
            for j in 0..n as usize {
                let line: &[u16] =
                    bytemuck::cast_slice(&data[j * row as usize..][..n as usize * 8]);
                out.extend(
                    line.chunks_exact(4)
                        .map(|c| std::array::from_fn(|k| f16_to_f32(c[k]))),
                );
            }
            out
        })
        .collect()
}

fn boat(x: f32, z: f32, heading: f32) -> HullWater {
    HullWater {
        position: Vec3::new(x, 0.0, z),
        heading,
        speed: 5.7,
        length: 67.0,
        beam: 6.2,
        deck: 1.8,
        rise_rate: 0.0,
        crossing_age: f32::INFINITY,
        tower: 4.0,
        tower_height: 4.5,
        seed: 7,
        wash: 0.0,
        pitch: 0.0,
        roll: 0.0,
        cut: None,
    }
}

/// The GPU's maps, every level of each, equal the CPU's reference within the half floats'
/// rounding: under way among other hulls, just surfaced, diving, surfacing, a fast
/// destroyer, waves washing along stopped and moving hulls; and a convoy spread over
/// several maps (one of them stopped, drawn into the nearest map it reaches).
#[test]
fn gpu_hull_map_matches_the_cpu_reference() {
    let ctx = match crate::context::GpuContext::new(Default::default()) {
        Ok(c) => c,
        Err(e) => {
            eprintln!("skipping GPU test: {e}");
            return;
        }
    };
    let (texture, _) = super::super::hull_map_texture(&ctx.device);
    let mut builder = HullMapBuilder::new(&ctx.device, &texture);
    let b = boat(0.0, 0.0, 0.3);
    let scenes = [
        vec![b, boat(60.0, 80.0, 0.3), boat(-90.0, 40.0, 2.4)],
        // A convoy: columns 400 m apart, an escort ahead, a straggler stopped.
        vec![
            b,
            boat(400.0, 0.0, 0.3),
            boat(0.0, -450.0, 0.3),
            HullWater {
                speed: 0.0,
                ..boat(150.0, 120.0, 1.0)
            },
            HullWater {
                speed: 14.0,
                length: 100.0,
                beam: 10.0,
                ..boat(-500.0, -300.0, 0.0)
            },
            boat(800.0, 300.0, 2.0),
        ],
        vec![HullWater {
            crossing_age: 1.0,
            speed: 1.0,
            ..b
        }],
        vec![HullWater {
            crossing_age: 3.0,
            deck: -0.5,
            rise_rate: -1.0,
            ..b
        }],
        vec![HullWater {
            deck: -1.0,
            rise_rate: 1.0,
            ..b
        }],
        vec![
            HullWater {
                speed: 15.0,
                length: 114.0,
                beam: 12.0,
                heading: 4.0,
                ..b
            },
            boat(30.0, -20.0, 2.0),
        ],
        // Waves washing at the waterline: a stopped hull and one under way.
        vec![
            HullWater {
                speed: 0.0,
                wash: 0.8,
                ..b
            },
            HullWater {
                wash: 0.4,
                ..boat(70.0, -30.0, 1.0)
            },
        ],
    ];
    // Cut hulls: bow up and surfacing (the fore stations out and draining, the after ones
    // welling up), the steady waves on the part piercing the sea; and one diving bow first.
    let cut = |b: &HullWater, wet: [f32; 2], fore: HullStation, aft: HullStation| HullWater {
        cut: Some(HullCutStations {
            wet,
            entry_draught: 3.5,
            stations: std::array::from_fn(|k| {
                let x = k as f32 / (STATIONS - 1) as f32;
                let s = if x < 0.45 { fore } else { aft };
                HullStation {
                    half_breadth: 0.5 * b.beam * (x / 0.1).min(1.0).sqrt() * (1.0 - 0.3 * x),
                    wave: b.wash * 3.0 * (x * 12.0).sin(),
                    cross_wave: b.wash * (x * 6.0).cos(),
                    retained: [0.12 * x, 0.15 * (1.0 - x)],
                    ..s
                }
            }),
        }),
        ..*b
    };
    // (Crossed at its vertical speed now, at `speed` and 6° bow up or down.)
    let station = |deck: f32, rise_rate: f32, crossing_age: f32| HullStation {
        half_breadth: 0.0,
        wave: 0.0,
        cross_wave: 0.0,
        retained: [0.0; 2],
        deck,
        rise_rate,
        crossing_age,
        crossing_rate: rise_rate,
        crossing_speed: 4.0,
        crossing_pitch: 0.1_f32.copysign(rise_rate),
    };
    let scenes = scenes.into_iter().chain([
        vec![cut(
            &HullWater { speed: 2.0, ..b },
            [0.0, 30.0],
            station(0.6, 0.9, 1.5),
            station(-0.8, 0.9, f32::INFINITY),
        )],
        vec![
            cut(
                &HullWater {
                    speed: 7.0,
                    wash: 0.3,
                    ..b
                },
                [25.0, 67.0],
                station(-1.2, -1.0, 2.5),
                station(0.4, -1.0, f32::INFINITY),
            ),
            boat(60.0, 80.0, 0.3),
        ],
        // At speed: the bow broke the surface at flank 4 s ago (its shed water falling
        // behind, the after body still welling up); stopped, rising straight up; a crash
        // dive at 8 m/s, the fore body under.
        vec![cut(
            &HullWater {
                speed: 4.0,
                pitch: 0.15,
                ..b
            },
            [0.0, 40.0],
            station(0.8, 1.6, 4.0),
            station(-0.6, 1.4, f32::INFINITY),
        )],
        vec![cut(
            &HullWater { speed: 0.0, ..b },
            [0.0, 67.0],
            HullStation {
                crossing_speed: 0.0,
                ..station(0.3, 0.4, 2.0)
            },
            HullStation {
                crossing_speed: 0.0,
                ..station(0.2, 0.4, 1.0)
            },
        )],
        vec![cut(
            &HullWater {
                speed: 8.0,
                pitch: -0.08,
                ..b
            },
            [20.0, 67.0],
            HullStation {
                crossing_speed: 8.0,
                ..station(-1.5, -0.9, 3.0)
            },
            station(0.5, -0.9, f32::INFINITY),
        )],
    ]);
    let scenes: Vec<Vec<HullWater>> = scenes.collect();
    assert!(scenes.iter().all(|s| s.len() <= MAX_HULLS));
    let mut layered = 0;
    for (n, hulls) in scenes.iter().enumerate() {
        let state = HullWaterState::from_frame(&HullWaterFrame { hulls });
        let camera = Vec3::new(10.0, 8.0, 3.0);
        let maps = MAX_MAPS;
        let reference = build_maps(&state, camera, maps);
        assert!(!reference.is_empty());
        layered = layered.max(reference.len());
        let mut field = HullField::default();
        assert!(field.update(&state, camera, maps));
        builder.write(&ctx.queue, &field.layout.uniforms());
        let mut encoder = ctx.device.create_command_encoder(&Default::default());
        builder.record(&mut encoder);
        ctx.queue.submit([encoder.finish()]);
        for (layer, reference) in reference.iter().enumerate() {
            let levels = read_levels(&ctx, &texture, layer as u32);
            for (level, gpu) in levels.iter().enumerate() {
                let (cpu, _) = reference.level(level);
                let mut worst = (0.0f32, 0);
                for (k, (g, c)) in gpu.iter().zip(cpu).enumerate() {
                    for ch in 0..4 {
                        // Half floats: 11 significant bits (and a mean of rounded texels).
                        let err = (g[ch] - c[ch]).abs() - 2e-3 * c[ch].abs();
                        if err > worst.0 {
                            worst = (err, k);
                        }
                    }
                }
                assert!(
                    worst.0 < 2e-3,
                    "scene {n} map {layer} level {level}: texel {} gpu {:?} cpu {:?}",
                    worst.1,
                    gpu[worst.1],
                    cpu[worst.1]
                );
            }
        }
    }
    // The convoy took more than one map.
    assert!(layered >= 4, "{layered}");
}
