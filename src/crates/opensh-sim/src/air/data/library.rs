//! The aircraft library: stores, torpedo racks and radar sets read from the data.

use super::*;

impl AirLibrary {
    /// [`Self::load`], shared by the users of one data set ([`opensh_assets::shared`]).
    pub fn shared(vfs: &Vfs, guns: &GunLibrary) -> std::sync::Arc<Self> {
        static SHARED: opensh_assets::shared::Shared<AirLibrary> =
            opensh_assets::shared::Shared::new();
        SHARED.get_or_build(vfs, || Self::load(vfs, guns))
    }

    /// Reads the libraries (`guns` gives the damage records by node id).
    pub fn load(vfs: &Vfs, guns: &GunLibrary) -> Self {
        let mut lib = Self::default();
        // One read of the library for all its readers (`opensh_assets::library_scan`).
        let scan = LibraryScan::shared(vfs);
        for e in vfs.files_in("data/Library") {
            if e.extension() != "sim" || !scan.may_hold(&e.path, &[Mark::Bomb]) {
                continue;
            }
            let Ok(bytes) = vfs.read(&e.path) else {
                continue;
            };
            if !opensh_formats::search::contains(&bytes, b"amun_Bomb") {
                continue;
            }
            let Ok(sim) = Scene::parse(&bytes) else {
                continue;
            };
            let dat = vfs
                .read(&opensh_vfs::sibling(&e.path, "dat"))
                .ok()
                .and_then(|b| Scene::parse_names(&b).ok());
            for c in sim.controllers.iter().filter(|c| c.class == "amun_Bomb") {
                let Some(t) = tree(c) else { continue };
                let Some(name) = dat.as_ref().unwrap_or(&sim).name(c.target) else {
                    continue;
                };
                let d = StoreParams::stock_air_depth_charge().charge;
                let g = |k: &str| t.number(&format!("amun_DepthCharge.{k}"));
                let charge = DepthChargeParams {
                    name: name.to_string(),
                    fall_speed: g("fall_speed").filter(|v| *v > 0.0).unwrap_or(d.fall_speed),
                    default_depth: g("detonate_depth").unwrap_or(d.default_depth),
                    depth_precision: g("depth_precision").unwrap_or(d.depth_precision),
                    explosion_range: g("explosion_range").unwrap_or(d.explosion_range),
                    impulse: g("explosion_impulse").unwrap_or(d.impulse),
                    // The damage record by node id; bombs that become charges (no record of
                    // their own) keep the stock air depth charge's.
                    damage: guns
                        .damage
                        .get(&c.target.0)
                        .map(|d| d.1)
                        .filter(|d| d.max_effect > 0.0)
                        .unwrap_or(d.damage),
                };
                lib.stores
                    .entry(name.to_ascii_lowercase())
                    .or_insert(StoreParams {
                        name: name.to_string(),
                        contact_fuse: !name.to_ascii_lowercase().contains("depthcharge"),
                        damage: guns.damage.get(&c.target.0).map(|d| d.1),
                        charge,
                        torpedo: None,
                    });
            }
        }
        if let Ok(bytes) = vfs.read(crate::asw::data::AI_SENSORS_DAT)
            && let Ok(dat) = Scene::parse(&bytes)
        {
            for c in dat.controllers.iter().filter(|c| c.class == "obj_Sensor") {
                let (Some(t), Some(name)) = (tree(c), dat.name(c.target)) else {
                    continue;
                };
                if t.get("Type").and_then(Value::as_i32) != Some(1) {
                    continue;
                }
                let Some(max_range) = t.number("MaxRange").filter(|r| *r > 0.0) else {
                    continue;
                };
                lib.radars.insert(
                    name.to_ascii_lowercase(),
                    RadarSet {
                        name: name.into(),
                        max_range,
                        min_surface: t.number("MinSurface").unwrap_or(0.0),
                    },
                );
            }
        }
        lib.torpedoes = load_torpedoes(vfs, guns, &scan);
        lib
    }

    /// The store of an aerial torpedo's link (a `T` pylon that is not a gun mount): a
    /// bomb-type store (twoteam/behaviour_spec_two_team.md 11.5 (A?, as read): GWX's
    /// `AirTorpedo` sits among the bombs; the release lets go only stores that behave as
    /// bombs, and a dropped torpedo does not run): released in the bomb window, falling with
    /// the aircraft's velocity and striking on contact, with the torpedo's own damage record
    /// ([`Self::torpedoes`]) and the fall of the smallest bomb (the record has no `amun_Bomb`
    /// of its own); an unknown link the stock air depth charge's record (logged). `loadout`
    /// is kept for the homing name, which no longer changes what the store does.
    pub fn torpedo_store(&self, link: &str, loadout: &str) -> StoreParams {
        let link = clean_link(link);
        let damage = self
            .torpedoes
            .get(&link.to_ascii_lowercase())
            .map(|t| t.damage)
            .unwrap_or_else(|| {
                tracing::debug!(
                    link,
                    loadout,
                    "aerial torpedo not in the library; a stand-in used"
                );
                STOCK_AIR_DEPTH_CHARGE_DAMAGE
            });
        let bomb = self.store(&link);
        StoreParams {
            name: link.clone(),
            contact_fuse: true,
            damage: Some(damage),
            charge: DepthChargeParams {
                name: link,
                damage,
                ..bomb.charge
            },
            torpedo: None,
        }
    }

    /// The store of a link; unknown bombs take the smallest known bomb (logged), unknown
    /// depth charges the stock air depth charge.
    pub fn store(&self, link: &str) -> StoreParams {
        if let Some(s) = self.stores.get(&link.to_ascii_lowercase()) {
            return s.clone();
        }
        let lower = link.to_ascii_lowercase();
        if !lower.contains("depthcharge")
            && let Some(s) = self
                .stores
                .values()
                .filter(|s| s.contact_fuse)
                .min_by(|a, b| a.charge.impulse.total_cmp(&b.charge.impulse))
        {
            tracing::debug!(link, "store not in the library; smallest bomb used");
            return StoreParams {
                name: link.to_string(),
                ..s.clone()
            };
        }
        StoreParams {
            name: link.to_string(),
            contact_fuse: !lower.contains("depthcharge"),
            ..StoreParams::stock_air_depth_charge()
        }
    }

    /// A radar by link name.
    pub fn radar(&self, link: &str) -> Option<RadarSet> {
        self.radars.get(&link.to_ascii_lowercase()).cloned()
    }
}

/// The aircraft torpedoes of a data set: every `T` pylon link of the `data/Air` `.eqp`
/// files, resolved in the library. A link that is a library root whose nodes hold guns
/// (`wpn_Cannon`, in a library `.dat` the gun library does not read: GWX's torpedo racks)
/// takes the strongest damage record of its guns' shells and their longest `Range.range`;
/// one with a damage record of its own (GWX `AirTorpedo`) takes that and
/// [`AIR_TORPEDO_RANGE`]. Links that resolve to neither are left out.
pub(super) fn load_torpedoes(
    vfs: &Vfs,
    guns: &GunLibrary,
    scan: &LibraryScan,
) -> BTreeMap<String, AirTorpedo> {
    let mut links: Vec<String> = Vec::new();
    for e in vfs.files_in("data/Air") {
        if e.extension() != "eqp" {
            continue;
        }
        let Ok(bytes) = vfs.read(&e.path) else {
            continue;
        };
        let ini = Ini::parse(&bytes, Comments::Inline);
        for s in &ini.sections {
            let (Some(node), Some(link)) = (s.get("NodeName"), s.get("LinkName")) else {
                continue;
            };
            let link = clean_link(link);
            if node.trim().to_ascii_uppercase().starts_with('T')
                && real_link(&link)
                && names_torpedo(&link)
                && !links.iter().any(|l| l.eq_ignore_ascii_case(&link))
            {
                links.push(link);
            }
        }
    }
    let mut out = BTreeMap::new();
    if links.is_empty() {
        return out;
    }
    let racks = torpedo_racks(vfs, guns, scan);
    for link in links {
        let key = link.to_ascii_lowercase();
        let torpedo = racks.get(&key).copied().or_else(|| {
            guns.damage_by_name(&link)
                .filter(|d| d.max_effect > 0.0)
                .map(|damage| AirTorpedo {
                    damage,
                    homing: names_homing(&link),
                    range: AIR_TORPEDO_RANGE,
                })
        });
        match torpedo {
            Some(t) => {
                out.insert(key, t);
            }
            None => tracing::debug!(link, "aircraft torpedo link not found in the library"),
        }
    }
    out
}

/// The library roots whose nodes hold guns in a `.dat` beside a `.sim` (the gun library
/// reads such a `.dat` only without a `.sim`): per lower-case root name, the strongest
/// damage record of the guns' shells, the longest gun range, and whether a node names an
/// acoustic torpedo.
pub(super) fn torpedo_racks(
    vfs: &Vfs,
    guns: &GunLibrary,
    scan: &LibraryScan,
) -> BTreeMap<String, AirTorpedo> {
    let mut out = BTreeMap::new();
    let entries = vfs.files_in("data/Library");
    for e in &entries {
        if e.extension() != "dat" || !scan.may_hold(&e.path, &[Mark::Cannon]) {
            continue;
        }
        let sim = opensh_vfs::sibling(&e.path, "sim");
        if !entries.iter().any(|o| o.path.eq_ignore_ascii_case(&sim)) {
            continue;
        }
        let Ok(bytes) = vfs.read(&e.path) else {
            continue;
        };
        let Ok(scene) = Scene::parse(&bytes) else {
            continue;
        };
        let parent: std::collections::HashMap<_, _> =
            scene.nodes.iter().map(|n| (n.id, n.parent)).collect();
        let root_of = |mut id| {
            while let Some(&p) = parent.get(&id) {
                if p == opensh_formats::container::ObjectId::NONE {
                    break;
                }
                id = p;
            }
            id
        };
        // Damage records the rack's `.dat` holds itself (GWX: the homing rack's shell).
        let own: std::collections::HashMap<u64, AmmoDamage> = scene
            .controllers
            .iter()
            .filter(|c| c.class == "AmmoDamageInfo")
            .filter_map(|c| Some((c.target.0, crate::guns::data::ammo_damage(&tree(c)?, ""))))
            .collect();
        let mut acc: BTreeMap<String, AirTorpedo> = BTreeMap::new();
        for c in scene.controllers.iter().filter(|c| c.class == "wpn_Cannon") {
            let Some(t) = tree(c) else { continue };
            let Some(root) = scene.name(root_of(c.target)) else {
                continue;
            };
            // The shells' damage records by node id (the rack's `.dat`, or the library's
            // `.sim` files).
            let strongest = crate::guns::data::AmmoKind::ALL
                .iter()
                .filter_map(|k| {
                    t.get(&format!("ammo_storage.{}.shell", k.slot()))
                        .and_then(Value::as_id)
                })
                .filter_map(|id| {
                    own.get(&id.0)
                        .copied()
                        .filter(|d| d.max_effect > 0.0)
                        .or_else(|| guns.damage.get(&id.0).map(|d| d.1))
                })
                .filter(|d| d.max_effect > 0.0)
                .max_by(|a, b| a.max_effect.total_cmp(&b.max_effect));
            let range = t.number("Range.range").unwrap_or(0.0);
            // The data's node names carry the links' control characters too (GWX).
            let entry = acc.entry(root.to_string()).or_insert(AirTorpedo {
                damage: AmmoDamage {
                    min_effect: 0.0,
                    max_effect: 0.0,
                    penetration: 0.0,
                    min_radius: 0.0,
                    max_radius: 0.0,
                },
                homing: names_homing(root),
                range: 0.0,
            });
            if let Some(d) = strongest
                && d.max_effect > entry.damage.max_effect
            {
                entry.damage = d;
            }
            entry.range = entry.range.max(range);
        }
        for (root, mut t) in acc {
            if t.damage.max_effect <= 0.0 {
                continue;
            }
            // A node under the rack named for an acoustic torpedo makes it a homing one.
            t.homing |= scene.nodes.iter().any(|n| {
                scene
                    .name(root_of(n.id))
                    .is_some_and(|r| r.eq_ignore_ascii_case(&root))
                    && scene.name(n.id).is_some_and(names_homing)
            });
            if t.range <= 0.0 {
                t.range = AIR_TORPEDO_RANGE;
            }
            out.insert(clean_link(&root).to_ascii_lowercase(), t);
        }
    }
    out
}

/// The stock radars by name (fallback without data: `AI_Sensors.dat` values).
pub fn stock_radar(link: &str) -> Option<RadarSet> {
    let (max_range, min_surface) = match link.to_ascii_lowercase().as_str() {
        "asvmarki" => (8000.0, 1.5),
        "asvmarkii" => (10_000.0, 1.5),
        "asvmarkiii" => (12_000.0, 0.3),
        "asvmarkvi" => (14_000.0, 0.3),
        "asvmarkvii" => (16_000.0, 0.03),
        _ => return None,
    };
    Some(RadarSet {
        name: link.into(),
        max_range,
        min_surface,
    })
}
