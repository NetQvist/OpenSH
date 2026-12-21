//! The load benchmark's steps in the window (`--bench`, [`crate::bench`]): one step a
//! redraw, results as `bench-…` lines on stdout.

use std::collections::VecDeque;

use super::*;
use crate::bench::{Frames, Step};

/// A `--bench` run in progress.
pub(in crate::window) struct Bench {
    steps: VecDeque<Step>,
    /// The current step has begun (its action is done; waiting for its end).
    begun: Option<Instant>,
    /// Frames drawn in the current step (the first one's time spans the step's start).
    count: u32,
    frames: Frames,
    /// Loading-screen frames of the current load (step plus drawing: what the player sees).
    loading: Frames,
    last: Option<Instant>,
    /// The sound device callback's time and frames when the current step began.
    audio: (Duration, u64),
}

impl Bench {
    pub(in crate::window) fn new(steps: VecDeque<Step>) -> Self {
        Self {
            steps,
            begun: None,
            count: 0,
            frames: Frames::default(),
            loading: Frames::default(),
            last: None,
            audio: (Duration::ZERO, 0),
        }
    }

    fn next(&mut self) {
        self.steps.pop_front();
        self.begun = None;
        self.count = 0;
        self.frames = Frames::default();
    }
}

impl Shell {
    /// After each redraw: the current benchmark step, if any.
    pub(in crate::window) fn bench_tick(&mut self, event_loop: &ActiveEventLoop) {
        let Some(mut b) = self.bench.take() else {
            return;
        };
        let now = Instant::now();
        let dt = b.last.map(|t| now - t);
        b.last = Some(now);
        if let Err(e) = self.bench_step(&mut b, event_loop, dt) {
            eprintln!("error: bench: {e:#}");
            self.error = Some(e);
            event_loop.exit();
        }
        // The benchmark's own work (a menu script, a save) is not the next frame's.
        b.last = Some(Instant::now());
        self.bench = Some(b);
    }

    fn bench_step(
        &mut self,
        b: &mut Bench,
        event_loop: &ActiveEventLoop,
        dt: Option<Duration>,
    ) -> Result<()> {
        if self.mode == Mode::Loading {
            if let Some(d) = dt {
                b.loading.push(d);
            }
            return Ok(());
        }
        let Some(step) = b.steps.front().cloned() else {
            return Ok(());
        };
        match step {
            Step::Wait => {
                self.bench_loaded(b);
                b.next();
            }
            Step::Launch(script) => match b.begun {
                None => {
                    anyhow::ensure!(self.mode == Mode::Menu, "`launch` outside the menus");
                    let steps = crate::menu::parse_script(&script)?;
                    let size = (self.size.width, self.size.height);
                    let out = crate::menu::run_script(self.front()?, &steps, size, |_, _| Ok(()))?;
                    let launch = out.launch.context("the menu script launched nothing")?;
                    println!("bench-step launch {}", launch.describe());
                    self.start_loading(Some(launch), None)?;
                    b.begun = Some(Instant::now());
                }
                Some(_) => {
                    self.bench_loaded(b);
                    b.next();
                }
            },
            Step::Play(n) | Step::Idle(n) => {
                let play = matches!(step, Step::Play(_));
                let want = if play { Mode::Game } else { Mode::Menu };
                anyhow::ensure!(self.mode == want, "{step:?} in {:?}", self.mode);
                if b.begun.is_none() {
                    b.begun = Some(Instant::now());
                    b.audio = opensh_audio::device_cost::total();
                } else if let Some(d) = dt {
                    b.frames.push(d);
                }
                b.count += 1;
                if b.count > n {
                    let name = if play { "play" } else { "idle" };
                    println!("bench-{name} {}", b.frames.summary());
                    let (spent, frames) = opensh_audio::device_cost::total();
                    let wall = b.begun.map_or(Duration::ZERO, |t| t.elapsed());
                    println!(
                        "bench-audio {name}: mixer_ms={:.1} wall_ms={:.1} mixer_pct={:.2} audio_frames={}",
                        (spent - b.audio.0).as_secs_f64() * 1e3,
                        wall.as_secs_f64() * 1e3,
                        100.0 * (spent - b.audio.0).as_secs_f64() / wall.as_secs_f64().max(1e-9),
                        frames - b.audio.1
                    );
                    crate::bench::memory(&format!("after {name} {n}"), self.renderer.gpu_memory());
                    b.next();
                }
            }
            Step::Save(name) => {
                let t = Instant::now();
                let target = crate::saves::SaveTarget::Named(name);
                let path = self
                    .write_save(&target)
                    .map_err(anyhow::Error::msg)?
                    .map(|p| p.path)
                    .unwrap_or_default();
                let ms = t.elapsed().as_secs_f64() * 1e3;
                let bytes = std::fs::metadata(&path).map_or(0, |m| m.len());
                println!("bench-save ms={ms:.1} bytes={bytes}");
                b.next();
            }
            Step::Menu => match b.begun {
                None => {
                    let t = Instant::now();
                    crate::bench::timed("leave game", || self.end_mission());
                    self.open_menu()?;
                    crate::bench::time("to the menu", t.elapsed());
                    b.begun = Some(t);
                }
                Some(t) => {
                    // The menu's first frame is drawn.
                    crate::bench::time("menu shown", t.elapsed());
                    crate::bench::memory("in the menu", self.renderer.gpu_memory());
                    b.next();
                }
            },
            Step::Load(name) => match b.begun {
                None => {
                    let dir = crate::saves::saves_dir(self.config.as_deref())
                        .context("no saves folder")?;
                    let path = crate::saves::save_path(&dir, &name);
                    let t = Instant::now();
                    if let Err(e) = self.load_saved(&path, Vec::new()) {
                        anyhow::bail!("loading {} failed: {e}", path.display());
                    }
                    crate::bench::time("save read", t.elapsed());
                    b.begun = Some(t);
                }
                Some(_) => {
                    self.bench_loaded(b);
                    b.next();
                }
            },
            Step::Memory => {
                crate::bench::memory("now", self.renderer.gpu_memory());
                b.next();
            }
            Step::Exit => {
                println!("bench-done");
                event_loop.exit();
                b.next();
            }
        }
        Ok(())
    }

    /// The end of a load (or the start-up): its last mark, the loading screen's frames
    /// and the memory.
    fn bench_loaded(&mut self, b: &mut Bench) {
        let label = match self.mode {
            Mode::Game => {
                crate::bench::load_mark("playable");
                "after load"
            }
            _ => {
                crate::bench::mark("menu shown");
                "in the menu"
            }
        };
        if !b.loading.is_empty() {
            println!("bench-loadframes {}", b.loading.summary());
            b.loading = Frames::default();
        }
        crate::bench::memory(label, self.renderer.gpu_memory());
    }
}
