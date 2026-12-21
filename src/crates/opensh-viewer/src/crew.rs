//! `--crew` on a unit: the bridge watch and gun crews at the model's outdoor sockets
//! (`documentation/rendering/animation-crew.md`, "Crew figures"), as their own scene drawn with the unit.
//! `--crew-cue` makes the crew react (rooms and units): the cues the game derives from the
//! simulation, held or sent from the start of `--crew-time`.

use anyhow::{Result, bail};
use glam::Mat4;
use opensh_assets::crew::{
    self, AttackOutcome, BoatState, CompartmentMood, CrewCues, CrewKit, CrewOrder, CrewSet,
    MouthPose, Speaking, Station, lips,
};
use opensh_assets::{AssetCache, UnitOptions, load_unit};
use opensh_render::import::{CrewInstances, SceneImporter};
use opensh_render::{DrawInstance, Renderer, SceneDesc, UploadedScene};
use opensh_vfs::Vfs;

/// A unit's outdoor crew, before and after upload.
pub struct UnitCrew {
    /// The figures' scene (upload it, then `UnitCrew::bind`).
    pub scene: SceneDesc,
    crew: CrewSet,
    instances: CrewInstances,
    /// Rest transform of each socket of the unit's model.
    rest: Vec<Mat4>,
}

impl UnitCrew {
    /// Builds the figures of every outdoor socket of the unit at `path` (the type's first
    /// roster; a default look where nobody is rostered).
    pub fn load(
        vfs: &Vfs,
        cache: &mut AssetCache,
        path: &str,
        options: &UnitOptions,
    ) -> Result<Self> {
        let model = load_unit(vfs, cache, path, options)?;
        let roster = crew::roster_label_of_model(path)
            .map(|l| crew::read_roster(vfs, &crew::roster_path(l, 1)))
            .unwrap_or_default();
        let mut kit = CrewKit::new();
        let set = kit.crew_for(vfs, cache, &model, &roster, |s| !s.station.interior());
        let mut importer = SceneImporter::new();
        let instances = CrewInstances::add(&mut importer, &set);
        println!(
            "crew: {} figures ({}) from {} roster men; {} baked clips, crew assets {:.1} MB",
            set.figures.len(),
            set.figures
                .iter()
                .map(|f| format!("{:?}", f.station))
                .collect::<Vec<_>>()
                .join(", "),
            roster.len(),
            set.baked_clips().len(),
            kit.bytes() as f64 / 1e6
        );
        let rest = crew::socket_transforms(&model);
        for f in &set.figures {
            if let Some(m) = rest.get(f.socket) {
                println!("  {:?} at {:.1?}", f.station, m.w_axis.truncate());
            }
        }
        Ok(UnitCrew {
            scene: importer.finish(),
            crew: set,
            instances,
            rest,
        })
    }

    /// Runs the figures from 0 to `time` seconds under `cue`, writes their bodies and faces
    /// and returns the uploaded scene's instances, posed.
    pub fn pose(
        &mut self,
        renderer: &mut Renderer,
        uploaded: &UploadedScene,
        time: f64,
        cue: &CueRun,
    ) -> Vec<DrawInstance> {
        self.instances.bind(&uploaded.meshes);
        let fire = cue.cue == Cue::Fire;
        let steps = (time * STEP_RATE).ceil().max(1.0) as usize;
        for k in 0..=steps {
            let t = time * k as f64 / steps as f64;
            let cues = cue.at(k, t);
            // A gun firing every `FIRE_PERIOD` seconds: the loaders' cycle runs from each shot.
            self.crew.update(t, &cues, |f| {
                (fire && f.fire).then(|| (t % FIRE_PERIOD) as f32)
            });
        }
        let mut out = uploaded.instances.clone();
        let rest = &self.rest;
        self.instances
            .update(&self.crew, |f| rest.get(f.socket).copied(), &mut out);
        self.instances.flush(&self.crew, renderer);
        out
    }

    /// The figures.
    pub fn crew(&self) -> &CrewSet {
        &self.crew
    }
}

/// Updates per second when the viewer runs a crew to `--crew-time`.
pub const STEP_RATE: f64 = 30.0;
/// Seconds between shots with `--crew-cue fire`.
const FIRE_PERIOD: f64 = 2.5;

/// What `--crew-cue` makes the crew react to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Cue {
    /// Nothing: the calm idle loops.
    Calm,
    /// The boat hunted (`UboatState Prey`).
    Alarm,
    /// Depth charges close by (`ReadyForShake`, a shock every few seconds).
    Shake,
    /// A rudder order at the start.
    Order,
    /// An officer speaks (a lip-sync phrase from the data, looped).
    Speak,
    /// The guns fire (outdoor crews).
    Fire,
    /// Under fire surfaced (`ReadyForShakeSurface`, a shock every few seconds).
    Surface,
    /// The boat's torpedo hit (`Hunter_Success` at the start).
    Hit,
    /// A worn-out crew with low morale (every compartment's mood).
    Tired,
}

impl Cue {
    /// Parses a `--crew-cue` value.
    pub fn parse(s: Option<&str>) -> Result<Cue> {
        Ok(match s.map(str::to_ascii_lowercase).as_deref() {
            None | Some("calm") => Cue::Calm,
            Some("alarm") => Cue::Alarm,
            Some("shake") => Cue::Shake,
            Some("order") => Cue::Order,
            Some("speak") => Cue::Speak,
            Some("fire") => Cue::Fire,
            Some("surface") => Cue::Surface,
            Some("hit") => Cue::Hit,
            Some("tired") => Cue::Tired,
            Some(o) => bail!(
                "--crew-cue {o}: expected calm, alarm, shake, order, speak, fire, surface, hit \
                 or tired"
            ),
        })
    }
}

/// A speaker: the station, the phrase and its lip-sync keys.
pub type Speaker = (Station, String, Vec<(f32, i32)>);

/// A cue with what it needs to run: the speaking station and its phrase.
#[derive(Debug, Clone)]
pub struct CueRun {
    /// The cue.
    pub cue: Cue,
    /// With [`Cue::Speak`]: the station that speaks and the phrase's lip-sync keys.
    pub speaker: Option<Speaker>,
}

impl CueRun {
    /// A cue for `crew`: with [`Cue::Speak`] its chief (else the watch officer, else an
    /// officer, else anyone with a face) speaks the
    /// longest phrase of voice 1's lip-sync table.
    pub fn new(vfs: &Vfs, cue: Cue, crew: &CrewSet) -> CueRun {
        let speaker = (cue == Cue::Speak)
            .then(|| {
                let with_face = |want: &dyn Fn(Station) -> bool| {
                    crew.figures
                        .iter()
                        .find(|f| want(f.station) && f.figure.face.is_some())
                };
                let f = with_face(&|s| s == Station::Chief)
                    .or_else(|| with_face(&|s| s == Station::WatchOfficer))
                    .or_else(|| with_face(&|s| s.officer()))
                    .or_else(|| with_face(&|_| true))?;
                let folder = lips::lips_folder(vfs, "Speech_En")?;
                let table = lips::LipTable::load(vfs, &lips::table_path(&folder, 1));
                let (stem, keys) = table.iter().max_by(|a, b| {
                    let d = |k: &[(f32, i32)]| k.last().map_or(0.0, |x| x.0);
                    d(a.1).total_cmp(&d(b.1)).then(a.0.cmp(b.0))
                })?;
                println!(
                    "crew: {:?} speaks {stem} ({} keys, first {:?})",
                    f.station,
                    keys.len(),
                    &keys[..keys.len().min(12)]
                );
                Some((f.station, stem.to_string(), keys.to_vec()))
            })
            .flatten();
        CueRun { cue, speaker }
    }

    /// The cues of update `step` at `t` seconds.
    pub fn at(&self, step: usize, t: f64) -> CrewCues {
        let mut cues = CrewCues::default();
        match self.cue {
            Cue::Calm | Cue::Fire => {}
            Cue::Alarm => cues.state = BoatState::Prey,
            Cue::Shake | Cue::Surface => {
                cues.state = if self.cue == Cue::Shake {
                    BoatState::ReadyForShake
                } else {
                    BoatState::ReadyForShakeSurface
                };
                // A charge every four seconds.
                if step.is_multiple_of((4.0 * STEP_RATE) as usize) {
                    cues.shock = Some(60.0);
                }
            }
            Cue::Hit => {
                if step == 0 {
                    cues.outcome = Some(AttackOutcome::Success);
                }
            }
            Cue::Tired => {
                // The tired pace and faces are crew life's (the OpenSH+ extra).
                cues.life = true;
                cues.moods = (0..12)
                    .map(|compartment| CompartmentMood {
                        compartment,
                        fatigue: 1.0,
                        morale: 0.1,
                    })
                    .collect();
            }
            Cue::Order => {
                if step == 0 {
                    cues.orders.push(CrewOrder {
                        name: "Set_rudder".into(),
                        group: "AnyManeuver",
                        value: Some(15.0),
                    });
                }
            }
            Cue::Speak => {
                if let Some((station, phrase, keys)) = &self.speaker {
                    let duration = keys.last().map_or(1.0, |k| f64::from(k.0)).max(0.5);
                    let at = t % (duration + 0.5);
                    cues.speaking.push(Speaking {
                        station: *station,
                        phrase: phrase.clone(),
                        time: at,
                        duration,
                        started: true,
                        mouth: if at <= duration {
                            lips::mouth_at(keys, at)
                        } else {
                            MouthPose::REST
                        },
                    });
                }
            }
        }
        cues
    }
}
