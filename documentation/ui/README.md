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
| `gpu-backend.md` | GPU backend and preloading the stations. | touching UI textures or load times. |
| `hud.md` | In-game HUD and stations (`hud`), contact dialog. | changing a station page or HUD piece. |
| `next-steps.md` | Next steps for the game. | picking up UI integration work. |
