//! The graphics page (OpenSH's own; graphics settings do not follow the original's options,
//! and the assets always load at full quality, so there is no texture option): display
//! (window mode, resolution, vertical sync, frame cap, render scale, gamma) and quality
//! (anti-aliasing, anisotropic filtering, shadows, reflections, bloom, field of view,
//! sharpening, the interface's filter, crisp text, surface detail, upscaling, motion blur,
//! HDR output and its paper white). Built on the
//! options page like the controls page ([`super::controls`]): a copy of the saved careers
//! list holds one row per setting ("label:  value"), copies of the page's buttons step the
//! selected row's value (Previous, Next), restore the defaults and apply. The labels are
//! English (the data has no strings for them). Apply emits `SettingsChanged`; the game
//! applies everything at once, the MSAA count included.

use opensh_formats::menu::ItemId;

use super::controls::{
    ListPage, OPEN_BUTTON_WIDTH, VISIBLE_ROWS, add_button_under_video, add_list_page,
};
use super::frontend::{strings, text_of};
use super::{Action, Nav, Screen, ScreenCtx};
use crate::settings::{
    AntiAliasing, FOV_MAX, FOV_MIN, FullScreenMode, GAMMA_RANGE, GraphicsOptions,
    PAPER_WHITE_RANGE, RENDER_SCALE_RANGE, Reflections, SHARPEN_MAX, ShadowQuality, UPSCALING,
    UiFilter, Upscaling, VideoSettings,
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
}

impl Row {
    /// The rows, top to bottom.
    pub const ALL: [Row; 20] = [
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
        Row::Bloom,
        Row::FieldOfView,
        Row::Sharpen,
        Row::UiFilter,
        Row::CrispText,
        Row::SurfaceDetail,
        Row::MotionBlur,
        Row::Hdr,
        Row::PaperWhite,
    ];

    fn label(self) -> &'static str {
        match self {
            Row::WindowMode => "Window mode",
            Row::Resolution => "Resolution",
            Row::VSync => "Vertical sync",
            Row::FrameCap => "Frame rate limit",
            Row::RenderScale => "Render scale",
            Row::Gamma => "Brightness (gamma)",
            Row::AntiAliasing => "Anti-aliasing",
            Row::Anisotropy => "Texture filtering",
            Row::Shadows => "Shadows",
            Row::Reflections => "Sea reflections",
            Row::Bloom => "Bloom",
            Row::FieldOfView => "Field of view",
            Row::Sharpen => "Sharpening",
            Row::UiFilter => "Interface scaling",
            Row::CrispText => "Crisp text",
            Row::SurfaceDetail => "Surface detail",
            Row::Upscaling => "Upscaling",
            Row::MotionBlur => "Motion blur",
            Row::Hdr => "HDR output",
            Row::PaperWhite => "HDR paper white",
        }
    }

    /// A note on the status line when the row is selected.
    fn note(self) -> &'static str {
        match self {
            Row::Resolution => "Window size; in exclusive full screen the display mode",
            Row::RenderScale => "Size of the 3D image; the interface stays sharp",
            Row::AntiAliasing => "TAA: smoothest, slight softness; MSAA: geometry edges only",
            Row::FrameCap => "Frames per second at most; Off: no limit",
            Row::Upscaling => "Draws fewer pixels and rebuilds the picture over time",
            Row::MotionBlur => "Blur along the motion of the camera and of objects",
            Row::Hdr => "Brighter highlights on an HDR display (when it offers HDR)",
            Row::PaperWhite => "Brightness of white and the interface in HDR (nits)",
            Row::Anisotropy => "Sharper textures at grazing angles",
            Row::FieldOfView => "Outside cameras (vertical); optics and rooms keep theirs",
            Row::Sharpen => "Sharper 3D image (the interface is not sharpened)",
            Row::UiFilter => "Smooth: as painted; Edges: cleaner lines; Pixels: blocky",
            Row::CrispText => "Sharp letter edges on large screens",
            Row::SurfaceDetail => "Relief from the textures close up (rivets, plates)",
            Row::Reflections => "Ships and the coast mirrored in the sea; Low: half size",
            _ => "Previous / Next change the value",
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

/// The text of a row's value.
fn value_text(row: Row, v: &VideoSettings) -> String {
    let g = &v.graphics;
    let on = |b: bool| if b { "On" } else { "Off" }.to_string();
    match row {
        Row::WindowMode => match window_mode(v) {
            WindowMode::Windowed => "Windowed",
            WindowMode::Borderless => "Borderless full screen",
            WindowMode::Exclusive => "Exclusive full screen",
        }
        .into(),
        Row::Resolution => match v.resolution {
            Some((w, h)) => format!("{w} x {h}"),
            None => "Window size".into(),
        },
        Row::VSync => ["Off", "On", "Adaptive"][vsync(v) as usize].into(),
        Row::FrameCap => match g.frame_cap {
            0 => "Off".into(),
            n if frame_caps().contains(&n) => format!("{n} fps"),
            n => format!("{n} fps (custom)"),
        },
        Row::RenderScale => format!("{} %", g.render_scale),
        Row::Gamma => format!("{:.2}", g.gamma),
        Row::AntiAliasing => match g.anti_aliasing {
            AntiAliasing::Off => "Off".into(),
            AntiAliasing::Fxaa => "FXAA".into(),
            AntiAliasing::Taa => "TAA".into(),
            a => format!("MSAA {}x", a.samples()),
        },
        Row::Anisotropy => match g.anisotropy {
            1 => "Trilinear (off)".into(),
            n => format!("Anisotropic {n}x"),
        },
        Row::Shadows => g.shadows.key().into(),
        Row::Reflections => crate::settings::reflections_key(g.reflections).into(),
        Row::Bloom => on(g.bloom),
        Row::FieldOfView => format!("{} degrees", g.fov),
        Row::Sharpen => match g.sharpen {
            0 => "Off".into(),
            n => format!("{n} %"),
        },
        Row::UiFilter => match g.ui_filter {
            UiFilter::Smooth => "Smooth",
            UiFilter::Edges => "Edges",
            UiFilter::Pixels => "Pixels",
        }
        .into(),
        Row::CrispText => on(g.crisp_text),
        Row::SurfaceDetail => on(g.surface_detail),
        Row::Upscaling => match g.upscaling {
            Upscaling::Off => "Off".into(),
            u => format!(
                "{} ({} %)",
                crate::settings::upscaling_key(u),
                (100.0 / u.ratio()).round()
            ),
        },
        Row::MotionBlur => on(g.motion_blur),
        Row::Hdr => on(g.hdr),
        Row::PaperWhite => format!("{} nits", g.paper_white),
    }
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
    }
    v.graphics = v.graphics.clone().sanitized();
    v
}

/// The graphics page.
#[derive(Debug, Default)]
pub struct Graphics {
    edit: VideoSettings,
    selected: Option<usize>,
}

impl Graphics {
    fn refresh(&self, cx: &mut ScreenCtx<'_>) {
        let rows = Row::ALL
            .iter()
            .map(|&r| format!("{}:  {}", r.label(), value_text(r, &self.edit)))
            .collect();
        let list = ItemId(ids::LIST);
        cx.state.set_rows(list, rows);
        cx.state.select_row(list, self.selected, VISIBLE_ROWS);
    }

    fn status(cx: &mut ScreenCtx<'_>, text: &str) {
        cx.state.set_text(ItemId(ids::STATUS), text);
    }

    fn step(&mut self, cx: &mut ScreenCtx<'_>, dir: i32) {
        let Some(row) = self.selected.and_then(|i| Row::ALL.get(i)) else {
            Self::status(cx, "Select a setting first");
            return;
        };
        self.edit = step_row(*row, &self.edit, dir, &cx.data.display);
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
        super::controls::enter_list_page(cx, &ids::PAGE, "GRAPHICS");
        for (id, label) in [
            (ids::PREV, "< Previous"),
            (ids::NEXT, "Next >"),
            (ids::DEFAULTS, "Defaults"),
        ] {
            cx.state.set_text(ItemId(id), label);
        }
        self.edit = cx.data.settings.video.clone();
        self.refresh(cx);
        Self::status(cx, "Select a setting, then Previous / Next");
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
                self.refresh(cx);
                Self::status(cx, "OpenSH's defaults (Apply to keep them)");
            }
            UiEvent::Clicked(id)
                if id.0 == ids::APPLY || text_of(cx, id) == Some(strings::APPLY) =>
            {
                cx.data.settings.video = self.edit.clone();
                cx.emit(Action::SettingsChanged(cx.data.settings.clone()));
                Self::status(
                    cx,
                    if self.edit.graphics.hdr && !cx.data.display.hdr {
                        "Applied; this display offers no HDR output"
                    } else {
                        "Applied"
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
}
