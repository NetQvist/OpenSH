# Land defences

## Land defences

Module `land` (`src/crates/opensh-sim/src/land.rs`; the campaign side in `campaign/living-world.md`, "The
living world"). Coast batteries, flak sites and searchlights of the campaign's land layer
near the boat, kept in their own table (`state.land`, not units: they neither move nor take
damage yet). The game adds a land group's sites when it streams in
(`land::add_sites(state, vfs, &LandCatalog, date, &specs)`, specs from
`opensh_campaign::world::land::site_specs`) and drops them when it leaves
(`land::remove_group`). Saved as `land`.

| Item | Rule |
|------|------|
| Sites | Every land-layer unit but air bases (`Type` 406) and naval bases (407). Its guns: the class's `data/Land/<F>/<F>.eqp` links and `.sim` guns on the date (`GunLibrary::unit_guns`, as ships; *data*: stock `CDBunker*` carry 15-inch, 8-inch and 4.7-inch twin or single mounts, `CDAAPlatform` flak by its loadout). Kind: a class named `*SearchLight*` is a searchlight (no guns in any set); a site with only anti-aircraft mounts is flak; else a battery. Side, crew rating, position from the layer (*data*). |
| Fire | Batteries and flak fire at the nearest surfaced hostile submarine within the lower of the gun's range and `[AI Cannons]` (flak: `[AI AA guns]`) `Max fire range` (*data*, as ships), each gun at its round time plus the AI's pause before each volley as for ships (uniform up to `Max fire wait` × the crew's pause factor, a volley being the clip, at most 10 rounds; *data*), spread over the volley's rounds. They fire only at a boat seen. Every land unit's `.sns` links the AI's visual set (*data*), so a site sees out to `AI_Sensors.dat` `AI_Visual` `MaxRange` (*data*: stock 8000 m, OAE 9000, GWX 17 000) within the visibility; in the dark (daylight below the visual model's 0.7, `sensors::SILHOUETTE_NIGHT_LIGHT`) only a hull's silhouette out to 3 km (`sensors::SILHOUETTE_NIGHT_RANGE`, the visual model's night rule, fitted to an observation). A searchlight does not help them see (the owner, 2026-12-13): it comes on once the boat is spotted ("Searchlights" below). The owner (2026-12-13, `notes/observed/career/campaign-world.md`): shore batteries and flak open up on a surfaced boat in range. |
| Shells | Fired from the ground height at the site (the world relief through the simulation's sea-floor source, *data*); without a relief 15 m (`SITE_HEIGHT_M`, *guess*). Time of flight from the gun's ballistics. Each volley lays on a random point of the boat's silhouette above the water, as ships' guns (`guns::silhouette_aim`; the owner, 2026-12-13). The fall round it: uniform across the line ± range × tan(`Max error angle` × the crew's spread factor), along it ± twice that (*guess*); within the boat's outline across (the tower's span for an aim point above the casing, else the hull's) and her half-length along plus 10 m (`FALL_BAND_M`), a hit at that place on her (`LandShellHit`, then `damage::shell_hit` with the gun's damage record, armour rules as for ships' guns); else a splash (`ShellBurst`). Every round: `LandGunFired`. |

Numbers (`opensh-campaign` `tests/it/real_world.rs`, `real_world_land_defences`): stock 121
land groups with 267 sites (173 batteries, 94 searchlights, all Allied; no flak sites), OAE
677 and GWX 958 sites (batteries, flak and searchlights of the Allies, the Axis and
neutrals). A surfaced Type VIIC stopped 4 km off a stock battery near Dover for 2 minutes
by day drew 127 rounds and 7 hits; off a pack battery in Shetland 41 rounds, 1 to 4 hits
(hull figures with the penetration rule of 2026-12-13 under Guns "Hits": stock 0.767 after the
7 hits, was 1.0; OAE 0.900, GWX 0.855). At night 1.5 km off a searchlight of each set the
site sees the boat (the night silhouette) and its light burns on her within 10 s.
