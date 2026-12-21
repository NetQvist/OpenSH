//! The graphics page (OpenSH's own; graphics settings do not follow the original's options,
//! and the assets always load at full quality, so there is no texture option): display
//! (window mode, resolution, vertical sync, frame cap, render scale, gamma) and quality
//! (anti-aliasing, anisotropic filtering, shadows, reflections, bloom, field of view,
//! sharpening, the interface's filter, crisp text, surface detail, upscaling, motion blur,
//! HDR output and its paper white), and OpenSH's own options past the graphics rows (the
//! interface's HUD scale, menu scale and message text size, `[Interface]`; recording
//! replays, `[Replays] Record`; the autosaves, the hours between two and how many are kept,
//! `[Saves]`). Built on the
//! options page like the controls page ([`super::controls`]): a copy of the saved careers
//! list holds one row per setting ("label:  value"), copies of the page's buttons step the
//! selected row's value (Previous, Next), restore the defaults and apply. The labels and
//! notes are OpenSH's own lines ([`super::own`]; the data has no strings for them). Apply
//! emits `SettingsChanged`; the game applies everything at once, the MSAA count included.

use opensh_formats::menu::ItemId;

use super::controls::{
    ListPage, OPEN_BUTTON_WIDTH, VISIBLE_ROWS, add_button_under_video, add_list_page,
};
use super::frontend::{strings, text_of};
use super::own;
use super::{Action, Nav, Screen, ScreenCtx};
use crate::format::{Arg, format};
use crate::settings::{
    AUTOSAVE_HOURS, AUTOSAVE_SLOTS, AntiAliasing, CloudQuality, FOV_MAX, FOV_MIN, FullScreenMode,
    GAMMA_RANGE, GraphicsOptions, HUD_SCALE_RANGE, InterfaceOptions, MENU_SCALE_RANGE,
    PAPER_WHITE_RANGE, RENDER_SCALE_RANGE, Reflections, ReplayOptions, SCALE_STEP, SHARPEN_MAX,
    SaveOptions, ShadowQuality, TextSize, UPSCALING, UiFilter, Upscaling, VideoSettings,
};
use crate::state::UiEvent;

/// What the display and the GPU offer, filled by the game ([`super::FrontEndData::display`]).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct DisplayCaps {
    /// The monitor's resolutions, ascending, without repeats (empty: a standard list).
    pub resolutions: Vec<(u32, u32)>,
    /// The MSAA counts the GPU offers (empty: all).
    pub msaa: Vec<u32>,
    /// The MSAA count the renderer runs with (0: unknown).
    pub msaa_running: u32,
    /// Adaptive vertical sync is offered.
    pub adaptive_vsync: bool,
    /// The display offers HDR output.
    pub hdr: bool,
}

/// Resolutions offered when the monitor's are unknown.
const STANDARD_RESOLUTIONS: [(u32, u32); 8] = [
    (1024, 768),
    (1280, 720),
    (1280, 1024),
    (1600, 900),
    (1920, 1080),
    (2560, 1080),
    (2560, 1440),
    (3840, 2160),
];

/// The added items (ids free in the three data sets).
mod ids {
    /// The settings list.
    pub const LIST: u32 = 0x6C01_00E0;
    /// "Previous" value.
    pub const PREV: u32 = 0x6C01_00E1;
    /// "Next" value.
    pub const NEXT: u32 = 0x6C01_00E2;
    /// "Defaults".
    pub const DEFAULTS: u32 = 0x6C01_00E3;
    /// "Apply changes".
    pub const APPLY: u32 = 0x6C01_00E4;
    /// The status line.
    pub const STATUS: u32 = 0x6C01_00E5;
    /// The options page's button to this page.
    pub const OPEN: u32 = 0x6C01_00E6;
    /// Every added item of the graphics page.
    pub const PAGE: [u32; 6] = [LIST, PREV, NEXT, DEFAULTS, APPLY, STATUS];
}

/// The options page's "Graphics" button id.
pub const OPEN_BUTTON: u32 = ids::OPEN;

/// Adds the options page's "Graphics" button (a copy of "Video settings", beside the
/// "Controls" button; once per interface).
pub(crate) fn add_open_button(cx: &mut ScreenCtx<'_>) {
    add_button_under_video(cx, ids::OPEN, "Graphics", OPEN_BUTTON_WIDTH + 10.0);
}

/// Shows or hides the graphics page's items (the options page hides them).
pub(crate) fn show_items(cx: &mut ScreenCtx<'_>, on: bool) {
    for id in ids::PAGE {
        cx.state.set_visible(ItemId(id), on);
    }
}

/// One row of the page.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Row {
    /// Windowed, borderless or exclusive full screen.
    WindowMode,
    /// Window size or exclusive mode.
    Resolution,
    /// Vertical sync off, on, adaptive.
    VSync,
    /// Frame cap.
    FrameCap,
    /// Render scale.
    RenderScale,
    /// Display gamma.
    Gamma,
    /// Anti-aliasing.
    AntiAliasing,
    /// Anisotropic filtering.
    Anisotropy,
    /// Shadows.
    Shadows,
    /// Reflections of hulls and the coast in the sea.
    Reflections,
    /// Bloom.
    Bloom,
    /// Field of view of the outside cameras.
    FieldOfView,
    /// Sharpening of the 3D image.
    Sharpen,
    /// The interface images' magnifying filter.
    UiFilter,
    /// Crisp interface text.
    CrispText,
    /// Relief from the models' textures close up.
    SurfaceDetail,
    /// Temporal upscaling.
    Upscaling,
    /// Motion blur.
    MotionBlur,
    /// HDR output.
    Hdr,
    /// HDR paper white.
    PaperWhite,
    /// Record every game as a replay (`[Replays] Record`; not a video setting: the page
    /// keeps it in its own [`ReplayOptions`]).
    RecordReplays,
    /// The weather's clouds: off, flat or volumetric.
    Clouds,
    /// Lingering foam on the sea (an enhancement beyond the original).
    LingeringFoam,
    /// Flood water in the rooms (an enhancement beyond the original).
    FloodWater,
    /// How many of the nearest hulls raise their own bow and stern waves (more than one:
    /// an enhancement beyond the original).
    HullMaps,
    /// Help the external camera see in unusually dark water.
    UnderwaterVisibility,
    /// The crew's eyes and turns follow the view (`VideoSettings::crew_look`; presentation
    /// only).
    CrewLook,
    /// Distant rain (an enhancement beyond the original).
    DistantRain,
    /// The in-game HUD's size (`[Interface] HudScale`; not a video setting: the page keeps
    /// it in its own [`InterfaceOptions`], as the two rows below).
    HudScale,
    /// The front end's pages' size (`[Interface] MenuScale`).
    MenuScale,
    /// The message log's text size (`[Interface] LogTextSize`).
    LogTextSize,
    /// Rotating autosaves on or off (`[Saves] Autosave`; not a video setting: the page
    /// keeps it in its own [`SaveOptions`], as the two rows below).
    Autosave,
    /// Game hours at sea between two autosaves (`[Saves] AutosaveHours`).
    AutosaveHours,
    /// Autosaves kept per career or game (`[Saves] AutosaveSlots`).
    AutosaveSlots,
}

impl Row {
    /// The rows, top to bottom.
    pub const ALL: [Row; 34] = [
        Row::WindowMode,
        Row::Resolution,
        Row::VSync,
        Row::FrameCap,
        Row::RenderScale,
        Row::Upscaling,
        Row::Gamma,
        Row::AntiAliasing,
        Row::Anisotropy,
        Row::Shadows,
        Row::Reflections,
        Row::UnderwaterVisibility,
        Row::Clouds,
        Row::DistantRain,
        Row::LingeringFoam,
        Row::HullMaps,
        Row::FloodWater,
        Row::CrewLook,
        Row::Bloom,
        Row::FieldOfView,
        Row::Sharpen,
        Row::UiFilter,
        Row::CrispText,
        Row::SurfaceDetail,
        Row::MotionBlur,
        Row::Hdr,
        Row::PaperWhite,
        Row::HudScale,
        Row::MenuScale,
        Row::LogTextSize,
        Row::RecordReplays,
        Row::Autosave,
        Row::AutosaveHours,
        Row::AutosaveSlots,
    ];

    /// The rows whose labels and notes are in the graphics block of OpenSH's lines (the
    /// rows after them use [`own::OPTION_ROWS`] / [`own::OPTION_NOTES`]).
    const GRAPHICS_BLOCK: u32 = 20;

    /// The row's label (OpenSH's own line).
    fn label(self) -> u32 {
        match self as u32 {
            _ if self.interface() => own::INTERFACE_ROWS + self as u32 - Row::HudScale as u32,
            _ if self.saves() => own::SAVE_ROWS + self as u32 - Row::Autosave as u32,
            i if i < Self::GRAPHICS_BLOCK => own::GRAPHICS_ROWS + i,
            i => own::OPTION_ROWS + i - Self::GRAPHICS_BLOCK,
        }
    }

    /// One of the interface rows (their lines are in the interface block of OpenSH's
    /// lines, [`own::INTERFACE_ROWS`]).
    fn interface(self) -> bool {
        matches!(self, Row::HudScale | Row::MenuScale | Row::LogTextSize)
    }

    /// One of the save rows (their lines are in the save block of OpenSH's lines,
    /// [`own::SAVE_ROWS`]).
    fn saves(self) -> bool {
        matches!(
            self,
            Row::Autosave | Row::AutosaveHours | Row::AutosaveSlots
        )
    }

    /// A note on the status line when the row is selected (OpenSH's own line).
    fn note(self) -> u32 {
        match self {
            Row::Resolution
            | Row::RenderScale
            | Row::AntiAliasing
            | Row::FrameCap
            | Row::Upscaling
            | Row::MotionBlur
            | Row::Hdr
            | Row::PaperWhite
            | Row::Anisotropy
            | Row::FieldOfView
            | Row::Sharpen
            | Row::UiFilter
            | Row::CrispText
            | Row::SurfaceDetail
            | Row::Reflections => own::GRAPHICS_NOTES + self as u32,
            Row::RecordReplays
            | Row::Clouds
            | Row::LingeringFoam
            | Row::UnderwaterVisibility
            | Row::FloodWater
            | Row::CrewLook
            | Row::DistantRain
            | Row::HullMaps => own::OPTION_NOTES + self as u32 - Self::GRAPHICS_BLOCK,
            Row::HudScale | Row::MenuScale | Row::LogTextSize => {
                own::INTERFACE_NOTES + self as u32 - Row::HudScale as u32
            }
            Row::Autosave | Row::AutosaveHours | Row::AutosaveSlots => {
                own::SAVE_NOTES + self as u32 - Row::Autosave as u32
            }
            _ => own::GRAPHICS_STEP,
        }
    }
}

/// The step to the previous (`dir` < 0) or next value in `list` from `cur` (the nearest
/// entry when `cur` is not in it); stays at the ends.
fn step<T: Copy + PartialEq>(list: &[T], cur: T, dir: i32, near: impl Fn(T) -> f64) -> T {
    let i = list.iter().position(|&v| v == cur).unwrap_or_else(|| {
        // The first entry past `cur` going up, the last before it going down.
        let x = near(cur);
        if dir > 0 {
            list.iter()
                .position(|&v| near(v) > x)
                .map_or(list.len(), |p| p.saturating_sub(1))
                .min(list.len().saturating_sub(1))
        } else {
            list.iter().rposition(|&v| near(v) < x).map_or(0, |p| p + 1)
        }
    });
    let j = (i as i64 + i64::from(dir.signum())).clamp(0, list.len() as i64 - 1);
    list.get(j as usize).copied().unwrap_or(cur)
}

/// Window mode as the page shows it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum WindowMode {
    Windowed,
    Borderless,
    Exclusive,
}

fn window_mode(v: &VideoSettings) -> WindowMode {
    match (v.full_screen, v.graphics.full_screen_mode) {
        (false, _) => WindowMode::Windowed,
        (true, FullScreenMode::Borderless) => WindowMode::Borderless,
        (true, FullScreenMode::Exclusive) => WindowMode::Exclusive,
    }
}

fn set_window_mode(v: &mut VideoSettings, m: WindowMode) {
    v.full_screen = m != WindowMode::Windowed;
    match m {
        WindowMode::Borderless => v.graphics.full_screen_mode = FullScreenMode::Borderless,
        WindowMode::Exclusive => v.graphics.full_screen_mode = FullScreenMode::Exclusive,
        WindowMode::Windowed => {}
    }
}

/// Vertical sync as the page shows it: 0 off, 1 on, 2 adaptive.
fn vsync(v: &VideoSettings) -> u8 {
    match (v.vsync, v.graphics.adaptive_vsync) {
        (false, _) => 0,
        (true, false) => 1,
        (true, true) => 2,
    }
}

/// The text of a row's value; `line` gives a menu line by id (OpenSH's own words; the
/// anti-aliasing modes are named by their abbreviations).
fn value_text(
    row: Row,
    v: &VideoSettings,
    (replays, interface, saves): (ReplayOptions, InterfaceOptions, SaveOptions),
    line: &dyn Fn(u32) -> String,
) -> String {
    let g = &v.graphics;
    let n = |id: u32, n: &dyn std::fmt::Display| format(&line(id), &[Arg::from(&n.to_string())]);
    let on = |b: bool| line(if b { own::ON } else { own::OFF });
    let level = |name: &str| match name {
        "Low" => line(own::LOW),
        "Medium" => line(own::MEDIUM),
        "High" => line(own::HIGH),
        _ => line(own::OFF),
    };
    match row {
        Row::WindowMode => line(match window_mode(v) {
            WindowMode::Windowed => own::WINDOWED,
            WindowMode::Borderless => own::BORDERLESS,
            WindowMode::Exclusive => own::EXCLUSIVE,
        }),
        Row::Resolution => match v.resolution {
            Some((w, h)) => format!("{w} x {h}"),
            None => line(own::WINDOW_SIZE),
        },
        Row::VSync => line([own::OFF, own::ON, own::ADAPTIVE][vsync(v) as usize]),
        Row::FrameCap => match g.frame_cap {
            0 => line(own::OFF),
            c if frame_caps().contains(&c) => n(own::FPS, &c),
            c => n(own::FPS_CUSTOM, &c),
        },
        Row::RenderScale => format!("{} %", g.render_scale),
        Row::Gamma => format!("{:.2}", g.gamma),
        Row::AntiAliasing => match g.anti_aliasing {
            AntiAliasing::Off => line(own::OFF),
            AntiAliasing::Fxaa => "FXAA".into(),
            AntiAliasing::Taa => "TAA".into(),
            a => format!("MSAA {}x", a.samples()),
        },
        Row::Anisotropy => match g.anisotropy {
            1 => line(own::TRILINEAR),
            a => n(own::ANISOTROPIC, &a),
        },
        Row::Shadows => level(g.shadows.key()),
        Row::Reflections => level(crate::settings::reflections_key(g.reflections)),
        Row::Clouds => line(match g.clouds {
            CloudQuality::Off => own::OFF,
            CloudQuality::Flat => own::FLAT,
            CloudQuality::Volumetric => own::VOLUMETRIC,
        }),
        Row::Bloom => on(g.bloom),
        Row::FieldOfView => n(own::DEGREES, &g.fov),
        Row::Sharpen => match g.sharpen {
            0 => line(own::OFF),
            p => format!("{p} %"),
        },
        Row::UiFilter => line(match g.ui_filter {
            UiFilter::Smooth => own::SMOOTH,
            UiFilter::Edges => own::EDGES,
            UiFilter::Pixels => own::PIXELS,
        }),
        Row::CrispText => on(g.crisp_text),
        Row::SurfaceDetail => on(g.surface_detail),
        Row::LingeringFoam => on(g.lingering_foam),
        Row::DistantRain => on(g.distant_rain),
        Row::UnderwaterVisibility => on(g.underwater_visibility),
        Row::FloodWater => on(g.flood_water),
        Row::HullMaps => g.hull_maps.to_string(),
        Row::CrewLook => on(v.crew_look),
        Row::Upscaling => match g.upscaling {
            Upscaling::Off => line(own::OFF),
            u => format!(
                "{} ({} %)",
                line(match u {
                    Upscaling::Quality => own::QUALITY,
                    Upscaling::Balanced => own::BALANCED,
                    _ => own::PERFORMANCE,
                }),
                (100.0 / u.ratio()).round()
            ),
        },
        Row::MotionBlur => on(g.motion_blur),
        Row::Hdr => on(g.hdr),
        Row::PaperWhite => n(own::NITS, &g.paper_white),
        Row::RecordReplays => on(replays.record),
        Row::HudScale => format!("{} %", interface.hud_scale),
        Row::MenuScale => format!("{} %", interface.menu_scale),
        Row::LogTextSize => line(match interface.log_text {
            TextSize::Small => own::TEXT_SMALL,
            TextSize::Normal => own::TEXT_NORMAL,
            TextSize::Large => own::TEXT_LARGE,
        }),
        Row::Autosave => on(saves.autosave),
        Row::AutosaveHours => n(own::HOURS, &saves.hours),
        Row::AutosaveSlots => saves.slots.to_string(),
    }
}

/// `o` with a save row stepped by `dir`: autosave Next on, Previous off; the hours through
/// [`AUTOSAVE_HOURS`]; the autosaves kept by one within [`AUTOSAVE_SLOTS`]; other rows leave
/// it.
pub fn step_saves(row: Row, mut o: SaveOptions, dir: i32) -> SaveOptions {
    match row {
        Row::Autosave => o.autosave = dir > 0,
        Row::AutosaveHours => o.hours = step(&AUTOSAVE_HOURS, o.hours, dir, f64::from),
        Row::AutosaveSlots => {
            let list: Vec<u32> = (AUTOSAVE_SLOTS.0..=AUTOSAVE_SLOTS.1).collect();
            o.slots = step(&list, o.slots, dir, f64::from);
        }
        _ => {}
    }
    o.sanitized()
}

/// `o` with the replay row stepped by `dir`: Next on, Previous off.
pub fn step_replays(mut o: ReplayOptions, dir: i32) -> ReplayOptions {
    o.record = dir > 0;
    o
}

/// `o` with an interface row stepped by `dir`: the scales by [`SCALE_STEP`] within their
/// ranges, the text size small, normal, large; other rows leave it.
pub fn step_interface(row: Row, mut o: InterfaceOptions, dir: i32) -> InterfaceOptions {
    let scales = |(lo, hi): (u32, u32)| (lo..=hi).step_by(SCALE_STEP as usize).collect::<Vec<_>>();
    match row {
        Row::HudScale => {
            o.hud_scale = step(&scales(HUD_SCALE_RANGE), o.hud_scale, dir, f64::from);
        }
        Row::MenuScale => {
            o.menu_scale = step(&scales(MENU_SCALE_RANGE), o.menu_scale, dir, f64::from);
        }
        Row::LogTextSize => {
            o.log_text = step(&TextSize::ALL, o.log_text, dir, |t| f64::from(t.percent()));
        }
        _ => {}
    }
    o.sanitized()
}

/// The frame caps the page steps through: off, 10–60 in fives, 70–240 in tens with the
/// common refresh rates 144 and 165, 250–500 in fifties, 1000 (a value from the file
/// between them is kept and stepped from).
fn frame_caps() -> Vec<u32> {
    let mut caps = vec![0];
    caps.extend((10..=60).step_by(5));
    caps.extend((70..=240).step_by(10));
    caps.extend([144, 165]);
    caps.extend((250..=500).step_by(50));
    caps.push(1000);
    caps.sort_unstable();
    caps
}

/// `v` with `row` stepped by `dir` (−1 previous, +1 next) within what `caps` offers.
pub fn step_row(row: Row, v: &VideoSettings, dir: i32, caps: &DisplayCaps) -> VideoSettings {
    let mut v = v.clone();
    let g = &mut v.graphics;
    match row {
        Row::WindowMode => {
            let modes = [
                WindowMode::Windowed,
                WindowMode::Borderless,
                WindowMode::Exclusive,
            ];
            let m = step(&modes, window_mode(&v), dir, |m| m as u8 as f64);
            set_window_mode(&mut v, m);
        }
        Row::Resolution => {
            let list: &[(u32, u32)] = if caps.resolutions.is_empty() {
                &STANDARD_RESOLUTIONS
            } else {
                &caps.resolutions
            };
            let cur = v.resolution.unwrap_or(list[list.len() / 2]);
            let area = |(w, h): (u32, u32)| f64::from(w) * f64::from(h) + f64::from(w) * 1e-6;
            v.resolution = Some(if v.resolution.is_none() {
                cur
            } else {
                step(list, cur, dir, area)
            });
        }
        Row::VSync => {
            let modes: &[u8] = if caps.adaptive_vsync {
                &[0, 1, 2]
            } else {
                &[0, 1]
            };
            let m = step(
                modes,
                vsync(&v).min(*modes.last().unwrap_or(&1)),
                dir,
                f64::from,
            );
            v.vsync = m > 0;
            v.graphics.adaptive_vsync = m == 2;
        }
        Row::FrameCap => {
            let mut caps_list = frame_caps();
            if !caps_list.contains(&g.frame_cap) {
                caps_list.push(g.frame_cap);
                caps_list.sort_unstable();
            }
            g.frame_cap = step(&caps_list, g.frame_cap, dir, f64::from);
        }
        Row::RenderScale => {
            let (lo, hi) = RENDER_SCALE_RANGE;
            let list: Vec<u32> = (lo..=hi).step_by(10).collect();
            g.render_scale = step(&list, g.render_scale, dir, f64::from);
        }
        Row::Gamma => {
            let n = ((g.gamma - GAMMA_RANGE.0) / 0.05).round() as i32 + dir.signum();
            let top = ((GAMMA_RANGE.1 - GAMMA_RANGE.0) / 0.05).round() as i32;
            g.gamma = GAMMA_RANGE.0 + n.clamp(0, top) as f32 * 0.05;
        }
        Row::AntiAliasing => {
            let list: Vec<AntiAliasing> = AntiAliasing::ALL
                .into_iter()
                .filter(|a| caps.msaa.is_empty() || caps.msaa.contains(&a.samples()))
                .collect();
            let rank = |a: AntiAliasing| {
                AntiAliasing::ALL.iter().position(|&b| b == a).unwrap_or(0) as f64
            };
            g.anti_aliasing = step(&list, g.anti_aliasing, dir, rank);
        }
        Row::Anisotropy => {
            g.anisotropy = step(&[1, 2, 4, 8, 16], g.anisotropy, dir, f64::from);
        }
        Row::Shadows => {
            let rank = |q: ShadowQuality| q as u8 as f64;
            g.shadows = step(&ShadowQuality::ALL, g.shadows, dir, rank);
        }
        Row::Reflections => {
            let list = [Reflections::Off, Reflections::Low, Reflections::High];
            g.reflections = step(&list, g.reflections, dir, |r| r as u8 as f64);
        }
        Row::Clouds => {
            g.clouds = step(&crate::settings::CLOUDS, g.clouds, dir, |c| c as u8 as f64);
        }
        Row::Bloom => g.bloom = dir > 0,
        Row::FieldOfView => {
            let list: Vec<u32> = (FOV_MIN..=FOV_MAX).step_by(5).collect();
            g.fov = step(&list, g.fov, dir, f64::from);
        }
        Row::Sharpen => {
            let list: Vec<u32> = (0..=SHARPEN_MAX).step_by(10).collect();
            g.sharpen = step(&list, g.sharpen, dir, f64::from);
        }
        Row::UiFilter => {
            let list = [UiFilter::Smooth, UiFilter::Edges, UiFilter::Pixels];
            g.ui_filter = step(&list, g.ui_filter, dir, |f| f as u8 as f64);
        }
        Row::CrispText => g.crisp_text = dir > 0,
        Row::SurfaceDetail => g.surface_detail = dir > 0,
        Row::LingeringFoam => g.lingering_foam = dir > 0,
        Row::DistantRain => g.distant_rain = dir > 0,
        Row::UnderwaterVisibility => g.underwater_visibility = dir > 0,
        Row::FloodWater => g.flood_water = dir > 0,
        Row::HullMaps => {
            let list: Vec<u32> = (1..=crate::settings::HULL_MAPS_MAX).collect();
            g.hull_maps = step(&list, g.hull_maps, dir, f64::from);
        }
        Row::Upscaling => {
            g.upscaling = step(&UPSCALING, g.upscaling, dir, |u| u as u8 as f64);
        }
        Row::MotionBlur => g.motion_blur = dir > 0,
        Row::Hdr => g.hdr = dir > 0 && caps.hdr,
        Row::PaperWhite => {
            let (lo, hi) = PAPER_WHITE_RANGE;
            let list: Vec<u32> = (lo..=hi).step_by(20).collect();
            g.paper_white = step(&list, g.paper_white, dir, f64::from);
        }
        Row::CrewLook => v.crew_look = dir > 0,
        // Not video settings ([`step_replays`], [`step_interface`]).
        Row::RecordReplays
        | Row::HudScale
        | Row::MenuScale
        | Row::LogTextSize
        | Row::Autosave
        | Row::AutosaveHours
        | Row::AutosaveSlots => {}
    }
    v.graphics = v.graphics.clone().sanitized();
    v
}

/// The graphics page.
#[derive(Debug, Default)]
pub struct Graphics {
    edit: VideoSettings,
    replays: ReplayOptions,
    interface: InterfaceOptions,
    saves: SaveOptions,
    selected: Option<usize>,
}

impl Graphics {
    fn refresh(&self, cx: &mut ScreenCtx<'_>) {
        let rows = Row::ALL
            .iter()
            .map(|&r| {
                let own = (self.replays, self.interface, self.saves);
                let value = value_text(r, &self.edit, own, &|id| cx.string(id));
                format!("{}:  {value}", cx.string(r.label()))
            })
            .collect();
        let list = ItemId(ids::LIST);
        cx.state.set_rows(list, rows);
        cx.state.select_row(list, self.selected, VISIBLE_ROWS);
    }

    /// Shows menu line `id` on the status line.
    fn status(cx: &mut ScreenCtx<'_>, id: u32) {
        let text = cx.string(id);
        cx.state.set_text(ItemId(ids::STATUS), text);
    }

    fn step(&mut self, cx: &mut ScreenCtx<'_>, dir: i32) {
        let Some(row) = self.selected.and_then(|i| Row::ALL.get(i)) else {
            Self::status(cx, own::SELECT_SETTING_FIRST);
            return;
        };
        match row {
            Row::RecordReplays => self.replays = step_replays(self.replays, dir),
            r if r.interface() => self.interface = step_interface(*r, self.interface, dir),
            r if r.saves() => self.saves = step_saves(*r, self.saves, dir),
            _ => self.edit = step_row(*row, &self.edit, dir, &cx.data.display),
        }
        self.refresh(cx);
    }
}

impl Screen for Graphics {
    fn name(&self) -> &'static str {
        "graphics"
    }

    fn pages(&self) -> Vec<&'static str> {
        vec!["background", "Page settings"]
    }

    fn enter(&mut self, cx: &mut ScreenCtx<'_>, _again: bool) {
        add_list_page(
            cx,
            &ListPage {
                list: (ids::LIST, "Graphics list"),
                status: (ids::STATUS, "Graphics status"),
                buttons: &[
                    (ids::PREV, "Previous", None, (88.0, 250.0)),
                    (ids::NEXT, "Next", None, (330.0, 250.0)),
                    (ids::DEFAULTS, "Defaults", None, (330.0, 205.0)),
                    (ids::APPLY, "Apply", Some(strings::APPLY), (88.0, 205.0)),
                ],
            },
        );
        let title = cx.string(own::GRAPHICS_TITLE);
        super::controls::enter_list_page(cx, &ids::PAGE, &title);
        for (id, label) in [
            (ids::PREV, format!("< {}", cx.string(strings::PREVIOUS))),
            (ids::NEXT, format!("{} >", cx.string(strings::NEXT))),
            (ids::DEFAULTS, cx.string(own::DEFAULTS)),
        ] {
            cx.state.set_text(ItemId(id), label);
        }
        self.edit = cx.data.settings.video.clone();
        self.replays = cx.data.settings.replays;
        self.interface = cx.data.settings.interface;
        self.saves = cx.data.settings.saves;
        self.refresh(cx);
        Self::status(cx, own::SELECT_SETTING);
    }

    fn event(&mut self, cx: &mut ScreenCtx<'_>, event: &UiEvent) -> Nav {
        match *event {
            UiEvent::Selected { item, row } if item.0 == ids::LIST => {
                self.selected = (row < Row::ALL.len()).then_some(row);
                if let Some(r) = self.selected.map(|i| Row::ALL[i]) {
                    Self::status(cx, r.note());
                }
            }
            UiEvent::Clicked(id) if id.0 == ids::PREV => self.step(cx, -1),
            UiEvent::Clicked(id) if id.0 == ids::NEXT => self.step(cx, 1),
            UiEvent::Clicked(id) if id.0 == ids::DEFAULTS => {
                self.edit.graphics = GraphicsOptions::default();
                self.edit.full_screen = false;
                self.edit.vsync = false;
                self.edit.resolution = None;
                self.edit.crew_look = VideoSettings::default().crew_look;
                self.replays = ReplayOptions::default();
                self.interface = InterfaceOptions::default();
                self.saves = SaveOptions::default();
                self.refresh(cx);
                Self::status(cx, own::GRAPHICS_DEFAULTS);
            }
            UiEvent::Clicked(id)
                if id.0 == ids::APPLY || text_of(cx, id) == Some(strings::APPLY) =>
            {
                cx.data.settings.video = self.edit.clone();
                cx.data.settings.replays = self.replays;
                cx.data.settings.interface = self.interface;
                cx.data.settings.saves = self.saves;
                cx.emit(Action::SettingsChanged(cx.data.settings.clone()));
                Self::status(
                    cx,
                    if self.edit.graphics.hdr && !cx.data.display.hdr {
                        own::APPLIED_NO_HDR
                    } else {
                        own::APPLIED
                    },
                );
            }
            _ => {}
        }
        Nav::Stay
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rows_step_within_what_is_offered() {
        let caps = DisplayCaps {
            resolutions: vec![(1280, 720), (1920, 1080), (2560, 1440)],
            msaa: vec![1, 4],
            msaa_running: 4,
            adaptive_vsync: false,
            hdr: false,
        };
        let v = VideoSettings {
            full_screen: false,
            ..Default::default()
        };
        let next = |v: &VideoSettings, r| step_row(r, v, 1, &caps);
        let prev = |v: &VideoSettings, r| step_row(r, v, -1, &caps);
        // Window mode: windowed → borderless → exclusive, then stays.
        let b = next(&v, Row::WindowMode);
        assert!(b.full_screen && b.graphics.full_screen_mode == FullScreenMode::Borderless);
        let e = next(&next(&b, Row::WindowMode), Row::WindowMode);
        assert_eq!(e.graphics.full_screen_mode, FullScreenMode::Exclusive);
        // Resolution: first a value, then the monitor's list; one not in it steps nearby.
        let r = next(&v, Row::Resolution);
        assert_eq!(r.resolution, Some((1920, 1080)));
        assert_eq!(next(&r, Row::Resolution).resolution, Some((2560, 1440)));
        let odd = VideoSettings {
            resolution: Some((1600, 900)),
            ..v.clone()
        };
        assert_eq!(next(&odd, Row::Resolution).resolution, Some((1920, 1080)));
        assert_eq!(prev(&odd, Row::Resolution).resolution, Some((1280, 720)));
        // Vertical sync without adaptive: off, on.
        let on = next(&next(&v, Row::VSync), Row::VSync);
        assert!(on.vsync && !on.graphics.adaptive_vsync);
        // Anti-aliasing only the offered MSAA counts: MSAA 4 → back to TAA, not 2x.
        assert_eq!(
            prev(&v, Row::AntiAliasing).graphics.anti_aliasing,
            AntiAliasing::Taa
        );
        assert_eq!(
            next(&v, Row::AntiAliasing).graphics.anti_aliasing,
            AntiAliasing::Msaa4
        );
        // Numbers: scale in tens, gamma in 0.05, a custom frame cap between the steps.
        assert_eq!(prev(&v, Row::RenderScale).graphics.render_scale, 90);
        assert!((next(&v, Row::Gamma).graphics.gamma - 1.05).abs() < 1e-4);
        let mut custom = v.clone();
        custom.graphics.frame_cap = 75;
        assert_eq!(next(&custom, Row::FrameCap).graphics.frame_cap, 80);
        assert_eq!(prev(&custom, Row::FrameCap).graphics.frame_cap, 70);
        let mut capped = v.clone();
        capped.graphics.frame_cap = 140;
        assert_eq!(next(&capped, Row::FrameCap).graphics.frame_cap, 144);
        assert_eq!(next(&v, Row::FrameCap).graphics.frame_cap, 10);
        assert_eq!(prev(&v, Row::FieldOfView).graphics.fov, 45);
        assert!(!prev(&v, Row::Bloom).graphics.bloom);
        assert_eq!(
            prev(&v, Row::Shadows).graphics.shadows,
            ShadowQuality::Medium
        );
        assert_eq!(prev(&v, Row::Anisotropy).graphics.anisotropy, 8);
        // Sharpening in tens from off; the interface filter in order; crisp text on/off.
        assert_eq!(next(&v, Row::Sharpen).graphics.sharpen, 10);
        assert_eq!(prev(&v, Row::Sharpen).graphics.sharpen, 0);
        assert_eq!(next(&v, Row::UiFilter).graphics.ui_filter, UiFilter::Pixels);
        assert_eq!(prev(&v, Row::UiFilter).graphics.ui_filter, UiFilter::Smooth);
        assert!(next(&v, Row::SurfaceDetail).graphics.surface_detail);
        // Lingering foam: on by default, Previous turns it off.
        assert!(!prev(&v, Row::LingeringFoam).graphics.lingering_foam);
        assert!(next(&v, Row::LingeringFoam).graphics.lingering_foam);
        // Distant rain: the same.
        assert!(!prev(&v, Row::DistantRain).graphics.distant_rain);
        assert!(next(&v, Row::DistantRain).graphics.distant_rain);
        assert!(!v.graphics.underwater_visibility);
        let lifted = next(&v, Row::UnderwaterVisibility);
        assert!(lifted.graphics.underwater_visibility);
        assert!(
            !prev(&lifted, Row::UnderwaterVisibility)
                .graphics
                .underwater_visibility
        );
        // Flood water: on by default, Previous turns it off.
        assert!(!prev(&v, Row::FloodWater).graphics.flood_water);
        assert!(next(&v, Row::FloodWater).graphics.flood_water);
        // The crew looking at the view: on by default, Previous turns it off; its line is
        // the seventh past the graphics block.
        assert!(v.crew_look);
        assert!(!prev(&v, Row::CrewLook).crew_look);
        assert!(next(&prev(&v, Row::CrewLook), Row::CrewLook).crew_look);
        assert_eq!(Row::CrewLook.label(), own::OPTION_ROWS + 6);
        assert_eq!(Row::CrewLook.note(), own::OPTION_NOTES + 6);
        assert_eq!(Row::DistantRain.label(), own::OPTION_ROWS + 7);
        assert_eq!(Row::DistantRain.note(), own::OPTION_NOTES + 7);
        // Hull maps: 4 by default, one at a time, 1 to 8.
        assert_eq!(prev(&v, Row::HullMaps).graphics.hull_maps, 3);
        assert_eq!(next(&v, Row::HullMaps).graphics.hull_maps, 5);
        let mut one = v.clone();
        one.graphics.hull_maps = 1;
        assert_eq!(prev(&one, Row::HullMaps).graphics.hull_maps, 1);
        // Reflections: high by default, down to low and off, then stays.
        let low = prev(&v, Row::Reflections);
        assert_eq!(low.graphics.reflections, Reflections::Low);
        let none = prev(&prev(&low, Row::Reflections), Row::Reflections);
        assert_eq!(none.graphics.reflections, Reflections::Off);
        assert_eq!(
            next(&v, Row::Reflections).graphics.reflections,
            Reflections::High
        );
        assert!(!prev(&v, Row::CrispText).graphics.crisp_text);
        // Upscaling in order; motion blur on and off; HDR only where offered; paper white
        // in twenties.
        assert_eq!(
            next(&v, Row::Upscaling).graphics.upscaling,
            Upscaling::Quality
        );
        assert!(next(&v, Row::MotionBlur).graphics.motion_blur);
        assert!(!next(&v, Row::Hdr).graphics.hdr);
        let hdr_caps = DisplayCaps {
            hdr: true,
            ..caps.clone()
        };
        assert!(step_row(Row::Hdr, &v, 1, &hdr_caps).graphics.hdr);
        assert_eq!(next(&v, Row::PaperWhite).graphics.paper_white, 220);
    }

    #[test]
    fn the_replay_row_turns_recording_on_and_off() {
        // Off by default; Next turns it on, Previous off; the video settings stay.
        let off = ReplayOptions::default();
        assert!(!off.record);
        let on = step_replays(off, 1);
        assert!(on.record);
        assert!(!step_replays(on, -1).record);
        let v = VideoSettings::default();
        assert_eq!(
            step_row(Row::RecordReplays, &v, 1, &DisplayCaps::default()),
            v
        );
        // Its label and note are in the block past the graphics rows; the value reads On
        // / Off.
        assert_eq!(Row::ALL[Row::ALL.len() - 4], Row::RecordReplays);
        assert_eq!(Row::RecordReplays.label(), own::OPTION_ROWS);
        assert_eq!(Row::RecordReplays.note(), own::OPTION_NOTES);
        assert_eq!(Row::PaperWhite.label(), own::GRAPHICS_ROWS + 19);
        let line = |id: u32| id.to_string();
        let (i, k) = (InterfaceOptions::default(), SaveOptions::default());
        assert_eq!(
            value_text(Row::RecordReplays, &v, (on, i, k), &line),
            own::ON.to_string()
        );
        assert_eq!(
            value_text(Row::RecordReplays, &v, (off, i, k), &line),
            own::OFF.to_string()
        );
    }

    #[test]
    fn the_interface_rows_step_the_scales_and_the_text_size() {
        let d = InterfaceOptions::default();
        // HUD scale by fives from 100 to 75 and 200, then stays.
        let up = step_interface(Row::HudScale, d, 1);
        assert_eq!(up.hud_scale, 105);
        assert_eq!(step_interface(Row::HudScale, d, -1).hud_scale, 95);
        let mut top = d;
        top.hud_scale = 200;
        assert_eq!(step_interface(Row::HudScale, top, 1).hud_scale, 200);
        let mut bottom = d;
        bottom.hud_scale = 75;
        assert_eq!(step_interface(Row::HudScale, bottom, -1).hud_scale, 75);
        // Menu scale: 100 is its top (a page never exceeds the window).
        assert_eq!(step_interface(Row::MenuScale, d, 1).menu_scale, 100);
        assert_eq!(step_interface(Row::MenuScale, d, -1).menu_scale, 95);
        // Text size: normal, large, then stays; small below normal.
        let large = step_interface(Row::LogTextSize, d, 1);
        assert_eq!(large.log_text, TextSize::Large);
        assert_eq!(
            step_interface(Row::LogTextSize, large, 1).log_text,
            TextSize::Large
        );
        assert_eq!(
            step_interface(Row::LogTextSize, d, -1).log_text,
            TextSize::Small
        );
        // Other rows leave it; the interface rows leave the video settings.
        assert_eq!(step_interface(Row::Bloom, up, 1), up);
        let v = VideoSettings::default();
        assert_eq!(step_row(Row::HudScale, &v, 1, &DisplayCaps::default()), v);
        // Labels and notes in the interface block; values read as the page shows them.
        assert_eq!(Row::HudScale.label(), own::INTERFACE_ROWS);
        assert_eq!(Row::LogTextSize.label(), own::INTERFACE_ROWS + 2);
        assert_eq!(Row::MenuScale.note(), own::INTERFACE_NOTES + 1);
        assert_eq!(Row::RecordReplays.label(), own::OPTION_ROWS);
        let line = |id: u32| id.to_string();
        let own_rows = (ReplayOptions::default(), large, SaveOptions::default());
        assert_eq!(value_text(Row::HudScale, &v, own_rows, &line), "100 %");
        assert_eq!(
            value_text(Row::LogTextSize, &v, own_rows, &line),
            own::TEXT_LARGE.to_string()
        );
    }

    #[test]
    fn the_save_rows_step_the_autosave_options() {
        // On by default, every 6 game hours, 3 kept.
        let d = SaveOptions::default();
        assert_eq!((d.autosave, d.hours, d.slots), (true, 6, 3));
        assert!(!step_saves(Row::Autosave, d, -1).autosave);
        assert!(step_saves(Row::Autosave, d, 1).autosave);
        // The hours through the offered list, staying at its ends.
        assert_eq!(step_saves(Row::AutosaveHours, d, 1).hours, 8);
        assert_eq!(step_saves(Row::AutosaveHours, d, -1).hours, 4);
        let top = SaveOptions { hours: 24, ..d };
        assert_eq!(step_saves(Row::AutosaveHours, top, 1).hours, 24);
        // A value from the file between the steps steps from where it lies.
        let odd = SaveOptions { hours: 5, ..d };
        assert_eq!(step_saves(Row::AutosaveHours, odd, 1).hours, 6);
        // The slots by one within 1..=10.
        assert_eq!(step_saves(Row::AutosaveSlots, d, 1).slots, 4);
        let one = SaveOptions { slots: 1, ..d };
        assert_eq!(step_saves(Row::AutosaveSlots, one, -1).slots, 1);
        // Other rows leave them; the save rows leave the video settings.
        assert_eq!(step_saves(Row::Bloom, d, 1), d);
        let v = VideoSettings::default();
        assert_eq!(step_row(Row::Autosave, &v, 1, &DisplayCaps::default()), v);
        // The last rows of the page, their lines in the save block.
        assert_eq!(Row::ALL.last(), Some(&Row::AutosaveSlots));
        assert_eq!(Row::Autosave.label(), own::SAVE_ROWS);
        assert_eq!(Row::AutosaveSlots.label(), own::SAVE_ROWS + 2);
        assert_eq!(Row::AutosaveHours.note(), own::SAVE_NOTES + 1);
        let line = |id: u32| id.to_string();
        let rows = (ReplayOptions::default(), InterfaceOptions::default(), d);
        assert_eq!(
            value_text(Row::Autosave, &v, rows, &line),
            own::ON.to_string()
        );
        assert_eq!(value_text(Row::AutosaveSlots, &v, rows, &line), "3");
    }
}
