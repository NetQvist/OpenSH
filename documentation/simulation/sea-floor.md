# Sea floor

## Sea floor

Module `seabed` (`src/crates/opensh-sim/src/seabed.rs`), run right after physics.
- *Source*: `SimState::set_seabed(Some(Arc<dyn SeabedSource>))`; `SeabedSource::depth_at(x,
  z)` gives the floor depth (m, positive down; negative = land) at a mission-frame point,
  `None` where unknown. No source (the default) = no floor anywhere. Tests use
  `FlatSeabed(depth)` and `SlopedSeabed { depth, gradient }`; the game fills it from the world
  relief (`game/sea-floor-and-hazards.md`, "Sea floor"). A source must be deterministic; the simulation stays
  renderer- and world-free.
- *Sampling*: every live ship and submarine (not a sinking wreck) samples the floor under
  three keel stations (stern, midship, bow at −0.4, 0, +0.4 L) and reuses the samples until
  it has moved (or its bow swung) more than ¼ of the water under its keel, clamped to
  2..200 m. Keel depth: a submarine's reference depth + `depths.surface` *(data)*, a ship's
  reference depth + cfg `Draft` *(data)*, each station ∓ 0.4 L · sin(pitch).
- *Contact* (a station's keel within 5 cm of the floor): a submerged boat that is not
  rising pivots on the deepest station onto the floor's slope at up to 5°/s (faster than
  the planes pitch her; no steeper than the crash dive's 12°), unless her own moments
  are lifting the bow from the slope (the physics' pitch rate bow up,
  `PhysicsState::pitch_rate`): the floor only pushes up, so a bow the planes raise pivots
  on the stern and a heavy boat climbs off the bottom on her planes (held flat, a VIIC
  heavy by a crash dive's flooded dive tank lay some 95 s on a 25 m floor at 6 kn with the
  planes at full rise; *ours*); one rising (ordered up, the planes or the tanks lifting
  her) keeps the angle physics gives her, the stern the last to leave the floor (pivoting
  her back each tick would hold her on the bottom). Either way
  she is lifted onto the floor, stops sinking and loses way with a 20 s time constant
  (`FRICTION_TIME`; her engines still push: 4 kn along the bottom at standard, 5 at
  flank, *tuning* to the reference runs): she rests on the bottom ("bottoming"). A floor that would lift her
  above the surface, one rising more than 0.25 m/m along her course (a wall), and any
  contact of a surfaced boat or a surface ship (they cannot rise) runs her **aground**: no
  way towards the shallower end (she can back off), turning damped. A contact ends 0.5 m
  clear of the floor. Queries `in_contact`, `aground`, `floor_under`,
  `seabed::depth_under_keel(state, id)`.
- *Impact speed*: boats submerged `hypot(sink rate + way × rise of the floor ahead, 0.3 ×
  way)`; aground or against a wall `hypot(sink rate, 0.4 × way)`; ships their way.
- *Damage* (once per contact; the sea bed and
  land): the hull's figure is the energy it loses × the set's `Collision Factor` ÷ its own
  mass, `½·v²·10` whatever the hull (`seabed::impact_figure`; `collisions.md`), and it is
  damaged only above 0.1 (`collision::DAMAGE_FLOOR`: from about 0.14 m/s); the charge is 5 ×
  the figure (`SEABED_CHARGE_PER_FIGURE`, `25 v²`), piercing (the hull's armour never stops
  it). Boats take it on the hull and, shared, the touching compartments' structure (not the
  gear inside), `damage::seabed_hit`; above 1.0 m/s also `67 × (v − 1.0)² × (t/1000)^(2/3)` on the
  planes, rudder and screws at the touching end (stern: stern planes, rudder, screws; bow:
  bow planes) and a leak of 0.02 m³/s per m/s over; above 2.0 m/s a breach of 0.05 m³/s per
  m/s over (at 50 m). Ships take it as contact hits at the keel stations
  (`damage::collision_hit`: hit points and a hole). The 5 is *ours*, calibrated by damage
  (the figure's unit is open) to the reference settle onto 58 m at
  standard (97 % hull integrity; ours touches at 1.2 m/s, now about 96 %) and crash dive at
  flank onto 39 m (93 %; ours 1.6 m/s, now about 93 %); the outside gear's 67 is *tuning* to
  the same records, the rest *guesses* (`open-values.md`). A leak line comes only for a compartment that was dry.
- *Pounding*: a submarine aground (her way stopped by the floor) takes a hit every 5 s of
  0.037 of her hull's hit points, shared by the touching compartments (`POUND_INTERVAL`,
  `POUND_SHARE`, *tuning* to the reference beaching at 10 kn: lost 130-140 s after the
  impact; ours 88 % after the impact, 10 % at 110 s where the reference read 27 %, lost at
  141 s). Test `real_handling_response_sea_floor`. Only screws driving her further on pound
  her (`driven_on`): the hit goes with the square of the speed they turn for, whole from
  10 kn (`POUND_SPEED`, *ours*); lying still, or backing off, she takes none. Test
  `a_boat_stopped_aground_keeps_her_hull`.
- *AI ships* ground and take damage by the same rule as the boat (a ship's keel on the
  floor is a hard contact; *ours*: nothing in the data exempts them).
  They keep off the banks instead: docked ships stay at their berths and every AI ship
  steers clear of water shallower than its keel (`simulation/ai.md`, "Docked ships" and
  "Collision avoidance", Shoals).
- *Exempt*: a unit already below the floor at its first sample (a ship in a harbour the 1 km
  relief makes too shallow, units present when the source is set) ignores the floor until
  it has once been clear of it. So does a unit that comes into play (`detail`) below the
  floor: out of play no floor is looked at (`SeabedState::enter_play`).
- *Wrecks*: a lost unit comes to rest with its keel on the floor under it (`damage`,
  "Sinking motion"; without a floor at 500 m, `WRECK_REST_DEPTH`) and stays there; its oil
  slick and debris stay on the surface ("Hazards and aftermath", "Aftermath").
- *Outputs*: `SimEventKind::SeabedContact { unit, speed, damaged }` once per contact (a
  `Damaged` follows a damaging one); `PlayerView::depth_under_keel` (least along the hull,
  `None` without a floor), `seabed_depth` (under midship), `on_bottom`.

Tests (`tests/it/seabed.rs`, VIIC and a 140 m cargo ship): no source, no floor; ordered to
150 m at standard with the floor at 80 m she lies level on it (deepest station 80.00 m),
one contact at 1.35 m/s (integrity 0.90), and stopped stays there, never below 80.00 m; at
2 kt ordered 10 m past the floor she settles at 0.30 m/s without damage; at the submerged
flank into a floor at 60 m: 1.68 m/s, integrity 0.81, bow planes 0.75; surfaced at 8 kt up
a 5 % slope she grounds at 1.65 m/s (integrity 0.84), stopped, and backs off astern; the
cargo ship at 10 kt grounds (5.1 m/s, integrity 0.41, flooding 0.59) and stops; a ship
below a 5 m floor at its start is exempt; a sunk cargo ship rests with its keel on a 60 m
floor; two runs are identical. Real data (`opensh` `tests/it/real_seabed.rs`): see `game/sea-floor-and-hazards.md`.
