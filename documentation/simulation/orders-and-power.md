# Physics: order execution, attitude, battery, diesel overload

**Order execution** (`physics::orders`). The player's helm, telegraph/speed, depth, crash
dive and snorkel orders are registered and shown at once: `PhysicsState::helm` (ordered
telegraph, speed, course, depth) and `PhysicsState::ordered_rudder` read the newest order
from the tick it is given (the order indicators the player sets). The orders then go to the
crew: queued per station (engine room, helmsman, diving station, snorkel), carried out after
a delay, each with a `SimEventKind::OrderAcknowledged { unit, command }` for the crew's
reply (sound, message) at the observed time. Until then the machinery and the answering
telegraph needle follow the previous order (`PhysicsState::answered`; `Helm::rudder` is the
rudder's actual angle). A newer order for a waiting station replaces it without restarting
the delay (the crew is already on its way); `PhysicsState::pending_orders` lists the waiting
ones (each with the indicator reading it shows, `orders::Shown`).
The crew's reply (`OrderAcknowledged`) comes at once, in the tick the order arrives
*(observed runs on the stock game at 1×, default realism, Type VIIC: every
order is acknowledged at once in the log; the observed run saw the message about 2.7 s
later)*; the machinery waits. Delays at a normal crew: helm 4.0 s *(observed runs: the
rudder readout still for 4-5 s; was 2.75 s)*, telegraph 2.7 s, depth 0 s with the planes'
7.2 s dead time below, crash dive 2.7 s (the alarm, then the vents and the planes), snorkel
at once (not observed; was a 5 s *guess*); divided
by the station's crew efficiency (`crew::efficiency`: Steering, Propulsion, Diving) clamped
to 0.25–1.25 (an unmanned station answers four times slower). After a depth order the planes stay
where they are for `PLANES_DELAY` = 7.2 s (5 s for an order to surface, whose blow waits
7.2 s; a crash dive acts at once; on the surface the vents and planes act at once, with
the tower out after half of it; under water the ballast answers at once). *Sources*: no delay or response key in the `.sim`/`.cfg`; the
original's acknowledgement voice clips show orders are repeated back; *observed in the original stock game*
(`notes/observed/handling/orders.md`, `notes/observed/handling/diving.md`): the message line and the first movement of the
rudder 2.7-2.8 s and of the telegraph needle 2.2-3.2 s after the key; depth and crash-dive
messages within 5 s; the depth rate changes only about 9-10 s after a depth order (were
guesses of 1.5 / 3 / 2 / 1 s). Once acknowledged, the machinery's own rates do the rest:
the throttle follows at 2.0 of flank per second and the rudder at 9.7°/s (both *observed in
the same play*) × crew × rudder health, the path at 2°/s × plane authority, the tanks at
their flood and blow times × diving crew. AI units act at once; `set_crew_orders(false)` turns the delays
off (physics tests, tools). Tests: `crew_carries_out_orders_after_a_delay`,
`physics::orders` unit tests.

**Attitude.** Submarine pitch is dynamic (above). Submarine heel = (u·r/g) rad, outward on
the surface, inward submerged, ±10°, 4 s lag *(guess)*. Surface ships heel outward by
`atan(u·r·(KG − T/2)/(g·GM))` (KG and GM of the hull response, "Sea"; standard ship theory,
`simulation/physics-review-ships.md` item 6) less 0.2 × the heel of the turn rate still to come (the
brief inward heel while the rudder leads, *guess*), 4 s lag, ±20° *(guess)*. Hard over from
flank (test `heel_in_a_hard_over_turn`): 115 m destroyer at 30 kt 4.0° (the review's 6–15°
assumes GM 0.6–1.2 m; the band caps the data's 3.8 m at 1.4 m), 140 m cargo ship 2.0°
(target under 3°). Surface ships have no heave: physics
never writes their height, and leaves pitch/roll to damage while they flood or sink.

**Battery and top speed.** With limited batteries the submerged (motor) top speed is the
rated one times a charge factor (`model::BATTERY_SPEED_CURVE`, linear between points;
twoteam/behaviour_spec_two_team.md 1.1 (A)): 75 % up 1 (the data's rated speed), 50 % 4/5, 30 % 2/3, 20 % 1/2, 10 %
0.30, 5 % 1/6, 0 % none. Battery damage (`BoatSystem::Batteries` health) cuts the usable
capacity: the charge drains that much faster (health floor 0.1). The snorkel and diesels
are unaffected.

**Battery.** `dSoC/dt = −(u/u_ref)^3.1 / t_ref` while the motors drive, `u` = |throttle| ×
the electric flank speed (the motors' output, so nothing at stop, even while the boat
coasts) and `t_ref`, `u_ref` the endurance of `Ranges.Submerged` *(data)*, which comes out
exactly. The exponent 3.1 (power ∝ u³, nearly no Peukert loss, no hotel load) is fitted to
observed play (stock VIIC). VIIC
simulated per telegraph step (`tests/it/battery.rs`): Slow 46.8 h / 142 nm, One-third
15.6 h / 68 nm (observed about 16 h / 68 nm), Standard 5.5 h / 33 nm (about 5½ h), Full 3.3 h /
24 nm, Flank 2.7 h / 21 nm (about 2¾ h / 20 nm), 4 kt 20.0 h / 80 nm (the data). Charge
while the diesels run (surfaced on diesels, or on the snorkel; `PhysicsState::diesels_running`):
one diesel charges flat out while the other drives, so the charge does not depend on the
speed and does not slow the boat; 25 %/h to half, then the rate falls with
the charge still missing (floor 0.47 of it): half after 2.0 h, 80 % after 3.8 h, full after
5.5 h (observed: about 2, 4 and 5½ h). On the snorkel exactly as surfaced. **Propulsion
mode** (`Command::Propulsion`, the chief's "Recharge" / "Standard" menu entries, the data's
`Propulsion_recharge` / `Propulsion_standard`, OAE Shift+E / Ctrl+E): the charge runs only
in recharge mode; on standard propulsion the diesels run but none charges, and no fuel goes
to charging (`PhysicsState::charging`, `PlayerView::standard_propulsion`). Recharge is the
default and the boat goes back to it whenever she is fully submerged, so she surfaces on
recharge (mod-pack documentation, clean-room rewrite, `oae/fistful-of-iron`: the boat goes
into recharge mode on surfacing). The order acts at once (*ours*: the engine room's switch,
no crew delay); the chief answers "Standard propulsion!" / "Recharging batteries!" (strings
4406 / 4407, his voice lines). The mode does not change the speed: one diesel charges while
the other drives, as above (the pack's document calls recharge mode a nuisance when chasing
a target, which suggests the original slows the boat; not followed, the rule above
stands). The OAE and GWX
classes have their own `Ranges.Submerged` (*data*; e.g. GWX VIIC 59 nm at 4 kt), so their
table scales with it. A career boat's fitted batteries divide the drain by their `Energy`
and a diesel upgrade multiplies the diesels' top speed by its `SpeedBoost`
(`SimState::boost`, `campaign/careers.md` "Speed and energy"). No drain without
`Realism::limited_batteries`. Fuel, HP air and the
air aboard: "Supplies". The
career's battery upgrades (`Energy` 1.15 / 1.30, `notes/content/rules/boats.md`) are applied as above.

**Diesel overload** (`damage::overload`; `Tuning::diesel_overload`, the packs' patch settings file
(data) `Val9`..`Val16`, the same in OAE and GWX; stock none): each second the diesels run,
one fails with the chance `2e-4 × factor × s^exponent`, factor 1 / 4 / 8 and exponent 200 /
20 / 10 for 0 / 1 / 2 diesels already damaged, `s` the engine throttle as a share of flank
(our reading of the patch's "machine telegraph value"); chances below 1e-6 never damage.
Healthy diesels risk it only at Flank (mean about 80 min); Full (0.94) is below the floor.
A failed diesel drops to half health (a repairable "Damaged" engine, *guess*: the settings
give no harm), `EquipmentDamaged` and `SystemDamaged { Diesels }`.
