use super::*;

/// The OPTIONS page: three language selectors, links to video and sound, apply, and
/// OpenSH's "Controls", "Graphics", "Mod options" and "Advanced realism" buttons to its key
/// remapping page ([`super::super::controls`]), graphics page ([`super::super::graphics`]),
/// mod options page ([`super::super::mod_options`], only when the data set has optional
/// mods) and Advanced realism page ([`super::super::advanced_realism`]: the fidelity
/// setting with the data set's pack options and OpenSH's extras).
#[derive(Debug, Default)]
pub struct Options {
    pub(super) edit: Option<Settings>,
    /// The languages each selector offers (texts, voices, keyboard): those the set has.
    pub(super) offered: [Vec<&'static str>; 3],
}

impl Options {
    pub(super) fn selectors(cx: &ScreenCtx<'_>) -> [(Option<ItemId>, u32); 3] {
        let named = |n: &str| cx.item_named(n);
        [
            (named("Texts list"), strings::TEXTS),
            (named("Voices list"), strings::VOICES),
            (named("Keyb list"), strings::KEYBOARD),
        ]
    }
}

impl Screen for Options {
    fn name(&self) -> &'static str {
        "options"
    }

    fn pages(&self) -> Vec<&'static str> {
        vec!["background", "Page settings"]
    }

    fn enter(&mut self, cx: &mut ScreenCtx<'_>, _again: bool) {
        profile_line(cx);
        // OpenSH's controls page (ours: the original has no key remapping).
        super::super::controls::add_open_button(cx);
        super::super::controls::show_items(cx, false);
        let label = cx.string(super::super::own::CONTROLS_BUTTON);
        cx.state
            .set_text(ItemId(super::super::controls::OPEN_BUTTON), label);
        // OpenSH's graphics page (ours: graphics settings of our own renderer).
        super::super::graphics::add_open_button(cx);
        super::super::graphics::show_items(cx, false);
        let label = cx.string(super::super::own::GRAPHICS_BUTTON);
        cx.state
            .set_text(ItemId(super::super::graphics::OPEN_BUTTON), label);
        // OpenSH's mod options page (ours: the original's packs bring their own launcher).
        super::super::mod_options::add_open_button(cx);
        super::super::mod_options::show_items(cx, false);
        // OpenSH's Advanced realism page (ours: the fidelity setting, the data set's pack
        // options and OpenSH's extras).
        super::super::advanced_realism::add_open_button(cx);
        super::super::advanced_realism::show_items(cx, false);
        let settings = cx.data.settings.clone();
        let codes = [
            &settings.languages.text,
            &settings.languages.voice,
            &settings.languages.keyboard,
        ];
        // Only the languages the set has (a set without any: all three, as before).
        let vfs = &cx.ui.vfs;
        self.offered = [
            opensh_assets::language::text_languages(vfs),
            opensh_assets::language::voice_languages(vfs),
            opensh_assets::language::keyboard_languages(vfs),
        ]
        .map(|l| {
            if l.is_empty() {
                LANGUAGE_CODES.to_vec()
            } else {
                l
            }
        });
        for (((id, first), code), offered) in Self::selectors(cx)
            .into_iter()
            .zip(codes)
            .zip(&self.offered)
        {
            let Some(id) = id else { continue };
            let rows = offered
                .iter()
                .filter_map(|c| LANGUAGE_CODES.iter().position(|l| l == c))
                .map(|i| cx.string(first + i as u32))
                .collect();
            cx.state.set_rows(id, rows);
            // A language the set lacks shows as the one used instead: English, else the
            // first offered.
            let sel = [language::code(code), Some(language::ENGLISH)]
                .into_iter()
                .flatten()
                .find_map(|c| offered.iter().position(|o| *o == c))
                .unwrap_or(0);
            cx.state.select_row(id, Some(sel), 1);
        }
        // Mid-mission the text language is greyed: the HUD's texts are loaded at the
        // mission's start (the voice language changes at once; the keyboard's is stored).
        if let Some(id) = Self::selectors(cx)[0].0 {
            cx.state.set_enabled(id, !cx.data.game_running);
        }
        self.edit = Some(settings);
    }

    fn event(&mut self, cx: &mut ScreenCtx<'_>, event: &UiEvent) -> Nav {
        match *event {
            UiEvent::Selected { item, row } => {
                let sel = Self::selectors(cx);
                let Some(slot) = sel.iter().position(|(id, _)| *id == Some(item)) else {
                    return Nav::Stay;
                };
                let Some(code) = self.offered[slot].get(row).map(|c| c.to_string()) else {
                    return Nav::Stay;
                };
                if let Some(e) = self.edit.as_mut() {
                    let l = &mut e.languages;
                    *[&mut l.text, &mut l.voice, &mut l.keyboard][slot] = code;
                }
                Nav::Stay
            }
            UiEvent::Clicked(id) if id.0 == super::super::controls::OPEN_BUTTON => {
                Nav::Push(Box::new(super::super::controls::Controls::default()))
            }
            UiEvent::Clicked(id) if id.0 == super::super::graphics::OPEN_BUTTON => {
                Nav::Push(Box::new(super::super::graphics::Graphics::default()))
            }
            UiEvent::Clicked(id) if id.0 == super::super::mod_options::OPEN_BUTTON => {
                Nav::Push(Box::new(super::super::mod_options::ModOptions::default()))
            }
            UiEvent::Clicked(id) if id.0 == super::super::advanced_realism::OPEN_BUTTON => {
                Nav::Push(Box::new(
                    super::super::advanced_realism::AdvancedRealism::default(),
                ))
            }
            UiEvent::Clicked(id) => match text_of(cx, id) {
                Some(strings::VIDEO) => Nav::Push(Box::new(Video::default())),
                Some(strings::SOUND) => Nav::Push(Box::new(Sound::default())),
                Some(strings::APPLY) => {
                    if let Some(e) = &self.edit {
                        let mut s = cx.data.settings.clone();
                        s.languages = e.languages.clone();
                        cx.data.settings = s.clone();
                        cx.emit(Action::SettingsChanged(s));
                    }
                    Nav::Stay
                }
                _ => Nav::Stay,
            },
            _ => Nav::Stay,
        }
    }
}

/// The in-game options dialog (the layout's `Page Ingame Options`: `Game options` with the
/// button "Reset default action", `Multiplayer options` with two check boxes, OK and
/// Cancel), over the porthole scene: what OPTIONS opens while a mission runs (as the
/// original; the observer, 2026-12-12). "Reset default action" wipes the contact dialog's
/// saved answers for every kind at once (`[Spotting]`); OK and Cancel close it. The
/// multiplayer group is hidden (no multiplayer; ours). OpenSH adds one button the layout
/// lacks, "Options" ([`FULL_OPTIONS_BUTTON`], beside the reset button, styled like it),
/// opening the full settings ([`Options`]) with what cannot change mid-mission greyed.
#[derive(Debug, Default)]
pub struct GameOptions;

/// Item id of the added "Options" button (free in the three data sets).
pub const FULL_OPTIONS_BUTTON: u32 = 0x3D01_0002;

impl GameOptions {
    /// Adds the "Options" button under `Game options`, a copy of the reset button moved
    /// to its right (once per interface).
    pub(super) fn add_full_options(cx: &mut ScreenCtx<'_>) {
        let tree = &cx.ui.tree;
        if tree.node(ItemId(FULL_OPTIONS_BUTTON)).is_some() {
            return;
        }
        let Some(reset) = cx.item_by_text(strings::RESET_DEFAULT_ACTION, Some(ItemKind::Button))
        else {
            return;
        };
        let Some(node) = tree.node(reset) else {
            return;
        };
        let mut item = tree.layout.items[node].clone();
        item.id = ItemId(FULL_OPTIONS_BUTTON);
        item.name = Some("Full options".into());
        item.text = Some(strings::FULL_OPTIONS);
        item.tooltip_text = None;
        if let Some(p) = item.pos.as_mut() {
            p.x += p.w + 10.0;
            p.w = p.w.min(200.0);
        }
        cx.ui.tree.push_item(item);
    }
}

impl Screen for GameOptions {
    fn name(&self) -> &'static str {
        "game options"
    }

    fn pages(&self) -> Vec<&'static str> {
        vec!["background", "Page Ingame Options"]
    }

    fn enter(&mut self, cx: &mut ScreenCtx<'_>, _again: bool) {
        Self::add_full_options(cx);
        let options: Vec<ItemId> = cx.items_named("Multiplayer options").collect();
        for id in options {
            cx.state.set_visible(id, false);
        }
    }

    fn event(&mut self, cx: &mut ScreenCtx<'_>, event: &UiEvent) -> Nav {
        let UiEvent::Clicked(id) = event else {
            return Nav::Stay;
        };
        if id.0 == FULL_OPTIONS_BUTTON {
            return Nav::Push(Box::new(Options::default()));
        }
        match text_of(cx, *id) {
            Some(strings::RESET_DEFAULT_ACTION) => {
                let mut s = cx.data.settings.clone();
                s.spotting = Default::default();
                cx.data.settings = s.clone();
                cx.emit(Action::SettingsChanged(s));
                Nav::Stay
            }
            Some(strings::OK | strings::CANCEL) => Nav::Pop,
            _ => Nav::Stay,
        }
    }
}
