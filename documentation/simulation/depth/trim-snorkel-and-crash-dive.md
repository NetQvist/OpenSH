# Physics: depth, trim, snorkel, ballast timings and the crash dive

- *Drift*: `w_b = ±√(2g|F|/(ρ·C_D·L·B))`, C_D = 1 *(tuning)*: stopped 1 t heavy 0.21 m/s,
  5 t 0.48 m/s. Dynamic lift `c_L·u²·m_sub` (c_L = 0.0012 s²/m², *tuning*: 10 t at 6 kt)
  carries out-of-trim weight that works against the helmsman.
- *Out of trim*: damage water (each room's water at its own place, the damage model's load
  points: `simulation/depth/datum-and-buoyancy.md`, "Weights at their places"), the dive
  (negative) tank (± a twentieth of the reserve about the trim at half full, at the centre
  of gravity; "The dive sequence" in `simulation/depth/dive-sequence.md`) and the trim
  tanks, which stay half full: they add no weight, only the constant moment of their places
  when `fr_ratio` is not ½ (`vertical::trim_tank_moment`, *reference*). The crew never trims
  against flood water: only the dive tank and the planes hold a heavy boat, and the pumps
  serve only the dive tank (`simulation/depth/dive-sequence.md`); silent running does not
  stop them. No suction of the waves pulls her up near the surface and nobody trims for
  one; a boat at a held depth sits level (`periscope_depth_is_held_level_in_a_seaway`). A
  boat spawns trimmed. The pumps never move the flood water itself: it stays in the damage
  model's rooms until the crew clears it ("Flood water" in `simulation/damage-control.md`).
  Test: `physics::vertical_step` `trim_tanks_stay_half_full_unless_the_crew_trims`.
  *Crew trim* (the extra `crew_trim_compensation`, off in Faithful, `simulation/fidelity.md`;
  `vertical::CrewTrim`): the crew's trim water at the centre of gravity, up to 1.5 % of
  m_sub (`physics.crew_trim_capacity`, *guess*), flooded in at 100 kg/s
  (`physics.crew_trim_flood_rate`, *guess*) and pumped out at 15 kg/s (`PUMP_RATE`,
  *historical* 30–80 m³/h) × (1 − d/180 m) × pump health, set against the damage water's
  weight; what the pumps count as pumped out is booked against the damage water and
  dropped, so no trim water stays in the tanks (`PhysicsState::trim_water` reads 0) and the
  pumps run (`PhysicsState::pumping`). Rigged for silent running the crew's trim pumps stop,
  unless the boat sinks more than 20 m past the ordered depth (`physics.crew_trim_silent_slip`,
  *guess*) or loses a quarter of its reserve (`damage::SILENT_PUMP_LIMIT`, *guess*): then
  the crew pumps anyway until back within 5 m and under half the limit
  (`PhysicsState::pumps_anyway`, *ours*). *Depth creep* (`Tuning::silent_depth_creep`; on in OAE, off in stock and GWX):
  rigged for silent running with the keel below `Tuning::silent_creep_depth` (`[DIVING]
  SilentCreepDepth`, OAE 100 m, *reference*) the ordered depth itself grows every step by
  the speed band the boat makes: 0.0025 m/s at up to 1.8 kn (9 m an hour) and 0.001 m/s at
  up to 3.3 kn (3.6 m an hour), nothing faster, to 300 m at most
  (`vertical::{creep_rate, CREEP_MAX_DEPTH}`, *reference*). The boat follows it through her
  usual depth keeping. Silent running lets no water in and changes no weight. Every depth
  order is taken as usual, a shallower one too, and the creep goes on from it; an emergency
  blow sets the gauge to the surface like any blow. Stock and GWX: no creep (tests
  `tests/it/tuning.rs`, `silent_creep_*`).
- *Snorkel* (`Command::Snorkel(bool)`): with the snorkel ordered up, the
  boat submerged and the snorkel head still above the calm sea
  (the keel no deeper than the head's line at the mast's state,
  `SubmarineParams::snorkel_line_at`: her own line until the snorkel mast stands,
  [snorkel-mast.md](snorkel-mast.md); raised, `SubmarineParams::snorkel_line`: the
  deeper of the normal engines' line and the gauge's datum plus the head's height above the
  surfaced waterline; each boat's figure a *guess*). The head comes from the model that carries the snorkel's extensible entry: the
  boat's own (its top plus its travel), or the equipment the `.eqp` mounts on the `SNK`
  point (the VII and IX of stock and OAE, GWX's VIIC/41 and VIIF): the mounting place's height plus the top of the
  equipment's own upright box plus its travel (a folding mast counts raised;
  `SubmarineParams::snorkel_head`). Lines (keel): stock VIIC and VIIB 12.3 m, IXB and IXC
  14.8 m, IXD2 15.3 m, XXI 16.6 m (head 10.3 m); OAE VIIC 14.6 m, IXC 14.5 m, XXI 16.7 m.
  Boats whose snorkel head we do not find (GWX's VIIC and IX: their snorkel equipment
  carries no `obj_Snorkel`) keep `SnorkelDepth` + 1.5 m (*ours*, *guess*). The chief's refusal
  ("Snorkel not available!") uses the raised line,
  the diesels drive submerged at any speed: stock has no snorkel speed limit and the
  diesels give their full power, so flank on the
  snorkel is the diesels' power against the submerged resistance `k·u·(1 + u)` the motors'
  power and top speed imply (`physics::snorkel_top_speed`, `step::speed_at_power`;
  stock VIIC 12.7 kn);
  the battery charges as on the
  surface, the boat is as loud as on diesels and counts as surfaced (the compressor runs).
  The head stands 1.5 m (*tuning*) above the calm sea at the snorkel depth; the waves at
  the head play no part: no head valve, no cut-out. The top speed is the
  submerged hull's wherever the engines' line lies. Queries `snorkel_ordered`,
  `snorkelling`. VIIC at 10 m keel, 4 kt (tests `tests/it/physics.rs`): a half-charged
  battery gains charge over 10 min; 13 m keel: no snorkel; 7.5 kt: snorkelling; flank
  ordered: the 12.7 kn; in a 16 m/s sea she snorkels on. *Snorkel rule* (`Tuning::snorkel_wind`, the
  packs' executable patch; its winds from the patch settings file (data) `Val20`/`Val21`;
  on in OAE (10 / 13 m/s), off as GWX ships it (its file holds 10 / 15), none in stock:
  profile `[DIVING] SnorkelRule`): after 20 s on
  the snorkel's diesels with the keel deeper than 10 m (`Row::snorkel_time`,
  `vertical::SNORKEL_RULE_DELAY`, `SNORKEL_RULE_DEPTH`) the engine room holds the
  telegraph to 0.45 of the snorkel's flank, which is the diesels' surfaced flank power
  through the submerged hull (VIIC 5.5 kn), above the first wind 0.25, above the second
  to telegraph 0: the snorkel stays up, the diesels keep running and the battery keeps
  charging (`vertical::snorkel_cap`); the order stands (tests `tests/it/battery.rs`).
- *Ballast*: vents flood the main tanks at `ManBT_flood_speed` (VIIC 10.4 s at the full
  rate) times the sea pressure's share (above). Timings with these rules
  (`tests/it/physics.rs`, stock-valued VIIC): a clean surfaced VIIC at periscope depth from
  12 kt after 20 s and from 17 kt after 19 s (target about 20 s); the reference crash
  dive from 10 kt, ordered a minute after surfacing, within 2.5 m point by point from its
  reference start state (tolerance 3.5), the hull's rising resistance taking her way off as
  she goes under; the reference dive from periscope depth within 2.75 m (tolerance 4.5) and
  the rise from 145 m within 2.1 m (tolerance 4). Open: the crash dive from flank keeps 17 kt until the deck is under (about 30 s; the
  reference 11 kt at 20 s), the slow dive sinks faster than the reference (26 / 44 m at 78 / 156 s
  against 16 / 32). The ordinary surfacing rides about 1 m low at 40 s and is back within
  0.5 m of her waterline after about two minutes on these blow rates; the reference's
  30-40 s is read as the change to the diesels (the keel above
  the engines' line, 7.9 m, and the 8 s after; *guess*). The tests that use the reference crash
  dive start with the tanks 75 % full, the least water at which she reads 6 m
  (`PhysicsState::set_main_flooded`). The diesels
  take over once she counts as fully surfaced, 8 s after the keel rises past the
  engines' line ("Diesels and motors" in `simulation/depth/dive-sequence.md`).
  *Open:* a blow from deep, the emergency blow and surfacing with flooding have no
  reference run. A boat heavier than a tenth of her reserve at depth does not come up on an
  emergency blow (the fast blow stops at nine tenths full) unless her planes lift her
  within the ordinary blow's line.
- *Sea*: a dived boat does not move with the waves; a boat going
  under rides them less and less with the share of her waterplane still out
  (`simulation/sea.md`, Sea). No near-surface suction.
- `CrashDive` = ordered depth `CrashDepth` on the gauge's datum, the keel depth
  (`vertical::crash_level`; per boat from the class's data: stock 70 m in every boat, OAE
  70 m but the VIIC 80, GWX 80 m in the VIIB, VIIC and IX, 70 in the II and XXI; no
  shallower than 10 m below periscope depth, no deeper than `MaxDepth`) + telegraph flank, rung at the order on
  whichever plant drives (silent running does not hold it down). She slows as she
  nears it on the bow planes' law and settles there, and the crash dive ends within 1 m of
  it. Ordered at `CrashDepth` or deeper it does nothing (`vertical::crash_allowed`): no bell, no dive sequence and no echo either (`game/sound.md`, Diving). While damage says a boat is sinking, physics leaves its depth and
  attitude alone.
