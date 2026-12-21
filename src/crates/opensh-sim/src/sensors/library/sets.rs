//! Loading the electronic sets and decoys from the data into the library.

use super::*;

impl ElectronicsLibrary {
    /// Reads the libraries (missing files leave their part empty, logged).
    pub fn load(vfs: &Vfs) -> Self {
        let mut lib = Self::default();
        let dat = scene(vfs, BOAT_SENSORS_DAT);
        if let Some(dat) = &dat {
            lib.add_sets(dat);
        }
        if let Some(sim) = scene(vfs, BOAT_SENSORS_SIM) {
            let name_of = |id| {
                dat.as_ref()
                    .and_then(|d| d.name(id))
                    .or_else(|| sim.name(id))
                    .map(|s| s.trim().to_string())
            };
            let mut found: BTreeMap<String, DecoyType> = BTreeMap::new();
            for c in &sim.controllers {
                let (Some(t), Some(name)) = (tree(c), name_of(c.target)) else {
                    continue;
                };
                let d = found.entry(name.to_ascii_lowercase()).or_insert(DecoyType {
                    name: name.clone(),
                    life: 0.0,
                    surface: 0.0,
                    noise: 0.0,
                    count: 0,
                    eject_speed: 0.0,
                });
                match c.class.as_str() {
                    "amun_Bold" => {
                        d.life = t.number("life_time").unwrap_or(0.0) * 60.0;
                        d.surface = t.number("surface").unwrap_or(0.0);
                        d.noise = t
                            .get("noise")
                            .and_then(|v| match v {
                                Value::Int(i) => Some(f64::from(*i)),
                                Value::Float(f) => Some(f64::from(*f)),
                                _ => None,
                            })
                            .unwrap_or(0.0);
                    }
                    "wpn_BoldsLauncher" => {
                        d.count = t
                            .get("bolds_count")
                            .and_then(Value::as_i32)
                            .unwrap_or(0)
                            .max(0) as u32;
                        d.eject_speed = t.number("eject_speed").unwrap_or(0.0);
                    }
                    _ => {}
                }
            }
            lib.decoys = found.into_iter().filter(|(_, d)| d.life > 0.0).collect();
        }
        if let Some(dat) = scene(vfs, AI_SENSORS_DAT) {
            for c in dat.controllers.iter().filter(|c| c.class == "obj_Sensor") {
                let (Some(t), Some(name)) = (tree(c), dat.name(c.target)) else {
                    continue;
                };
                if t.get("Type").and_then(Value::as_i32) == Some(1)
                    && let Some(max_range) = t.number("MaxRange").filter(|r| *r > 0.0)
                {
                    lib.enemy_radars.insert(
                        name.trim().to_ascii_lowercase(),
                        RadarSet {
                            name: name.trim().into(),
                            max_range,
                            min_surface: t.number("MinSurface").unwrap_or(0.0),
                        },
                    );
                }
            }
        }
        lib
    }

    pub(super) fn add_sets(&mut self, dat: &Scene) {
        self.add_sets_named(dat, &[]);
    }

    /// [`Self::add_sets`]; a controller whose node chain (its node up to the root) holds
    /// one of `wanted` is also filed under that name (the packs' FuMB 37 sets hang below
    /// another root in their files).
    pub(super) fn add_sets_named(&mut self, dat: &Scene, wanted: &[String]) {
        for c in dat.controllers.iter().filter(|c| c.class == "SensorData") {
            let Some(t) = tree(c) else { continue };
            // The set's name is its root node's.
            let mut id = c.target;
            let mut name = dat.name(id).map(str::to_string);
            let mut chain: Vec<String> = name.iter().cloned().collect();
            while let Some(n) = dat.node(id) {
                if dat.node(n.parent).is_none() {
                    break;
                }
                id = n.parent;
                name = dat.name(id).map(str::to_string);
                chain.extend(name.iter().cloned());
            }
            let Some(name) = name.map(|n| n.trim().to_string()) else {
                continue;
            };
            let alias = chain.iter().map(|n| n.trim()).find(|n| {
                !n.eq_ignore_ascii_case(&name) && wanted.iter().any(|w| w.eq_ignore_ascii_case(n))
            });
            if let Some(alias) = alias
                && let Some(set) = parse_set(&t, alias)
            {
                self.sets.entry(alias.to_ascii_lowercase()).or_insert(set);
            }
            if let Some(set) = parse_set(&t, &name) {
                self.sets.entry(name.to_ascii_lowercase()).or_insert(set);
            }
        }
    }

    /// Looks for sets the tables name but [`BOAT_SENSORS_DAT`] lacks in the other library
    /// `.dat` files that contain the name (the packs keep snorkel receivers elsewhere).
    pub fn resolve_missing(&mut self, vfs: &Vfs, names: &[String]) {
        // The decoys (`BoldType…`) are in the tables too but are no sets.
        let mut missing: Vec<&String> = names
            .iter()
            .filter(|n| {
                let key = n.to_ascii_lowercase();
                !self.sets.contains_key(&key) && !self.decoys.contains_key(&key)
            })
            .collect();
        if missing.is_empty() {
            return;
        }
        let mut files: Vec<String> = vfs
            .files_in(LIBRARY_DIR)
            .into_iter()
            .map(|e| e.path.clone())
            .filter(|p| p.to_ascii_lowercase().ends_with(".dat"))
            .filter(|p| !p.eq_ignore_ascii_case(BOAT_SENSORS_DAT))
            .collect();
        files.sort();
        // One read of the library for all its readers (`opensh_assets::library_scan`): a
        // file without sets adds none.
        let scan = opensh_assets::library_scan::LibraryScan::shared(vfs);
        for path in files {
            missing.retain(|n| !self.sets.contains_key(&n.to_ascii_lowercase()));
            if missing.is_empty() {
                break;
            }
            if !scan.may_hold(&path, &[opensh_assets::library_scan::Mark::SensorData]) {
                continue;
            }
            let Ok(bytes) = vfs.read(&path) else { continue };
            let hit = missing
                .iter()
                .any(|n| opensh_formats::search::contains_ignore_case(&bytes, n.as_bytes()));
            if !hit {
                continue;
            }
            match Scene::parse(&bytes) {
                Ok(dat) => {
                    let before = self.sets.len();
                    let wanted: Vec<String> = missing.iter().map(|n| n.to_string()).collect();
                    self.add_sets_named(&dat, &wanted);
                    tracing::debug!(path, added = self.sets.len() - before, "sets read");
                }
                Err(e) => tracing::debug!("{path}: {e}"),
            }
        }
    }

    /// A set by name (case-insensitive).
    pub fn set(&self, name: &str) -> Option<&ElectronicSet> {
        self.sets.get(&name.trim().to_ascii_lowercase())
    }

    /// Every set, by lower-case name.
    pub fn sets(&self) -> impl Iterator<Item = &ElectronicSet> {
        self.sets.values()
    }

    /// A decoy type by name.
    pub fn decoy(&self, name: &str) -> Option<&DecoyType> {
        self.decoys.get(&name.trim().to_ascii_lowercase())
    }

    /// Every decoy type.
    pub fn decoys(&self) -> impl Iterator<Item = &DecoyType> {
        self.decoys.values()
    }

    /// An enemy radar (`AI_Sensors.dat` `obj_Sensor` `Type` 1) by name.
    pub fn enemy_radar(&self, name: &str) -> Option<&RadarSet> {
        self.enemy_radars.get(&name.trim().to_ascii_lowercase())
    }

    /// Adds or replaces a set (tests, synthetic data).
    pub fn insert_set(&mut self, set: ElectronicSet) {
        self.sets.insert(set.name.to_ascii_lowercase(), set);
    }

    /// Adds or replaces a decoy type (tests).
    pub fn insert_decoy(&mut self, decoy: DecoyType) {
        self.decoys.insert(decoy.name.to_ascii_lowercase(), decoy);
    }
}

pub(super) fn parse_set(t: &PropertyTree, name: &str) -> Option<ElectronicSet> {
    let kind = match t.get("SensorType").and_then(Value::as_i32)? {
        1 => SetKind::Radar,
        4 => SetKind::Warning,
        _ => return None,
    };
    let windows: Vec<(f64, f64)> = t
        .get("Bearing")
        .and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .filter_map(|v| {
                    let g = |k: &str| match v.get(k) {
                        Some(Value::Float(f)) => Some(f64::from(*f)),
                        Some(Value::Int(i)) => Some(f64::from(*i)),
                        _ => None,
                    };
                    Some((g("BearingMin")?, g("BearingMax")?))
                })
                .collect()
        })
        .unwrap_or_default();
    let windows = if windows.is_empty() {
        vec![(0.0, std::f64::consts::TAU)]
    } else {
        read_windows(name, &windows)
    };
    Some(ElectronicSet {
        name: name.to_string(),
        kind,
        max_range: t.number("MaxRange").filter(|r| *r > 0.0)?,
        precise_range: t.number("PreciseRange").unwrap_or(0.0),
        surface: t.number("Surface").unwrap_or(0.0),
        sweep_period: t.number("SweepPeriod").unwrap_or(0.0),
        beam: t.number("SweepArc").unwrap_or(0.0).to_radians(),
        prob_in_beam: t.number("ProbInsideArc").unwrap_or(0.0),
        revolving: t
            .get("Revolving")
            .and_then(|v| match v {
                Value::Bool(b) => Some(*b),
                _ => None,
            })
            .unwrap_or(false),
        windows,
        sensor_heights: (
            t.number("MinSensorHeight").unwrap_or(0.0),
            t.number("MaxSensorHeight").unwrap_or(f64::INFINITY),
        ),
    })
}

/// The library file at `path`, parsed once for every reader (`opensh_assets::shared::scene`).
pub(super) fn scene(vfs: &Vfs, path: &str) -> Option<std::sync::Arc<Scene>> {
    opensh_assets::shared::scene(vfs, path)
        .map_err(|e| tracing::warn!("{path}: {e}; no electronic sets"))
        .ok()
}

pub(super) fn tree(c: &opensh_formats::scene::Controller) -> Option<PropertyTree> {
    match controllers::decode(c) {
        Ok(body) => body.tree().cloned(),
        Err(e) => {
            tracing::debug!("{}: {e}", c.class);
            None
        }
    }
}
