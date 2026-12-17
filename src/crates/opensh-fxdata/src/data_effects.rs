//! The weapons' particle effects from the data (`documentation/rendering/effects/particles.md`,
//! "Effects from the data"): the effect links of the depth charges (`amun_DepthCharge`
//! `splash`, `bubbles`, `water_explosion`, `under_explosion`, `above_explosion`), of the
//! shells (`amun_Shell` `splash`, `explosion`, `trace`) and the guns' fire (`wpn_Cannon`
//! `Fire.effect`), read with the generator reader (`opensh_assets::particle_gen`) and turned
//! into the renderer's [`DataEffect`]s with their sprite textures.
//!
//! Units (`notes/formats/controllers/dat-effects.md`, "Generator reader"): sizes, speeds and
//! the emission radius are in the data's length unit (×
//! [`UNIT_METRES`]); `Size` is the sprite's width;
//! `Weight` a share of gravity; `EmissionArea` the emission disc's radius and the cone's
//! half-angle (degrees); `Alignement` 2 lies flat. *Likely*: with them the torpedo
//! explosion's spray (3 ± 2.5 at weight 0.8) climbs about 45–60 m, the observed column.
//!
//! Game hook, once at load: `let set = DataEffectSet::load(&vfs, &mut cache);` then
//! `set.apply(&mut renderer)`; the roles ([`WeaponEffects`]) go to the effects and combat
//! trackers.

use std::collections::HashMap;
use std::sync::Arc;

use glam::Vec3;
use opensh_assets::frame::UNIT_METRES;
use opensh_assets::particle_gen::{self, Blending, EffectGen, MATERIAL_LIBRARY, PARTICLE_LIBRARY};
use opensh_assets::{AssetCache, TextureAsset};
use opensh_core::color::srgb_u8_to_linear;
use opensh_formats::container::ObjectId;
use opensh_formats::controllers::{self, PropertyTree, Value};
use opensh_render::scene::{ColorSpace, TextureData};
use opensh_render::{
    DataBitmap, DataEffect, DataEffectId, DataEmitter, Renderer, ShellTrace, ShipFireEffects,
    SpriteAlpha,
};
use opensh_vfs::Vfs;

/// The library files the weapons' records sit in.
const LIBRARY: &str = "data/Library";
/// The shells' records (their node names carry the bore).
const SHELLS: &str = "data/Library/Shells.sim";
const SHELL_NODES: &str = "data/Library/Shells.dat";

/// A depth charge's effects (`amun_DepthCharge`; every charge of the three sets links the
/// same ones, so the first complete record is taken).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ChargeEffects {
    /// Entering the water.
    pub splash: Option<DataEffectId>,
    /// The sinking charge's bubbles.
    pub bubbles: Option<DataEffectId>,
    /// On the sea above the blast.
    pub water_explosion: Option<DataEffectId>,
    /// The blast under water.
    pub under_explosion: Option<DataEffectId>,
    /// A blast above the water.
    pub above_explosion: Option<DataEffectId>,
}

impl ChargeEffects {
    /// Whether the data gives the blast and the sea's answer.
    pub fn complete(&self) -> bool {
        self.under_explosion.is_some() && self.water_explosion.is_some()
    }
}

/// A shell's effects by its bore.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ShellEffects {
    /// Bore (m), from the shell's name.
    pub calibre: f32,
    /// Striking the sea.
    pub splash: Option<DataEffectId>,
    /// Striking a hull.
    pub explosion: Option<DataEffectId>,
    /// Its glowing trace in flight (the `trace` link).
    pub trace: Option<ShellTrace>,
}

/// Which registered effect each weapon shows (the roles of a [`DataEffectSet`]).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct WeaponEffects {
    pub charges: ChargeEffects,
    /// By bore, rising.
    pub shells: Vec<ShellEffects>,
    /// The guns' fire by bore, rising.
    pub guns: Vec<(f32, DataEffectId)>,
    /// The torpedoes' bubbles: the tubes' eject cloud and each torpedo's trail.
    pub torpedoes: crate::torpedo_bubbles::TorpedoBubbles,
    /// The time-fused rounds' bursts in the air by bore, rising (`amun_Shell`
    /// `Detonation.effect`: the anti-aircraft shells' `@AAGun_explosion`).
    pub flak: Vec<(f32, DataEffectId)>,
    /// The aircraft's damage trails, splinter bursts and crash (`crate::air_effects`).
    pub aircraft: crate::air_effects::AircraftEffects,
}

impl WeaponEffects {
    /// The effects of the shell nearest `calibre` (m) in bore.
    pub fn shell(&self, calibre: f32) -> Option<ShellEffects> {
        let list: Vec<(f32, ShellEffects)> = self.shells.iter().map(|s| (s.calibre, *s)).collect();
        nearest(&list, calibre)
    }

    /// The fire of the gun nearest `calibre` (m) in bore.
    pub fn gun_fire(&self, calibre: f32) -> Option<DataEffectId> {
        nearest(&self.guns, calibre)
    }

    /// The air burst of the time-fused round nearest `calibre` (m) in bore.
    pub fn flak_burst(&self, calibre: f32) -> Option<DataEffectId> {
        nearest(&self.flak, calibre)
    }
}

/// The weapons' effects of a data set and what the renderer needs of them.
#[derive(Debug, Clone, Default)]
pub struct DataEffectSet {
    /// The effects, [`DataEffectId`]`(i)` = `effects[i]`, with their library names.
    pub effects: Vec<(String, DataEffect)>,
    /// Their textures (`DataBitmap::sprite` indexes this) and how each is blended.
    pub sprites: Vec<(Arc<TextureAsset>, SpriteAlpha)>,
    /// What each weapon shows.
    pub roles: WeaponEffects,
    /// The oil spots drawn on sinking ships' slicks ([`OIL_SPOT`]).
    pub slick: Option<DataEffectId>,
    /// The burning ships' fires ([`FIRE_SMALL`], [`FIRE_BIG`]).
    pub ship_fire: ShipFireEffects,
    /// The damage zones' named effects (the `#name` of every non-fire `Effect<n>` line of
    /// `Zones.cfg` the particle library has), by library name.
    pub zone_effects: Vec<(String, DataEffectId)>,
}

/// The damage zones' effect file (`Effect<n>=#<name>, <percent>` lines).
const ZONES_CFG: &str = "data/Zones.cfg";

/// The distinct `#name`s of the effect lines of a `Zones.cfg` other than the fire links
/// (the fire model plays those), in file order.
pub fn zone_effect_names(zones: &str) -> Vec<String> {
    let mut names: Vec<String> = Vec::new();
    for line in zones.lines() {
        let line = line.split(';').next().unwrap_or("").trim();
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        // The cargo explosions' effects (`[Global Params]` `AmmoExplosion=#..`,
        // `FuelExplosion=#..`) are registered with the zones'.
        let key = key.trim().to_ascii_lowercase();
        if !(key.starts_with("effect") || key == "ammoexplosion" || key == "fuelexplosion") {
            continue;
        }
        // An OAE line may repeat `Effect1=` inside its value.
        let value = value.rsplit('=').next().unwrap_or("");
        let name = value.split(',').next().unwrap_or("").trim();
        if name.len() < 2
            || !name.starts_with('#')
            || name.eq_ignore_ascii_case(FIRE_SMALL)
            || name.eq_ignore_ascii_case(FIRE_BIG)
            || names.iter().any(|n| n.eq_ignore_ascii_case(name))
        {
            continue;
        }
        names.push(name.to_string());
    }
    names
}

impl DataEffectSet {
    /// The registered zone effect called `name` (any letter case).
    pub fn zone_effect(&self, name: &str) -> Option<DataEffectId> {
        self.zone_effects
            .iter()
            .find(|(n, _)| n.eq_ignore_ascii_case(name))
            .map(|(_, id)| *id)
    }
}

/// The particle library's small fire, the damage zones' fire link (`Zones.cfg`
/// `Effect<n>=#Fire_small, <start %>`; `documentation/rendering/sinking.md`, "Fire").
pub const FIRE_SMALL: &str = "#Fire_small";
/// The particle library's big fire (`Zones.cfg` `#Fire_big`): flames and, below them, the
/// big smoke generator.
pub const FIRE_BIG: &str = "#Fire_big";

/// The particle library's dark spots of spilt oil (`splash_donut` sprites lying on the
/// sea), drawn on the sinking ships' slicks (`documentation/rendering/sinking.md`, "Oil").
pub const OIL_SPOT: &str = "#Oil_spot";

/// The bore (m) written in a name: `105mm`, `16Inch`, `5_25Inch` (the first such token).
pub fn calibre_in_name(name: &str) -> Option<f32> {
    let lower = name.to_ascii_lowercase();
    for (unit, metres) in [("mm", 0.001), ("inch", 0.0254)] {
        let mut from = 0;
        while let Some(k) = lower[from..].find(unit) {
            let end = from + k;
            let digits: String = lower[..end]
                .chars()
                .rev()
                .take_while(|c| c.is_ascii_digit() || *c == '_')
                .collect::<Vec<_>>()
                .into_iter()
                .rev()
                .collect();
            let digits = digits.trim_start_matches('_');
            if digits.chars().next().is_some_and(|c| c.is_ascii_digit())
                && let Ok(v) = digits.replacen('_', ".", 1).parse::<f32>()
                && v > 0.0
            {
                return Some(v * metres);
            }
            from = end + unit.len();
        }
    }
    None
}

/// The nearest entry by bore of a list rising in bore.
fn nearest<T: Copy>(list: &[(f32, T)], calibre: f32) -> Option<T> {
    list.iter()
        .min_by(|a, b| {
            (a.0.ln() - calibre.max(1e-3).ln())
                .abs()
                .total_cmp(&(b.0.ln() - calibre.max(1e-3).ln()).abs())
        })
        .map(|e| e.1)
}

impl DataEffectSet {
    /// Reads the weapons' effects of the data set (empty when it has no particle
    /// library).
    pub fn load(vfs: &Vfs, cache: &mut AssetCache) -> Self {
        let mut b = Builder {
            vfs,
            set: Self::default(),
            by_node: HashMap::new(),
            textures: HashMap::new(),
        };
        let Ok(library) = cache.scene(vfs, PARTICLE_LIBRARY) else {
            return b.set;
        };
        let mut sims: Vec<String> = vfs
            .files_in(LIBRARY)
            .into_iter()
            .map(|e| e.path.clone())
            .filter(|p| p.to_ascii_lowercase().ends_with(".sim"))
            .collect();
        sims.sort();
        // Depth charges: the links most of the ships' complete records share (the charges'
        // own file's first on a tie), the aircraft's (inside the bomb files' stores) only
        // when no ship's record has any (GWX's own file is empty: its one ship's record is
        // the hedgehog's).
        sims.sort_by_key(|p| !p.to_ascii_lowercase().ends_with("/depthcharges.sim"));
        let keys = [
            "splash",
            "bubbles",
            "water_explosion",
            "under_explosion",
            "above_explosion",
        ];
        // (links, records sharing them, a ship's charge record rather than one inside an
        // aircraft's store)
        let mut records: Vec<([Option<ObjectId>; 5], u32, bool)> = Vec::new();
        for path in &sims {
            let Ok(scene) = cache.scene(vfs, path) else {
                continue;
            };
            for c in &scene.controllers {
                // A charge's own record, or one held inside another (the aircraft's charges
                // in the bomb files).
                let Some(tree) = controllers::decode(c).ok().and_then(|b| b.tree().cloned()) else {
                    continue;
                };
                let prefix = if c.class == "amun_DepthCharge" {
                    ""
                } else if tree.get("amun_DepthCharge").is_some() {
                    "amun_DepthCharge."
                } else {
                    continue;
                };
                let id = |k: &str| {
                    tree.get(&format!("{prefix}{k}"))
                        .and_then(Value::as_id)
                        .filter(|i| !i.is_none())
                };
                if id("under_explosion").is_none() {
                    continue;
                }
                let links = keys.map(id);
                let own = prefix.is_empty();
                match records
                    .iter_mut()
                    .find(|(l, _, o)| *l == links && *o == own)
                {
                    Some((_, n, _)) => *n += 1,
                    None => records.push((links, 1, own)),
                }
            }
        }
        // The ships' records when there are any, then the first of the most shared
        // (`max_by_key` keeps the last of equals).
        let ships = records.iter().any(|r| r.2);
        if let Some((links, _, _)) = records
            .iter()
            .filter(|r| r.2 == ships)
            .rev()
            .max_by_key(|r| r.1)
        {
            let mut link = |i: usize| links[i].and_then(|n| b.effect(cache, &library, n));
            b.set.roles.charges = ChargeEffects {
                splash: link(0),
                bubbles: link(1),
                water_explosion: link(2),
                under_explosion: link(3),
                above_explosion: link(4),
            };
        }
        // Shells by the bore in their names.
        if let (Ok(sim), Ok(nodes)) = (cache.scene(vfs, SHELLS), cache.scene(vfs, SHELL_NODES)) {
            let mut shells: Vec<ShellEffects> = Vec::new();
            for c in &sim.controllers {
                let Some(tree) = tree_of(c, "amun_Shell") else {
                    continue;
                };
                let Some(calibre) = nodes.name(c.target).and_then(calibre_in_name) else {
                    continue;
                };
                if shells.iter().any(|s| (s.calibre - calibre).abs() < 1e-4) {
                    continue;
                }
                let id = |k: &str| tree.get(k).and_then(Value::as_id).filter(|i| !i.is_none());
                let splash = id("splash").and_then(|n| b.effect(cache, &library, n));
                let explosion = id("explosion").and_then(|n| b.effect(cache, &library, n));
                let trace = id("trace")
                    .and_then(|n| b.effect(cache, &library, n))
                    .and_then(|e| ShellTrace::from_effect(&b.set.effects[usize::from(e.0)].1));
                shells.push(ShellEffects {
                    calibre,
                    splash,
                    explosion,
                    trace,
                });
            }
            shells.sort_by(|a, b| a.calibre.total_cmp(&b.calibre));
            b.set.roles.shells = shells;
            // The air bursts of the time-fused rounds (`Detonation.effect`), by bore; at a bore
            // with more than one (the 88 mm's flak and star shell) the one most rounds share.
            let bursts: Vec<(f32, ObjectId)> = sim
                .controllers
                .iter()
                .filter_map(|c| {
                    let tree = tree_of(c, "amun_Shell")?;
                    let calibre = nodes.name(c.target).and_then(calibre_in_name)?;
                    let id = tree
                        .get("Detonation.effect")
                        .and_then(Value::as_id)
                        .filter(|i| !i.is_none())?;
                    Some((calibre, id))
                })
                .collect();
            b.set.roles.flak = flak_links(&bursts)
                .into_iter()
                .filter_map(|(calibre, id)| Some((calibre, b.effect(cache, &library, id)?)))
                .collect();
        }
        // Guns' fire by the bore in their barrels' names.
        for path in &sims {
            let Ok(scene) = cache.scene(vfs, path) else {
                continue;
            };
            for c in &scene.controllers {
                let Some(tree) = tree_of(c, "wpn_Cannon") else {
                    continue;
                };
                let barrel = tree
                    .get("obj_Turret.Barrel")
                    .and_then(Value::as_str)
                    .or_else(|| tree.get("Fire.barrel").and_then(Value::as_str));
                let Some(calibre) = barrel.and_then(calibre_in_name) else {
                    continue;
                };
                if b.set
                    .roles
                    .guns
                    .iter()
                    .any(|g| (g.0 - calibre).abs() < 1e-4)
                {
                    continue;
                }
                let Some(fx) = tree
                    .get("Fire.effect")
                    .and_then(Value::as_id)
                    .filter(|i| !i.is_none())
                    .and_then(|n| b.effect(cache, &library, n))
                else {
                    continue;
                };
                b.set.roles.guns.push((calibre, fx));
            }
        }
        b.set.roles.guns.sort_by(|a, b| a.0.total_cmp(&b.0));
        // The slicks' oil spots.
        b.set.slick = library
            .node_by_name(OIL_SPOT)
            .map(|n| n.id)
            .and_then(|n| b.effect(cache, &library, n));
        // The ships' fires, their smoke coloured as the data draws it.
        let mut fire = |name: &str| {
            let node = library.node_by_name(name)?.id;
            let id = b.effect(cache, &library, node)?;
            Some(b.set.with_texture_colours(id, name))
        };
        b.set.ship_fire = ShipFireEffects {
            small: fire(FIRE_SMALL),
            big: fire(FIRE_BIG),
        };
        // The damage zones' other named effects (splinter blasts, oil traces, bubbles, smoke,
        // flares), the names the set's `Zones.cfg` uses.
        if let Ok(bytes) = vfs.read(ZONES_CFG) {
            for name in zone_effect_names(&String::from_utf8_lossy(&bytes)) {
                let Some(node) = library.node_by_name(&name).map(|n| n.id) else {
                    continue;
                };
                if let Some(id) = b.effect(cache, &library, node) {
                    b.set.zone_effects.push((name, id));
                }
            }
        }
        // The torpedoes' bubbles (`crate::torpedo_bubbles`).
        let torpedoes = crate::torpedo_bubbles::read(vfs, cache, &mut |cache, scene, node| {
            b.effect(cache, scene, node)
        });
        crate::torpedo_bubbles::bubble_speeds(&torpedoes, &mut b.set.effects);
        b.set.roles.torpedoes = torpedoes;
        // The aircraft's damage trails, splinter bursts and crash (`crate::air_effects`).
        b.set.roles.aircraft = crate::air_effects::read(vfs, &library, &mut |scene, node| {
            b.effect(cache, scene, node)
        });
        b.set
    }

    /// A copy of effect `id` registered as `name`, its blended bitmaps' colour keys
    /// multiplied by their texture's mean colour (weighted by its alpha): the data tints a
    /// dark smoke texture with its keys (the big fire's smoke: dark grey keys on a dark
    /// grey-brown texture, near black; stock's pale keys on a dark blue-grey one), while the
    /// renderer's sprites keep only the texture's relative detail (as the funnel smoke's
    /// colour, `crate::funnel_smoke`). Additive bitmaps keep their keys.
    fn with_texture_colours(&mut self, id: DataEffectId, name: &str) -> DataEffectId {
        let Some((_, effect)) = self.effects.get(usize::from(id.0)) else {
            return id;
        };
        let mut effect = effect.clone();
        for b in effect
            .emitters
            .iter_mut()
            .flat_map(|e| e.bitmaps.iter_mut())
        {
            if b.additive {
                continue;
            }
            // A texture the data set lacks (the stock copy here): a dark smoke texture's
            // mean (*guess*, about the packs' and stock's smoke textures).
            let mean = b
                .sprite
                .and_then(|s| self.sprites.get(usize::from(s)))
                .and_then(|(t, _)| texture_mean(&t.rgba))
                .unwrap_or(Vec3::splat(MISSING_SMOKE_TEXTURE));
            if b.colours.is_empty() {
                b.colours.push((0.0, Vec3::ONE));
            }
            // A first key later than the second (the packs' big smoke: 0.2, then 0.03) is
            // read as the curve's start (*our reading*; taken as written it held the
            // puffs black and fully opaque for the first fifth of their life).
            if b.colours.len() > 1 && b.colours[0].0 > b.colours[1].0 {
                b.colours[0].0 = 0.0;
            }
            if b.opacity_curve.len() > 1 && b.opacity_curve[0][0] > b.opacity_curve[1][0] {
                b.opacity_curve[0][0] = 0.0;
            }
            for (_, c) in &mut b.colours {
                *c *= mean * SMOKE_TEXTURE_GAIN;
            }
        }
        self.effects.push((format!("{name} (ship fire)"), effect));
        DataEffectId((self.effects.len() - 1) as u16)
    }

    /// Each registered effect's duration (s), by id.
    pub fn durations(&self) -> Vec<f32> {
        self.effects.iter().map(|(_, e)| e.duration()).collect()
    }

    /// The registered effect named `name` in the particle library, if any.
    pub fn by_name(&self, name: &str) -> Option<DataEffectId> {
        self.effects
            .iter()
            .position(|(n, _)| n == name)
            .map(|i| DataEffectId(i as u16))
    }

    /// Hands the effects and their textures to `renderer` (once per renderer).
    pub fn apply(&self, renderer: &mut Renderer) {
        let data: Vec<TextureData> = self
            .sprites
            .iter()
            .map(|(t, _)| TextureData {
                label: t.name.clone(),
                width: t.width,
                height: t.height,
                pixels: t.rgba.clone(),
                color_space: ColorSpace::Srgb,
            })
            .collect();
        let sprites: Vec<(&TextureData, SpriteAlpha)> = data
            .iter()
            .zip(&self.sprites)
            .map(|(d, (_, mode))| (d, *mode))
            .collect();
        renderer.set_data_effects(
            self.effects.iter().map(|(_, e)| e.clone()).collect(),
            &sprites,
        );
        renderer.set_slick_effect(self.slick);
        renderer.set_ship_fire_effects(self.ship_fire);
        tracing::info!(
            "data effects: {} effects, {} textures; charges {:?}, {} shells, {} guns",
            self.effects.len(),
            self.sprites.len(),
            self.roles.charges,
            self.roles.shells.len(),
            self.roles.guns.len()
        );
    }
}

/// One effect per bore from `(bore, effect)` links: at a bore with several, the effect most
/// links share overall (the first such on a tie); rising in bore.
fn flak_links(links: &[(f32, ObjectId)]) -> Vec<(f32, ObjectId)> {
    let shared = |id: ObjectId| links.iter().filter(|(_, l)| *l == id).count();
    let mut out: Vec<(f32, ObjectId)> = Vec::new();
    for &(calibre, id) in links {
        match out.iter_mut().find(|(c, _)| (c - calibre).abs() < 1e-4) {
            Some(e) if shared(id) > shared(e.1) => e.1 = id,
            Some(_) => {}
            None => out.push((calibre, id)),
        }
    }
    out.sort_by(|a, b| a.0.total_cmp(&b.0));
    out
}

/// The decoded body of `c` when it is of `class`.
fn tree_of(c: &opensh_formats::scene::Controller, class: &str) -> Option<PropertyTree> {
    if c.class != class {
        return None;
    }
    controllers::decode(c).ok()?.tree().cloned()
}

struct Builder<'a> {
    vfs: &'a Vfs,
    set: DataEffectSet,
    by_node: HashMap<ObjectId, Option<DataEffectId>>,
    /// Texture name → index in `set.sprites`.
    textures: HashMap<String, u16>,
}

impl Builder<'_> {
    /// The effect at `node` of the particle library, registered once.
    fn effect(
        &mut self,
        cache: &mut AssetCache,
        library: &opensh_formats::scene::Scene,
        node: ObjectId,
    ) -> Option<DataEffectId> {
        if let Some(id) = self.by_node.get(&node) {
            return *id;
        }
        let gens = particle_gen::effect(library, node);
        let effect = DataEffect {
            emitters: gens
                .iter()
                .map(|g| self.emitter(cache, library, g))
                .collect(),
            under_water: particle_gen::under_water(library, node),
        }
        .sanitized();
        let id = (!effect.emitters.is_empty()).then(|| {
            let name = library.name(node).unwrap_or("").to_string();
            self.set.effects.push((name, effect));
            DataEffectId((self.set.effects.len() - 1) as u16)
        });
        self.by_node.insert(node, id);
        id
    }

    fn emitter(
        &mut self,
        cache: &mut AssetCache,
        library: &opensh_formats::scene::Scene,
        g: &EffectGen,
    ) -> DataEmitter {
        let p = &g.generator;
        let s = p.global;
        let bitmaps = p
            .bitmaps
            .iter()
            .map(|b| {
                let sprite = b
                    .material
                    .and_then(|m| self.sprite(cache, library, m, sprite_mode(b)));
                data_bitmap(b, &s, sprite)
            })
            .collect();
        DataEmitter {
            offset: g.offset,
            life: if p.life_time > 0.0 { p.life_time } else { 1.0 },
            radius: p.emission_area[0] * UNIT_METRES,
            cone: p.emission_area[1].to_radians(),
            bitmaps,
        }
    }

    /// The sprite index of material `m`'s texture (registered once per texture).
    fn sprite(
        &mut self,
        cache: &mut AssetCache,
        library: &opensh_formats::scene::Scene,
        m: ObjectId,
        mode: SpriteAlpha,
    ) -> Option<u16> {
        let (name, path, embedded) = match library.material(m).and_then(|m| m.texture.as_ref()) {
            Some(t) => (
                t.name.clone(),
                PARTICLE_LIBRARY.to_string(),
                t.embedded.clone(),
            ),
            None => {
                let from_materials =
                    cache
                        .scene(self.vfs, MATERIAL_LIBRARY)
                        .ok()
                        .and_then(|mats| {
                            let t = mats.material(m)?.texture.as_ref()?;
                            Some((
                                t.name.clone(),
                                MATERIAL_LIBRARY.to_string(),
                                t.embedded.clone(),
                            ))
                        });
                match from_materials {
                    Some(found) => found,
                    // Else any library file holding a textured material of that id (a
                    // pack's effects name materials another library file defines, e.g. its
                    // ring sprite of the shell and bullet water splashes).
                    None => {
                        let index = opensh_assets::unit::library_index(self.vfs, cache);
                        let file = index.material_file(m)?.to_string();
                        let scene = cache.scene(self.vfs, &file).ok()?;
                        let t = scene.material(m)?.texture.as_ref()?;
                        (t.name.clone(), file, t.embedded.clone())
                    }
                }
            }
        };
        let key = format!("{}:{mode:?}", name.to_ascii_lowercase());
        if let Some(i) = self.textures.get(&key) {
            return Some(*i);
        }
        if self.set.sprites.len() >= opensh_render::DATA_SPRITES {
            return None;
        }
        let asset = cache
            .textures
            .resolve(self.vfs, &name, &path, embedded.as_deref())?;
        self.set.sprites.push((asset, mode));
        let i = (self.set.sprites.len() - 1) as u16;
        self.textures.insert(key, i);
        Some(i)
    }
}

/// How a bitmap's texture gives its coverage (`Blending`).
pub fn sprite_mode(b: &particle_gen::GenBitmap) -> SpriteAlpha {
    match b.blending {
        Blending::Additive => SpriteAlpha::Luminance,
        Blending::Alpha => SpriteAlpha::Alpha,
    }
}

/// The renderer's bitmap of a generator's bitmap `b` under its generator's scales `s`
/// (metres, seconds, linear colours; the units of this module's head), its texture
/// `sprite`. Shared with the hull sprays (`crate::ship_spray::hull_spray`).
pub fn data_bitmap(
    b: &particle_gen::GenBitmap,
    s: &particle_gen::GlobalScale,
    sprite: Option<u16>,
) -> DataBitmap {
    let colours = b
        .colours
        .iter()
        .scan(false, |ended, (t, c)| {
            // The keys up to the first at the life's end (padding after it).
            if *ended {
                return None;
            }
            *ended = *t >= 1.0;
            Some((*t, *c))
        })
        .map(|(t, c)| {
            let lin = srgb_u8_to_linear;
            (
                t,
                Vec3::new(lin(c[0]), lin(c[1]), lin(c[2])) * b.colour_scale,
            )
        })
        .collect();
    DataBitmap {
        sprite,
        additive: b.blending == Blending::Additive,
        flat: b.alignment == 2,
        max: b.max_particles,
        life: b.life[0] * s.life,
        life_variation: b.life[1] * s.life,
        rate: b.rate * s.density,
        rate_curve: b.rate_curve.0.clone(),
        size: b.size * s.size * UNIT_METRES,
        size_variation: b.size_variation * s.size * UNIT_METRES,
        size_curve: b.size_curve.0.clone(),
        direction: b.direction,
        speed: b.speed * s.velocity * UNIT_METRES,
        speed_variation: b.speed_variation * s.velocity * UNIT_METRES,
        speed_curve: b.speed_curve.0.clone(),
        weight: b.weight * s.weight,
        weight_curve: b.weight_curve.0.clone(),
        weight_variation: b.weight_variation * s.weight,
        opacity: b.opacity * s.opacity,
        opacity_variation: b.opacity_variation * s.opacity,
        // A fast generator's opacity rides on its colour keys.
        opacity_curve: if b.opacity_curve.0.is_empty() {
            b.colour_opacity.0.clone()
        } else {
            b.opacity_curve.0.clone()
        },
        colours,
        wind: b.wind_coef,
        spin_variation: b.spin_variation.to_radians() * s.spin,
        start: b.time_to_start[0],
    }
}

/// Factor on a fire smoke's colour from its keys and texture (*our fit*: the product
/// alone, near black (linear 0.002–0.01), drew the packs' plumes as flat black shapes
/// without the observer's brown-grey shading in the billows; with it their cores stay near
/// black under an overcast sky).
pub const SMOKE_TEXTURE_GAIN: f32 = 2.0;
/// Mean linear colour assumed for a fire's smoke texture the data set lacks (*guess*: the
/// smoke textures of the sets that have them are dark grey to blue-grey, sRGB 25–50).
pub const MISSING_SMOKE_TEXTURE: f32 = 0.025;

/// The mean linear colour of RGBA texels, weighted by their alpha.
fn texture_mean(rgba: &[u8]) -> Option<Vec3> {
    let (mut sum, mut w) = (Vec3::ZERO, 0.0f64);
    for p in rgba.chunks_exact(4) {
        let a = f32::from(p[3]) / 255.0;
        let lin = srgb_u8_to_linear;
        sum += Vec3::new(lin(p[0]), lin(p[1]), lin(p[2])) * a;
        w += f64::from(a);
    }
    (w > 0.0).then(|| sum / w as f32)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bores_from_names() {
        let near = |a: Option<f32>, b: f32| a.is_some_and(|a| (a - b).abs() < 1e-4);
        assert!(near(calibre_in_name("105mm_HE_shell"), 0.105));
        assert!(near(calibre_in_name("16Inch_AP_shell"), 0.4064));
        assert!(near(calibre_in_name("5_25Inch_AA_shell"), 0.13335));
        assert!(near(
            calibre_in_name("<88mm_UDeck_Gun_High_Body>105"),
            0.088
        ));
        assert!(near(
            calibre_in_name("<20mmTwin_UFlak_High_Body>20mm21_UFlak_BODY"),
            0.02
        ));
        assert_eq!(calibre_in_name("2pdr_HE_shell"), None);
        assert_eq!(nearest(&[(0.02, 1), (0.088, 2), (0.15, 3)], 0.1), Some(2));
        assert_eq!(nearest::<u8>(&[], 0.1), None);
    }

    #[test]
    fn flak_bursts_by_bore_take_the_shared_link() {
        let (aa, star) = (ObjectId(1), ObjectId(2));
        let links = [(0.088, aa), (0.088, star), (0.02, aa), (0.105, aa)];
        assert_eq!(
            flak_links(&links),
            vec![(0.02, aa), (0.088, aa), (0.105, aa)]
        );
        // A star shell listed first at its bore still gives way to the flak burst.
        let links = [(0.088, star), (0.088, aa), (0.02, aa)];
        assert_eq!(flak_links(&links), vec![(0.02, aa), (0.088, aa)]);
    }

    #[test]
    fn zone_effect_names_skip_fires_and_repeats() {
        let cfg = "[Load]\nEffect1=#Fire_small, 40\nEffect2=#Small_splinter_explosion, 100\n\
                   [Hold]\nEffect1=#small_splinter_explosion, 50\nEffect2=#dc_bubbles, 10\nEffect3=nothing\n";
        assert_eq!(
            zone_effect_names(cfg),
            vec!["#Small_splinter_explosion", "#dc_bubbles"]
        );
    }
}
