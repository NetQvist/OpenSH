//! CPU-side layouts of GPU buffers (`#[repr(C)]` + `bytemuck`), matching the WGSL structs
//! in `shaders/`.

use bytemuck::{Pod, Zeroable};
use glam::{Mat3, Mat4, Vec4};

use crate::camera::Camera;
use crate::exposure::{ExposureSettings, KEY};
use crate::scene::{Background, Lighting, MeshData};
use crate::shadow::{Cascade, MAX_CASCADES};
use crate::sinking::{FireLight, LightUniforms, MAX_WET_BOXES, WetBox};
use crate::weather::WeatherUniforms;

/// Interleaved vertex (40 bytes): position, normal, uv0, uv1.
#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
pub(crate) struct Vertex {
    pub position: [f32; 3],
    pub normal: [f32; 3],
    pub uv0: [f32; 2],
    pub uv1: [f32; 2],
}

impl Vertex {
    pub const ATTRIBUTES: [wgpu::VertexAttribute; 4] =
        wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x3, 2 => Float32x2, 3 => Float32x2];

    pub fn layout() -> wgpu::VertexBufferLayout<'static> {
        wgpu::VertexBufferLayout {
            array_stride: std::mem::size_of::<Vertex>() as u64,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &Self::ATTRIBUTES,
        }
    }
}

/// Interleaves a validated mesh (uv1 falls back to uv0).
pub(crate) fn interleave(mesh: &MeshData) -> Vec<Vertex> {
    let uv1 = mesh.uv1.as_ref().unwrap_or(&mesh.uv0);
    (0..mesh.positions.len())
        .map(|i| Vertex {
            position: mesh.positions[i].to_array(),
            normal: mesh.normals[i].to_array(),
            uv0: mesh.uv0[i].to_array(),
            uv1: uv1[i].to_array(),
        })
        .collect()
}

/// Per-instance data (112 bytes): model matrix and normal matrix (columns padded to vec4).
#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
pub(crate) struct InstanceRaw {
    pub model: [[f32; 4]; 4],
    pub normal: [[f32; 4]; 3],
}

impl InstanceRaw {
    pub const ATTRIBUTES: [wgpu::VertexAttribute; 7] = wgpu::vertex_attr_array![
        4 => Float32x4, 5 => Float32x4, 6 => Float32x4, 7 => Float32x4,
        8 => Float32x4, 9 => Float32x4, 10 => Float32x4
    ];

    pub fn layout() -> wgpu::VertexBufferLayout<'static> {
        wgpu::VertexBufferLayout {
            array_stride: std::mem::size_of::<InstanceRaw>() as u64,
            step_mode: wgpu::VertexStepMode::Instance,
            attributes: &Self::ATTRIBUTES,
        }
    }

    pub fn new(model: Mat4) -> Self {
        let m3 = Mat3::from_mat4(model);
        let normal = if m3.determinant().abs() > 1e-12 {
            m3.inverse().transpose()
        } else {
            m3
        };
        Self {
            model: model.to_cols_array_2d(),
            normal: [
                normal.x_axis.extend(0.0).to_array(),
                normal.y_axis.extend(0.0).to_array(),
                normal.z_axis.extend(0.0).to_array(),
            ],
        }
    }
}

/// `Frame` uniform shared by every scene pass (`frame.wgsl`).
#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
pub(crate) struct FrameUniforms {
    pub view_proj: [[f32; 4]; 4],
    pub camera_pos: [f32; 4],
    pub sun_dir: [f32; 4],
    pub sun_color: [f32; 4],
    pub sky_color: [f32; 4],
    pub ground_color: [f32; 4],
    /// xyz: unit camera forward (view depth = dot(p − camera, forward)); w: the material
    /// textures' LOD bias (negative when upscaling, `temporal.md`).
    pub camera_forward: [f32; 4],
    /// World → shadow clip per cascade.
    pub shadow_matrices: [[[f32; 4]; 4]; MAX_CASCADES],
    /// View depth where each cascade ends.
    pub cascade_far: [f32; 4],
    /// World size of a shadow texel per cascade.
    pub cascade_texel: [f32; 4],
    /// x: cascade count (0 = no shadows), y: 1 / resolution, z: view depth where the fade
    /// out of the last cascade starts; w: surface detail strength (not shadows: a free
    /// slot; `GraphicsSettings::surface_detail`, set per frame by the renderer).
    pub shadow_params: [f32; 4],
    /// Clip → world direction (camera rotation only), for sky rays.
    pub sky_inv_view_proj: [[f32; 4]; 4],
    /// xyz: sun illuminance at the top of the atmosphere; w: 1 = draw the sky.
    pub sun_illuminance: [f32; 4],
    /// xyz: ground albedo below the horizon; w: viewer altitude in metres.
    pub ground_albedo: [f32; 4],
    /// x: cosine of the sun disc's angular radius, y: its solid angle (sr), z: 1 = the
    /// ocean covers everything below the horizon.
    pub sun_disc: [f32; 4],
    /// Under water (`frame.wgsl`, "Water"): x: local `y` of the wavy surface above the
    /// camera, y: 1 = a sea is drawn (water volume below it), z: mean sea level, w: camera
    /// near-plane distance.
    pub water: [f32; 4],
    /// Local surface gradient (x,z), lens radius and mesh alignment weight.
    pub water_lens: [f32; 4],
    /// Weather and night sky (`weather.wgsl`); all off unless set.
    pub weather: WeatherUniforms,
    /// The point lights (fires, flashes, a room's lamps) and the grids selecting them
    /// (`sinking::LightUniforms`).
    pub point_lights: LightUniforms,
    /// x: wet hull box count, y: boat film count (five rows each, after the boxes).
    pub wet_params: [f32; 4],
    /// Per box: three rows of world → model, (min, wetness), (max, 0).
    pub wet: [[f32; 4]; 5 * MAX_WET_BOXES],
    /// The two boat films' actual waterlines, by station.
    pub waterlines: crate::hullwater::Waterlines,
    /// Interior frames (`interior`): (glow tint rgb, 1 = interior), (fog rgb, fog max),
    /// (fog near, fog far, unshaped ambient share, 0).
    pub interior: [[f32; 4]; 3],
    /// The water volume's optics (`frame.wgsl`, "Water"; [`crate::UnderwaterLook`]):
    /// extinction `c`, scattering `b`, daylight falloff `K_d`, per metre (rgb); `[0].w`:
    /// the pre-exposure of what an eye under water sees
    /// ([`crate::ocean::UnderwaterLook::eye_gain`]; 1 above the water); `[1].w`, `[2].w`:
    /// the fade's start and end (metres, `UnderwaterLook::fade`).
    pub water_optics: [[f32; 4]; 3],
    /// World anchoring of the procedural patterns on the sea (`frame.wgsl`, `anchor`):
    /// x unused (0), y the render origin's height over the sea (heights are measured from the
    /// sea, whatever the view's origin), the render origin's world `(x, z)` modulo [`RIPPLE_PERIOD_M`] (zw),
    /// so the rain rings stay in the world when the origin moves with the focused unit or
    /// the free camera.
    pub anchor: [f32; 4],
    /// The sky from the data (`data_sky`; all zero: the atmosphere model's sky).
    pub data_sky: crate::data_sky::DataSkyUniforms,
    /// Hull damage marks (`hull_marks`; all zero: none).
    pub marks: crate::hull_marks::HullMarkUniforms,
    /// The volumetric clouds' shared maps (`frame.wgsl` `CloudVolume`,
    /// `pass::clouds::CloudsPass::prepare`): the Beer shadow map's (centre x, z, 1 / extent,
    /// 1 = drawn), and (the direction to its light, 1 = the panorama is drawn). All zero:
    /// the flat clouds' shadows and reflection.
    pub cloud_volume: [[f32; 4]; 2],
}

/// Period (m) of the rain rings on the sea (`weather.wgsl`, `wx_rain_ripples`): 1850 cells
/// of 0.55 m and 2750 of 0.37 m.
pub const RIPPLE_PERIOD_M: f64 = 1_017.5;

/// The frame's [`FrameUniforms::anchor`] for a render origin at world `(x, z)`.
pub(crate) fn pattern_anchor(origin: glam::DVec2) -> [f32; 4] {
    let r = origin.rem_euclid(glam::DVec2::splat(RIPPLE_PERIOD_M));
    [0.0, 0.0, r.x as f32, r.y as f32]
}

fn water_optics(look: &crate::UnderwaterLook) -> [[f32; 4]; 3] {
    let l = look.sanitized();
    [
        l.extinction.extend(1.0).to_array(),
        (l.extinction * l.albedo).extend(l.fade.x).to_array(),
        l.light_falloff.extend(l.fade.y).to_array(),
    ]
}

impl FrameUniforms {
    pub fn new(
        camera: &Camera,
        aspect: f32,
        l: &Lighting,
        cascades: &[Cascade],
        shadow_resolution: u32,
    ) -> Self {
        let sun = l.direction_to_sun.try_normalize().unwrap_or(glam::Vec3::Y);
        let mut shadow_matrices = [Mat4::IDENTITY.to_cols_array_2d(); MAX_CASCADES];
        let mut cascade_far = [0.0; 4];
        let mut cascade_texel = [0.0; 4];
        for (i, c) in cascades.iter().take(MAX_CASCADES).enumerate() {
            shadow_matrices[i] = c.view_proj.to_cols_array_2d();
            cascade_far[i] = c.far;
            cascade_texel[i] = c.texel;
        }
        let fade_start = cascades.last().map_or(0.0, |c| c.far * 0.85);
        let rotation_only = camera.projection(aspect) * Mat4::from_quat(camera.rotation.inverse());
        let (sun_illuminance, ground_albedo, sun_radius) = match l.background {
            // Once the sun has set the model's scattered light fades out
            // (`sky::twilight_scatter`); the sun's disc is below the horizon by then.
            Background::Sky(sky) => (
                (sky.sun_illuminance * crate::sky::twilight_scatter(sun.y)).extend(1.0),
                sky.ground_albedo,
                sky.sun_angular_radius.clamp(1e-4, 0.2),
            ),
            Background::Color(_) => (Vec4::ZERO, glam::Vec3::ZERO, 0.01),
        };
        let cos_radius = sun_radius.cos();
        Self {
            view_proj: camera.view_projection(aspect).to_cols_array_2d(),
            camera_pos: camera.position.extend(1.0).to_array(),
            sun_dir: sun.extend(0.0).to_array(),
            sun_color: l.sun_color.extend(l.object_sun.max(0.0)).to_array(),
            sky_color: l.sky_color.extend(l.ambient_fill.max(0.0)).to_array(),
            ground_color: l.ground_color.extend(0.0).to_array(),
            camera_forward: camera.forward().extend(0.0).to_array(),
            shadow_matrices,
            cascade_far,
            cascade_texel,
            shadow_params: [
                cascades.len() as f32,
                1.0 / shadow_resolution.max(1) as f32,
                fade_start,
                0.0,
            ],
            sky_inv_view_proj: rotation_only.inverse().to_cols_array_2d(),
            sun_illuminance: sun_illuminance.to_array(),
            ground_albedo: ground_albedo.extend(camera.position.y).to_array(),
            sun_disc: [
                cos_radius,
                std::f32::consts::TAU * (1.0 - cos_radius),
                0.0,
                0.0,
            ],
            water: [0.0, 0.0, 0.0, camera.near],
            water_lens: [0.0; 4],
            weather: WeatherUniforms::off(),
            point_lights: LightUniforms::none(),
            wet_params: [0.0; 4],
            wet: [[0.0; 4]; 5 * MAX_WET_BOXES],
            waterlines: bytemuck::Zeroable::zeroed(),
            interior: [[1.0, 1.0, 1.0, 0.0], [0.0; 4], [0.0; 4]],
            water_optics: water_optics(&crate::UnderwaterLook::default()),
            anchor: [0.0; 4],
            data_sky: bytemuck::Zeroable::zeroed(),
            marks: bytemuck::Zeroable::zeroed(),
            cloud_volume: [[0.0; 4]; 2],
        }
    }

    /// Luminance of the daylight just under the sea surface as the water's glow counts it
    /// looking level (`frame.wgsl` `water_inscatter`: the sun at its level phase and under
    /// the cloud deck, the sky, the night's glow and the moon; no floor). For the
    /// pre-exposure of an under-water frame ([`crate::UnderwaterLook::store_gain`]): an
    /// estimate is enough, the same factor is taken out again.
    pub fn water_downwelling(&self) -> f32 {
        use opensh_core::color::luminance;
        let rgb = |v: [f32; 4]| glam::Vec3::new(v[0], v[1], v[2]);
        let w = &self.weather;
        let sun = luminance(rgb(self.sun_color)) * self.sun_dir[1].max(0.0) * w.cloud_map2[2];
        let sky = luminance(rgb(self.sky_color) + rgb(w.night_sky) + rgb(w.moon_sky));
        let moon = if w.moon_dir[3] > 1e-6 {
            luminance(rgb(w.moon_light)) * w.moon_dir[1].max(0.0)
        } else {
            0.0
        };
        0.6 * sun + std::f32::consts::PI * 0.93 * sky + moon
    }

    /// Writes the water volume's optics and the pre-exposure `eye_gain` of an eye under
    /// water (1 above it).
    pub fn set_water_optics(&mut self, look: &crate::UnderwaterLook, eye_gain: f32) {
        self.water_optics = water_optics(look);
        self.water_optics[0][3] = eye_gain;
    }

    /// Switches the frame to an interior: glow tint, room fog and the unshaped ambient
    /// share (`interior`).
    pub fn set_interior(
        &mut self,
        glow: glam::Vec3,
        fog: Option<&crate::interior::InteriorFog>,
        fill: f32,
    ) {
        self.interior[0] = glow.extend(1.0).to_array();
        if let Some(f) = fog {
            self.interior[1] = f.color.extend(f.max.clamp(0.0, 1.0)).to_array();
            self.interior[2] = [f.near, f.far.max(f.near + 1e-3), 0.0, 0.0];
        }
        self.interior[2][2] = fill.max(0.0);
    }

    /// Writes the point lights outdoors (fires, flashes: `sinking::derive`), each reaching
    /// as far as it shows in this frame's light ([`Self::light_level`]; set the sun, sky and
    /// weather first), and the wet hull boxes.
    pub fn set_ships(&mut self, lights: &[FireLight], wet: &[WetBox]) {
        self.point_lights = LightUniforms::reaching(lights, self.light_level());
        let n = wet.len().min(MAX_WET_BOXES);
        self.wet_params[0] = n as f32;
        for (i, b) in wet.iter().take(n).enumerate() {
            for r in 0..3 {
                self.wet[5 * i + r] = b.world_to_model.row(r).to_array();
            }
            self.wet[5 * i + 3] = b.min.extend(b.wet).to_array();
            self.wet[5 * i + 4] = b.max.extend(0.0).to_array();
        }
    }

    /// Writes a room's lamps: each reaches every point (no grid; rooms are small).
    pub fn set_lamps(&mut self, lamps: &[FireLight]) {
        self.point_lights = LightUniforms::everywhere(lamps);
    }

    /// The frame's light on a level surface outdoors (irradiance): the sun through the
    /// clouds' mean transmittance and the sky's ambient. The moon and the night sky are
    /// left out (the lights' reach then errs long; `sinking::LIGHT_FLOOR` bounds it).
    pub fn light_level(&self) -> f32 {
        let rgb = |c: [f32; 4]| opensh_core::color::luminance_rgb([c[0], c[1], c[2]]);
        let sun = rgb(self.sun_color) * self.sun_dir[1].max(0.0) * self.weather.cloud_map2[2];
        sun.max(0.0) + std::f32::consts::PI * rgb(self.sky_color).max(0.0)
    }
}

/// `Cascade` uniform in `shadow.wgsl`, one per cascade at a 256-byte stride (dynamic offset).
#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
pub(crate) struct CascadeUniforms {
    pub view_proj: [[f32; 4]; 4],
    pub _pad: [[f32; 4]; 12],
}

/// Byte stride of [`CascadeUniforms`] slots (the portable minimum uniform offset alignment).
pub(crate) const CASCADE_STRIDE: u64 = 256;

/// `Material` uniform in `forward.wgsl`.
#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
pub(crate) struct MaterialUniforms {
    pub base_color: [f32; 4],
    /// roughness, metallic, alpha cutoff, unused.
    pub params: [f32; 4],
    /// rgb: emissive colour; w unused.
    pub emissive: [f32; 4],
    /// UV scale (xy) and offset (zw) of the base texture and of the light map: the
    /// animated textures' tile (`crate::texanim`), the identity otherwise.
    pub uv0: [f32; 4],
    pub uv1: [f32; 4],
    /// The data's `Caustics` placement: `ScaleX`, `ScaleY`, `ScaleZ`, `OffsetY`.
    pub caustics: [f32; 4],
    /// The caustics picture's frame as a tile transform (scale xy, offset zw; `crate::texanim`);
    /// all zero for a material without caustics.
    pub caustic_tile: [f32; 4],
    /// Lit windows (`CityLights`, `documentation/rendering/state-materials.md`): x the
    /// daylight level at which they are fully on, y the level from which they are off,
    /// z 1 for such a material (0: the light map is an ordinary one), w unused.
    pub city: [f32; 4],
}

/// `Params` uniform in `tonemap.wgsl`.
#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
pub(crate) struct TonemapUniforms {
    pub values: [f32; 4],
    /// x: weight of the scene colour, y: weight of the bloom chain's sum (0 = no bloom);
    /// z, w: 2D interface layer size in pixels (0 = none; set by the renderer).
    pub bloom: [f32; 4],
    /// x: blur radius of the scene in pixels (0 = none; the periscope in motion); y: tone
    /// curve (0 = ACES filmic, 1 = neutral: linear with a soft shoulder, for interiors); z:
    /// overexposure in stops (a flash filling an optic), w: tangent of half the vertical FOV.
    pub post: [f32; 4],
    /// HDR output (`graphics.md`, "HDR output"): x: 1 = the extended tone curve, y: its
    /// peak in paper-white units, z: the factor on the written values (paper white / 80
    /// nits for an scRGB target written directly, else 1); w: the screen fade, the share the
    /// 3D picture is darkened toward black before the interface is laid over it (0 = none;
    /// [`crate::Renderer::set_screen_fade`], the main view only).
    pub hdr: [f32; 4],
    /// Water drops on the lens (`crate::storm::lens_params`): wetness, clock, shift, run-off.
    pub lens: [f32; 4],
    /// Drop blur and repeats, then the world vertical on the camera's right and up axes.
    pub lens2: [f32; 4],
    /// Local tone (`exposure::LocalTone`): strength (0 = off), the dead zones below and
    /// above the frame's level, the largest change (EV).
    pub local: [f32; 4],
    /// The under-water tint at the picture's top and bottom edges (sRGB colour, opacity;
    /// opacity 0 = none; `documentation/rendering/under-water/exposure-and-tint.md`, "Tint").
    pub water_tint: [[f32; 4]; 2],
    /// The waterline across the picture (NDC, y up): the tint lies where
    /// `x·[0] + y·[1] + [2] > 0`, the part under the water. [3] is the camera's forward y.
    pub water_cut: [f32; 4],
}

impl TonemapUniforms {
    /// `overlay` is the overlay image size in pixels ((0, 0) = no overlay); `bloom` is the
    /// strength and the chain's level count (strength 0 or no levels = no bloom); with
    /// `auto_exposure` the metered exposure (state buffer) multiplies `exposure`.
    pub fn new(exposure: f32, overlay: (u32, u32), bloom: (f32, u32), auto_exposure: bool) -> Self {
        let (strength, levels) = bloom;
        // The upsampled chain holds the sum of all levels; mixing with the average keeps the
        // total energy: scene × (1 − s) + average × s.
        let (scene, blur) = if levels > 0 && strength > 0.0 {
            let s = strength.clamp(0.0, 1.0);
            (1.0 - s, s / levels as f32)
        } else {
            (1.0, 0.0)
        };
        Self {
            values: Vec4::new(
                exposure,
                overlay.0 as f32,
                overlay.1 as f32,
                if auto_exposure { 1.0 } else { 0.0 },
            )
            .to_array(),
            bloom: [scene, blur, 0.0, 0.0],
            post: [0.0; 4],
            hdr: [0.0, 1.0, 1.0, 0.0],
            lens: [0.0; 4],
            lens2: [0.0; 4],
            local: [0.0; 4],
            water_tint: [[0.0; 4]; 2],
            water_cut: [0.0; 4],
        }
    }
}

/// `Params` uniform in `exposure.wgsl`.
#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
pub(crate) struct ExposureUniforms {
    /// Low and high percentile, log2(KEY), delta time (< 0 = snap).
    pub meter: [f32; 4],
    /// Min and max EV, brighten and darken speed.
    pub limits: [f32; 4],
    /// Centre weight, adaptation strength, compensation (EV), ceiling of the metered log2
    /// luminance (`exposure::meter_ceiling_log2`; a huge value = none).
    pub metering: [f32; 4],
    /// The camera for the sky weighting (`exposure::MeterView`): forward y, tan_x ×
    /// right y, tan_y × up y, sky weight.
    pub view: [f32; 4],
    /// tan_x, tan_y, the flash clip (EV over mid-grey; < −100 = none), the adaptation held
    /// (0–1).
    pub view2: [f32; 4],
    /// The anchor's log2 luminance and share (`exposure::anchored`; share 0 = none); z:
    /// how many EV brighter this frame is stored than the last metered one for the same
    /// scene (the change of an under-water frame's lift, `ExposureReading::rebased`; set
    /// by the renderer).
    pub anchor: [f32; 4],
}

impl ExposureUniforms {
    /// `settings` must be sanitized; `delta_time` `None` snaps to the target; `meter` holds
    /// the frame's horizon sky, glitter, camera and flash hold.
    pub fn new(
        settings: &ExposureSettings,
        delta_time: Option<f32>,
        meter: &crate::exposure::MeterFrame,
    ) -> Self {
        let dt = delta_time
            .filter(|d| d.is_finite())
            .map_or(-1.0, |d| d.max(0.0));
        let view = meter.view.unwrap_or(crate::exposure::MeterView {
            forward_y: -1.0,
            right_y: 0.0,
            up_y: 0.0,
            tan_x: 0.0,
            tan_y: 0.0,
        });
        let anchor = meter.anchor_log2(settings);
        Self {
            meter: [
                settings.low_percentile,
                settings.high_percentile,
                KEY.log2(),
                dt,
            ],
            limits: [
                settings.min_ev,
                settings.max_ev,
                settings.brighten_speed,
                settings.darken_speed,
            ],
            metering: [
                settings.center_weight,
                settings.adaptation_strength,
                settings.compensation_ev,
                crate::exposure::meter_ceiling_log2(meter.horizon, meter.glitter, settings)
                    .unwrap_or(1e9),
            ],
            view: [
                view.forward_y,
                view.tan_x * view.right_y,
                view.tan_y * view.up_y,
                settings.sky_weight,
            ],
            view2: [
                view.tan_x,
                view.tan_y,
                settings.flash_clip_ev.unwrap_or(-1e9),
                meter.hold.clamp(0.0, 1.0),
            ],
            anchor: [
                anchor.unwrap_or(0.0),
                if anchor.is_some() {
                    settings.anchor_share
                } else {
                    0.0
                },
                0.0,
                0.0,
            ],
        }
    }
}

/// `Ocean` uniform in `ocean.wgsl` (448 bytes).
#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
pub(crate) struct OceanUniforms {
    /// Per cascade: x = 1 / patch size (1/m), yz = texture-coordinate offset of the camera
    /// (`ocean::cascade_offset`), w = cell size (m). Unused cascades are zero.
    pub cascades: [[f32; 4]; crate::ocean::MAX_OCEAN_CASCADES],
    /// Unresolved slope variance per cascade and mip level: four vec4 (16 levels) per
    /// cascade.
    pub slope_variance: [[f32; 4]; 4 * crate::ocean::MAX_OCEAN_CASCADES],
    /// x: cascade count, y: resolution, z: mip levels, w: sea level (local y).
    pub params: [f32; 4],
    /// x: curvature 1 / 2R (0 = flat), y: grid segments, z: foam strength, w: standard
    /// deviation of the height (m).
    pub surface: [f32; 4],
    /// x: sub-grid slope variance, y: foam Jacobian threshold, z: whitecap coverage; w
    /// unused.
    pub micro: [f32; 4],
    /// The water look (`ocean::WaterLook`): [0] lit body reflectance (rgb, linear, scaled
    /// to the frame's light), w = weight of the smallest cascade's slopes in the shading
    /// normal; [1] dark body reflectance, w = crest light strength; [2] reflectance
    /// straight down, at grazing angles, Fresnel exponent, w = weight of the middle
    /// cascade's slopes; [3] texture offset of
    /// the camera in the turned copy of the smallest cascade (xy), cos and sin of its turn.
    pub look: [[f32; 4]; 4],
    /// xy: unit axis the waves run along (`ocean::FoamRamp::axis`), z: strength of the
    /// foam streaks along the wind (`ocean::foam_streaks`), w unused.
    pub wind: [f32; 4],
    /// The field's height scale by position (`opensh_core::sea_scale`): xy = camera's
    /// position in the lattice (cells), z = 1 / cell size (1/m), w = corners per side.
    pub scale: [f32; 4],
    /// The scale's corner values, row-major, four per `vec4`.
    pub scale_grid: [[f32; 4]; crate::pass::ocean::SCALE_VEC4S],
    /// The wave-length levels (`opensh_core::sea_scale::length_levels`), three `vec4` per
    /// level from the lowest: the camera's texture offsets in each cascade sampled at
    /// `p / length` (two per `vec4`), then the turned copy's offset, 1 / length, unused.
    pub levels: [[f32; 4]; crate::pass::ocean::LEVEL_VEC4S],
    /// The data's whitecap foam (`ocean::WhitecapFoam::uniform`): [0] slope gate on, angle
    /// min, angle max, 1 / texture tile (1/m); [1] x frame rate, yz the foam history's
    /// corner relative to the camera (m), w 1 / its side (1/m; 0: no history, or the
    /// data's foam does not linger); the lingering foam (`pass::ocean::linger`): [2] xy
    /// the map's corner relative to the camera (m), z 1 / its side (1/m; 0: off), w the
    /// share of a whitecap's level that lingers; [3] xy its drift with the water (m, added
    /// to the corner).
    pub whitecap: [[f32; 4]; 4],
}

/// `Effects` uniform in `effects.wgsl` (group 1 of the effects pass).
#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
pub(crate) struct EffectsUniforms {
    /// Clip → world (render frame), to rebuild scene positions from the depth buffer.
    pub inv_view_proj: [[f32; 4]; 4],
    /// xyz: camera right (billboard x axis).
    pub camera_right: [f32; 4],
    /// xyz: camera up (billboard y axis).
    pub camera_up: [f32; 4],
    /// x, y: output size in pixels; z: camera near distance; w: the frame's manual exposure,
    /// negative with the auto-exposure on top ([`Self::with_exposure`]; 0: not given).
    pub viewport: [f32; 4],
}

impl EffectsUniforms {
    pub fn new(camera: &Camera, width: u32, height: u32) -> Self {
        let aspect = width as f32 / height as f32;
        Self {
            inv_view_proj: camera.view_projection(aspect).inverse().to_cols_array_2d(),
            camera_right: (camera.rotation * glam::Vec3::X).extend(0.0).to_array(),
            camera_up: (camera.rotation * glam::Vec3::Y).extend(0.0).to_array(),
            viewport: [width as f32, height as f32, camera.near, 0.0],
        }
    }

    /// With the exposure the frame will be shown at: the `manual` factor and whether the
    /// auto-exposure multiplies it (what is drawn unlit takes both out again).
    pub fn with_exposure(mut self, manual: f32, auto: bool) -> Self {
        let manual = manual.max(1e-9);
        self.viewport[3] = if auto { -manual } else { manual };
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::Vec3;

    #[test]
    fn sizes_match_wgsl() {
        assert_eq!(std::mem::size_of::<Vertex>(), 40);
        assert_eq!(std::mem::size_of::<InstanceRaw>(), 112);
        assert_eq!(
            std::mem::size_of::<FrameUniforms>(),
            2320 + 2 * 32 * 16
                + std::mem::size_of::<LightUniforms>()
                + std::mem::size_of::<crate::hull_marks::HullMarkUniforms>()
        );
        assert_eq!(
            std::mem::size_of::<CascadeUniforms>() as u64,
            CASCADE_STRIDE
        );
        assert_eq!(std::mem::size_of::<MaterialUniforms>(), 128);
        assert_eq!(std::mem::size_of::<TonemapUniforms>(), 160);
        assert_eq!(std::mem::size_of::<ExposureUniforms>(), 96);
        assert_eq!(std::mem::size_of::<OceanUniforms>(), 1920);
        assert_eq!(std::mem::size_of::<EffectsUniforms>(), 112);
        assert_eq!(
            std::mem::size_of::<crate::effects::particles::ParticleRaw>(),
            128
        );
        assert_eq!(
            std::mem::size_of::<crate::effects::wake::WakeUniforms>(),
            16 + 16 * 4 * crate::effects::wake::MAX_WAKES
                + 16 * crate::effects::wake::MAX_WAKE_POINTS
                + 4 * crate::effects::wake::MAX_WAKE_POINTS
                + 4 * crate::effects::wake::MAX_WAKE_POINTS
                + 4 * crate::effects::wake::MAX_WAKE_POINTS
                + 32 * crate::sinking::MAX_PATCHES
                + 8 * crate::effects::wake::MAX_WAKES
                + 4 * crate::effects::wake::MAX_WAKES
                + 16 * crate::effects::wake::MAX_WAKES
                + 16 * crate::effects::wake::MAX_WAKE_CHUNKS
                + 16 * crate::effects::wake::MAX_WAKES
                + 16 * 6
        );
    }

    #[test]
    fn shader_loop_caps_match_rust() {
        let frame = include_str!("../shaders/frame.wgsl");
        let ocean = include_str!("../shaders/ocean.wgsl");
        for (shader, name, value) in [
            (frame, "MAX_SHIP_LIGHTS", crate::sinking::MAX_SHIP_LIGHTS),
            (frame, "MAX_WET_BOXES", crate::sinking::MAX_WET_BOXES),
            (frame, "WATERLINE_STATIONS", crate::hullwater::STATIONS),
            (ocean, "MAX_WAKES", crate::effects::wake::MAX_WAKES),
            (ocean, "MAX_PATCHES", crate::sinking::MAX_PATCHES),
        ] {
            let line = format!("const {name}: u32 = {value}u;");
            assert!(shader.contains(&line), "the shader lacks `{line}`");
        }
    }

    #[test]
    fn the_object_sun_rides_in_the_sun_colour() {
        let camera = Camera::look_at(Vec3::new(0.0, 2.0, 10.0), Vec3::ZERO, 1.0, 0.1, 100.0);
        let physical = FrameUniforms::new(&camera, 1.5, &Lighting::default(), &[], 1);
        assert_eq!(physical.sun_color[3], 1.0);
        let l = Lighting {
            object_sun: 0.25,
            ..Lighting::default()
        };
        let u = FrameUniforms::new(&camera, 1.5, &l, &[], 1);
        assert_eq!(u.sun_color[3], 0.25);
        assert_eq!(u.sun_color[..3], physical.sun_color[..3]);
    }

    #[test]
    fn normal_matrix_handles_non_uniform_scale() {
        let m = Mat4::from_scale(Vec3::new(2.0, 1.0, 1.0));
        let r = InstanceRaw::new(m);
        // A normal of a 45° slope in XY must stay perpendicular to the scaled surface.
        let n = Mat3::from_cols(
            Vec3::from_slice(&r.normal[0][..3]),
            Vec3::from_slice(&r.normal[1][..3]),
            Vec3::from_slice(&r.normal[2][..3]),
        ) * Vec3::new(1.0, 1.0, 0.0);
        let tangent = m.transform_vector3(Vec3::new(1.0, -1.0, 0.0));
        assert!(n.dot(tangent).abs() < 1e-6);
    }
}
