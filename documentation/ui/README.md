# 2D interface (`opensh-ui`)

The game's menus, HUD and station screens come from the original data: one layout file
(`data/Menu/menu_1024_768.ini`, format in `notes/formats/menu-ini/README.md`), its bitmaps (TGA),
bitmap fonts (`.off` + `.tga`, `notes/formats/off.md`) and the menu string tables. The crate
`opensh-ui` (ADR 0006 layer 4) turns them into a draw list for any screen size, following
ADR 0008. It has no game logic: screens set item state and read clicks.

## Files

| File | Covers | Read when |
|------|--------|-----------|
| `pipeline.md` | Pipeline, reading the layout, canvas per page, drawing quality, headless tool. | Read first when touching `opensh-ui`. |
| `placement.md` | Placement on modern screens (ADR 0008), ticker placement, status. | changing aspect-ratio handling. |
| `screens.md` | Runtime state and the front-end screens. | adding or changing a menu screen. |
| `multiplayer-pages.md` | The multiplayer pages: models, actions, how the game drives them. | changing a multiplayer page or wiring the network to it. |
| `gpu-backend.md` | GPU backend and preloading the stations. | touching UI textures or load times. |
| `hud/` | In-game HUD and stations (`hud`): model and commands, strips, map pages, 2D pages, crew and damage, optics, dials and TDC, contact dialog (index `hud/README.md`). | changing a station page or HUD piece. |
| `officer-orders.md` | The officers' menu orders, gun crew orders, TDC setter keys, navigator reports and the gramophone. | changing an officer's order or its key. |
| `next-steps.md` | Next steps for the game. | picking up UI integration work. |
