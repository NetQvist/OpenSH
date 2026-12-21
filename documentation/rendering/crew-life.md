# Rendering: crew life and viewer attention (`opensh_assets::crew`)

Two presentation rules of the crew figures (`animation-crew.md`): the OpenSH+ extra that
makes the crew move and look as men do, and the men's eyes and turns following the drawn
view. Neither reaches the simulation.

## Crew life

Crew life is the OpenSH+ extra `crew_life` (`simulation/fidelity.md`; off in Faithful, on
in OpenSH+, the Advanced realism page sets it apart). The game reads it from the running game's
fidelity setting when the game starts (`Crews::set_life`; a loaded save or replay its own)
and puts it into every frame's cues (`CrewCues::life`, outside and in the rooms, recorded
with the other cues). With it:

- men walk to and from their seats (`walk::Walk`, `animation-crew.md`): up from the middle of the bridge and
  down again, between the rooms' seats, from seat to seat when the crew page moves a man;
- a tired man plays his clips up to 20 % slower (`TIRED_PACE`, *guess*);
- the faces show the men's mood: a scared face at low morale, the lids drooping with
  fatigue (`face::mood_expression`, `face::tired_lids`, *guesses*).

Without it a man sent to or from his seat is there, or gone, at once (`walk::settle`, the
man on the bridge shown only while the boat is surfaced), every clip plays at speed 1 (the
graphs' speed action is in no data set) and the faces follow the graphs' `FacialChangeSet`
and the blinks of the head's `FacialExpression` timing alone.

## Viewer attention

The men's eyes and the graphs' `Camera` condition follow the drawn view, a presentation
input that is never one of the crew's recorded cues: the simulation, saves and replays never
depend on it, and two crews recording the same game keep the same timeline whatever the view
did (`crew::tests::attention_leaves_the_recorded_timeline_alone`,
`world::crew::tests::attention_is_not_recorded_and_the_setting_turns_it_off`). The view
setting "crew look at you" (`[Video] CrewLook`, on by default, the Graphics page's "Crew look at you" row; `game/settings.md`) turns it
off: the eyes look ahead and nobody is looked at. The render test that the crew does not
follow the camera (`crew_poses_and_places_do_not_follow_the_camera`) runs with it off.

- **Per drawn frame**, after the crew is posed, the host gives each figure on duty the view's
  eye and direction in his socket space (`CrewSet::attend` with `eyes::Viewer`: outside
  `opensh/src/world/crew.rs`, in the rooms `opensh_render::interior`, `InteriorInput::crew_attention`).
- **Looked at**: the view looks at a man whose head (between his eyes) lies within 15° of
  the view's axis and 5 m of its eye (`eyes::LOOK_AT_DEGREES`, `LOOK_AT_RANGE`, *ours*). At the
  next ticks his graph's `Camera on` holds and `Camera off` does not; once the view looks
  away the reverse. "Looked at" holds for ticks up to 0.5 s after the drawn frame that saw
  it (`eyes::LOOKED_AT_HOLD`, *ours*), so a crew brought up to the game's time after a while
  undrawn (another room, the boat dived) runs that catch-up as not looked at. The chief's
  graph turns him to the view (`CH_s1_d`) and back (`CH_s1_r`) as written; the same holds
  for every graph with `Camera` branches.
- **Eyes**: each eye's target is the view unless the man's graph sent it ahead
  (`EyeballSetTarget` without a target; `EyeballSetTarget CrtCamera` brings it back; every
  head starts on the view). Each eye turns toward the view from its place now (the figure's
  way at rest carried through the eye node's turn from its rest) within the head's limits
  (*data*, `EyeBall`: up and down 7°, sideways 18°), and the eye part turns about its
  centre (`CrewFigure::part_transforms`). When the target changes (the view comes or goes,
  the graph sends the eyes ahead or back) the eyes move from where they are to the new aim
  over the eye's `TargetToTarget` (*data*, 0.4 s; linearly, *ours*); while it stays they
  follow it.
