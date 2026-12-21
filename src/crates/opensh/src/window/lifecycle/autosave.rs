//! The running game's autosaves, the quick-save and quick-load keys and an ironman career's
//! save on leaving (`documentation/game/saving.md`, "Autosaves", "Quick save and quick
//! load", "Ironman careers"; where each save goes: `crate::saves::SaveTarget`).
//!
//! [`AutosaveWatch`] says when an autosave is due, from what the game shows each frame: the
//! game time (the simulation's clock, so time compression and pauses count as the game
//! does, never the wall clock), the boat's place and whether she is docked. The points:
//! - **leaving port**: a career patrol that starts in port, once the boat is
//!   `LEFT_START_M` from where the patrol started (the distance at which a home port
//!   starts offering to dock again), and every time the boat leaves a port she docked at;
//! - **at sea**: every `[Saves] AutosaveHours` game hours since the last autosave point
//!   (or the game's start or load) while the boat is not in port;
//! - **before docking**: as the boat docks at a port where the patrol may end, before the
//!   dock prompt opens.
//!
//! Nothing is written while saving is not allowed ([`Game::may_save`], [`Shell::may_save`]):
//! a replay played back, a multiplayer battle, a game without a recorded source or
//! a saves folder, the boat lost, or a career patrol that has ended. A point reached then
//! waits (the timer) or passes (a port left or reached).

use super::*;
use crate::saves::SaveTarget;
use crate::window::shell::Shell;

/// An autosave point ([`AutosaveWatch::observe`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::window) enum AutosavePoint {
    /// The boat left port.
    LeftPort,
    /// The hours at sea since the last autosave point have passed.
    AtSea,
    /// The boat docks at a port.
    Docking,
}

/// What the autosave watch sees in one frame.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(in crate::window) struct AutosaveLook {
    /// Game time, seconds (the simulation's clock).
    pub(in crate::window) at: f64,
    /// The boat's place, mission frame (m).
    pub(in crate::window) position: glam::DVec3,
    /// The boat is docked at a port.
    pub(in crate::window) docked: bool,
    /// Saving is allowed now.
    pub(in crate::window) allowed: bool,
}

/// When the running game writes its autosaves (the module docs).
#[derive(Debug, Clone, PartialEq)]
pub(in crate::window) struct AutosaveWatch {
    /// Where the patrol started (a career patrol from port, before the boat left it).
    start: Option<glam::DVec3>,
    /// The boat has left the port the game started in (a game that starts at sea, or was
    /// made from a save, has).
    left_port: bool,
    /// Docked at the last look (`None`: no look yet).
    docked: Option<bool>,
    /// Game time of the last autosave point, or of the first look.
    last: Option<f64>,
}

impl AutosaveWatch {
    /// The watch of a new game; `from_port`: it starts in port (a career patrol).
    pub(in crate::window) fn new(from_port: bool) -> Self {
        AutosaveWatch {
            start: None,
            left_port: !from_port,
            docked: None,
            last: None,
        }
    }

    /// The game was made from a save: whatever port the patrol left from is behind (a port
    /// the save lies docked at is left as any other).
    pub(in crate::window) fn loaded(&mut self) {
        self.left_port = true;
        self.start = None;
    }

    /// One frame's look; `every_s`: game seconds at sea between two autosaves. The point due
    /// now, if any (only when saving is allowed: a timer point waits for it, a port left or
    /// reached meanwhile passes).
    pub(in crate::window) fn observe(
        &mut self,
        look: AutosaveLook,
        every_s: f64,
    ) -> Option<AutosavePoint> {
        let last = *self.last.get_or_insert(look.at);
        let was_docked = self.docked.replace(look.docked);
        let point = match (was_docked, look.docked) {
            (Some(false), true) => Some(AutosavePoint::Docking),
            (Some(true), false) => {
                self.left_port = true;
                Some(AutosavePoint::LeftPort)
            }
            (_, true) => None,
            (_, false) if !self.left_port => {
                let start = *self.start.get_or_insert(look.position);
                let d = look.position - start;
                let away = d.x.hypot(d.z) > crate::campaign::world::LEFT_START_M;
                if away {
                    self.left_port = true;
                }
                away.then_some(AutosavePoint::LeftPort)
            }
            (_, false) => (look.at - last >= every_s).then_some(AutosavePoint::AtSea),
        };
        let point = point.filter(|_| look.allowed)?;
        self.last = Some(look.at);
        Some(point)
    }
}

impl Game {
    /// Saving this game is allowed now: not a replay played back nor a multiplayer battle,
    /// the boat afloat and not lost, a career patrol still going.
    pub(in crate::window) fn may_save(&self) -> bool {
        let afloat = self.link.latest().is_some_and(|snap| {
            snap.player
                .as_ref()
                .and_then(|p| snap.unit(p.id))
                .is_some_and(|u| u.alive)
        });
        afloat
            && !self.link.sim.is_playing()
            && !self.link.sim.is_net()
            && self.lost_seen.is_none()
            && !self.behind_page
            && self.board.as_ref().is_none_or(|b| b.ongoing())
    }

    /// What the autosave watch sees now (`None`: no snapshot or no boat yet).
    fn autosave_look(&self, allowed: bool) -> Option<AutosaveLook> {
        let snap = self.link.latest()?;
        let boat = snap.player.as_ref().and_then(|p| snap.unit(p.id))?;
        Some(AutosaveLook {
            at: snap.tick.seconds(),
            position: boat.position,
            docked: self.board.as_ref().is_some_and(|b| b.docked().is_some()),
            allowed,
        })
    }
}

impl Shell {
    /// Saving the running game is allowed now: it has a recorded source, there is a
    /// saves folder, and the game allows it ([`Game::may_save`]).
    fn may_save(&self) -> bool {
        self.source.is_some()
            && self.game.as_ref().is_some_and(Game::may_save)
            && crate::saves::saves_dir(self.config.as_deref()).is_some()
    }

    /// The running game is a career patrol (only a career can be an ironman one).
    fn career_game(&self) -> bool {
        matches!(self.source, Some(crate::saves::Source::Career))
    }

    /// One game frame's look for the autosaves: when a point is due, the next rotating
    /// autosave (`[Saves] Autosave`), or with autosaves off an ironman career's one save.
    pub(in crate::window) fn autosave_frame(&mut self) {
        let allowed = self.may_save();
        let options = self.settings.saves;
        let Some(game) = self.game.as_mut() else {
            return;
        };
        let Some(look) = game.autosave_look(allowed) else {
            return;
        };
        let every = f64::from(options.hours.max(1)) * 3600.0;
        let Some(point) = game.autosave.observe(look, every) else {
            return;
        };
        let target = if options.autosave {
            SaveTarget::Auto {
                slots: options.slots as usize,
            }
        } else if self.career_game() {
            SaveTarget::IronmanOnly
        } else {
            return;
        };
        tracing::info!(?point, "autosave point");
        let _ = self.save_to(&target);
    }

    /// Saves the running game to `target` (`crate::saves::SaveTarget`); the result goes to
    /// the game's message log ("Game saved successfully!", the autosave's or the ironman
    /// save's own line, or "Save failed!" with the reason) and the log file.
    pub(in crate::window) fn save_to(
        &mut self,
        target: &SaveTarget,
    ) -> Result<std::path::PathBuf, String> {
        /// Saved, save failed (menu strings).
        const SAVED: u32 = 3022;
        const FAILED: u32 = 3023;
        use opensh_ui::format::{Arg, format};
        use opensh_ui::screens::own;
        let result = self.write_save(target);
        let text = match &result {
            Ok(Some(placed)) => {
                tracing::info!("game saved: {}", placed.path.display());
                let name = placed
                    .path
                    .file_stem()
                    .map(|s| s.to_string_lossy().into_owned())
                    .unwrap_or_default();
                let line = |id: u32| format(&self.menu_string(id), &[Arg::from(&name)]);
                if placed.ironman {
                    line(own::IRONMAN_SAVED)
                } else if matches!(target, SaveTarget::Auto { .. }) {
                    line(own::AUTOSAVED)
                } else {
                    self.menu_string(SAVED)
                }
            }
            // Nothing to write (not an ironman career): no line.
            Ok(None) => return Err("nothing to save".to_string()),
            Err(e) => {
                tracing::warn!("save: {e}");
                format!("{} {e}", self.menu_string(FAILED))
            }
        };
        self.game_line(text);
        result.map(|p| p.map(|p| p.path).unwrap_or_default())
    }

    /// A line in the running game's message log.
    fn game_line(&mut self, text: String) {
        if let Some(g) = self.game.as_mut()
            && let Some(tick) = g.link.latest().map(|s| s.tick)
        {
            g.log.push(tick, text);
            g.hud.dirty = true;
        }
    }

    /// The `Quick_save` key: the running game to the quick save (an ironman career's to
    /// its one save), the result in the message log.
    pub(in crate::window) fn quick_save(&mut self) {
        if !self.may_save() {
            /// Save failed (menu string).
            const FAILED: u32 = 3023;
            let text = format!(
                "{} {}",
                self.menu_string(FAILED),
                self.menu_string(opensh_ui::screens::own::CANNOT_SAVE_NOW)
            );
            self.game_line(text);
            return;
        }
        let _ = self.save_to(&SaveTarget::Quick);
    }

    /// The `Quick_load` key: loads the quick save as the saved missions page's Load Save
    /// does (`Shell::load_saved`: checked first, the later saves of its run discarded only
    /// once the loaded game runs); a refused load leaves the running game, with the reason
    /// in its message log.
    pub(in crate::window) fn quick_load(&mut self) {
        let Some(dir) = crate::saves::saves_dir(self.config.as_deref()) else {
            return;
        };
        let path = crate::saves::save_path(&dir, crate::saves::QUICK_SAVE);
        if !path.is_file() {
            let text = self.menu_string(opensh_ui::screens::own::NO_QUICK_SAVE);
            self.game_line(text);
            return;
        }
        let saves = opensh_ui::screens::saves::list_saves(&dir);
        let discard = saves
            .iter()
            .position(|s| s.path.file_name() == path.file_name())
            .map(|i| opensh_ui::screens::saves::later_in_run(&saves, i, &crate::saves::run_of))
            .unwrap_or_default();
        if let Err(reason) = self.load_saved(&path, discard) {
            /// "Error while loading the saved game!" (menu string).
            const LOAD_ERROR: u32 = 3026;
            let text = format!("{} {reason}", self.menu_string(LOAD_ERROR));
            self.game_line(text);
        }
    }

    /// Leaving the running game (the window closes, another game or a save loads): an
    /// ironman career's one save is written first, while saving is allowed. Nothing for
    /// another game.
    pub(in crate::window) fn ironman_exit_save(&mut self) {
        if !self.career_game() || !self.may_save() {
            return;
        }
        match self.write_save(&SaveTarget::IronmanOnly) {
            Ok(Some(placed)) => {
                tracing::info!("ironman career saved on leaving: {}", placed.path.display())
            }
            Ok(None) => {}
            Err(e) => tracing::warn!("ironman career's save on leaving: {e}"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const HOUR: f64 = 3600.0;

    fn look(at: f64, x: f64, docked: bool) -> AutosaveLook {
        AutosaveLook {
            at,
            position: glam::DVec3::new(x, 0.0, 0.0),
            docked,
            allowed: true,
        }
    }

    /// The timer counts the game's clock: frames at one game time never reach it, however
    /// many; the game hours do.
    #[test]
    fn the_timer_at_sea_fires_on_game_time_not_wall_time() {
        let mut w = AutosaveWatch::new(false);
        for _ in 0..10_000 {
            assert_eq!(w.observe(look(100.0, 0.0, false), 6.0 * HOUR), None);
        }
        assert_eq!(
            w.observe(look(100.0 + 5.9 * HOUR, 0.0, false), 6.0 * HOUR),
            None
        );
        assert_eq!(
            w.observe(look(100.0 + 6.0 * HOUR, 0.0, false), 6.0 * HOUR),
            Some(AutosavePoint::AtSea)
        );
        // From that point on: the next one 6 game hours later.
        assert_eq!(
            w.observe(look(100.0 + 11.0 * HOUR, 0.0, false), 6.0 * HOUR),
            None
        );
        assert_eq!(
            w.observe(look(100.0 + 12.0 * HOUR, 0.0, false), 6.0 * HOUR),
            Some(AutosavePoint::AtSea)
        );
    }

    /// A career patrol from port: the first point as the boat is clear of the start, then
    /// before docking and on leaving again; no timer while docked.
    #[test]
    fn leaving_port_and_docking_are_points() {
        let away = crate::campaign::world::LEFT_START_M;
        let every = 6.0 * HOUR;
        let mut w = AutosaveWatch::new(true);
        assert_eq!(w.observe(look(0.0, 0.0, false), every), None);
        // Hours in the harbour before leaving: no timer.
        assert_eq!(w.observe(look(7.0 * HOUR, away * 0.5, false), every), None);
        assert_eq!(
            w.observe(look(8.0 * HOUR, away + 1.0, false), every),
            Some(AutosavePoint::LeftPort)
        );
        assert_eq!(w.observe(look(9.0 * HOUR, 0.0, false), every), None);
        assert_eq!(
            w.observe(look(10.0 * HOUR, 0.0, true), every),
            Some(AutosavePoint::Docking)
        );
        assert_eq!(
            w.observe(look(30.0 * HOUR, 0.0, true), every),
            None,
            "docked"
        );
        assert_eq!(
            w.observe(look(31.0 * HOUR, 0.0, false), every),
            Some(AutosavePoint::LeftPort)
        );
        // A game made from a save is past its start: no point for the distance.
        let mut l = AutosaveWatch::new(true);
        l.loaded();
        assert_eq!(l.observe(look(0.0, 0.0, false), every), None);
        assert_eq!(l.observe(look(HOUR, away * 3.0, false), every), None);
        // A game that starts at sea has only the timer.
        let mut m = AutosaveWatch::new(false);
        assert_eq!(m.observe(look(0.0, 0.0, false), every), None);
        assert_eq!(m.observe(look(HOUR, away * 3.0, false), every), None);
    }

    /// While saving is not allowed nothing is due: the timer waits for it, a port reached
    /// meanwhile passes.
    #[test]
    fn no_autosave_while_saving_is_not_allowed() {
        let every = 6.0 * HOUR;
        let forbidden = |at, docked| AutosaveLook {
            allowed: false,
            ..look(at, 0.0, docked)
        };
        let mut w = AutosaveWatch::new(false);
        assert_eq!(w.observe(look(0.0, 0.0, false), every), None);
        assert_eq!(w.observe(forbidden(7.0 * HOUR, false), every), None);
        assert_eq!(
            w.observe(forbidden(8.0 * HOUR, true), every),
            None,
            "docking"
        );
        assert_eq!(
            w.observe(forbidden(9.0 * HOUR, false), every),
            None,
            "leaving"
        );
        assert_eq!(
            w.observe(look(10.0 * HOUR, 0.0, false), every),
            Some(AutosavePoint::AtSea),
            "the timer waited"
        );
    }
}
