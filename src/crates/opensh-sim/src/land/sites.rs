//! Land sites from the data: the catalogue, sites built from specs, added and removed by group.

use super::*;

impl LandCatalog {
    /// Scans `data/Land/<folder>/<folder>.cfg`.
    pub fn build(vfs: &Vfs) -> Self {
        let mut models = HashMap::new();
        let mut sizes = HashMap::new();
        for e in vfs.files_in("data/Land") {
            let parts: Vec<&str> = e.path.split('/').collect();
            if parts.len() != 4 || e.extension() != "cfg" {
                continue;
            }
            let Ok(bytes) = vfs.read(&e.path) else {
                continue;
            };
            let ini = Ini::parse(&bytes, Comments::for_extension("cfg"));
            let Some(class) = ini.get("Unit", "ClassName") else {
                continue;
            };
            let key = class.trim().to_ascii_lowercase();
            let dim = |k: &str| {
                ini.section("Unit")
                    .and_then(|s| s.get_f64(k))
                    .filter(|v| v.is_finite() && *v > 0.0)
                    .unwrap_or(0.0)
            };
            sizes
                .entry(key.clone())
                .or_insert([dim("Length"), dim("Width")]);
            models
                .entry(key)
                .or_insert_with(|| opensh_vfs::sibling(&e.path, "dat"));
        }
        let sight = crate::sensors::sensor_set_value(
            vfs,
            crate::sensors::AI_SENSORS,
            "obj_Sensor",
            "AI_Visual",
            "MaxRange",
        )
        .filter(|r| *r > 0.0)
        .unwrap_or(crate::sensors::AIRCRAFT_VISUAL_RANGE);
        LandCatalog {
            models,
            sizes,
            sight,
        }
    }

    /// The class cfg's `Length` and `Width` (m; 0 where the cfg has none).
    pub fn size(&self, class: &str) -> [f64; 2] {
        self.sizes
            .get(&class.trim().to_ascii_lowercase())
            .copied()
            .unwrap_or_default()
    }

    /// The AI's visual range (m).
    pub fn sight(&self) -> f64 {
        self.sight
    }

    /// The `.dat` path of class `class`.
    pub fn model(&self, class: &str) -> Option<&str> {
        self.models
            .get(&class.trim().to_ascii_lowercase())
            .map(String::as_str)
    }

    /// Number of classes.
    pub fn len(&self) -> usize {
        self.models.len()
    }

    /// No classes.
    pub fn is_empty(&self) -> bool {
        self.models.is_empty()
    }
}

/// True for an air or naval base class by its name (*data*: `NavalBase`, `*AirBase*`):
/// these have empty models and no guns. The campaign also leaves out every unit of
/// `Type` 406 and 407 (the packs name some air bases otherwise).
pub fn is_base_class(class: &str) -> bool {
    let c = class.to_ascii_lowercase();
    c.contains("navalbase") || c.contains("airbase")
}

/// True for a searchlight class (by its name, *data*: `CDSearchLight`).
pub fn is_searchlight(class: &str) -> bool {
    class.to_ascii_lowercase().contains("searchlight")
}

/// Builds a site from its spec and guns: a [`SiteKind::Structure`] when it has no guns and
/// is no searchlight. `None` for a class with nothing to draw (the empty models of the
/// air and naval bases: [`is_base_class`]).
pub fn site_of(spec: &LandSiteSpec, guns: &[Arc<GunParams>]) -> Option<LandSite> {
    let guns: Vec<SiteGun> = guns.iter().map(|g| SiteGun::of(g)).collect();
    let kind = if is_searchlight(&spec.class) {
        SiteKind::Searchlight
    } else if guns.is_empty() {
        if is_base_class(&spec.class) {
            return None;
        }
        SiteKind::Structure
    } else if guns.iter().all(|g| g.anti_aircraft) {
        SiteKind::Flak
    } else {
        SiteKind::Battery
    };
    Some(LandSite {
        name: spec.name.clone(),
        class: spec.class.clone(),
        kind,
        side: spec.side,
        position: DVec3::new(spec.position.x, SITE_HEIGHT_M, spec.position.z),
        heading: spec.heading,
        skill: crate::asw::Skill::from_rating(spec.crew_rating).0,
        guns,
        group: spec.group,
        active: true,
        fired: 0,
        hits: 0,
        target: None,
        sight: crate::sensors::AIRCRAFT_VISUAL_RANGE,
        loadout: spec.loadout.clone(),
        ..LandSite::default()
    })
}

/// Adds the sites of `specs` (guns from the data for `date`, `YYYYMMDD`): defences and
/// structures; returns the indices of the sites added (classes not in the data and bases
/// are skipped).
pub fn add_sites(
    state: &mut SimState,
    vfs: &Vfs,
    catalog: &LandCatalog,
    date: u32,
    specs: &[LandSiteSpec],
) -> Vec<usize> {
    if state.guns.library.is_none() {
        state.guns.ai = crate::guns::AiGunnery::load(vfs);
    }
    let lib = state
        .guns
        .library
        .get_or_insert_with(|| GunLibrary::shared(vfs))
        .clone();
    let mut out = Vec::new();
    let zones = crate::fire::data::ZoneTable::load(vfs);
    let penetration = vfs
        .read(crate::damage::equipment::ZONES_CFG)
        .map(|b| crate::damage::equipment::Penetration::from_ini(&Ini::parse(&b, Comments::Inline)))
        .unwrap_or_default();
    for spec in specs {
        let Some(model) = catalog.model(&spec.class) else {
            tracing::debug!(class = %spec.class, "land class not in data/Land; skipped");
            continue;
        };
        let guns = lib.unit_guns(vfs, model, date, spec.loadout.as_deref());
        if let Some(mut site) = site_of(spec, &guns) {
            apply_turrets(
                vfs,
                &lib,
                model,
                date,
                spec.loadout.as_deref(),
                &mut site.guns,
            );
            site.sight = catalog.sight();
            site.model = model.to_string();
            site.size = catalog.size(&spec.class);
            site.strength = site_strength(vfs, &zones, penetration, model);
            // On the ground under it (depth negative on land).
            if let Some(d) = state.seabed.depth_at(site.position.x, site.position.z) {
                site.position.y = (-d).max(0.0);
            }
            let index = state.land.sites.len();
            let light = site.kind == SiteKind::Searchlight;
            out.push(index);
            state.land.sites.push(site);
            if light {
                crate::searchlight::add_site(state, index);
            }
        }
    }
    out
}

/// Takes the sites tagged `group` out of play (their rounds in flight still land) and
/// frees their rows ([`release_site`]): a site never comes back into play, and a group that
/// enters again adds new sites.
pub fn remove_group(state: &mut SimState, group: u64) -> usize {
    let mut n = 0;
    for s in state
        .land
        .sites
        .iter_mut()
        .filter(|s| s.group == group && s.active)
    {
        s.active = false;
        s.target = None;
        release_site(s);
        n += 1;
    }
    // Their lights burn no more (a site never comes back into play): only the list grew.
    if n > 0 {
        let sites = &state.land.sites;
        state
            .searchlights
            .release_sites(|s| sites.get(s).is_some_and(|s| s.group == group && !s.active));
    }
    n
}

/// Frees what a site taken out of play keeps beyond its inline values: its guns, name,
/// class, model and loadout. Nothing reads them again (its guns fire and its light burns
/// only in action, the snapshot draws only the sites in play, its rounds in flight carry
/// what they need); the row stays so that site indices (the rounds', the lights', the
/// batteries' random draws) stay as they are. A long patrol along a coast streams the same
/// land groups in and out, each entry adding new sites.
pub(crate) fn release_site(site: &mut LandSite) {
    site.guns = Vec::new();
    site.name = String::new();
    site.class = String::new();
    site.model = String::new();
    site.loadout = None;
}

/// Frees the rows of every site out of play ([`release_site`]): a restored state's, whose
/// save may be from before the release and kept them whole.
pub(crate) fn release_removed(state: &mut SimState) {
    for s in state.land.sites.iter_mut().filter(|s| !s.active) {
        release_site(s);
    }
}

/// Gives the site's `.eqp` guns the limits of the standalone `obj_Turret` controllers of its
/// `.sim` (the sea forts' flak and gun platforms): a gun fitted at equipment node `N` takes
/// the turret whose node is named `cfg#N_<model>`; its `Traverse` and `Elevation` blocks
/// become the mount's limits and its `Fire[]` windows the bearings and elevations it may
/// fire in ([`SiteGun::can_engage`]). `guns` are in `.eqp` order, as
/// [`GunLibrary::unit_guns`] returns them.
fn apply_turrets(
    vfs: &Vfs,
    lib: &GunLibrary,
    model: &str,
    date: u32,
    loadout: Option<&str>,
    guns: &mut [SiteGun],
) {
    let Ok(eqp) = vfs.read(&opensh_vfs::sibling(model, "eqp")) else {
        return;
    };
    let Ok(scene) = opensh_assets::shared::unit_scene(vfs, &opensh_vfs::sibling(model, "sim"))
    else {
        return;
    };
    let Ok(dat) = opensh_assets::shared::unit_scene(vfs, model) else {
        return;
    };
    let options = opensh_assets::unit::UnitOptions {
        date: Some(date),
        loadout: loadout.map(str::to_string),
        ..Default::default()
    };
    let nodes = opensh_assets::unit::select_equipment(&eqp, &options)
        .into_iter()
        .filter(|e| lib.is_gun(&e.link))
        .map(|e| e.node);
    for (gun, node) in guns.iter_mut().zip(nodes) {
        let turret = scene
            .controllers
            .iter()
            .filter(|c| c.class == "obj_Turret")
            .find(|c| dat.name(c.target).is_some_and(|n| turret_node_is(n, &node)));
        let Some(tree) =
            turret.and_then(|c| opensh_formats::controllers::decode(c).ok()?.tree().cloned())
        else {
            continue;
        };
        let pair =
            |a: &str, b: &str| [tree.number(a).unwrap_or(0.0), tree.number(b).unwrap_or(0.0)];
        let windows = tree
            .get("Fire")
            .and_then(|v| v.as_array())
            .map(|a| {
                a.iter()
                    .flat_map(|w| {
                        ["trav_min", "trav_max", "elev_min", "elev_max"]
                            .map(|k| w.get(k).and_then(|v| v.as_number()).unwrap_or(0.0))
                    })
                    .collect()
            })
            .unwrap_or_default();
        gun.set_turret(
            pair("Traverse.min", "Traverse.max"),
            pair("Elevation.min", "Elevation.max"),
            windows,
        );
    }
}

/// Whether the model node `name` is the standalone turret of equipment node `node`
/// (`cfg#<node>_<model>`, or the bare node name).
pub(super) fn turret_node_is(name: &str, node: &str) -> bool {
    let n = name.strip_prefix("cfg#").unwrap_or(name);
    n.eq_ignore_ascii_case(node)
        || n.get(..node.len() + 1)
            .is_some_and(|h| h[..node.len()].eq_ignore_ascii_case(node) && h.ends_with('_'))
}
