//! The front end in the game (`documentation/game.md`, "Front end"): the original's menus
//! from `opensh_ui::screens` (main menu, single missions, difficulty, options) plus the
//! loading screen ([`crate::loading`]), the data they work on, the scenario a menu launch
//! starts, and the `--menu-script` syntax for scripted runs.

use std::path::{Path, PathBuf};

use anyhow::{Context, Result, anyhow, bail};
use opensh_formats::menu::ItemId;
use opensh_sim::realism::{Preset, Realism, RealismSettings};
use opensh_ui::Ui;
use opensh_ui::draw::DrawList;
use opensh_ui::missions::list_single_missions;
use opensh_ui::placement::Viewport;
use opensh_ui::screens::frontend::MainMenu;
use opensh_ui::screens::{Action, FrontEndData, Input, MissionLaunch, ScreenStack};
use opensh_ui::settings::{RealismModel, Settings};
use opensh_ui::state::Key;
use opensh_ui::tree::CanvasPolicy;
use opensh_vfs::Vfs;

use crate::session::{Loaded, load_scenario};

/// The realism presets and weights of the data (`GameplaySettings.cfg`; stock values when
/// the file is missing) for the menus.
pub fn realism_model(vfs: &Vfs) -> RealismModel {
    let s = RealismSettings::load(vfs).unwrap_or_default();
    let presets = [
        Preset::Easy,
        Preset::Normal,
        Preset::Hard,
        Preset::Realistic,
    ]
    .map(|p| s.preset(p).flags());
    RealismModel {
        presets,
        weights: s.weights,
    }
}

/// The scenario a menu launch starts: the mission file with the chosen realism switches.
/// The boat list offers the mission's own class (in configuration years); the year is
/// not applied yet (the simulation fits the boat for the mission year), so a different
/// year is only logged.
pub fn load_launch(vfs: &Vfs, launch: &MissionLaunch, seed: u64) -> Result<Loaded> {
    let mut scenario = load_scenario(vfs, Some(&launch.mission.path), "slice", seed)?;
    scenario
        .state
        .set_realism(Realism::from_flags(launch.realism));
    if let Some((class, year)) = &launch.boat
        && *year != launch.mission.date.0
    {
        tracing::info!(
            "boat {class} ({year}) chosen; fitted for the mission year {} (boat years not applied yet)",
            launch.mission.date.0
        );
    }
    Ok(Loaded {
        scenario,
        own_weather: true,
        patrol: None,
    })
}

/// What the front end shows besides the menus.
#[derive(Debug, Clone, PartialEq)]
pub struct LoadingView {
    /// The loading picture (virtual path), if the data has one.
    pub picture: Option<String>,
    /// 0..1.
    pub progress: f32,
    /// The picture's texture once loaded (`Some(None)`: it did not load).
    texture: Option<Option<opensh_ui::assets::TextureId>>,
}

impl LoadingView {
    /// The loading screen for a picture, at 0 %.
    pub fn new(picture: Option<String>) -> LoadingView {
        LoadingView {
            picture,
            progress: 0.0,
            texture: None,
        }
    }
}

/// The menus (a [`ScreenStack`] over the original pages) and the loading screen.
#[derive(Debug)]
pub struct FrontEnd {
    /// The interface of the data set.
    pub ui: Ui,
    /// The menu screens; `stack.data.settings` are the settings in effect.
    pub stack: ScreenStack,
    /// Shown instead of the menus while a mission loads.
    pub loading: Option<LoadingView>,
}

impl FrontEnd {
    /// Loads the interface for `roots` in the settings' text language and opens the main
    /// menu (with GO TO GAME when `game_running`).
    pub fn open(
        roots: &[PathBuf],
        settings: Settings,
        realism: RealismModel,
        game_running: bool,
    ) -> Result<FrontEnd> {
        let vfs = Vfs::new(roots.iter().cloned()).context("opening data roots")?;
        let lang = settings.languages.text.clone();
        let missions = list_single_missions(&vfs, &lang);
        tracing::info!(
            "front end: {} single missions, realism {} %",
            missions.len(),
            realism.percentage(&settings.realism)
        );
        let mut ui = Ui::load(vfs, &lang, CanvasPolicy::Auto)?;
        let data = FrontEndData {
            settings,
            realism,
            missions,
            game_running,
        };
        let stack = ScreenStack::new(&mut ui, data, Box::new(MainMenu));
        Ok(FrontEnd {
            ui,
            stack,
            loading: None,
        })
    }

    /// The settings in effect.
    pub fn settings(&self) -> &Settings {
        &self.stack.data.settings
    }

    /// Back to a fresh main menu (GO TO GAME when `game_running`); the settings stay.
    pub fn main_menu(&mut self, game_running: bool) {
        let mut data = std::mem::take(&mut self.stack.data);
        data.game_running = game_running;
        self.stack = ScreenStack::new(&mut self.ui, data, Box::new(MainMenu));
        self.loading = None;
    }

    /// Takes new settings; a new text language reloads the menu strings and the mission
    /// list (texts already on screen change when their page is entered again).
    pub fn apply_settings(&mut self, settings: &Settings) {
        let lang = &settings.languages.text;
        if *lang != self.stack.data.settings.languages.text || self.stack.data.missions.is_empty() {
            self.ui.strings = opensh_ui::assets::load_strings(&self.ui.vfs, lang);
            self.stack.data.missions = list_single_missions(&self.ui.vfs, lang);
        }
        self.stack.data.settings = settings.clone();
    }

    /// Feeds input to the menus (ignored while loading).
    pub fn handle(&mut self, input: Input) -> Vec<Action> {
        if self.loading.is_some() && !matches!(input, Input::Tick(_)) {
            return Vec::new();
        }
        self.stack.handle(&mut self.ui, input)
    }

    /// The draw list for a `w`×`h` screen: the loading screen or the menus.
    pub fn draw(&mut self, w: u32, h: u32) -> DrawList {
        match &mut self.loading {
            Some(l) => {
                let ui = &mut self.ui;
                let texture = *l.texture.get_or_insert_with(|| {
                    l.picture
                        .as_deref()
                        .and_then(|p| crate::loading::load_picture(ui, p))
                });
                crate::loading::draw(ui, texture, l.progress, (w, h))
            }
            None => self.stack.draw(&mut self.ui, Viewport::new(w, h)),
        }
    }

    /// Runs one scripted step at a `w`×`h` screen (the menus are drawn first, so items
    /// are where a player would see them). [`MenuStep::Shot`] is the caller's.
    pub fn step(&mut self, step: &MenuStep, w: u32, h: u32) -> Result<Vec<Action>> {
        let _ = self.draw(w, h);
        let ui = &mut self.ui;
        let stack = &mut self.stack;
        let screen = stack.current();
        let find = |stack: &ScreenStack, ui: &Ui, t: &MenuTarget| -> Result<ItemId> {
            let id = match t {
                MenuTarget::Text(s) => stack.item_by_text(ui, *s),
                MenuTarget::Name(n) => stack.item_named(ui, n),
                MenuTarget::Id(i) => Some(ItemId(*i)),
            };
            id.filter(|id| stack.item_rect(*id, ui).is_some())
                .ok_or_else(|| anyhow!("menu script: {t:?} is not on the screen `{screen}`"))
        };
        Ok(match step {
            MenuStep::Click(t) => {
                let id = find(stack, ui, t)?;
                stack.click_item(ui, id).unwrap_or_default()
            }
            MenuStep::Row(t, row) => {
                let id = find(stack, ui, t)?;
                let rect = stack
                    .item_rect(id, ui)
                    .ok_or_else(|| anyhow!("menu script: {t:?} not drawn"))?;
                let node = ui.tree.node(id).ok_or_else(|| anyhow!("no item {t:?}"))?;
                let visible =
                    opensh_ui::widgets::key_f32(&ui.tree.layout.items[node], "VisibleItems")
                        .unwrap_or(1.0)
                        .max(1.0);
                if *row as f32 >= visible {
                    bail!("menu script: row {row} is not visible in {t:?} ({visible} rows)");
                }
                let rh = rect.h / visible;
                stack
                    .click_at(ui, rect.x + rect.w * 0.3, rect.y + rh * (*row as f32 + 0.5))
                    .unwrap_or_default()
            }
            MenuStep::Answer(i) => {
                let id = stack
                    .dialog_button(ui, *i)
                    .ok_or_else(|| anyhow!("menu script: no message box answer {i}"))?;
                // The box is placed by the draw above.
                stack.click_item(ui, id).unwrap_or_default()
            }
            MenuStep::Key(k) => stack.handle(ui, Input::Key(*k)),
            MenuStep::Tick(s) => stack.handle(ui, Input::Tick(*s)),
            MenuStep::Shot(_) | MenuStep::Progress(_) => Vec::new(),
        })
    }
}

/// An item for a scripted click.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MenuTarget {
    /// The item showing menu string `n` (decimal).
    Text(u32),
    /// The item id (`0x...`).
    Id(u32),
    /// The item called this (case-insensitive).
    Name(String),
}

/// One step of a `--menu-script`.
#[derive(Debug, Clone, PartialEq)]
pub enum MenuStep {
    /// `click:<target>`.
    Click(MenuTarget),
    /// `row:<target>:<n>`: click visible row `n` (0-based) of a list.
    Row(MenuTarget, usize),
    /// `answer:<n>`: the message box's answer `n` (0-based; `yes` = 0, `no` = 1).
    Answer(usize),
    /// `key:escape|enter|backspace`.
    Key(Key),
    /// `tick:<seconds>`: let menu time pass (the ticker).
    Tick(f32),
    /// `shot:<file>`: render what the front end shows (headless).
    Shot(PathBuf),
    /// `progress:<0..1>`: set the loading bar (after a launch; for screenshots).
    Progress(f32),
}

fn target(s: &str) -> Result<MenuTarget> {
    let s = s.trim();
    if let Some(hex) = s.strip_prefix("0x").or_else(|| s.strip_prefix("0X")) {
        return u32::from_str_radix(hex, 16)
            .map(MenuTarget::Id)
            .map_err(|_| anyhow!("bad item id `{s}`"));
    }
    if let Ok(n) = s.parse::<u32>() {
        return Ok(MenuTarget::Text(n));
    }
    if s.is_empty() {
        bail!("empty menu target");
    }
    Ok(MenuTarget::Name(s.to_string()))
}

/// Parses a `--menu-script`: steps separated by `;` (see [`MenuStep`]), e.g.
/// `click:4; click:1941; click:0x66000002`.
pub fn parse_script(s: &str) -> Result<Vec<MenuStep>> {
    s.split(';')
        .map(str::trim)
        .filter(|p| !p.is_empty())
        .map(|p| {
            let (verb, rest) = p.split_once(':').unwrap_or((p, ""));
            let step = match verb.trim().to_ascii_lowercase().as_str() {
                "click" => MenuStep::Click(target(rest)?),
                "row" => {
                    let (t, n) = rest
                        .rsplit_once(':')
                        .ok_or_else(|| anyhow!("`row` needs <target>:<n>"))?;
                    MenuStep::Row(target(t)?, n.trim().parse().context("row number")?)
                }
                "answer" => MenuStep::Answer(match rest.trim().to_ascii_lowercase().as_str() {
                    "yes" => 0,
                    "no" => 1,
                    n => n.parse().context("answer number")?,
                }),
                "yes" => MenuStep::Answer(0),
                "no" => MenuStep::Answer(1),
                "key" => MenuStep::Key(match rest.trim().to_ascii_lowercase().as_str() {
                    "escape" | "esc" => Key::Escape,
                    "enter" => Key::Enter,
                    "backspace" => Key::Backspace,
                    k => bail!("unknown key `{k}` (escape, enter, backspace)"),
                }),
                "tick" => MenuStep::Tick(rest.trim().parse().context("tick seconds")?),
                "shot" if !rest.trim().is_empty() => MenuStep::Shot(PathBuf::from(rest.trim())),
                "progress" => MenuStep::Progress(rest.trim().parse().context("progress")?),
                _ => bail!("unknown menu script step `{p}`"),
            };
            Ok(step)
        })
        .collect::<Result<Vec<_>>>()
        .with_context(|| format!("parsing --menu-script {s:?}"))
}

/// The script that starts the first single mission from the main menu (SINGLE MISSION,
/// SINGLE MISSIONS, the start button of the stock layout).
pub const START_FIRST_MISSION: &str = "click:4; click:1941; click:0x66000002";

/// Where a scripted run ended up.
#[derive(Debug, Default)]
pub struct ScriptOutcome {
    /// The launch, if the script started a mission.
    pub launch: Option<MissionLaunch>,
    /// Quit was confirmed.
    pub quit: bool,
    /// Every action, in order.
    pub actions: Vec<Action>,
}

/// Runs `steps` on the front end at a `w`×`h` screen; `shot` renders [`MenuStep::Shot`]
/// steps. After a launch the front end shows the loading screen (picture of the mission)
/// and only `shot` and `progress` steps run on.
pub fn run_script(
    front: &mut FrontEnd,
    steps: &[MenuStep],
    (w, h): (u32, u32),
    mut shot: impl FnMut(&mut FrontEnd, &Path) -> Result<()>,
) -> Result<ScriptOutcome> {
    let mut out = ScriptOutcome::default();
    for step in steps {
        match step {
            MenuStep::Shot(path) => {
                shot(front, path)?;
                continue;
            }
            MenuStep::Progress(p) => {
                match front.loading.as_mut() {
                    Some(l) => l.progress = p.clamp(0.0, 1.0),
                    None => bail!("menu script: `progress` before a launch"),
                }
                continue;
            }
            _ => {}
        }
        if out.launch.is_some() || out.quit {
            bail!("menu script: step {step:?} after the menus closed");
        }
        for action in front.step(step, w, h)? {
            match &action {
                Action::StartMission(l) => tracing::info!("menu: start {}", l.mission.path),
                other => tracing::info!("menu: {other:?}"),
            }
            match &action {
                Action::StartMission(l) => {
                    let picture = crate::loading::picture_for(&front.ui.vfs, Some(&l.mission.path));
                    front.loading = Some(LoadingView::new(picture));
                    out.launch = Some(l.clone());
                }
                Action::SettingsChanged(s) => front.apply_settings(s),
                Action::Quit => out.quit = true,
                _ => {}
            }
            out.actions.push(action);
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn script_syntax() {
        let s = parse_script(
            "click:4; click:0x66000002; click:BackB; row:0x66000004:2; yes; answer:1; key:esc; tick:0.5; shot:a/b.png",
        )
        .unwrap();
        assert_eq!(
            s,
            vec![
                MenuStep::Click(MenuTarget::Text(4)),
                MenuStep::Click(MenuTarget::Id(0x6600_0002)),
                MenuStep::Click(MenuTarget::Name("BackB".into())),
                MenuStep::Row(MenuTarget::Id(0x6600_0004), 2),
                MenuStep::Answer(0),
                MenuStep::Answer(1),
                MenuStep::Key(Key::Escape),
                MenuStep::Tick(0.5),
                MenuStep::Shot(PathBuf::from("a/b.png")),
            ]
        );
        assert!(parse_script("jump:1").is_err());
        assert!(parse_script("row:3").is_err());
        assert_eq!(parse_script(START_FIRST_MISSION).unwrap().len(), 3);
    }
}
