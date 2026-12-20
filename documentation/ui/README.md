# 2D interface (`opensh-ui`)

The game's menus, HUD and station screens come from the game data: one layout file
(`data/Menu/menu_1024_768.ini`), its bitmaps (TGA),
bitmap fonts (`.off` + `.tga`) and the menu string tables. The crate
`opensh-ui` (layer 4) turns them into a draw list for any screen size, following
the placement rules. It has no game logic: screens set item state and read clicks.

## Files

| File | Covers | Read when |
|------|--------|-----------|
| `pipeline.md` | Pipeline, reading the layout, one canvas per layout, drawing quality, headless tool. | Read first when touching `opensh-ui`. |
| `placement.md` | Placement on modern screens, ticker placement, status. | changing aspect-ratio handling. |
| `screens/` | Runtime state and the front-end screens: screen stack and option pages, career pages and debriefing, academy and museum, credits and help (index `screens/README.md`). | adding or changing a menu screen. |
| `multiplayer-pages.md` | The multiplayer pages: models, actions, how the game drives them. | changing a multiplayer page or wiring the network to it. |
| `gpu-backend.md` | GPU backend and preloading the stations. | touching UI textures or load times. |
| `hud/` | In-game HUD and stations (`hud`): model and commands, strips, map pages, 2D pages, crew and damage, optics, dials and TDC, contact dialog (index `hud/README.md`). | changing a station page or HUD piece. |
| `officer-orders.md` | The officers' menu orders, gun crew orders, TDC setter keys, navigator reports and the gramophone. | changing an officer's order or its key. |
| `next-steps.md` | Next steps for the game. | picking up UI integration work. |
