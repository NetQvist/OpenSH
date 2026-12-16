//! Key handling: the model search, sea and animation keys, exposure.

use super::*;

impl App {
    pub(super) fn open_search(&mut self) {
        let mut search = Search::default();
        if let Some(index) = &self.index {
            search.results = index.search("").into_iter().map(String::from).collect();
        }
        self.ui.search = Some(search);
        self.ui.help = false;
        self.input.keys.clear();
        self.set_looking(false);
        self.ui.dirty = true;
    }

    /// Keys while the search box is open (it takes all keyboard input).
    pub(super) fn search_key(&mut self, event: &KeyEvent, code: Option<KeyCode>) {
        let Some(search) = self.ui.search.as_mut() else {
            return;
        };
        let mut query_changed = false;
        let mut close = false;
        match code {
            Some(KeyCode::Escape) => close = true,
            Some(KeyCode::Enter | KeyCode::NumpadEnter) => {
                if let Some(path) = search.selection().map(String::from)
                    && let Some(loader) = self.loader.as_mut()
                {
                    let id = loader.request(&path);
                    self.ui.message = Some((format!("loading {path} ..."), false));
                    self.loading = Some((id, path));
                    close = true;
                }
            }
            Some(KeyCode::ArrowUp) => search.move_selection(-1),
            Some(KeyCode::ArrowDown) => search.move_selection(1),
            Some(KeyCode::PageUp) => search.move_selection(-10),
            Some(KeyCode::PageDown) => search.move_selection(10),
            Some(KeyCode::Home) if self.input.ctrl => search.move_selection(isize::MIN / 2),
            Some(KeyCode::End) if self.input.ctrl => search.move_selection(isize::MAX / 2),
            Some(KeyCode::Backspace) => {
                if self.input.ctrl {
                    search.query.clear();
                } else {
                    search.query.pop();
                }
                query_changed = true;
            }
            _ => {
                if let Some(text) = event.text.as_deref()
                    && !self.input.ctrl
                {
                    let printable: String = text.chars().filter(|c| !c.is_control()).collect();
                    if !printable.is_empty() {
                        search.query.push_str(&printable);
                        query_changed = true;
                    }
                }
            }
        }
        if query_changed && let Some(index) = &self.index {
            search.results = index
                .search(&search.query)
                .into_iter()
                .map(String::from)
                .collect();
            search.selected = 0;
            search.scroll = 0;
        }
        if close {
            self.ui.search = None;
        }
        self.ui.dirty = true;
        if let Some(run) = &self.running {
            run.window.request_redraw();
        }
    }

    /// Applies new exposure settings and reports them.
    pub(super) fn set_exposure(&mut self, settings: ExposureSettings) {
        self.renderer.set_exposure_settings(settings);
        let settings = self.renderer.exposure_settings();
        self.ui.exposure = describe_exposure(&settings);
        self.ui.message = Some((self.ui.exposure.clone(), false));
        self.ui.dirty = true;
        self.redraw();
    }

    /// Sea keys: `O` sea, `1`/`2` wind, `K` under way, `3`/`4` speed, `L` smoke, `V` fire,
    /// `Y` torpedo hit, `T` pause the clock.
    pub(super) fn sea_key(&mut self, code: KeyCode) {
        let s = &mut self.sea.settings;
        let text = match code {
            KeyCode::KeyO => {
                s.ocean = !s.ocean;
                None
            }
            KeyCode::Digit1 | KeyCode::Digit2 => {
                let step = if code == KeyCode::Digit1 { -1.0 } else { 1.0 };
                s.wind = (s.wind + step).clamp(0.0, MAX_WIND);
                None
            }
            KeyCode::KeyK => {
                s.under_way = !s.under_way;
                None
            }
            KeyCode::Digit3 | KeyCode::Digit4 => {
                let step = if code == KeyCode::Digit3 { -1.0 } else { 1.0 };
                s.speed_kn = (s.speed_kn + step).clamp(0.0, MAX_SPEED_KN);
                None
            }
            KeyCode::KeyL => {
                s.smoke = !s.smoke;
                None
            }
            KeyCode::KeyV => {
                s.fire = !s.fire;
                None
            }
            KeyCode::KeyY => {
                let eye = self
                    .running
                    .as_ref()
                    .map_or(Vec3::X, |r| r.camera().position);
                self.sea.hit(eye.x - self.sea.hull.centre.x);
                Some(format!("torpedo hit at t {:.1} s", self.sea.clock))
            }
            _ => {
                self.sea.paused = !self.sea.paused;
                self.sea_step = None;
                None
            }
        };
        self.ui.sea = self.sea_status();
        self.ui.message = Some((text.unwrap_or_else(|| self.ui.sea.clone()), false));
        if self.ui.message.as_ref().is_some_and(|(m, _)| m.is_empty()) {
            self.ui.message = Some(("nothing at sea".into(), false));
        }
        self.ui.dirty = true;
        self.redraw();
    }

    /// Animation keys: `P` play/pause, `,`/`.` previous/next clip.
    pub(super) fn anim_key(&mut self, code: KeyCode) {
        let Some(anim) = self.anim.as_mut() else {
            self.ui.message = Some(("this model has no animation clips".into(), true));
            self.ui.dirty = true;
            self.redraw();
            return;
        };
        match code {
            KeyCode::KeyP => {
                anim.playing = !anim.playing;
                self.anim_clock = None;
            }
            KeyCode::Comma => anim.step_clip(-1),
            _ => anim.step_clip(1),
        }
        if let Some(run) = self.running.as_mut() {
            anim.apply(&mut run.scene.instances);
        }
        self.ui.anim = Some(anim.describe());
        self.ui.message = None;
        self.ui.dirty = true;
        self.redraw();
    }
}
