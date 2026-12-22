//! The classes' wake strips from the data, by role, and the torpedo classes.

use super::*;

/// A class's wake strips from the data by role (`opensh_fxdata::wake_strip::read_unit`; the
/// roles by each strip's height band, `notes/formats/val.md`, "Units"): the hull's (laid
/// with its waterline point at the sea, the surfaced trail), the awash one (a boat's
/// tower strip, laid while the hull is under and the tower cuts the water) and the masts'
/// feathers (a raised periscope's or snorkel's).
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct ClassStrips {
    /// The hull's strip.
    pub hull: Option<StripRule>,
    /// The tower's, while awash.
    pub awash: Option<StripRule>,
    /// A mast's feather.
    pub mast: Option<StripRule>,
}

/// One wake strip of a class: the renderer's strip and when it is laid.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct StripRule {
    /// Size, time and opacity speeds (m, s, m/s).
    pub strip: HullStrip,
    /// Depths (m) of the strip's node below the sea between which it is laid (`Height`).
    pub depths: Option<[f32; 2]>,
    /// Seconds over which it fades in and out (`1 / FadeInSpeed`, `1 / FadeOutSpeed`).
    pub fade: Option<[f32; 2]>,
}

impl StripRule {
    fn of(w: &opensh_fxdata::wake_strip::WakeData) -> Option<Self> {
        Some(Self {
            strip: w.hull_strip()?,
            depths: w
                .height
                .map(|h| h.map(|v| v * opensh_core::units::WAKE_DATA_UNIT_F32)),
            fade: w.fade_times(),
        })
    }

    /// Whether the strip is laid with its node `depth` metres below the sea.
    pub fn lays_at(&self, depth: f32) -> bool {
        self.depths
            .is_none_or(|[lo, hi]| depth >= lo && depth <= hi)
    }
}

impl ClassStrips {
    /// The roles of a unit's strips: the hull's is laid with its node at the sea (the
    /// widest such), the awash one only below it, the masts' are on masts.
    pub fn of(strips: &[opensh_fxdata::wake_strip::WakeData]) -> Self {
        let widest = |f: &dyn Fn(&opensh_fxdata::wake_strip::WakeData) -> bool| {
            strips
                .iter()
                .filter(|w| f(w))
                .filter_map(StripRule::of)
                .max_by(|a, b| a.strip.half_width.total_cmp(&b.strip.half_width))
        };
        Self {
            hull: widest(&|w| !w.on_mast() && w.lays_at(0.0)),
            awash: widest(&|w| !w.on_mast() && !w.lays_at(0.0)),
            mast: widest(&|w| w.on_mast()),
        }
    }

    /// Whether the data has any strip for the class.
    pub fn any(&self) -> bool {
        self.hull.is_some() || self.awash.is_some() || self.mast.is_some()
    }
}

/// The ship and boat classes' wake strips from the data, by class name: their model's
/// `.val` and its mounted parts' (`opensh_fxdata::wake_strip::read_unit`; a boat's conning
/// tower carries its awash and periscope strips), each read once, when the class's first
/// unit is seen (a class first met later in a campaign included).
#[derive(Debug, Clone, Default)]
pub struct HullStrips {
    /// The classes looked at so far: their strips by role.
    read: HashMap<String, ClassStrips>,
    /// The classes looked at so far: their bow spray generators
    /// (`opensh_fxdata::ship_spray`), `None` without any (the renderer's defaults).
    bows: HashMap<String, Option<BowSpray>>,
    /// The classes looked at so far: all their spray generators (bow, stern, exhaust) as
    /// registered in [`Self::sprays`], `None` without any.
    spray_ids: HashMap<String, Option<opensh_render::HullSprayId>>,
    /// The classes' hull sprays for the renderer ([`EffectsTracker::apply_hull_sprays`]).
    sprays: opensh_fxdata::ship_spray::HullSprayBook,
    /// The book's version last handed to the renderer.
    applied: Option<u64>,
    /// The boat classes looked at so far: their stream sets (`crate::hull_streams`), `None`
    /// without any.
    streams: HashMap<String, Option<std::sync::Arc<crate::hull_streams::StreamSet>>>,
    /// The boat classes looked at so far: their hull bubble nodes
    /// (`opensh_fxdata::hull_bubbles`), `None` without any.
    bubbles: HashMap<String, Option<std::sync::Arc<opensh_fxdata::hull_bubbles::BubbleSet>>>,
    /// The boat classes looked at so far: the mark on the sea over them
    /// (`opensh_fxdata::surface_mark`), `None` without one.
    marks: HashMap<String, Option<opensh_fxdata::surface_mark::MarkData>>,
    /// The marks' picture from the first class that names one, until the renderer has it
    /// ([`Self::apply_sprays`]; every boat of the three sets names the same).
    mark_picture: Option<opensh_render::TextureData>,
}

impl HullStrips {
    /// Reads the strips of the ship and boat classes in `units` (class name, kind, model
    /// path) not looked at yet.
    pub fn read<'a>(
        &mut self,
        vfs: &opensh_vfs::Vfs,
        units: impl IntoIterator<Item = (&'a str, UnitKind, &'a str)>,
    ) {
        for (class, kind, model) in units {
            if self.read.contains_key(class) {
                continue;
            }
            let hull = matches!(kind, UnitKind::Ship | UnitKind::Submarine);
            let strips = if hull {
                ClassStrips::of(&opensh_fxdata::wake_strip::read_unit(vfs, model))
            } else {
                ClassStrips::default()
            };
            tracing::debug!("wake strips of {class} from the data: {strips:?}");
            self.read.insert(class.to_owned(), strips);
            let bow = hull
                .then(|| {
                    opensh_fxdata::ship_spray::bow_spray(&opensh_fxdata::ship_spray::read(
                        vfs, model,
                    ))
                })
                .flatten();
            tracing::debug!("bow spray of {class} from the data: {bow:?}");
            self.bows.insert(class.to_owned(), bow);
            let spray = hull.then(|| self.sprays.add(vfs, model)).flatten();
            self.spray_ids.insert(class.to_owned(), spray);
            let streams = (kind == UnitKind::Submarine)
                .then(|| crate::hull_streams::read(vfs, model, &mut self.sprays))
                .flatten()
                .map(std::sync::Arc::new);
            self.streams.insert(class.to_owned(), streams);
            let bubbles = (kind == UnitKind::Submarine)
                .then(|| opensh_fxdata::hull_bubbles::read(vfs, model, &mut self.sprays))
                .flatten()
                .map(std::sync::Arc::new);
            self.bubbles.insert(class.to_owned(), bubbles);
            let mark = (kind == UnitKind::Submarine)
                .then(|| opensh_fxdata::surface_mark::read(vfs, model))
                .flatten();
            if let Some(m) = &mark
                && !self.marks.values().any(Option::is_some)
            {
                self.mark_picture = opensh_fxdata::surface_mark::picture(vfs, m);
            }
            self.marks.insert(class.to_owned(), mark);
        }
    }

    /// The hull bubble nodes of boat class `class`, if read and in the data.
    pub fn bubble_set(&self, class: &str) -> Option<&opensh_fxdata::hull_bubbles::BubbleSet> {
        self.bubbles.get(class).and_then(Option::as_deref)
    }

    /// The mark on the sea over boat class `class`, if read and in the data.
    pub fn mark(&self, class: &str) -> Option<&opensh_fxdata::surface_mark::MarkData> {
        self.marks.get(class).and_then(Option::as_ref)
    }

    /// Sets the mark of boat class `class` (tests).
    #[cfg(test)]
    pub(super) fn insert_mark(&mut self, class: &str, mark: opensh_fxdata::surface_mark::MarkData) {
        self.marks.insert(class.to_owned(), Some(mark));
    }

    /// The stream set of boat class `class`, if read and in the data.
    pub fn stream_set(
        &self,
        class: &str,
    ) -> Option<&std::sync::Arc<crate::hull_streams::StreamSet>> {
        self.streams.get(class).and_then(Option::as_ref)
    }

    /// The registered hull spray of `class` (all its generators), if read and in the data.
    pub fn spray(&self, class: &str) -> Option<opensh_render::HullSprayId> {
        self.spray_ids.get(class).copied().flatten()
    }

    /// Hands the classes' hull sprays to `renderer` when classes were added since the last
    /// call (and the first time), and the surface marks' picture.
    pub fn apply_sprays(&mut self, renderer: &mut opensh_render::Renderer) {
        if self.applied.is_none() || self.mark_picture.is_some() {
            renderer.set_surface_mark_picture(self.mark_picture.take().as_ref());
        }
        if self.applied != Some(self.sprays.version) {
            self.sprays.apply(renderer);
            self.applied = Some(self.sprays.version);
        }
    }

    /// Sets the strips of `class` (a scenario's own, tests).
    pub fn insert(&mut self, class: &str, strips: ClassStrips) {
        self.read.insert(class.to_owned(), strips);
    }

    /// The hull strip of `class` (its name as in the units), if read and in the data.
    pub fn get(&self, class: &str) -> Option<HullStrip> {
        self.read.get(class).and_then(|c| c.hull).map(|r| r.strip)
    }

    /// Every strip of `class` by role (empty if not read or not in the data).
    pub fn strips(&self, class: &str) -> ClassStrips {
        self.read.get(class).copied().unwrap_or_default()
    }

    /// The bow spray generators of `class` (model frame), if read and in the data.
    pub fn bow(&self, class: &str) -> Option<BowSpray> {
        self.bows.get(class).copied().flatten()
    }
}

/// The wake strips of the ship and boat classes of `state`, read for the classes that have
/// units in it (the rest when their first unit is seen, [`EffectsTracker::stream_hull_strips`]).
pub fn hull_strips(vfs: &opensh_vfs::Vfs, state: &SimState) -> HullStrips {
    let mut strips = HullStrips::default();
    strips.read(
        vfs,
        state.units.iter().map(|u| {
            let c = &state.classes[u.class.0 as usize];
            (c.name.as_str(), u.kind, c.model.as_str())
        }),
    );
    strips
}

/// A torpedo class whose track shows: the steam types (class names with `G7a`, the T I
/// family; `notes/content/rules/boats.md`, `[TORPEDO_TYPE…]`).
pub fn steam_torpedo(class: &str) -> bool {
    class.to_ascii_lowercase().contains("g7a")
}

/// Every torpedo class of `state`: the registered ones and those the boats carry (a class
/// is registered at its first shot).
pub fn torpedo_classes(state: &SimState) -> impl Iterator<Item = &UnitClass> {
    state.classes.iter().chain(state.weapons.torpedo_kinds())
}
