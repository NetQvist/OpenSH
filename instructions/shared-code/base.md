# Shared code: base crates

Building blocks of the lowest layers: `opensh-formats`, `opensh-vfs`, `opensh-core`, `opensh-memtrack`, `opensh-save`, `opensh-testkit` and the workspace dependencies. Rules and the crate index: `README.md`.

### opensh-formats

| Need | Use | Crate |
|------|-----|-------|
| Bounds-checked little-endian reading, `FormatError` | `reader::Reader` (crate-private), `FormatError` | `opensh-formats` |
| cp1252 text (every data text file; never `from_utf8_lossy` or a byte-to-`char` map), and back to a byte for the bitmap fonts | `text::{decode_cp1252, encode_cp1252_char}` | `opensh-formats` |
| Searching raw file bytes for a name (class names, set names; never a hand-rolled `windows()` scan) | `search::{find, contains, contains_ignore_case}` | `opensh-formats` |
| A scene file's node names only (no meshes, materials or controllers), for name lookups | `scene::Scene::parse_names` | `opensh-formats` |
| INI dialect, value parsing (`parse_bool/f64/i64`, `parse_f64_comma` for a decimal comma, `split_list`) | `ini` | `opensh-formats` |
| A value before any `;`: in a section as a number, integer/float with a default, owned text; of a raw line (never `split(';').next()` by hand) | `ini::Section::{value, num, int_or, float_or, text}`, `ini::value_part` | `opensh-formats` |
| Images | `tga::decode` → RGBA8 top-left | `opensh-formats` |
| 2D layout file, menu strings, colours `0xRRGGBBAA` | `menu::{MenuLayout, StringTable, Rgba}` | `opensh-formats` |
| Message and UI lines by id (the set's string over OpenSH's own table `strings/en_opensh.txt`, shown part before `;`, nothing when missing); never player-visible text in code | `lines::{LineTable, display_part, own_line, OWN_FIRST}`, loaded by `opensh_assets::language::load_lines`; per crate `opensh_player::messages::Messages`, `opensh_campaign::world::WorldTexts`, `opensh_ui::Ui::menu_string`; ids in `opensh_player::text_ids`, `opensh_ui::screens::own` | `opensh-formats` |
| A language's texts and what a set offers (never a hand-built `<lang>_menu.txt` path or `en`/`de` match): codes, menu table with English fallback, own lines, offered languages, the data's defaults (`documentation/game/languages.md`) | `opensh_formats::language::{code, CODES, ENGLISH, menu_path}`; `opensh_assets::language::{load_menu_table, load_own, load_lines, text_language, text_languages, ..}` | `opensh-formats`, `opensh-assets` |
| Container records, object ids | `container::{Container, Record, ObjectId}` | `opensh-formats` |
| Controller bodies → typed values; a number whether float or integer (never `as_f32` alone, which drops integers) | `controllers::decode` (`PropertyTree::get("A.B")`, `Value::as_*`); `PropertyTree::number`, `Value::as_number` | `opensh-formats` |

### opensh-vfs

| Need | Use | Crate |
|------|-----|-------|
| File lookup, overlays, listing | `Vfs` | `opensh-vfs` |
| A file's companion (a unit's `.dat` → `.val`, `.sim`, `.eqp`, `.dsd`, `.zon`, `.cam`), the extension in any case; never `rsplit_once('.')` or a `.dat` string replace | `opensh_vfs::{sibling, sibling_of, without_extension}` | `opensh-vfs` |
| Data a thread must not read itself (the simulation thread once the mission runs: `documentation/game/threads.md`, "Data on the simulation thread"): files read ahead on a worker and answered from memory; a check that flags reads on the thread | `opensh_vfs::{Preread, Vfs::with_preread}`, `opensh_vfs::stats::watch_thread`; a patrol's classes: `opensh::campaign::prefetch::ClassPrefetch` | `opensh-vfs`, `opensh` |
| Opening the data again on a worker or in a subsystem: the index of a root list shared while a `Vfs` of it lives (no folder walk; `Vfs` clones cheaply) | `Vfs::shared` (never `Vfs::new` in the game: it walks the folders) | `opensh-vfs` |
| Which layer a file comes from, what a layer replaces | `Vfs::{provenance, files_from_layer, overrides_of_layer}` | `opensh-vfs` |
| Load timing and data-access counters (`--bench`): marks, durations, slow main-thread steps, checkpoints; files indexed / read / read again; the sound device callback's cost | `opensh::bench::{mark, load_mark, time, timed, slow, Probe, memory, io}`, `opensh_vfs::stats`, `opensh_audio::device_cost` | `opensh`, `opensh-vfs`, `opensh-audio` |

### opensh-core

| Need | Use | Crate |
|------|-----|-------|
| World positions, lat/long, mission coordinates, origin rebasing, distance/bearing | `coords::{WorldPos, GeoPos, LocalFrame}` (ADR 0014) | `opensh-core` |
| Angles: wrap to (−π, π] / [−π, π) / [0, 2π) (f64; the f32 variants keep their own edges), signed difference, bearing of a vector, heading → unit vector (3D or x,z), radians → compass or signed degrees, horizontal length; never a local wrap or `to_degrees().rem_euclid(360.0)` | `angle::{wrap_pi, wrap_pi_shifted, wrap_pi_f32, wrap_pi_shifted_f32, wrap_tau, angle_diff, bearing_of, heading_vector, heading_xz, compass_degrees, signed_degrees, horizontal, horizontal_hypot}` (`coords::bearing_vector` for degrees) | `opensh-core` |
| Quiet mode for automated runs (invisible window, null sound; never read `OPENSH_QUIET` by hand) | `quiet::{from_env, is_on, ENV}` (the game's `Args::quiet`) | `opensh-core` |
| Knots, nautical miles | `units::{KNOT, KNOT_F32, MS_TO_KNOTS, NAUTICAL_MILE}` | `opensh-core` |
| Deterministic random building blocks (keep the exact mixing: results and saves depend on it); a hash as a float in 0..1 | `rng::{splitmix64, finalize, GOLDEN, unit_f64, unit_f32, unit_f32_of_u32, mix32, fmix64, xorshift64, xorshift64_star}` | `opensh-core` |
| sRGB transfer curve both ways (f32, clamped or not, u8 in or out, per channel on a `Vec3`) and Rec. 709 luminance; never a local copy of the curve (the shaders have theirs in `common.wgsl`) | `color::{srgb_to_linear, srgb_to_linear_clamped, srgb_u8_to_linear, srgb_to_linear_rgb, srgb_to_linear_rgb_clamped, linear_to_srgb, linear_to_srgb_unclamped, linear_to_srgb_u8, luminance, luminance_rgb, LUMA_709}` | `opensh-core` |
| Smooth steps (Hermite, clamped): between two edges, on 0..1, f32 and f64 | `math::{smoothstep, smoothstep_f64, smooth01, smooth01_f64}` | `opensh-core` |
| Bounding boxes | `bounds::Aabb` (`opensh_render::bounds::Aabb` re-exports it; no `(Vec3, Vec3)` tuples in new code) | `opensh-core` |
| An environment variable as a non-empty path or as an on/off flag (never `std::env::var` by hand) | `env::{path, flag}`; `opensh_vfs::env_root` where core is not a dependency | `opensh-core`, `opensh-vfs` |
| Gregorian dates ↔ day counts from 1970-01-01, days in a month | `calendar::{days_from_civil, civil_from_days, days_in_month, is_leap_year}` | `opensh-core` |
| Sun/moon position, moon phase, twilight from UTC and place | `astro::{UtcDateTime, sky_state, sun_events}`; `Horizontal::direction()` gives the engine-frame vector | `opensh-core` |
| The sea's height scale by position (weather fronts) on a world-anchored lattice, the same in the simulation and the renderer (never a camera- or origin-relative blend) | `opensh_core::sea_scale::{SeaScale, interpolate}`; the simulation's `weather::local_sea` | `opensh-core` |
| Fog patches: the fog's visibility by position, the same for the lookouts and the drawn fog | `opensh_core::fog_patches::{FogPatches, patchiness}`; the simulation's `weather::DynamicWeather::{conditions_at, fog_patches}` | `opensh-core`, `opensh-sim` |
| Work over the cores with results in index order (any thread count gives the same result), on the shared worker pool (threads started once; never start threads per tick or frame) | `opensh_core::parallel::{map, for_each, for_each_mut, run, all_cores}` | `opensh-core` |

### opensh-memtrack

| Need | Use | Crate |
|------|-----|-------|
| Memory accounting: heap by subsystem (`scope(Tag::…)` at loading sites, worker threads tag themselves), private bytes; GPU memory | `opensh_memtrack::{Tracking, scope, with_tag, report, private_bytes, thread_allocations}` (the one crate with `unsafe`), `Renderer::{gpu_memory, gpu_allocations}`, `opensh::memory::log_report` | `opensh-memtrack` |

### opensh-save

| Need | Use | Crate |
|------|-----|-------|
| Save files: header, upgrade steps, end marker, atomic write, fields with named errors (ADR 0021) | `opensh_save::{Schema, load, compose, write_atomic, SaveDoc, SaveProfile}`; kinds define their own save types (`opensh_campaign::save`) | `opensh-save` |
| Saving running state field by field (each subsystem its own section; how to add one: `documentation/saves.md`, "Saving a subsystem's state") | `opensh_save::{Persist, persist_struct!, persist_enum!, persist_variants!, persist_newtype!}` (every field saved or named in `[skip: ..]`, checked at compile time), `persist::{save_slice, load_slice, ..}`; the simulation's sections `opensh_sim::save::{save, restore, subsystems!, round_trip, differences, save_block}` | `opensh-save`, `opensh-sim` |

### opensh-testkit

| Need | Use | Crate |
|------|-----|-------|
| Real-data test roots, data sets indexed once per process, per-process cache of expensive loads, data sets or items checked in parallel | `opensh_testkit::{data_sets, first_set, stock_root, data_root, shared, repo_root, par_sets, par_map}` (dev-dependency only; never copy a `data_sets()` helper into a test file, never read a data variable with `std::env` — `data_root` enforces `OPENSH_REQUIRE_DATA`) | `opensh-testkit` |
| A fresh `Vfs` per data set for a test that takes it by value, the sets' root paths, writing a test picture (PNG/JPG; the `image` feature) | `opensh_testkit::{fresh_sets, set_roots, save_image}` | `opensh-testkit` |

### Workspace dependencies

| Need | Use | Crate |
|------|-----|-------|
| Vector/matrix math | `glam` (no hand-written matrix code); world positions `DVec3`, local hot math `f32` SIMD types, no fast-math (ADR 0013) | workspace dep |
