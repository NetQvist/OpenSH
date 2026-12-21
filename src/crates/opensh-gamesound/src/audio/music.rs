//! The music: the menu track, the situation music from [`crate::music`], silent above
//! [`MUSIC_MAX_COMPRESSION`].

use super::*;

/// The music player and its situation.
#[derive(Debug)]
pub(super) struct MusicState {
    /// The player (`None`: the data has no music, or no music asked for).
    pub(super) player: Option<MusicPlayer>,
    pub(super) director: MusicDirector,
}

impl GameAudio {
    /// The menu music file: the sound table's `Menu.Music.Track1` (`notes/formats/
    /// music-cfg.md`), resolved in the data.
    pub fn menu_track(&self) -> Option<String> {
        let bank = self.audio.bank();
        let def = bank.get(MENU_TRACK)?;
        def.path.clone().or_else(|| {
            tracing::warn!("{MENU_TRACK}: no file");
            None
        })
    }

    /// The front end opens: every game sound stops (the music too unless the menu track
    /// replaces it) and the menu track plays, looping, at full level while what played falls
    /// away (`MusicPlayer::play_file`).
    pub fn enter_menu(&mut self) {
        self.stop_everything(0.3);
        // Off the headphones: the music bus comes back for the menu track.
        if self.headphones.worn.take().is_some() {
            self.apply_buses(0.3);
            if let Some(m) = self.music.player.as_mut() {
                m.reset_headphones();
            }
        }
        self.run.paused = true;
        let track = self.menu_track();
        let Some(music) = self.music.player.as_mut() else {
            return;
        };
        // The menu track at full volume (a game left above the music's compression limit
        // had silenced the player), and no situation music coming back over it.
        music.set_volume(1.0);
        music.clear_situation();
        if music.current_track() == track.as_deref() && music.is_playing() {
            return;
        }
        match track {
            Some(path) => {
                if let Err(e) = music.play_file(&mut self.audio, &path, true) {
                    tracing::warn!("menu music {path}: {e}");
                }
            }
            // Out over the music file's `FadeTime`, as the player's own changes fade.
            None => {
                let fade = music.config().general.fade_time.max(0.05);
                music.stop(&mut self.audio, fade);
            }
        }
    }

    /// Per-frame update while a menu or loading screen shows: the mix and the music only.
    pub fn update_menu(&mut self, dt: f32) {
        self.audio.update(dt);
        if let Some(m) = self.music.player.as_mut() {
            m.update(&mut self.audio, dt);
        }
    }

    /// The music situation asked for last and the current piece, if music plays.
    pub fn music_state(&mut self, snap: &Snapshot, time: f64) -> (Situation, Option<String>) {
        let s = self.music.director.situation(snap, time);
        let track = self
            .music
            .player
            .as_ref()
            .and_then(|m| m.current_track().map(str::to_string));
        (s, track)
    }

    /// The music: the mission's first track from `BEGIN` (at the director's first call),
    /// then the situation from the director, silent above [`MUSIC_MAX_COMPRESSION`]; the
    /// track rises again when the headphones come off; after [`Audio::update`].
    pub(super) fn update_music(&mut self, frame: &AudioFrame, dt: f32) {
        let Some(music) = self.music.player.as_mut() else {
            return;
        };
        if self.music.director.take_start() {
            music.begin_mission();
        }
        music.set_headphones(self.headphones.worn.is_some());
        let situation = self.music.director.situation(frame.snapshot, frame.time);
        music.set_situation(situation);
        // A record on the gramophone holds the situation music (*ours*).
        music.set_volume(
            if frame.compression > MUSIC_MAX_COMPRESSION || self.gramophone.playing() {
                0.0
            } else {
                1.0
            },
        );
        music.update(&mut self.audio, dt);
    }
}

/// A situation director whose Joy and battle holds last the music's minimum play time
/// (`MinDuration`, at least `FadeTime` + 4 s; [`crate::music::DEFAULT_VICTORY_HOLD`] without
/// music).
pub(super) fn new_director(player: Option<&MusicPlayer>) -> MusicDirector {
    MusicDirector::new(player.map_or(crate::music::DEFAULT_VICTORY_HOLD, |m| {
        f64::from(opensh_audio::music::effective_min_duration(
            &m.config().general,
        ))
    }))
}

/// The music player over the data's `Music/music.cfg`; `None` (logged) without one. A file
/// that lists no track in any situation gives a silent player (logged by
/// [`MusicPlayer::new`]).
pub(super) fn load_music(bank: &SoundBank, seed: u64) -> Option<MusicPlayer> {
    let path = bank.resolve("Music/music.cfg")?;
    let bytes = bank.read_file(&path)?;
    match MusicConfig::parse(&bytes) {
        Ok(cfg) => Some(MusicPlayer::new(cfg, seed ^ 0x6D75_5349)),
        Err(e) => {
            tracing::warn!("no music: {e}");
            None
        }
    }
}
