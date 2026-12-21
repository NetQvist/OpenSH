use super::*;

/// The largest time compressions by situation (`Main.cfg [TIME COMPRESSION]` keys).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CompressionLimits {
    /// `EnemyDetected`: a contact on an enemy ship or submarine.
    pub enemy_detected: u32,
    /// `AirEnemyDetected`: a contact on an enemy aircraft.
    pub air_enemy_detected: u32,
    /// `CriticalDamage`: the boat damaged (any hull damage, *guess*), held while damage
    /// goes on (`crate::compression_watch::critical_damage`).
    pub critical_damage: u32,
    /// `CrewEfficiency`: a station worn out (`crate::compression_watch::crew_exhausted`).
    pub crew_efficiency: u32,
    /// `LandProximity`: land or shallows close to the boat (`crate::compression_watch`).
    pub land_proximity: u32,
    /// `HunterState`: an enemy holds the boat on its sensors or hunts her
    /// (`crate::compression_watch`).
    pub hunter_state: u32,
    /// `PrayState`: an escort hunts the boat or depth charges fall
    /// (`crate::compression_watch::prayed_on`).
    pub pray_state: u32,
    /// `RadioReport`: a radio contact report about something near the boat drops
    /// compression to this, as do a reached depth and a mission status change.
    pub radio_report: u32,
    /// `SoundEffects`: above it no one-shot sound effect starts (loops go on).
    pub sound_effects: u32,
    /// `CharacterAnim`: above it the crew's clips play out and hold and their graphs start
    /// no new ones (`CrewCues::quick`).
    pub character_anim: u32,
    /// `Particles`: above it no particle effect is drawn.
    pub particles: u32,
    /// `3DRender`: while a 3D view shows (more is allowed only on the navigation map).
    pub render_3d: u32,
    /// `Maximum`: the highest compression of the data's levels; above it only the transit
    /// levels ([`Self::transit`], [`Self::top`]).
    pub maximum: u32,
    /// A campaign news message (the campaign's radio messages) drops compression to this:
    /// stock ×1 (*reference*, also the default without the key); `None`: no drop, the
    /// packs (*reference*). Profile `[COMPRESSION RULES] RadioMessage` (a number, or
    /// [`NO_DROP_KEY`]); nearby contact reports keep [`Self::radio_report`].
    pub radio_message: Option<u32>,
    /// Fatigue builds and recovers only at or below this compression: the data's
    /// `3DRender` in every set (twoteam/crew_spec_two_team.md 4.2 (D/A)); `None` (always)
    /// only with the profile's `FatigueUpTo3DRender=false`.
    pub fatigue_max: Option<u32>,
    /// The minimum the player can switch on (the packs' Shift+N, ×128): contacts (ships and
    /// aircraft) and the contact dialog do not drop compression below it while it runs at
    /// or above it (so only on the navigation map). `None`: no such key, stock.
    pub minimum: Option<u32>,
    /// The minimum is switched on (the player's toggle, not a data value).
    pub minimum_on: bool,
    /// The transit levels above [`Self::maximum`] up to [`TRANSIT_MAXIMUM`] are offered: the
    /// game's `transit_compression` switch (`opensh_sim::fidelity::Switch::TransitCompression`,
    /// not a data value). They run only on the navigation map while nothing calls for
    /// attention (`crate::compression_watch::CompressionWatch::transit_ceiling`).
    pub transit: bool,
    /// The contact dialog's compression rules (`None`: every dialog drops to ×1, stock).
    pub dialog: Option<DialogRule>,
}

/// The packs' contact-dialog rule: the first dialog drops compression to ×1; the following
/// ones only cap it at [`DialogRule::later_cap`] (OAE ×128, mod-pack documentation; GWX
/// [`NO_CAP`]: they keep compression), except the aircraft dialog (always ×1), until
/// [`DialogRule::reset_seconds`] after the first. Profile `[COMPRESSION RULES]`
/// `DialogLaterCap` (a number, or [`NO_DROP_KEY`]), `DialogResetHours`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DialogRule {
    /// The cap of a later dialog (OAE ×128; [`NO_CAP`]: none, GWX).
    pub later_cap: u32,
    /// Game seconds after the first dialog when the next drops to ×1 again (6 h).
    pub reset_seconds: u32,
}

/// The profile value of a compression rule that drops nothing (`RadioMessage`,
/// `DialogLaterCap`; any case).
pub const NO_DROP_KEY: &str = "none";
/// [`DialogRule::later_cap`] of a later dialog that does not drop compression at all: no
/// compression lies above it.
pub const NO_CAP: u32 = u32::MAX;
/// [`CompressionLimits::radio_message`] without the profile key: stock's drop to ×1 on a
/// campaign news message (*reference*).
pub const NEWS_DROP: u32 = 1;

/// The highest transit level (×2048, ×4096 and ×8192 continue the data's levels above its
/// `Maximum`, ×1024 in every set; *ours*).
pub const TRANSIT_MAXIMUM: u32 = 8192;

/// `SoundEffects` when neither the data nor the profile gives it (stock's own settings
/// file, `[TIME COMPRESSION] SoundEffects=2`; the packs too).
pub const SOUND_EFFECTS: u32 = 2;
/// `CharacterAnim` when neither the data nor the profile gives it (stock's `CharacterAnim=4`;
/// the packs too).
pub const CHARACTER_ANIM: u32 = 4;
/// `Particles` when neither the data nor the profile gives it (stock's `Particles=8`; the
/// packs ship 32).
pub const PARTICLES: u32 = 8;

impl Default for CompressionLimits {
    /// The simulation's own values and the original's range (×32 off the map, ×1024).
    fn default() -> Self {
        CompressionLimits {
            enemy_detected: opensh_sim::attention::ENEMY_DETECTED,
            air_enemy_detected: opensh_sim::attention::UNDER_ATTACK,
            critical_damage: opensh_sim::attention::DAMAGED,
            crew_efficiency: crate::compression_watch::CREW_EFFICIENCY,
            land_proximity: crate::compression_watch::LAND_PROXIMITY,
            hunter_state: crate::compression_watch::HUNTER_STATE,
            pray_state: crate::compression_watch::PRAY_STATE,
            radio_report: opensh_sim::attention::RADIO_REPORT,
            sound_effects: SOUND_EFFECTS,
            character_anim: CHARACTER_ANIM,
            particles: PARTICLES,
            render_3d: 32,
            maximum: 1024,
            radio_message: Some(NEWS_DROP),
            fatigue_max: None,
            minimum: None,
            minimum_on: false,
            transit: false,
            dialog: None,
        }
    }
}

impl CompressionLimits {
    /// The limits of a data set: the data first, then the profile's stand-ins, else the
    /// defaults ([`profile::time_compression_limit`]); each logged with its source.
    pub fn load(vfs: &Vfs, settings: &ProfileSettings) -> CompressionLimits {
        let d = CompressionLimits::default();
        let get =
            |key: &str, default: u32| match profile::time_compression_limit(vfs, settings, key) {
                Some(r) if r.value >= 1 => {
                    tracing::debug!(
                        "time compression {key} = {} ({})",
                        r.value,
                        source(&r.source)
                    );
                    r.value
                }
                _ => default,
            };
        let limits = CompressionLimits {
            enemy_detected: get("EnemyDetected", d.enemy_detected),
            air_enemy_detected: get("AirEnemyDetected", d.air_enemy_detected),
            critical_damage: get("CriticalDamage", d.critical_damage),
            crew_efficiency: get("CrewEfficiency", d.crew_efficiency),
            land_proximity: get("LandProximity", d.land_proximity),
            hunter_state: get("HunterState", d.hunter_state),
            pray_state: get("PrayState", d.pray_state),
            radio_report: get("RadioReport", d.radio_report),
            sound_effects: get("SoundEffects", d.sound_effects),
            character_anim: get("CharacterAnim", d.character_anim),
            particles: get("Particles", d.particles),
            render_3d: get("3DRender", d.render_3d),
            maximum: get("Maximum", d.maximum),
            ..d
        };
        let rule = |key: &str| {
            settings
                .get_i64(RULES, key)
                .filter(|r| r.value >= 1)
                .inspect(|r| log_value(key, r))
                .and_then(|r| u32::try_from(r.value).ok())
        };
        let limits = CompressionLimits {
            radio_message: match drop_rule(settings, "RadioMessage") {
                DropRule::Missing => d.radio_message,
                DropRule::NoDrop => None,
                DropRule::To(n) => Some(n),
            },
            minimum: rule("MinimumKey"),
            fatigue_max: settings
                .get_bool(RULES, "FatigueUpTo3DRender")
                .inspect(|r| log_value("FatigueUpTo3DRender", r))
                .is_none_or(|r| r.value)
                .then_some(limits.render_3d),
            dialog: match drop_rule(settings, "DialogLaterCap") {
                DropRule::Missing => None,
                DropRule::NoDrop => Some(NO_CAP),
                DropRule::To(n) => Some(n),
            }
            .map(|later_cap| DialogRule {
                later_cap,
                reset_seconds: (settings
                    .get_f64(RULES, "DialogResetHours")
                    .map_or(6.0, |r| r.value.max(0.0))
                    * 3600.0)
                    .round() as u32,
            }),
            ..limits
        };
        tracing::info!("time compression limits: {limits:?}");
        limits
    }

    /// The compression a campaign news message drops to (`None`: it keeps compression).
    pub fn news_cap(&self) -> Option<u32> {
        self.radio_message.map(|m| m.max(1))
    }

    /// The largest compression `events` allow at compression `now` (`None`: no attention
    /// event): the simulation's value for each attention event, with the data's limit where
    /// it names the situation (an enemy contact, an aircraft contact, damage); a contact
    /// not below the player's [`Self::minimum`] when it is on and `now` is at it or above.
    pub fn limit(&self, events: &[SimEvent], state: &SimState, now: u32) -> Option<u32> {
        let floor = self.active_minimum(now);
        events
            .iter()
            .filter_map(|e| match e.kind {
                SimEventKind::Attention {
                    reason,
                    max_compression,
                    ..
                } => {
                    let cap = self.attention(&reason, max_compression, |id| {
                        state
                            .units
                            .get(id.index())
                            .is_some_and(|u| u.kind == UnitKind::Aircraft)
                    });
                    Some(match (reason, floor) {
                        (AttentionReason::EnemyContact { .. }, Some(f)) => cap.max(f),
                        _ => cap,
                    })
                }
                _ => None,
            })
            .min()
    }

    /// The highest compression the game's control offers: the data's [`Self::maximum`], or
    /// [`TRANSIT_MAXIMUM`] with the transit levels on.
    pub fn top(&self) -> u32 {
        if self.transit {
            self.maximum.max(TRANSIT_MAXIMUM)
        } else {
            self.maximum
        }
        .max(1)
    }

    /// `level` may be set only while the navigation map is open: above `3DRender`, and every
    /// transit level above the data's maximum.
    pub fn map_only(&self, level: u32) -> bool {
        level > self.render_3d.min(self.maximum)
    }

    /// The player's minimum, if switched on and `now` is at it or above.
    pub fn active_minimum(&self, now: u32) -> Option<u32> {
        self.minimum.filter(|&m| self.minimum_on && now >= m)
    }

    /// Fatigue is held at compression `now` ([`Self::fatigue_max`]).
    pub fn fatigue_held(&self, now: u32) -> bool {
        self.fatigue_max.is_some_and(|m| now > m)
    }

    /// The cap of one attention event (`sim`: the simulation's own).
    pub fn attention(
        &self,
        reason: &AttentionReason,
        sim: u32,
        is_aircraft: impl Fn(opensh_sim::UnitId) -> bool,
    ) -> u32 {
        match reason {
            AttentionReason::EnemyContact { target } if is_aircraft(*target) => {
                self.air_enemy_detected
            }
            AttentionReason::EnemyContact { .. } => self.enemy_detected,
            AttentionReason::Damaged | AttentionReason::Collision { .. } => self.critical_damage,
            _ => sim,
        }
        .max(1)
    }
}

/// A compression rule's profile value: missing (or empty, or unreadable), "none", or a
/// compression of at least ×1.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum DropRule {
    Missing,
    NoDrop,
    To(u32),
}

/// The profile's `[COMPRESSION RULES] key` as a [`DropRule`] (logged when set).
fn drop_rule(settings: &ProfileSettings, key: &str) -> DropRule {
    let Some(r) = settings.get(RULES, key) else {
        return DropRule::Missing;
    };
    let v = r.value.trim();
    if v.eq_ignore_ascii_case(NO_DROP_KEY) {
        log_value(key, &r);
        return DropRule::NoDrop;
    }
    match opensh_formats::ini::parse_i64(v).and_then(|n| u32::try_from(n).ok()) {
        Some(n) if n >= 1 => {
            log_value(key, &r);
            DropRule::To(n)
        }
        _ => DropRule::Missing,
    }
}

#[cfg(test)]
mod tests;
