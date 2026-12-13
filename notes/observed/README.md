# Observations of the running original

Black-box observations of the original game (`instructions/original-install.md`). Each note
states which screenshots it is based on; the screenshots themselves are local only
(`tools/local/observations/<date>/`, gitignored). Interpretations are marked "(our note)".

## Observations of 2026-12-12
`orders.md`, `diving.md`, `wake.md`, `career.md`, `sinking.md`, `torpedo-camera.md`, `navigation-map.md` and the 2026-12-12 section of `stations.md` were observed by an agent
playing the original stock game (2026-12-12): stock data, default realism, 1024×768, time
compression 1×. `handling-response.md` holds the owner's runs on the stock game at 1×, default
realism, Type VIIC unless stated, 2026-12-12 (figures reported by the owner).

## Install state for the 2026-12-11 screenshots
Stock data set, with the version label shown in the main menu; runs with the compatibility fix
at 1920×1440 (4:3), full screen. English text and keyboard, German voices. No mod-pack
branding or third-party overlays visible.

| File | Topic |
|------|-------|
| `front-end-menus.md` | Main menu and all front-end screens seen: options, profiles, single missions, academy, mission summary. |
| `loading-screens.md` | Loading screen layouts and progress bar. |
| `career-menus.md` | Career setup, office, barracks, logs, U-boat screen, difficulty/realism screen. |
| `career.md` | Career from the main menu to the first patrol (2026-12-12): profiles, new career, the office's objects, orders (grid drawn from the pool), the patrol starting at a quay in the base. |
| `hud.md` | In-patrol HUD: stations column, officer portraits, message log, dials, clock, scaling at 4:3. |
| `stations.md` | Station screens: periscope, attack map (TDC), navigation map, crew management, officer menus; station keys in a mission started submerged (2026-12-12). |
| `navigation-map.md` | The navigation map (2026-12-12): opening, zoom levels and the grid at each, the square AN's labels and lines, colours, the tool drawer and tools, plotting a course. |
| `orders.md` | Order acknowledgement and response (2026-12-12): telegraph, flank acceleration, rudder hard over and back, surfacing from periscope depth. |
| `handling-response.md` | The owner's runs (2026-12-12): every order logged at once, the machinery after a delay; flank from a standstill, step changes, the all-stop coast, astern, steady speeds; rudder delay and rate; dive, maintain depth, periscope depth, surface and crash dive (VIIC, IXC, IIA). |
| `periscope-exposure.md` | The owner's figures (2026-12-13, stock VIIC): draught about 4.5 m, the gauge reads the keel; at 12 m the tower top is about 1.5 m under and the fully raised attack scope shows about 2.5–3 m; the tower breaks the surface at about 10.5 m. |
| `periscope-raise.md` | Raising and lowering the attack periscope (observed by an agent playing the original stock game, 2026-12-13): the lever held (a click does nothing, the handle springs back, the scope stops where let go); the height scale (6–20, the red marker climbing about 0.65 units/s, the yellow column the keel depth, the surface broken when the marker passes it); the eyepiece black, glowing from the top, under water with bubbles and the own bow, the lens breaking the surface and clearing in about 1 s, darkening from the bottom when lowered; the reticle's geometry. |
| `dive-sequence.md` | The owner's account (2026-12-13) of the make-depth sequence: periscope depth (P) from the surface on a VIIC (vents and the dive tank at the order, stern planes 3°/s to 30°, bow planes unfolding in about 8 s, flooding quickening with depth, the motors 5 s after she is fully under, periscope depth in 40–60 s, about 1 m overshoot, the dive tank pumped back to half); speed and boat type; P from depth on the planes and the dive tank, no blow; dial orders against P; `PeriscopeDepth` per boat and set; the packs' refusal to dive during external reloads. |
| `engine-sounds.md` | The owner's account (2026-12-13) of the own boat's engine, screw, wake and wave-lap sounds: one engine loop at a time (diesels outside / under water, motors), pitch by revolutions over the rated `eng_rpm` (2/3 at dead slow, 1 at full), volume 90–98 %, cut-out at all stop, inside 86 % muffled, the wake gone by 6 m, the lap lying still above 7 m, the instant diesel ↔ motor switch 5 s after fully under and on surfacing. |
| `diving.md` | Diving (2026-12-12): crash dive, periscope depth, deep dive, hold, surfacing from 145 m; depth curves and hull angles. |
| `campaign-world.md` | The owner's account (2026-12-13) of the campaign world around a patrol: other U-boats and headquarters' contact reports, shore batteries and flak firing on a surfaced boat, air patrols growing over the war, U-tanker resupply in the packs (1–4 torpedoes, some repair, up to 30 % fuel, reasonable weather, every two weeks), the dock prompt in friendly and supply ports, radio orders adding tasks, the end of a patrol. |
| `hazards.md` | The owner's account (2026-12-13) of mines, harbour nets and survivors: minefields on harbour approaches and channels, a mine's heavy damage often sinking the boat; nets blocking entrances at depth, stopping and damaging the boat, passed through the gap or over on the surface; lifeboats and men in the water drifting for a while after a sinking, atmosphere only (no pickup). |
| `flak.md` | The owner's account (2026-12-13) of escort gunnery in all three sets: light flak's one open-fire distance from `[AI AA guns]` (stock 1 km, OAE 2.5 km, GWX 3.5 km) for aircraft and a surfaced boat alike, aircraft first, spread and burst pauses; main guns open fire at `[AI Cannons]` 6 / 20 / 31 km; the rate of fire in three layers (the gun's round time, ready-use load and reload; the crew's random pause before each volley of at most about 10 rounds; the crew rating scaling pause and aim); a badly damaged mount falls silent. |
| `sinking.md` | Torpedo attack on a stopped armed merchant (2026-12-12): the contact dialog, the torpedo camera, the merchant's alarm, ten minutes of its gunfire and the damage. |
| `torpedo-camera.md` | A running torpedo (2026-12-12): steam and electric types aboard, the torpedo camera's shots over a run and at the hit, the torpedo icons, colours and trails; the gyro turn after leaving the tube (2026-12-13: 75° within about 3 s on a small arc, then straight). |
| `wake.md` | Wakes (2026-12-12): the boat's bow wave, side foam, deck wash and trail at 5, 11 and 15 kn; warships' wakes; hard turns at flank seen from above (2026-12-13: the trail's arc, the hook after reversing the rudder, old arcs as pale bands, 17 → 12 kn in a hard turn); at flank in a light to moderate sea (the owner's screenshots, 2026-12-13: bow spray bursts, the foam collar round the hull, the short narrow straight trail). |
| `external-cameras.md` | The owner's account (2026-12-13) of the external cameras: F12 the free camera (EXTERNAL VIEW) over the fore deck, staying in the water, arrows, End/Home steps; F12 then `,` the ship camera (SHIP CAMERA) fixed on the boat; letter keys stay boat orders; OpenSH's fitted values. |
| `interior.md` | 3D interior rooms, crew models, lighting, camera. |
| `museum.md` | Museum 3D unit viewer: layout, categories, unit stats. |
| `academy-and-museum.md` | The owner's account (2026-12-13): the academy's training missions are scored and passing earns a certificate; the museum's models are turned by the player. |
| `exterior-rendering.md` | External view as a rendering reference: water, sky, wakes, underwater, models. |
| `environment.md` | Day/dusk/night/dawn and underwater looks, sampled colours vs the environment colour tables. |
| `time-compression.md` | Time compression limits and the original's problems above ×1024. |
| `storm.md` | Heavy storm (user screenshots, install not recorded): sea state, rain, foam, haze. |
| `crew-life.md` | The owner's account (2026-12-13) of the crew aboard: reactions under depth charges, turning to the captain, faces with fatigue and morale, officers' lip-sync, dragging single men on the crew page, the dead marked until cleared, only three walk-around rooms (the rest 2D pages). |
| `crew-screen.md` | Crew screen per boat type (user screenshots): leader seats and crew places per compartment for the IIA, VIIB, IXC and XXI; a Type VIIC's page observed by an agent playing the original stock game (top row, box sizes, bars); the owner's answers (2026-12-13) on gun crews' "None" state, the damage-control team's 11 places and the burial question. |
| `slice-measurements.md` | Black-box test sheet for the vertical slice: acceleration, turning, diving, torpedo, detection and sinking measurements. |
| `video1-message-log.md` | Third-party video 1: message log transcript and wording patterns (partial). Video 1 is an old stock-game recording (about 15 years old, patch level unknown): it ranks below our own and the agent's observations. |
| `video1-timings.md` | Third-party video 1: timings and detection ranges (very limited). Video 1 is an old stock-game recording (about 15 years old, patch level unknown): it ranks below our own and the agent's observations. |
| `repair.md` | Repair times seen in a stock run (realism 29 %, realistic repair on) and how they compare with the repair model. |
