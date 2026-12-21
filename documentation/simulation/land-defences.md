# Land defences

## Land defences

Module `land` (`src/crates/opensh-sim/src/land.rs`; the campaign side in `campaign/living-world.md`, "The
living world"). Coast batteries, flak sites and searchlights of the campaign's land layer
near the boat, kept in their own table (`state.land`, not units: they do not move; they
take damage from the guns of the player's side, "Shooting at sites" below). The game adds a land group's sites when it streams in
(`land::add_sites(state, vfs, &LandCatalog, date, &specs)`, specs from
`opensh_campaign::world::land::site_specs`) and drops them when it leaves
(`land::remove_group`): a site out of play never comes back (the group entering again adds
new sites), so its row keeps only its inline values (guns, name, class, model and loadout
freed, `land::release_site`; the index stays for its rounds in flight and the batteries'
random draws). Saved as `land`.

| Item | Rule |
|------|------|
| Sites | Every land-layer unit but air bases (`Type` 406) and naval bases (407; their models are empty). Its guns: the class's `data/Land/<F>/<F>.eqp` links and `.sim` guns on the date (`GunLibrary::unit_guns`, as ships; *data*: stock `CDBunker*` carry 15-inch, 8-inch and 4.7-inch twin or single mounts, `CDAAPlatform` flak by its loadout). Kind: a class named `*SearchLight*` is a searchlight (no guns in any set); a site with only anti-aircraft mounts is flak; one with guns a battery; one without guns a structure (`SiteKind::Structure`: the packs' farm houses, village, lighthouses, memorial, island and undersea scenery, and platforms and bunkers not armed on the date; drawn and hittable, never firing). Side, crew rating, position and heading from the layer (*data*). |
| Fire | Batteries and flak fire at the nearest surfaced hostile submarine within the lower of the gun's range and `[AI Cannons]` (flak: `[AI AA guns]`) `Max fire range` (*data*, as ships), each gun at its round time plus the AI's pause before each volley as for ships (uniform up to `Max fire wait` × the crew's pause factor, a volley being the clip, at most 10 rounds; *data*), spread over the volley's rounds. They fire only at a boat seen. A mount engages only a boat inside its limits, the bearing taken clockwise from the site's heading: the library mount's `Traverse` and `Elevation` (*data*), and for a gun fitted at an `.eqp` node the site's standalone `obj_Turret` controller named for that node (`cfg#<node>_<model>`; OAE's `LAA_AAMaunsell*` sea forts carry one per mount) whose `Traverse`/`Elevation` replace them and whose `Fire[]` windows (`trav_min/max`, `elev_min/max`, degrees; a window with min above max wraps through north) list where it may fire: the bearing must be in a window's traverse and the elevation the shot needs at that range (the gun's range table) in its elevation (*data*: stock-like sea-fort mounts have a low-fire window over the open side and a high-angle-only window, elevation 60-90, over the rest, so a surface boat there is not engaged). Mounts without such a controller have the library's limits only (`LandSite::guns[].can_engage`, `guns::in_sector`). Every land unit's `.sns` links the AI's visual set (*data*), so a site sees out to `AI_Sensors.dat` `AI_Visual` `MaxRange` (*data*: stock 8000 m, OAE 9000, GWX 17 000) within the visibility; in the dark (daylight below the visual model's 0.7, `sensors::SILHOUETTE_NIGHT_LIGHT`) only a hull's silhouette out to 3 km (`sensors::SILHOUETTE_NIGHT_RANGE`, the visual model's night rule, *tuning*). A searchlight does not help them see: it comes on once the boat is spotted ("Searchlights" below). |
| Model and footprint | The class's model `data/Land/<F>/<F>.dat` (`LandSite::model`, *data*) and its cfg `[Unit] Length` × `Width` (`size`, *data*: stock large bunker 11.5 × 13.8 m); the footprint is a circle of half the longer side, at least 5 m (`land::hits::MIN_FOOTPRINT_M`, *guess*). Drawn by the game (`rendering/land-sites.md`) from `Snapshot.land` (`LandSiteView`: model, position, heading, kind, side, destroyed, health), turned to the layer unit's `Heading` (*data*: about 70 % of the stock sites and most pack sites face other than north). The footprint stays a circle. |
| Shells | Fired from the ground height at the site (the world relief through the simulation's sea-floor source, *data*); without a relief 15 m (`SITE_HEIGHT_M`, *guess*). Time of flight from the gun's ballistics. Each volley lays on a random point of the boat's silhouette above the water (`guns::silhouette_aim`) and its rounds fall statistically round it; ships' guns lay on their target's box and fly their rounds (`guns.md`, "AI gunnery"). The fall round it: uniform across the line ± range × tan(`Max error angle` × the crew's spread factor), along it ± twice that (*guess*); within the boat's outline across (the tower's span for an aim point above the casing, else the hull's) and her half-length along plus 10 m (`FALL_BAND_M`), a hit at that place on her (`LandShellHit`, then `damage::shell_hit_record` with the gun's damage record carried on the round, `land::LandShell::damage`: its `AP` and its reach beyond the room it strikes, as for ships' guns); else a splash (`ShellBurst`). Every round: `LandGunFired { site, gun, position, target }` (`gun`: the site's gun, index in `LandSite::guns`); the round in flight (`LandShell`) keeps its gun and firing tick, so the game draws it from that gun's muzzle (`rendering/land-sites.md`). The site keeps its `Loadout` label (`LandSite::loadout`, saved) for drawing its model with the same guns. |

Numbers (`opensh-campaign` `tests/it/real_world.rs`, `real_world_land_defences`): stock 121
land groups with 267 sites (173 batteries, 94 searchlights, all Allied; no flak sites), OAE
677 and GWX 958 sites (batteries, flak and searchlights of the Allies, the Axis and
neutrals). A surfaced Type VIIC stopped 4 km off a stock battery near Dover for 2 minutes
by day drew 127 rounds and 7 hits; off a pack battery in Shetland 41 rounds, 1 to 4 hits
(hull figures with the penetration rule under Guns "Hits": stock 0.767 after the
7 hits; OAE 0.900, GWX 0.855). At night 1.5 km off a searchlight of each set the
site sees the boat (the night silhouette) and its light burns on her within 10 s.

### Shooting at sites

The deck gun of the player's side engages a land site while it fires at will (`guns`,
`choose_site`): the site ordered for the station (`GunCommand::TargetSite`, a defence or a
structure: from the gun view's bearing or a click on the maps, `game/maps.md` "Land targets";
a unit target clears it and the other way round), before any unit, else, with no unit to
engage, the nearest hostile defence in action (structures only when ordered, *our choice*);
either within the gun's range, its arc and the visibility. An ordered site out of reach stays
ordered while the gun fires at will on others; a destroyed one is dropped
(`drop_gone_targets`). Holding fire, the gun fires at no site. Flak mounts and AI units do
not shoot at sites.
The gun lays as on a ship (slew plus `LAY_TIME`, the crew's range-estimate bias halving each
round, a range set by hand overriding it) and each round falls round the site's position
with the player's gunnery dispersion (`guns::ballistics::dispersion`, no crossing speed);
it strikes the site when it falls within the footprint plus the round's full-damage radius
`MinRadius` (`land::site_at`), else it bursts on the ground (`ShellBurst`). Rounds in flight
carry `ShellOutcome::Site { site, hit }` (saved).

| Item | Rule |
|------|------|
| Strength | `land::site_strength`: the `ColisionableObject` of the class's `.zon` (`Hit_Points`, `ArmorLevel`; *data*, some pack sites) where there is one; else the `ZonesCtrl` boxes' zones in `Zones.cfg` (*data*): their `HitPoints` summed (boxes of one zone merged as for fires), the highest `Armor Level`, the `Multiplier` weighted by the hit points; else 100 hit points (`SITE_HIT_POINTS`, *guess*: the commonest `HitPoints` of `Zones.cfg`). |
| A hit | `land::shell_on_site`: the round's effect (its `MinEF`..`MaxEF` draw; the same effect units as the hit points) × the multiplier × the share through the armour (`Zones.cfg` `[Global Params]`, the boat hull's rule `Penetration::share` of the round's `AP`). Event `LandSiteHit { site, shooter, position }`. |
| Near miss | `land::near_miss` (a round bursting on the ground, `ShellBurst`): every site in action whose footprint lies within the round's `MaxRadius` takes the round's effect × its share — all within `MinRadius` of the footprint, falling linearly to nothing at `MaxRadius` (`near_miss_share`, *our taper*: the data gives the two radii only) — through its armour as a hit. No `LandSiteHit` (it struck nothing); past the hit points destroyed as below. Real data: `real_world_land_site_near_misses` (opensh-campaign; 20 batteries of each set, each destroyed by one of its own gun's rounds bursting at its footprint's edge: their 40 hit points against rounds of `MaxEF` 50–1100; none worn by a round beyond `MaxRadius`). |
| Destroyed | Past its hit points: `destroyed`, `LandSiteDestroyed { site, position }`; its guns stop and its searchlight goes dark (`LandSite::in_action`); it stays drawn (no wreck model for land units in the data). Saved with the site (`damage`, `destroyed`, `strength`). |

The layers hold no vehicles or parked aircraft in any set, so none are drawn.

Tests: unit (`land.rs`): kinds by guns and class, a lighthouse without guns a structure
with its heading, a naval base none; (`land/hits.rs`): a site's footprint holds a point 5 m from it and not one 30 m
off; a near miss wears a site by the round's radii (all within `MinRadius`, half halfway
to `MaxRadius`, none beyond); a light round turns on armour 5 (AP 2 against 20: under the 0.2 threshold), two rounds
of 30 through it destroy a 50-point site, which is then no target; save round trips of the
site (`land/save.rs`) and of a shell falling on a site (`guns/save.rs`).
