# Physics: the snorkel mast

The snorkel mast's level and the snorkel line that follows it (`sensors::periscope`
`SnorkelSpec`, `SnorkelMast`, `snorkel_wanted`, `snorkel_line`;
`SubmarineParams::snorkel_line_at`). The snorkel's diesels, the battery and the packs'
snorkel rule: `trim-snorkel-and-crash-dive.md`, "Snorkel". The drawn mast:
`rendering/periscope.md`, "Snorkel mast".

- **The mast** (*data*): the model's `obj_Snorkel` controller (an embedded
  `obj_Extensible`; `opensh_assets::masts::snorkel_mast`): on the boat's own model (the
  XXI) or on the equipment her `.eqp` mounts on the `SNK` point by its dates (the VII and
  IX; before the snorkel's date the point carries the casing's cover). Its `ext_time` is
  the time for the full travel or swing (10 s on every boat of the three sets); a vertical
  mast rises its `max_height` (the XXI's 5 m). The simulation reads the mast from the
  class's model without a date (the last `SNK` entry, the snorkel). Who may raise it
  (`SimState::snorkel_fitted`) follows what the boat draws: the player's boat under a fit
  when the fit has a snorkel (her `SNK` point then carries the snorkel, else the cover,
  whatever the dates: `opensh_sim::fit::snorkel_mount`, `rendering/moving-parts.md`,
  "Fitted conning tower"; a single mission's boat carries her year's fit from `Basic.cfg`,
  `sensors::library::equip`); any other boat, and a player's boat without any fit, only
  when her `.eqp` mounts the snorkel on her fit date (`sensors::periscope::equip_snorkels`,
  `UnitInfo::snorkel_dated_out`: a computer-run VIIC of 1942 cannot snorkel; a point whose
  entries all carry one model, or `NULL`, gives no dates to follow). A boat
  that may not raise it keeps it stowed. A boat without one (the II and
  XXIII, and boats whose snorkel equipment carries no `obj_Snorkel`, GWX's VIIC and IX among
  them) has no level and keeps the fixed line below.
- **Kind** (*reference*): a mast whose node's up axis has an upward component above 0.9
  (within about 25° of vertical; `masts::UPRIGHT`) is **vertical** and rises along its axis
  like a periscope; any other is **hinged**: it swings about its foot (the node's origin)
  from its stowed angle up to vertical, the angle growing in proportion to the level
  (the VII's and IX's lie flat along the casing, stowed at 0°, raised at 90°).
- **Level** (`SnorkelMast { level, ordered, destroyed }`, every boat with a mast, the
  player's and the AI's): 0 stowed ..= 1 raised. It moves toward its order at
  (1 − damage) ÷ `ext_time` per second (*reference*; `ext_time` taken no shorter than
  0.001 s, `SNORKEL_EXT_TIME_FLOOR`), the damage being the share of the hit points the
  data's `Snorkel` equipment item has lost (`snorkel_damage`): undamaged 10 s, at half its
  hit points 20 s. A hinged mast's order snaps to fully up when more than its level is
  asked and fully down when less (`SnorkelSpec::target`, *reference*).
- **The order** (`snorkel_wanted`, *ours*: the orders mapped on OpenSH's own snorkel and
  depth orders): up while the snorkel is ordered up (`Command::Snorkel(true)`: raise
  snorkel, snorkel depth), the boat alive and submerged, not in a crash dive, and her
  ordered depth neither the surface nor deeper than her snorkel line
  (`SubmarineParams::snorkel_line`); otherwise down: the lower order, a depth order below
  the line, a surfacing order or a blow, a crash dive, and a surfaced boat (the mast lies
  stowed). A depth order below the line or to the surface, a blow and a crash dive taken
  also end the snorkel order (`physics::orders`), so the mast stays down when the boat
  comes back to snorkel depth until the snorkel is ordered again (and the X key's toggle
  then raises it at the first press).
- **Destroyed**: a snorkel with no hit points left drops to stowed in the same tick, cannot
  be raised and is published as destroyed (`UnitView::snorkel_destroyed`) so the renderer
  hides it; repaired back to some hit points it is a mast again.
- **Snorkel line** (`snorkel_line_at`, *reference*): the keel depth to which the boat
  counts as above the water on the snorkel (the physics' snorkelling test,
  `physics::step`). For a boat with a mast and a raised head it does not follow the head
  while the mast moves: it is her own line without the snorkel (`engines_line`) until the
  mast stands, a **hinged** mast only once fully up, a **vertical** one as soon as it is
  not fully down; then the deeper of that and the gauge's datum plus the raised head (the
  fixed `snorkel_line`: stock VIIC 12.3 m keel). So a VIIC ordered to snorkel at her
  snorkel depth starts her diesels 10 s after the order, when the mast stands, and a XXI
  at once. The crew's refusal ("Snorkel not available!") uses the raised line. Without a
  mast the fixed line applies.
- **Published and saved**: `UnitView::snorkel` (the level) and `snorkel_destroyed`; saved
  with the periscope masts (`sensors::periscope::save`); a save without them loads the
  snorkels stowed.
- Tests: `sensors::periscope` unit tests (hinged 90° in 10 s and stowed surfaced, vertical
  at its rate and counting once not fully down, the orders that lower it and end the order
  (back at snorkel depth it stays down), damage 0.5 halving
  the rate, destroyed hidden, the time floor and the hinged snap), `periscope::save` (round
  trip, an old save), `opensh-assets` `masts` (kinds, swing about the foot, rise);
  `opensh-sim` `fit` (the `SNK` point's snorkel and cover); real-data
  `opensh/tests/it/real_masts.rs` (each boat's snorkel kind per set; a 1942 career VIIC
  draws the snorkel only when it is bought).
