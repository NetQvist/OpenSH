# Raising and lowering the attack periscope (as observed)

| | |
|-|-|
| **Status** | Confirmed (observed) for what is stated; figures read from screenshots, approximate; interpretation marked "(our note)" |
| **Provenance** | Observed by an agent playing the original stock game (2026-12-13). Stock data set, 1024×768, time compression 1×, default realism (29 %). A single mission set up for it: a Type VIIC alone in a calm sea at noon, ordered to periscope depth and left 150 s to settle at about 10–12 m on the depth gauge, then the attack periscope station (F3). Screenshots every 0.2 s (local only, not in the repository). |

## The lever
- Right of the eyepiece, below the tube lamps: a small cream handle on a pivot in front of a
  dark half-ring marked with an arrow up at its top and one down at its bottom. Its tooltip
  reads "Up/down periscope" (the layout's string for the `Periscope move` item).
- A plain click on it, top or bottom, does nothing: the handle stays level and the view stays
  black.
- Held on its upper half, the handle tips up (its tip about 30–40° up to the right) and the
  periscope rises for as long as the button is held; held on its lower half it tips down by the
  same amount and the periscope goes down.
- Let go, the handle is level again within one 0.2 s shot and the periscope stops where it is.
- (Our note) The layout's `Periscope btn` carries three pictures of the handle: level, tipped
  up and tipped down (in that slot order in all three sets; GWX draws its own tall lever).

## The height scale
- Left of the lever: a vertical gauge numbered 6 (bottom) to 20 (top), with a grey drawing
  of the mast behind it, a yellow column rising from the bottom and a red triangle on its left
  edge. (Our note) Its numbers are spaced as the layout's `Gradation (4,33)(10,228)(20,412)`
  says: wider below 10 than above.
- Readings (scale units):

| Moment | Red marker | Yellow column top |
|---|---|---|
| at rest, periscope down | about 10 | about 11.3 |
| held up 2 s | about 11.3 | about 11.4 |
| held up 4 s | about 12.6 | about 11.6 |
| let go after raising | about 12.6 (stays) | about 11.4 |
| held down 2.4 s | about 11.2 | about 11.6 |
| held down 5 s | about 10 (stops there) | about 11.4 |
| let go after lowering | about 10 | about 11.6 |

- The marker climbs about 0.65 of a scale unit per second while held and stops at about 10
  when lowered (holding longer changes nothing).
- The view breaks the surface just as the marker passes the top of the yellow column.
- The yellow column moves a little by itself, up and down, as the boat's depth changes.
- (Our note) The column is the keel depth (the depth gauge read 11 m beside it) and the
  marker is the keel depth at which the head would stand at the water: the head clears the
  water when the marker is above the column. Read so, the scope rose about 2.6 m in 4 s, about
  0.65 m/s; the data's stock attack mast is 5 m in 10 s (0.5 m/s; `notes/formats/sim/README.md`,
  `obj_Extensible`): the two disagree. The rise also matches the lowering (marker 12.6 to
  about 10.4 by 3.4 s, 0.65 m/s). No other reading of the data fits: the mast controller has
  no other time or travel key, no config file names a periscope speed, and the scale reads
  metres of keel depth (its column the gauge's figure). OpenSH takes the observed rate
  (`open-values.md`).

## The eyepiece view
Raising, the button held 4 s:

| Time held | View |
|---|---|
| 0–0.4 s | black (periscope down) |
| 0.4–0.8 s | a dark blue glow spreading down from the top edge |
| 0.8–1.2 s | dark blue water with small rising bubbles; a pale band of light across the upper half (the surface seen from below) |
| 1.2–2.2 s | clearer green-blue water; below the centre a dark, tapering, ribbed shape standing up into the view (the boat's own bow seen from behind and above); the surface a bright band above |
| about 2.4 s | the top lens breaks the surface: sky in the upper half, a blurred, rippling waterline with white water running over the lens |
| 2.6–4 s | above water: sky, horizon and sea; the waterline in the lower part of the view settles and clears over about 1 s |

Lowering, the button held 5 s, is the reverse: above water to about 1.2 s (the horizon moving
up in the view), under water from about 1.4 s (the bow again, bubbles at 2–2.6 s), darkening
from the bottom up at 2.8–3.2 s, black from about 3.4 s.

- The cross-hair and the bearing scale are drawn over the view the whole time. Their ink is
  dark: over the black of the lowered scope nothing of them can be told apart (a full-size
  shot of the lowered view is black inside the lens).
- The reticle (attack periscope at 1.5×, screen pixels at 1024×768): a cross-hair through
  x 362, y 340; a horizontal ruler at y 122 with ticks downwards every 14.3 px, long
  (10 px) at ±10 ticks (under the `10` labels), short (6 px) else; a vertical ruler at
  x 144 with ticks to the right, long at ±10 ticks about the centre row; lines 1 px; the
  ink about 17,24,30 over water of 57,82,94.
- (Our note) The layout's `Cover` group (`Top cover`: a black sheet fading out upwards, from
  `Fade.tga`; `Bottom cover`: solid black over the view) explains the glow from the top and
  the darkening from the bottom: the cover slides down off the view as the scope leaves its
  well and comes back up when it goes down. From the times and the marker's rate, the view is
  black below about 0.3–0.4 m of travel and clear from about 0.8 m.

## Not yet observed
- The same at a deeper keel depth, and at speed (spray, the scope's wake).
- Whether a key raises it as well (Page Up, held with the periscope already up, changed
  nothing visible).
- The observation periscope, and the mod packs' levers.

## OpenSH use
`src/crates/opensh-ui/src/hud/scope.rs` (lever, cover, stock reticle),
`src/crates/opensh-hud/src/eyepiece.rs` (marker, cover share, lens water; the bubbles are the hull's in the 3D view),
`documentation/ui/README.md` ("Periscope lever, height scale and cover"),
`documentation/rendering/periscope.md` ("Periscope eyepiece").
