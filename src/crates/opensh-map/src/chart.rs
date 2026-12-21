//! The navigation map's chart: the tinted paper, sea and land, the marks layer (naval
//! grid, patrol area, places), cached per camera, and the data set's degree labels.

use std::time::{Duration, Instant};

use glam::DVec2;
use opensh_campaign::grid::GridSquare;
use opensh_render::RgbaImage;

use super::MapState;
use super::draw::Canvas;
use super::font::{chart_text, chart_text_height};
use super::grid::{GridDetail, GridText, GridView, draw_degree_labels, draw_naval_grid};
use super::palette::{
    DEEP_TINT, HILL_RELIEF, HILL_TINT, LAND_TINT, PAPER_MEAN, PLACE, PLACE_ENEMY, SEA_TINT,
};
use super::symbols::{blit_tinted, sample_bilinear};
use super::view::MapCamera;

/// What the cached chart image depends on.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct BackgroundKey {
    pub(super) camera: MapCamera,
    pub(super) size: (u32, u32),
    pub(super) rect: [f64; 4],
    pub(super) goal: Option<String>,
    pub(super) labelled: Vec<String>,
    /// The data set's inks (zero lines, degree labels).
    pub(super) colours: crate::MapColours,
}

/// The cached chart image of the navigation map.
#[derive(Debug)]
pub(super) struct Background {
    pub(super) key: BackgroundKey,
    pub(super) image: RgbaImage,
    pub(super) complete: bool,
}

/// What the chart's marks layer depends on besides the camera's centre.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct MarksKey {
    pub(super) mpp: f64,
    pub(super) zoom: f64,
    pub(super) size: (u32, u32),
    pub(super) rect: [f64; 4],
    pub(super) goal: Option<String>,
    pub(super) labelled: Vec<String>,
    pub(super) colours: crate::MapColours,
}

/// The chart's marks for one camera (naval grid, prime meridian and equator, their labels,
/// the patrol area, the places) on a transparent layer laid over the tinted paper. While
/// the chart is dragged the layer moves with it and is redrawn at most every
/// [`MARKS_REFRESH`], and once the drag ends (*our design*: the redraw of the whole
/// chart per mouse move made dragging lag).
#[derive(Debug)]
pub(super) struct Marks {
    pub(super) key: MarksKey,
    pub(super) centre: DVec2,
    pub(super) layer: RgbaImage,
    pub(super) drawn: Instant,
}

/// How often the chart's marks are redrawn while the chart is being dragged.
pub(super) const MARKS_REFRESH: Duration = Duration::from_millis(250);

/// What the page's border round the drawn chart depends on ([`MapState::draw_border`]).
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct BorderKey {
    /// The drawn chart's pixel span (x0, y0, x1, y1): the border is everything outside.
    pub(super) inner: (usize, usize, usize, usize),
    pub(super) size: (u32, u32),
    /// The page's rectangle (paper on it, the plain colour beyond).
    pub(super) page: [f64; 4],
    /// The scaled paper's rectangle and size, if there is paper.
    pub(super) paper: Option<([f64; 4], (u32, u32))>,
}

/// The page's border pixels for one [`BorderKey`]: a full-screen RGBA image whose pixels
/// outside the drawn chart are the border's (inside unused), copied over each redraw row
/// span by row span instead of worked out pixel by pixel.
#[derive(Debug)]
pub(super) struct Border {
    pub(super) key: BorderKey,
    pub(super) pixels: Vec<u8>,
}

/// The paper art scaled to the chart rectangle.
#[derive(Debug)]
pub(super) struct ScaledPaper {
    pub(super) rect: [f64; 4],
    pub(super) size: (u32, u32),
    /// RGB per screen pixel.
    pub(super) rgb: Vec<u8>,
}

impl MapState {
    /// The large squares whose two-digit squares carry their numbers: the one the boat lies
    /// in (observed: its neighbours' nets show without numbers) and the patrol area's.
    pub(super) fn labelled_squares(&self) -> Vec<String> {
        let mut out = Vec::new();
        if let Some(own) = self.own
            && let Some(name) = GridSquare::name_at(self.frame.geo(own.pos), 0)
        {
            out.push(name);
        }
        if let Some(g) = &self.goal
            && let Some(name) = g.name.get(..2)
            && !out.iter().any(|n| n == name)
        {
            out.push(name.to_string());
        }
        out
    }

    /// The chart (paper, sea, land, graticule, naval grid, patrol area, places), from the
    /// cache when nothing it shows changed.
    /// Draws it into `out`; returns whether the chart is complete.
    pub(super) fn nav_background(
        &mut self,
        out: &mut Canvas,
        width: u32,
        height: u32,
        budget: Option<Duration>,
    ) -> bool {
        let rect = self.chart_rect_now();
        let key = BackgroundKey {
            camera: self.nav,
            size: (width, height),
            rect,
            goal: self.goal.as_ref().map(|g| g.name.clone()),
            labelled: self.labelled_squares(),
            colours: self.tool_style.colours,
        };
        if let Some(bg) = &self.background
            && bg.complete
            && bg.key == key
        {
            out.copy_from(&bg.image);
            return true;
        }
        let (w, h) = (width as usize, height as usize);
        let zoom = self.nav_zoom();
        let source = self.settings.terrain.source(zoom);
        let (cover, complete) = self
            .chart
            .coverage(&self.nav, &self.frame, (w, h), source, budget);
        self.scale_paper(rect, (width, height));
        let paper = self.paper.as_ref().map(|p| p.rgb.as_slice());
        let pixels = tint_chart(paper, &cover, false);
        let mut c = Canvas::from_image(RgbaImage {
            width,
            height,
            pixels,
        });
        let marks_key = MarksKey {
            mpp: self.nav.mpp,
            zoom,
            size: (width, height),
            rect,
            goal: key.goal.clone(),
            labelled: key.labelled.clone(),
            colours: key.colours,
        };
        // The layer drawn for another centre lies `shift` screen pixels off; it is used
        // moved while the chart is dragged and the shift is whole pixels.
        let dragging = self.press.is_some() && self.drag_waypoint.is_none();
        let shift = self
            .marks
            .as_ref()
            .filter(|m| m.key == marks_key)
            .and_then(|m| {
                let d = (m.centre - self.nav.centre) / self.nav.mpp;
                let d = DVec2::new(d.x, -d.y);
                let r = d.round();
                let whole = (d - r).abs().max_element() < 0.01;
                let fresh = r == DVec2::ZERO || (dragging && m.drawn.elapsed() < MARKS_REFRESH);
                (whole && fresh).then_some(r)
            });
        let shift = match shift {
            Some(d) => d,
            None => {
                let cfg = (self.settings.nav.krieg_zoom, self.settings.nav.city_zoom);
                let layer =
                    self.draw_marks(self.nav, (width, height), zoom, cfg, &marks_key.labelled);
                self.marks = Some(Marks {
                    key: marks_key,
                    centre: self.nav.centre,
                    layer,
                    drawn: Instant::now(),
                });
                DVec2::ZERO
            }
        };
        if let Some(m) = &self.marks {
            c.composite_at(&m.layer, shift.x as i32, shift.y as i32);
        }
        // The degree labels keep to the chart's edges, so they are drawn for the present
        // camera rather than moved with the marks layer.
        self.draw_degree_labels(&mut c, (width, height), zoom);
        // A moved layer stands in until it is redrawn: draw again soon.
        let complete = complete && shift == DVec2::ZERO;
        if complete {
            self.background = Some(Background {
                key,
                image: c.image().clone(),
                complete,
            });
        }
        *out = c;
        complete
    }

    /// The chart's marks for the present camera on a transparent layer: the naval grid
    /// (no graticule: the observed chart shows the naval grid only, and the prime meridian
    /// and equator), the patrol area and, far enough in, the places.
    /// `cam` is the map's camera, `zoom` its metres per layout pixel and `(krieg_zoom,
    /// city_zoom)` the map's `Maps.cfg` label thresholds.
    pub(super) fn draw_marks(
        &mut self,
        cam: MapCamera,
        (width, height): (u32, u32),
        zoom: f64,
        (krieg_zoom, city_zoom): (f64, f64),
        labelled: &[String],
    ) -> RgbaImage {
        let mut c = Canvas::new(width, height, [0, 0, 0, 0]);
        let mut scratch = std::mem::take(&mut self.grid_scratch);
        let size = DVec2::new(f64::from(width), f64::from(height));
        let detail = GridDetail::at(zoom, krieg_zoom);
        let colours = self.tool_style.colours;
        let view = GridView {
            cam: &cam,
            frame: &self.frame,
            size,
            detail,
            layout_scale: self.layout_scale(),
            colours: &colours,
        };
        let text = GridText {
            font: self.art.font.as_ref(),
            scale: self.text_scale(),
            labelled,
        };
        draw_naval_grid(&mut c, &view, &text, &mut scratch);
        self.grid_scratch = scratch;
        if zoom < city_zoom * 0.99 {
            self.draw_places(&mut c, size, &cam);
        }
        c.into_image()
    }

    /// The data set's degree labels along the drawn chart's top and left edges, if it has
    /// them ([`crate::MapColours::degree_labels`], [`super::grid::degree_labels`]).
    pub(super) fn draw_degree_labels(
        &self,
        c: &mut Canvas,
        (width, height): (u32, u32),
        zoom: f64,
    ) {
        let colours = self.tool_style.colours;
        let Some(colour) = colours.degree_labels else {
            return;
        };
        let view = GridView {
            cam: &self.nav,
            frame: &self.frame,
            size: DVec2::new(f64::from(width), f64::from(height)),
            detail: GridDetail::at(zoom, self.settings.nav.krieg_zoom),
            layout_scale: self.layout_scale(),
            colours: &colours,
        };
        let text = GridText {
            font: self.art.font.as_ref(),
            scale: self.text_scale(),
            labelled: &[],
        };
        let inset = f64::from(colours.degree_inset);
        draw_degree_labels(c, &view, &text, self.chart_inner_now(), (colour, inset));
    }

    /// Scales the paper art to the chart rectangle (cached per rectangle and screen).
    #[expect(
        clippy::float_cmp,
        reason = "the cache key: the same rectangle, not a near one"
    )]
    pub(super) fn scale_paper(&mut self, rect: [f64; 4], size: (u32, u32)) {
        if self
            .paper
            .as_ref()
            .is_some_and(|p| p.rect == rect && p.size == size)
        {
            return;
        }
        let Some(art) = self.art.paper.as_ref() else {
            self.paper = None;
            return;
        };
        let (w, h) = (size.0 as usize, size.1 as usize);
        let mut rgb = vec![0u8; w * h * 3];
        // Rows from `y0` into `out`; bands on up to 8 threads (the first open of the
        // chart at a desktop size took 70 ms on one).
        let band = |y0: usize, out: &mut [u8]| {
            for (dy, row) in out.chunks_exact_mut((w * 3).max(1)).enumerate() {
                let v = (((y0 + dy) as f64 + 0.5 - rect[1]) / rect[3]).clamp(0.0, 1.0);
                for (x, px) in row.chunks_exact_mut(3).enumerate() {
                    let u = ((x as f64 + 0.5 - rect[0]) / rect[2]).clamp(0.0, 1.0);
                    px.copy_from_slice(&sample_bilinear(art, u, v)[..3]);
                }
            }
        };
        let threads = std::thread::available_parallelism()
            .map_or(1, |n| n.get())
            .min(8);
        if threads < 2 || w * h < 256 * 1024 {
            band(0, &mut rgb);
        } else {
            let rows = h.div_ceil(threads);
            let bands = rgb.chunks_mut(rows * w * 3);
            opensh_core::parallel::for_each(threads, bands, |n, out| band(n * rows, out));
        }
        self.paper = Some(ScaledPaper { rect, size, rgb });
    }

    /// Harbours shown on the map (`Locations.cfg` `ShowOnMap`): the city dot and the name
    /// in blue, as observed.
    pub(super) fn draw_places(&self, c: &mut Canvas, size: DVec2, cam: &MapCamera) {
        let ts = self.text_scale();
        let font = self.art.font.as_ref();
        let th = chart_text_height(font, ts);
        for place in &self.places {
            let s = cam.to_screen(self.frame.plane(place.pos), size);
            if s.x < -200.0 || s.y < -20.0 || s.x > size.x + 20.0 || s.y > size.y + 20.0 {
                continue;
            }
            let dot = 3.0 * ts;
            match &self.art.city {
                Some(img) => blit_tinted(c, img, s, ts, [20, 20, 40, 255]),
                None => c.disc(s, dot, [20, 20, 40, 255]),
            }
            chart_text(
                c,
                font,
                s + DVec2::new(dot + 1.0, -th * 0.5),
                &place.name,
                if place.enemy { PLACE_ENEMY } else { PLACE },
                ts,
            );
        }
    }
}

/// The chart's sea and land over the paper (`None`: its mean colour), one RGBA pixel per
/// coverage pixel. Row bands run on several threads at full-screen sizes.
/// `deep_sea`: the sea has the deep sea's tint at every depth (the attack map, observed
/// plain deep-tinted paper; only the land shows).
pub(super) fn tint_chart(
    paper: Option<&[u8]>,
    cover: &crate::terrain::Coverage,
    deep_sea: bool,
) -> Vec<u8> {
    let (w, h) = (cover.width, cover.height);
    let mut pixels = vec![0u8; w * h * 4];
    // The tints of each relief byte, worked out once instead of per pixel.
    let tints: Vec<([f64; 3], [f64; 3])> = (0..=255u8)
        .map(|v| {
            let (sea, land) = relief_tints(v);
            (if deep_sea { DEEP_TINT } else { sea }, land)
        })
        .collect();
    let band = |first: usize, out: &mut [u8]| {
        for (j, px) in out.chunks_exact_mut(4).enumerate() {
            let i = first + j;
            let base = match paper {
                Some(rgb) => [rgb[i * 3], rgb[i * 3 + 1], rgb[i * 3 + 2]],
                None => [PAPER_MEAN[0], PAPER_MEAN[1], PAPER_MEAN[2]],
            };
            let t = f64::from(cover.land[i]) / 255.0;
            let (sea, land) = tints[usize::from(cover.relief[i])];
            for k in 0..3 {
                let tint = sea[k] * (1.0 - t) + land[k] * t;
                // No coast line is drawn (observed: the land's edge is the colour change).
                px[k] = (f64::from(base[k]) * tint).min(255.0).round() as u8;
            }
            px[3] = 255;
        }
    };
    let threads = std::thread::available_parallelism()
        .map_or(1, |n| n.get())
        .min(8);
    if threads < 2 || w * h < 256 * 1024 {
        band(0, &mut pixels);
        return pixels;
    }
    let rows = h.div_ceil(threads);
    let bands = pixels.chunks_mut(rows * w * 4);
    opensh_core::parallel::for_each(threads, bands, |n, out| band(n * rows * w, out));
    pixels
}

/// The sea and land tints over the paper at relief byte `v` (`map_terrain`): the sea
/// darkens with depth, the land browns with height (observed on the original's chart;
/// the curves are ours).
pub(super) fn relief_tints(v: u8) -> ([f64; 3], [f64; 3]) {
    let sea_level = f64::from(crate::terrain::SEA_LEVEL_RELIEF);
    let v = f64::from(v);
    let deep = ((sea_level - v) / sea_level).clamp(0.0, 1.0).powf(1.5);
    let high = ((v - sea_level) / HILL_RELIEF).clamp(0.0, 1.0);
    let mut sea = [0.0; 3];
    let mut land = [0.0; 3];
    for k in 0..3 {
        sea[k] = SEA_TINT[k] + (DEEP_TINT[k] - SEA_TINT[k]) * deep;
        land[k] = LAND_TINT[k] + (HILL_TINT[k] - LAND_TINT[k]) * high;
    }
    (sea, land)
}
