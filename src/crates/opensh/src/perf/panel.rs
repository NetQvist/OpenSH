use super::*;

impl Perf {
    /// Draws the panel at font `scale`.
    pub fn draw(&self, scale: u32) -> OverlayCanvas {
        let mut lines: Vec<(String, [u8; 4])> = Vec::new();
        let mut line = |text: String, color: [u8; 4]| lines.push((text, color));
        let frames = summarize(self.recent(WINDOW_S).map(|s| s.interval));
        let fps = if frames.mean > 0.0 {
            1e3 / frames.mean
        } else {
            0.0
        };
        line("PERFORMANCE  Ctrl+Shift+F12".into(), HEAD);
        line(
            format!("FPS {fps:6.1}   frame {:6.2} ms", frames.mean),
            TEXT,
        );
        line(
            format!(
                "{:.0}s: 95th {:5.1}  worst {:5.1} ms",
                WINDOW_S, frames.p95, frames.max
            ),
            DIM,
        );
        let graph_at = lines.len();
        // The graph's place.
        let graph_lines = GRAPH_H.div_ceil(GLYPH + 2);
        for _ in 0..graph_lines {
            lines.push((String::new(), TEXT));
        }
        let recent: Vec<Sample> = self.recent(STAGE_WINDOW_S).collect();
        self.stage_lines(&mut lines, &recent);
        self.sim_lines(&mut lines);
        self.memory_lines(&mut lines);

        let s = scale.max(1);
        let lh = (GLYPH + 2) * s;
        let pad = 4 * s;
        let width = COLUMNS * GLYPH * s + 2 * pad;
        let height = lines.len() as u32 * lh + 2 * pad;
        let mut c = OverlayCanvas::new(width, height);
        c.fill_rect(0, 0, width, height, BACK);
        for (i, (text, color)) in lines.iter().enumerate() {
            c.text(pad as i32, (pad + i as u32 * lh) as i32, text, *color, s);
        }
        self.draw_graph(
            &mut c,
            (pad, pad + graph_at as u32 * lh),
            (width - 2 * pad, graph_lines * lh - 2 * s),
            s,
        );
        c
    }

    /// The frame-time graph: one bar per frame, newest at the right; lines at 60 and
    /// 30 FPS.
    pub(super) fn draw_graph(
        &self,
        c: &mut OverlayCanvas,
        (x, y): (u32, u32),
        (w, h): (u32, u32),
        s: u32,
    ) {
        c.fill_rect(x as i32, y as i32, w, h, [0, 0, 0, 120]);
        let bar = s;
        let bars = (w / bar) as usize;
        let to_y = |ms: f32| -> u32 { ((ms / GRAPH_MAX_MS).clamp(0.0, 1.0) * h as f32) as u32 };
        for (i, f) in self.frames.newest().take(bars).enumerate() {
            let bh = to_y(f.interval).max(1);
            let color = if f.interval <= 1e3 / 59.0 {
                GOOD
            } else if f.interval <= 1e3 / 29.0 {
                SLOW
            } else {
                BAD
            };
            let bx = x + w - (i as u32 + 1) * bar;
            c.fill_rect(bx as i32, (y + h - bh) as i32, bar, bh, color);
        }
        for ms in [1e3 / 60.0, 1e3 / 30.0] {
            let ly = y + h - to_y(ms);
            c.fill_rect(x as i32, ly as i32, w, s, [255, 255, 255, 90]);
        }
    }

    /// The CPU stages' means and maxima, then the GPU passes.
    fn stage_lines(&self, lines: &mut Vec<(String, [u8; 4])>, recent: &[Sample]) {
        let mut line = |text: String, color: [u8; 4]| lines.push((text, color));
        let n = recent.len().max(1) as f32;
        let mean = |f: &dyn Fn(&Sample) -> f32| recent.iter().map(f).sum::<f32>() / n;
        let max = |f: &dyn Fn(&Sample) -> f32| recent.iter().map(f).fold(0.0f32, f32::max);
        line(
            format!(
                "CPU frame {:5.2} ms (max {:5.2})",
                mean(&|s| s.cpu),
                max(&|s| s.cpu)
            ),
            HEAD,
        );
        line("  stage          mean    max".into(), DIM);
        for stage in Stage::ALL {
            let i = stage.index();
            let (m, x) = (mean(&|s| s.stages[i]), max(&|s| s.stages[i]));
            if stage == Stage::Map && x == 0.0 {
                continue;
            }
            line(format!("  {:<12} {m:6.2} {x:6.2}", stage.name()), TEXT);
            if stage == Stage::Render {
                for (name, f) in [
                    ("gpu wait", (|s: &Sample| s.acquire) as fn(&Sample) -> f32),
                    ("encode", |s: &Sample| s.encode),
                    ("present", |s: &Sample| s.present),
                ] {
                    line(
                        format!("    {name:<10} {:6.2} {:6.2}", mean(&f), max(&f)),
                        DIM,
                    );
                }
            }
        }
        match self.gpu_timing {
            Some(true) => {
                let gpu: Vec<GpuTimes> = self.gpu.newest().take(recent.len().max(1)).collect();
                let g = gpu.len().max(1) as f32;
                let total = gpu.iter().map(|t| t.total).sum::<f32>() / g;
                line(format!("GPU frame {total:5.2} ms"), HEAD);
                let mut row = String::new();
                for (k, name) in GPU_PASSES.iter().enumerate() {
                    let t = gpu.iter().map(|t| t.passes[k]).sum::<f32>() / g;
                    let cell = format!("  {:<8}{t:5.2}", short(name));
                    row.push_str(&cell);
                    if k % 2 == 1 {
                        line(std::mem::take(&mut row), TEXT);
                    }
                }
                if !row.is_empty() {
                    line(row, TEXT);
                }
            }
            Some(false) => line("GPU: no timestamp queries".into(), DIM),
            None => {}
        }
    }

    /// The simulation's rates and the draw counts.
    fn sim_lines(&self, lines: &mut Vec<(String, [u8; 4])>) {
        let mut line = |text: String, color: [u8; 4]| lines.push((text, color));
        let c = &self.context;
        line("SIMULATION".into(), HEAD);
        line(
            format!(
                "  tick {:5.2} ms  {:6.0} ticks/s",
                self.sim.tick_ms, self.sim.ticks_per_s
            ),
            TEXT,
        );
        line(
            format!(
                "  snapshot {:5.2} ms  time x{}{}",
                self.sim.snapshot_ms,
                c.compression,
                if c.paused {
                    " paused".to_string()
                } else if c.compression > 1 {
                    format!(" ({:.0})", c.effective)
                } else {
                    String::new()
                }
            ),
            TEXT,
        );
        if let Some((_, st)) = &self.last {
            line("DRAWS".into(), HEAD);
            line(
                format!(
                    "  calls {} inst {} tri {}",
                    st.draw_calls,
                    st.instances,
                    count(st.triangles)
                ),
                TEXT,
            );
            line(
                format!(
                    "  shadow {} ui {} fx {}",
                    st.shadow_draw_calls, st.ui_draw_calls, st.effect_particles
                ),
                TEXT,
            );
        }
    }

    /// The memory in use.
    fn memory_lines(&self, lines: &mut Vec<(String, [u8; 4])>) {
        let c = &self.context;
        let mut line = |text: String, color: [u8; 4]| lines.push((text, color));
        let m = &self.memory;
        line("MEMORY (MB)".into(), HEAD);
        line(
            format!(
                "  private {}  HUD tex {}",
                opt_mb(m.private.map(|b| b as u64)),
                opt_mb(c.hud_texture_bytes.map(|b| b as u64))
            ),
            TEXT,
        );
        if let Some((a, r)) = m.gpu {
            line(format!("  GPU {} alloc / {} reserved", mb(a), mb(r)), TEXT);
        }
        if let Some(total) = m.heap_total {
            line(format!("  heap {}", mb(total as u64)), TEXT);
            let mut row = String::new();
            for (k, (name, bytes)) in m.heap.iter().enumerate() {
                row.push_str(&format!("  {:<9}{:>6}", short(name), mb(*bytes as u64)));
                if k % 2 == 1 {
                    line(std::mem::take(&mut row), DIM);
                }
            }
            if !row.is_empty() {
                line(row, DIM);
            }
        }
    }
}
