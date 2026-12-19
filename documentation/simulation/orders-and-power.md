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
the same play*) × crew × rudder health, the planes at 3°/s with their force × plane health × diving crew, the tanks at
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
rated one times a factor of the battery's power share `s = health·(2 − c)·c` (charge `c`,
battery health; `model::battery_power_share`, `model::battery_speed_factor`): the factor
runs through `model::BATTERY_SPEED_CURVE`, linear in `s` between points, so that at full
health it falls without a plateau: 90 % charge 0.99, 75 % 0.96, 60 % 0.89, 50 % 0.8, 30 %
0.63, 20 % 1/2, 10 % under 1/3, 5 % 1/6, 0 % none (twoteam/behaviour_spec_two_team.md 1.1
(A) and the analysis team's answer to its question B 1.1 (A); the points at 0.99 /
0.96 / 0.89 come from the answer, the curve through them in `s` is *our reading*). Battery
damage (`BoatSystem::Batteries` health, the two battery zones' mean) cuts the power and the
capacity: the charge is held to the health's share of the undamaged capacity
(`model::battery_cap`; one zone wrecked caps it at half, the charge above is lost) and `c`
counts against what the damaged battery holds, so the top speed falls with the share (half
health at full charge about 0.62 of rated, none at health 0; twoteam/behaviour_spec_two_team.md
1.1, 1.2 (A), twoteam/diving_spec_two_team.md 11.2 (A)). Without limited batteries the
charge counts as full. The snorkel and diesels are unaffected.

**Battery.** While the motors drive, each screw draws its share of the motors' rated power
`P_e` (the `.sim`'s `E_propulsion` `eng_power`) times `r³(1 + r)`, `r` the screws' revolution
share, so two screws at full revolutions draw twice the rated power (twoteam/
behaviour_spec_two_team.md 1.2 (A); `model::battery_drain`, `model::motor_revolutions`). The
revolutions are those that hold the speed against the submerged hull's `k·u·(1 + u)`
(`r³ = u²(1 + u) / (u_top²(1 + u_top))`), so nothing at stop, even while the boat coasts. The
battery's capacity is not stored: it is set so that the boat covers the `.sim`'s submerged
`miles` at its `knots` on a full battery (1.2 (A)), which comes out exactly. A `.sim` without
a screw list counts as two screws.
**Electric floor** (`Tuning::electric_floor_kw`, profile `[BATTERY] ElectricFloorKw`: 0 in
stock, 22 in OAE and GWX; 1.2 (A), fixed in the packs' patch, no data key): while the
electric screws turn at all, the first screw draws at least 22 kW and the others their own
need, in the same units as the screws' draw (watts against `P_e`), so with the `.sim`'s two
screws (`Propulsion.Propellers`, `SubmarineParams::screw_count`) the draw is
`max(22 kW, s) + s` for each screw's need `s`. Nothing while the screws stand or the diesels
drive (surfaced, or on the snorkel), so a surfaced boat with her diesels stopped draws
nothing, in every set. At a creep the packs' battery runs down at about 22 kW; once the
screws draw more themselves the floor no longer matters. A stock-valued VIIC (750 hp, 7.6 kt,
80 nm at 4 kt) lasts about 2.7 h at flank, 20 h at 4 kt and about 310 h at 1½ kt in stock,
about 112 h there with the packs' 22 kW (the spec's figures, twoteam/answers_round9_boat.md
confB B 1.2 (A; A? for the figures)). VIIC simulated per telegraph
step (`tests/it/battery.rs`): Slow 46.0 h / 139 nm, One-third 16.2 h / 70 nm (observed about
16 h / 68 nm), Standard 5.7 h / 34 nm (about 5½ h), Full 3.4 h / 24 nm, Flank 2.8 h / 21 nm
(about 2¾ h / 20 nm), 4 kt 20.0 h / 80 nm (the data). Charge
while the diesels run (surfaced on diesels, or on the snorkel; `PhysicsState::diesels_running`):
with both diesels whole one screw is declutched and its diesel charges at full revolutions
while the other drives, so the charge does not depend on the speed and the drive has half
their power: the speed half the power holds against the resistance `k·u·(1 + u)`
(`step::speed_at_power`), a stock VIIC about 13¼ kt surfaced instead of 17 and 9.9 kt on
the snorkel instead of 12.7 (`physics::step` `Drive::charge_half`, `CHARGING_POWER_SHARE`;
twoteam/behaviour_spec_two_team.md 1.3, diving_spec 6.2 (A), round 4). The step back to full
power comes at the battery's full nominal capacity (`CHARGE_FULL_MARGIN`), not at a
damaged battery's cap: a damaged battery never reaches it, so the charge and the slowdown
run on until the stop order or a dive (the observer's report that charging does not slow
the boat fits an unlimited or a full battery, A?, kept in `notes/observed/handling/`).
With one diesel at half damage or more (`Hurt::diesels_charge`: the two diesels' health
above a quarter) the other charges and drives: the charge takes its power first, half
the motors' rated power × `r·(r − c²)` (`r` the screw's revolutions over the motors'
rated, `c` the charge), its `r` that screw's revolutions' share × `r₀`
(`step::charge_revolutions`, `charge_power_share`; nothing at stop, more the faster the
telegraph). Two diesel zones with their own damage, and the choice of the charging one by
its side, are not built: the damage model has one health for both diesels
(twoteam/answers_round6_keeping.md B 1.3 (A) describes them). Charging starts by
itself on changing to the diesels with the battery short of full; the crew's charge order
is taken below 99 % (`orders::CHARGE_ORDER_BELOW`). The charge follows one law
(twoteam/behaviour_spec_two_team.md 1.3 (A), round 6; `model::charge_power`,
`battery_energy`): the power `½·P_e·r(r − c²)` (`P_e` the motors' power, `c` the charge,
`r = r₀ = ∛(P_d/P_e)` with both diesels whole: the charging diesel at full revolutions)
into a battery that holds the energy for the `.sim`'s submerged range at its range speed
(`P_e·r³(1 + r)·range/v_r`, `r³ = v_r²(1 + v_r)/(V²(1 + V))`, `V` the motors' top speed:
a stock VIIC about 1.08·10¹⁰ J). The stock VIIC: about 24½ %/h from empty, half after
2.2 h, 80 % after 3.8 h, full after 5.5 h (observed: about 2, 4 and 5½ h). Without power
data the charge runs at `model::CHARGE_RATE` (*ours*). On the snorkel exactly as surfaced. **Propulsion
mode** (`Command::Propulsion`, the chief's "Recharge" / "Standard" menu entries, the data's
`Propulsion_recharge` / `Propulsion_standard`, OAE Shift+E / Ctrl+E): the charge runs only
in recharge mode; on standard propulsion the diesels run but none charges, and no fuel goes
to charging (`PhysicsState::charging`, `PlayerView::standard_propulsion`). Recharge is the
default and the boat goes back to it whenever she is fully submerged, so she surfaces on
recharge (mod-pack documentation, clean-room rewrite, `oae/fistful-of-iron`: the boat goes
into recharge mode on surfacing). The order acts at once (*ours*: the engine room's switch,
no crew delay); the chief answers "Standard propulsion!" / "Recharging batteries!" (strings
4406 / 4407, his voice lines). Recharge mode costs speed while the charge runs, as above
(the pack's document calls recharge mode a nuisance when chasing a target); standard
propulsion gives the diesels' full power. The OAE and GWX
classes have their own `Ranges.Submerged` (*data*; e.g. GWX VIIC 59 nm at 4 kt), so their
table scales with it. A career boat's fitted batteries divide the drain by their `Energy`
and a diesel upgrade multiplies the diesels' top speed by its `SpeedBoost`
(`SimState::boost`, `campaign/careers.md` "Speed and energy"). No drain without
`Realism::limited_batteries`. Fuel, HP air and the
air aboard: "Supplies". The
career's battery upgrades (`Energy` 1.15 / 1.30, `notes/content/rules/boats.md`) are applied as above.

**Diesel overload** (`damage::overload`; `Tuning::diesel_overload`: values from the packs' patch
settings file (data) `Val9`..`Val16`, the same in OAE and GWX; stock none; both packs ship
the rule off, so it applies only where the profile key `[DAMAGE] DieselOverload` is on;
twoteam/behaviour_spec_two_team.md 1.14 (A)). Once per whole game second the diesels run, one
fails with the chance `2e-4 × factor × t^exponent` (factor 1 / 4 / 8, exponent 200 / 20 / 10 for 0 /
1 / 2 diesels damaged, a diesel hurt but not destroyed), `t` the ordered engine setting: the
telegraph step's fraction (Flank 1.00), or for a typed speed its share of the top speed, held to
0..1, astern by its size; chances below 1e-6 never damage. Mean time to the first failure with
healthy diesels about 83 game minutes at Flank (Full, 0.85 in the packs, is below the floor);
one damaged about 21 min at Flank, 9 h at 0.85; two damaged about 10 min at Flank, 53 min at 0.85.
The diesel hit is the most damaged one not destroyed (ties evenly at random); nothing happens when
all are destroyed. The failure adds 1–59 % of its capacity (drawn evenly) while no diesel is
damaged, 30–100 % once any is, capped at whole, so it can destroy the diesel. A failure that
leaves it short of destroyed gives `EquipmentDamaged` and `SystemDamaged { Diesels }`; one that
destroys it gives the equipment's destroyed report and no `SystemDamaged` unless it takes the last
diesel. Either way the failure emits `DieselOverloadFailure`, which drops the time compression to ×1
(`AttentionReason::DieselOverload`, `simulation/attention.md`). Ordering Flank with the diesels
running (and the rule on) emits `DieselOverloadWarning` after the order's acknowledgement: the chief
engineer's warning (string 4893, text only; `game/event-log.md`) (twoteam/behaviour_spec_two_team.md
1.14 (A)).
