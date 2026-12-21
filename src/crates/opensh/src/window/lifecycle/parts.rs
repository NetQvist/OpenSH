use super::*;

impl Game {
    /// Writes the window's parts of a patrol save (`crate::saves`): the maps' drawings,
    /// the message log, radio page and captain's log, the notepad and the TDC panel's
    /// selection, the station and camera, the crew's reaction clocks and, with the game's
    /// `sound`, the crew's reports still waiting to be said.
    pub(in crate::window) fn save_parts(
        &self,
        doc: &mut opensh_save::SaveDoc,
        sound: Option<&GameAudio>,
    ) {
        use crate::saves;
        doc.put_value(saves::MAP_SECTION, saves::save_map(&self.map));
        if let Some(s) = sound {
            doc.put_value(
                saves::SPEECH_SECTION,
                saves::save_speech(&s.speech_snapshot()),
            );
        }
        let log = saves::save_log(&self.log, &self.hud.radio, &self.hud.captains_log);
        doc.put_value(saves::LOG_SECTION, log);
        let notepad = saves::save_notepad(&self.attack.notepad, &self.fire);
        doc.put_value(saves::NOTEPAD_SECTION, notepad);
        let view = saves::save_view(self.station(), &self.view);
        doc.put_value(saves::VIEW_SECTION, view);
        doc.put_value(saves::CREW_SECTION, saves::save_crew(&self.scene.crews));
        doc.put_value(saves::MARKS_SECTION, self.scene.marks.save());
    }

    /// Restores what [`Self::save_parts`] wrote into the game just made from a save (a
    /// part that does not read is logged and left as at a mission start); the crew's
    /// waiting reports go into the game's `sound`.
    pub(in crate::window) fn load_parts(
        &mut self,
        doc: &opensh_save::SaveDoc,
        sound: Option<&mut GameAudio>,
    ) {
        use crate::saves;
        // Made from a save: past any port the patrol left from (`autosave.rs`).
        self.autosave.loaded();
        if let Some(s) = doc.get(saves::MAP_SECTION)
            && let Err(e) = saves::load_map(&mut self.map, s)
        {
            tracing::warn!("map drawings of the save not restored: {e}");
        }
        // A save without the waiting reports: none wait.
        if let (Some(s), Some(sound)) = (doc.get(saves::SPEECH_SECTION), sound) {
            match saves::load_speech(s) {
                Ok(snapshot) => sound.restore_speech(&snapshot),
                Err(e) => tracing::warn!("waiting crew reports of the save not restored: {e}"),
            }
        }
        if let Some(s) = doc.get(saves::LOG_SECTION) {
            match saves::load_log(
                &mut self.log,
                &mut self.hud.radio,
                &mut self.hud.captains_log,
                s,
            ) {
                // The career board's radio lines and log entries, and the kills so far, are
                // in the restored lists already.
                Ok(()) => {
                    self.mission_log.kills = None;
                    if let Some(b) = self.board.as_mut() {
                        b.mark_seen();
                    }
                }
                Err(e) => tracing::warn!("message log of the save not restored: {e}"),
            }
        }
        if let Some(s) = doc.get(saves::NOTEPAD_SECTION)
            && let Err(e) = saves::load_notepad(&mut self.attack.notepad, &mut self.fire, s)
        {
            tracing::warn!("notepad of the save not restored: {e}");
        }
        // A save without the hull marks: the hulls start clean.
        if let Some(s) = doc.get(saves::MARKS_SECTION)
            && let Err(e) = self.scene.marks.load(s)
        {
            tracing::warn!("hull marks of the save not restored: {e}");
        }
        // A save without the crew's clocks: the crew starts calm.
        if let Some(s) = doc.get(saves::CREW_SECTION)
            && let Err(e) = saves::load_crew(&mut self.scene.crews, s)
        {
            tracing::warn!("crew reaction clocks of the save not restored: {e}");
        }
        if let Some(s) = doc.get(saves::VIEW_SECTION) {
            if let Some(station) = saves::saved_station(s) {
                self.set_station(station);
            }
            let mut view = self.view.clone();
            match saves::load_view(&mut view, s) {
                Ok(()) => self.view = view,
                Err(e) => tracing::warn!("view of the save not restored: {e}"),
            }
        }
        self.hud.dirty = true;
    }

    /// The debriefing page's model as the mission stands (`None` without a script).
    pub(in crate::window) fn mission_summary(
        &self,
    ) -> Option<opensh_ui::screens::debrief::DebriefModel> {
        self.debriefing().as_ref().map(crate::menu::debrief_model)
    }

    /// The mission's debriefing with the time played up to the shown tick (the simulation
    /// sends one only when the script changes, `crate::sim_thread::Published::mission`).
    pub(in crate::window) fn debriefing(&self) -> Option<opensh_sim::mission::debrief::Debriefing> {
        let d = self.mission.as_deref()?;
        Some(match self.link.latest() {
            Some(s) => d.at(s.tick),
            None => d.clone(),
        })
    }

    /// The debriefing to open now: the boat was lost [`LOST_DEBRIEF_DELAY`] ago (once).
    pub(in crate::window) fn lost_debrief(
        &mut self,
    ) -> Option<opensh_ui::screens::debrief::DebriefModel> {
        use opensh_sim::mission::script::EndReason;
        let d = self.mission.as_deref()?;
        if d.end != Some(EndReason::BoatLost) {
            return None;
        }
        let now = Instant::now();
        let (since, shown) = self.lost_seen.get_or_insert((now, false));
        if *shown || now - *since < LOST_DEBRIEF_DELAY {
            return None;
        }
        *shown = true;
        let mut model = crate::menu::debrief_model(d);
        model.lost = Some(self.loss.cause());
        Some(model)
    }

    /// The game behind the boat-lost results page: the ship camera on the wreck, circling
    /// it; the simulation goes on (the observed page lies over the live scene).
    pub(in crate::window) fn show_wreck(&mut self) {
        self.input.end_drag();
        self.view.enter_ship();
        self.view.ship_surface = true;
        self.behind_page = true;
    }
}
