use super::*;

/// VIDEO SETTINGS: four check boxes and the particle-density slider.
#[derive(Debug, Default)]
pub struct Video {
    pub(super) edit: crate::settings::VideoSettings,
}

/// Stock ids of the slider's end buttons on the video page (our reading: they step the
/// value down and up).
pub(super) const SLIDER_DOWN: u32 = 0x1D00_0002;
pub(super) const SLIDER_UP: u32 = 0x1D00_0005;

impl Video {
    pub(super) fn slider(cx: &ScreenCtx<'_>) -> Option<ItemId> {
        cx.pages.iter().find_map(|&p| {
            cx.ui.tree.subtree(p).into_iter().find_map(|n| {
                let i = &cx.ui.tree.layout.items[n];
                (i.kind == ItemKind::Slider).then_some(i.id)
            })
        })
    }

    pub(super) fn show_value(&self, cx: &mut ScreenCtx<'_>) {
        if let Some(s) = Self::slider(cx) {
            cx.state
                .set_slider(s, self.edit.particle_density as f32 / 100.0);
        }
        let val = cx.item_named("Val");
        cx.set_text(val, self.edit.particle_density.to_string());
    }

    pub(super) fn boxes(&mut self) -> [(u32, &mut bool); 4] {
        [
            (strings::EVENT_CAMERA, &mut self.edit.event_camera),
            (strings::FULL_SCREEN, &mut self.edit.full_screen),
            (strings::SYNCHRONIZED, &mut self.edit.vsync),
            (strings::HIGH_TEXTURES, &mut self.edit.high_textures),
        ]
    }
}

impl Screen for Video {
    fn name(&self) -> &'static str {
        "video settings"
    }

    fn pages(&self) -> Vec<&'static str> {
        vec!["background", "video settings"]
    }

    fn enter(&mut self, cx: &mut ScreenCtx<'_>, _again: bool) {
        profile_line(cx);
        self.edit = cx.data.settings.video.clone();
        let marks: Vec<(u32, bool)> = self.boxes().map(|(t, v)| (t, *v)).into();
        for (text, on) in marks {
            if let Some(id) = cx.item_by_text(text, Some(ItemKind::CheckBox)) {
                cx.state.set_selected(id, on);
            }
        }
        // Mid-mission the switches that need the renderer set up again (vertical sync,
        // texture quality) are greyed; event camera and full screen change at once.
        for text in [strings::SYNCHRONIZED, strings::HIGH_TEXTURES] {
            if let Some(id) = cx.item_by_text(text, Some(ItemKind::CheckBox)) {
                cx.state.set_enabled(id, !cx.data.game_running);
            }
        }
        self.show_value(cx);
    }

    fn event(&mut self, cx: &mut ScreenCtx<'_>, event: &UiEvent) -> Nav {
        match *event {
            UiEvent::Toggled(id, on) => {
                let text = text_of(cx, id);
                for (t, v) in self.boxes() {
                    if Some(t) == text {
                        *v = on;
                    }
                }
            }
            UiEvent::SliderChanged { fraction, .. } => {
                self.edit.particle_density = (fraction * 100.0).round() as u32;
                self.show_value(cx);
            }
            UiEvent::Clicked(id) if id.0 == SLIDER_DOWN || id.0 == SLIDER_UP => {
                let d = &mut self.edit.particle_density;
                *d = if id.0 == SLIDER_UP {
                    (*d + 1).min(100)
                } else {
                    d.saturating_sub(1)
                };
                self.show_value(cx);
            }
            UiEvent::Clicked(id) if text_of(cx, id) == Some(strings::APPLY) => {
                cx.data.settings.video = self.edit.clone();
                cx.emit(Action::SettingsChanged(cx.data.settings.clone()));
            }
            _ => {}
        }
        Nav::Stay
    }
}

/// SOUND SETTINGS: music on/off and four volume knobs.
#[derive(Debug, Default)]
pub struct Sound {
    pub(super) edit: AudioSettings,
}

/// The knob groups of the sound page, by name.
pub(super) const KNOBS: [&str; 4] = ["General", "Music", "FX", "Speech"];
/// Knob travel: fraction 0 at -135 degrees, full level at +135 (ours; the observed knobs
/// at 0 dB point to the lower right).
pub(super) const KNOB_RANGE: (f32, f32) = (-135.0, 135.0);

impl Sound {
    pub(super) fn level(&mut self, k: usize) -> &mut f32 {
        match k {
            0 => &mut self.edit.general,
            1 => &mut self.edit.music_volume,
            2 => &mut self.edit.fx,
            _ => &mut self.edit.speech,
        }
    }

    /// (knob, value text) of the group.
    pub(super) fn knob(cx: &ScreenCtx<'_>, k: usize) -> (Option<ItemId>, Option<ItemId>) {
        let group = cx.pages.iter().find_map(|&p| {
            cx.ui.tree.subtree(p).into_iter().find_map(|n| {
                let i = &cx.ui.tree.layout.items[n];
                (i.kind == ItemKind::Group
                    && i.name
                        .as_deref()
                        .is_some_and(|s| s.trim().eq_ignore_ascii_case(KNOBS[k])))
                .then_some(i.id)
            })
        });
        let Some(g) = group else {
            return (None, None);
        };
        (child_named(cx, g, "Value"), child_named(cx, g, "ValNum"))
    }

    pub(super) fn show(&mut self, cx: &mut ScreenCtx<'_>, k: usize) {
        let f = *self.level(k);
        let (knob, text) = Self::knob(cx, k);
        if let Some(knob) = knob {
            cx.state
                .set_angle(knob, KNOB_RANGE.0 + (KNOB_RANGE.1 - KNOB_RANGE.0) * f);
        }
        cx.set_text(text, format!("{}db", AudioSettings::db(f)));
    }
}

impl Screen for Sound {
    fn name(&self) -> &'static str {
        "sound settings"
    }

    fn pages(&self) -> Vec<&'static str> {
        vec!["background", "audio settings"]
    }

    fn enter(&mut self, cx: &mut ScreenCtx<'_>, _again: bool) {
        self.edit = cx.data.settings.audio.clone();
        if let Some(id) = cx.item_by_text(strings::MUSIC, Some(ItemKind::CheckBox)) {
            cx.state.set_selected(id, self.edit.music);
        }
        for k in 0..KNOBS.len() {
            self.show(cx, k);
        }
    }

    fn event(&mut self, cx: &mut ScreenCtx<'_>, event: &UiEvent) -> Nav {
        match *event {
            UiEvent::Toggled(id, on) if text_of(cx, id) == Some(strings::MUSIC) => {
                self.edit.music = on;
            }
            UiEvent::DialTurned { item, degrees } => {
                for k in 0..KNOBS.len() {
                    if Self::knob(cx, k).0 == Some(item) {
                        let f = ((degrees - KNOB_RANGE.0) / (KNOB_RANGE.1 - KNOB_RANGE.0))
                            .clamp(0.0, 1.0);
                        *self.level(k) = f;
                        self.show(cx, k);
                    }
                }
            }
            UiEvent::Clicked(id) if text_of(cx, id) == Some(strings::APPLY) => {
                cx.data.settings.audio = self.edit.clone();
                cx.emit(Action::SettingsChanged(cx.data.settings.clone()));
            }
            _ => {}
        }
        Nav::Stay
    }
}

/// DIFFICULTY SETTINGS: 17 realism switches, four presets, the percentage, accept.
#[derive(Debug, Default)]
pub struct Realism {
    pub(super) switches: [bool; REALISM_OPTIONS],
}

impl Realism {
    pub(super) fn option(cx: &ScreenCtx<'_>, k: usize) -> Option<ItemId> {
        cx.item_by_text(REALISM_LABEL + k as u32, Some(ItemKind::CheckBox))
    }

    pub(super) fn show(&self, cx: &mut ScreenCtx<'_>) {
        for k in 0..REALISM_OPTIONS {
            if let Some(id) = Self::option(cx, k) {
                cx.state.set_selected(id, self.switches[k]);
            }
        }
        let pct = cx.data.realism.percentage(&self.switches);
        // The value under REALISM (stock item; its own string is `0;min`).
        let id = cx.item(0x6E00_0003);
        cx.set_text(id, format!("{pct} %"));
    }

    pub(super) fn description(cx: &ScreenCtx<'_>) -> Option<ItemId> {
        cx.item_named("Description")
    }
}

impl Screen for Realism {
    fn name(&self) -> &'static str {
        "difficulty settings"
    }

    fn pages(&self) -> Vec<&'static str> {
        vec!["gameplay settings"]
    }

    fn enter(&mut self, cx: &mut ScreenCtx<'_>, _again: bool) {
        self.switches = cx.data.settings.realism;
        // The help box starts empty (observed).
        let d = Self::description(cx);
        cx.set_text(d, "");
        self.show(cx);
    }

    fn event(&mut self, cx: &mut ScreenCtx<'_>, event: &UiEvent) -> Nav {
        match *event {
            UiEvent::Toggled(id, on) => {
                if let Some(k) = (0..REALISM_OPTIONS).find(|&k| Self::option(cx, k) == Some(id)) {
                    self.switches[k] = on;
                    self.show(cx);
                }
                Nav::Stay
            }
            UiEvent::Clicked(id) => {
                let text = text_of(cx, id);
                // ACCEPT asks first; Yes keeps the switches and leaves (observed).
                if text == Some(strings::ACCEPT) {
                    return Nav::Ask(Dialog {
                        tag: "accept",
                        title: String::new(),
                        text: cx.string(strings::SURE),
                        buttons: vec![cx.string(strings::YES), cx.string(strings::NO)],
                    });
                }
                // A preset ticks its boxes at once (observed: no question).
                let preset = match text.and_then(|t| t.checked_sub(strings::EASY)) {
                    Some(0) => Preset::Easy,
                    Some(1) => Preset::Normal,
                    Some(2) => Preset::Hard,
                    Some(3) => Preset::Realistic,
                    _ => return Nav::Stay,
                };
                self.switches = cx.data.realism.preset(preset);
                self.show(cx);
                Nav::Stay
            }
            _ => Nav::Stay,
        }
    }

    fn hover(&mut self, cx: &mut ScreenCtx<'_>, item: Option<ItemId>) {
        let k = item.and_then(|id| (0..REALISM_OPTIONS).find(|&k| Self::option(cx, k) == Some(id)));
        let text = k.map_or(String::new(), |k| cx.string(REALISM_HELP + k as u32));
        let d = Self::description(cx);
        cx.set_text(d, text);
    }

    fn dialog(&mut self, cx: &mut ScreenCtx<'_>, tag: &'static str, button: usize) -> Nav {
        if tag == "accept" && button == 0 {
            cx.data.settings.realism = self.switches;
            cx.emit(Action::SettingsChanged(cx.data.settings.clone()));
            return Nav::Pop;
        }
        Nav::Stay
    }
}

/// CREDITS: the porthole scene and the page's animated scroll (`Scroll`, kind `1043`),
/// rolling OpenSH's own credits ([`super::super::own::CREDITS`]) up through its box
/// (one line per [`crate::draw::ANIM_SCROLL_LINE_SECONDS`], fading at the box's edges). The data's credits file (`credits.crd`) is not
/// readable (`notes/formats/crd.md`), so its text is not shown.
#[derive(Debug, Default)]
pub struct Credits;

/// The credits page's scroll item (every set).
pub const CREDITS_SCROLL: u32 = 0x1E00_0002;

impl Screen for Credits {
    fn name(&self) -> &'static str {
        "credits"
    }

    fn pages(&self) -> Vec<&'static str> {
        vec!["background", "Credits"]
    }

    fn enter(&mut self, cx: &mut ScreenCtx<'_>, _again: bool) {
        let scroll = cx.item_named("Scroll").or_else(|| cx.item(CREDITS_SCROLL));
        let text = cx.string(super::super::own::CREDITS);
        cx.set_text(scroll, text);
    }

    fn event(&mut self, _cx: &mut ScreenCtx<'_>, _event: &UiEvent) -> Nav {
        Nav::Stay
    }
}
