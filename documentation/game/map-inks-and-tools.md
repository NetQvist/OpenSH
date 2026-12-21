# Game: the maps' inks and tools' digits by data set

What a data set's profile sets for the navigation and attack maps' drawing (profile `[MAP]`,
`opensh::profile::tool_style`, `map_colours`): the plotting tools' digits and the chart's
inks. The maps themselves: `maps.md`.

## The tools' digits by data set

`opensh_map::ToolStyle` (`opensh::profile::tool_style`), set when a mission loads
(`MapState::tool_style`). `ToolDecimals` gives five whole numbers, the decimals of the ruler's start
label, the marks along the ruler, the ruler's length, the dividers' radius (all km) and the protractor's angle
(degrees); `RulerMarks` says whether the ruler carries a labelled dot every scale-bar length. Stock and GWX use `1,1,1,1,0` with
the marks (the defaults; the data has no answer, so the choice is OpenSH's); OAE writes `1,2,3,3,1` and draws the ruler
bare, a line with its two labels (*ours*: its digits follow the mod's own look, not read from the data). Tests
`tool_labels_take_their_decimals`, `the_ruler_follows_its_style` (`opensh-map`), `map_tool_style_from_the_built_in_profiles`
(`opensh`).

## The chart's inks by data set

`opensh_map::MapColours` in `ToolStyle::colours` (`opensh::profile::map_colours`; each `r,g,b` or `r,g,b,a`, a missing or unreadable key keeps the chart's own colour).
`ToolColour` is the tools and the highlight: a drawing being made, the newest drawing and its writing, a mark's label,
the waypoint being laid or picked and its text, the boat's start when selected. `DrawnColour` is the finished drawings'
lines and marks (their writing stays grey) and the course's text while it is being plotted. `CourseColour` is the
plotted course's legs and flags; the legs and points already sailed take it at 110/255 opacity. Stock and GWX:
`136,18,18`, `17,17,17`, `30,31,31` (the stock chart as observed); OAE: dark red `128,20,19`, dark brown `64,58,52`,
dark blue `12,0,117` (*reference*). `EquatorColour` and `MeridianColour` colour the two zero lines (stock: the chart's
own translucent dark red and blue, `grid::EQUATOR`, `grid::MERIDIAN`); the packs draw them opaque, red `255,0,0` and
blue `0,0,255` (the look *reference*, the colours *guess*). `DegreeLabelColour` turns on degree labels, which stock has
none of: the longitudes along the drawn chart's top edge and the latitudes along its left edge (`30°W`, `45°N`, `0°`),
each centred on its meridian or parallel, `DegreeLabelInset` layout pixels in from the edge (the packs: the course
colour, *guess*; no set's profile gives the inset, so the tunable `map.degree_label_inset`'s 12 px, *guess*, holds). The step is the finest of 1, 2,
5, 10, 15, 30 and 45° that keeps neighbours 100 layout pixels apart; a label that would leave the chart, or a longitude
over the latitudes' column, is left out (*ours*: the places and steps; `grid::degree_labels`). They are drawn for the
present camera over the cached marks layer, so they keep to the edges while the chart is dragged. Tests
`equator_and_meridian_take_the_sets_colours`, `degree_labels_stand_in_from_the_edge`, `degree_texts_and_steps`,
`default_inks_are_the_palette` (`opensh-map`), `map_colours_from_the_built_in_profiles`,
`map_colour_keys_read_and_fall_back` (`opensh`), `real_map_colours` (real data).
