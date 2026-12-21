use super::*;

impl Shell {
    /// New settings from the options pages: sound volumes, the display and graphics
    /// options (`display.rs`; all at once but the MSAA count), the menu texts; saved to the
    /// settings file. Realism and the game rules (the fidelity setting) apply at the next
    /// new mission, patrol or career (the launch carries the realism, `Launch::load_with`
    /// the fidelity; a running game and a loaded save keep theirs), and a lobby this
    /// machine hosts takes the game rules at once; particle density applies at once, the
    /// keyboard language too (the key table is read again), "crew look at you" (the
    /// viewer attention, outside and in the rooms), and the interface scale and text size
    /// (the HUD's here, the menus' through the front end).
    pub(in crate::window) fn apply_settings(&mut self, s: Settings) {
        if let Some(sound) = self.sound.as_mut() {
            let mut o = crate::config::audio_options(&s);
            if self.args.mute {
                o.master = 0.0;
            }
            sound.set_options(o);
            if s.languages.voice != self.settings.languages.voice {
                sound.set_voice_language(german_voice(&s));
            }
        }
        if let Some(g) = self.game.as_mut() {
            g.scene.event_cam_option = s.video.event_camera;
            g.scene.crews.set_attention(s.video.crew_look);
            g.scene.interiors.set_crew_attention(s.video.crew_look);
            g.scene.underwater_visibility = s.video.graphics.underwater_visibility;
            g.scene
                .interiors
                .set_flood_water(s.video.graphics.flood_water);
            g.map.attack_aids = s.maps.attack_aids;
            if let Some(h) = g.hud.ghud.as_mut() {
                h.set_interface(s.interface);
            }
            g.hud.teach.on = s.teaching.overlays;
            g.apply_debug_options(&s.debug);
            // "Reset default action" (options) reaches the running game.
            g.spotting.set_defaults(s.spotting);
        }
        self.apply_display(&s.video);
        if let Some(f) = self.front.as_mut() {
            f.apply_settings(&s);
        }
        self.apply_effects_quality(&s);
        if let Some(n) = self.net.as_mut() {
            n.set_rules(crate::net_game::lobby::settings_rules(&s.fidelity));
        }
        let keys_changed = s.languages.keyboard != self.settings.languages.keyboard;
        self.settings = s;
        if keys_changed {
            self.reload_keys();
        }
        if let Some(path) = &self.config
            && let Err(e) = crate::config::save(path, &self.settings)
        {
            tracing::warn!("{e:#}");
        }
    }

    /// The running game and the controls page take the key table again (keyboard
    /// language or `keys.ini` changed).
    pub(in crate::window) fn reload_keys(&mut self) {
        let map = self.key_map();
        if let Some(f) = self.front.as_mut() {
            f.stack.data.keys = map.rows();
        }
        self.modes.museum_keys = map.key_names("museum_camera");
        if let Some(g) = self.game.as_mut() {
            g.input.keymap = map;
        }
    }

    /// The controls page's new keys: `keys.ini` beside the settings file is rewritten
    /// (other lines kept) and the key table read again.
    pub(in crate::window) fn save_keys(&mut self, changed: Vec<(String, Option<Vec<String>>)>) {
        let Some(path) = crate::keymap::overrides_path(self.config.as_deref()) else {
            tracing::warn!("no settings folder: the keys are not saved");
            return;
        };
        let old = crate::keymap::read_overrides(&path).unwrap_or_default();
        let changed: Vec<_> = changed
            .into_iter()
            .map(|(name, keys)| {
                let keys = keys.map(|k| {
                    k.iter()
                        .filter_map(|n| crate::keymap::parse_binding(n))
                        .collect()
                });
                (name, keys)
            })
            .collect();
        let text = crate::keymap::write_overrides(&old, &changed);
        match opensh_save::write_atomic(&path, &text) {
            Ok(()) => tracing::info!("keys saved to {}", path.display()),
            Err(e) => tracing::warn!("writing {}: {e:#}", path.display()),
        }
        self.reload_keys();
    }

    /// The video options that scale the effects: particle density (0-100 %, at least 10 %).
    pub(in crate::window) fn apply_effects_quality(&mut self, s: &Settings) {
        let mut fx = self.renderer.effects_settings();
        fx.particle_density = s.video.particle_density as f32 / 100.0;
        self.renderer.set_effects_settings(fx);
    }
}
