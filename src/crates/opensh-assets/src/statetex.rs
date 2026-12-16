//! State-driven materials: the controllers that change a material's look by a state of the
//! game rather than by a clock (`notes/formats/controllers/state-materials.md`;
//! `documentation/rendering/state-materials.md`).
//!
//! - [`SelfColor`] (`.sim`, on the rooms' indicator bulbs): the bulb glows in the colour of
//!   its `ColorsList` that the state of the simulation variable `Variable` picks.
//! - [`TextureChange`] (`TextureChanger`, `.sim`, on the rooms' gauge glass): the base
//!   texture shifted by `OffsetX`, `OffsetY` (the cracked glass of the glass atlas).
//! - [`CityLights`] (`CityLights`, `CityLightsR`, `.dat`, on the materials or nodes of
//!   harbour buildings and a few ships): the material's self-illumination map is a picture
//!   of the lit windows, shown when the daylight is low.
//!
//! The decoding is the data's; what drives each state is our reading (the notes).

use glam::{Vec2, Vec3};
use opensh_formats::controllers::{self, PropertyTree, Value};
use opensh_formats::scene::Controller;

use opensh_core::color::srgb_to_linear;

/// The bulb class.
pub const SELF_COLOR_CLASS: &str = "SelfColor";
/// The glass class.
pub const TEXTURE_CHANGER_CLASS: &str = "TextureChanger";
/// The lit-windows classes (`CityLightsR` in OAE's city blocks only).
pub const CITY_LIGHTS_CLASSES: [&str; 2] = ["CityLights", "CityLightsR"];

fn tree(c: &Controller, class: &str) -> Option<PropertyTree> {
    if c.class != class {
        return None;
    }
    controllers::decode(c).ok()?.tree().cloned()
}

fn number(v: Option<&Value>) -> Option<f32> {
    v.and_then(Value::as_number)
        .filter(|v| v.is_finite())
        .map(|v| v as f32)
}

/// One colour of a [`SelfColor`] list.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct StateColor {
    /// `Red`, `Green`, `Blue` (0..255 in the data), linear 0..1.
    pub rgb: Vec3,
    /// `Alpha` 0..1 (255 throughout the data; not used).
    pub alpha: f32,
    /// `Strength` (1.0 throughout the data).
    pub strength: f32,
}

impl StateColor {
    /// The glow: the colour times its strength.
    pub fn glow(&self) -> Vec3 {
        self.rgb * self.strength
    }
}

/// `SelfColor`: a bulb whose glow colour follows a simulation variable.
#[derive(Debug, Clone, PartialEq)]
pub struct SelfColor {
    /// `Variable`: which state of the boat picks the colour (0..11 in the data; the readings
    /// are [`lamp_variable`]).
    pub variable: i32,
    /// `ColorsList`: the colour of each state, state 0 first.
    pub colors: Vec<StateColor>,
}

impl SelfColor {
    /// Decodes a `SelfColor` controller; `None` for another class, an undecodable body or
    /// an empty colour list.
    pub fn from_controller(c: &Controller) -> Option<Self> {
        let t = tree(c, SELF_COLOR_CLASS)?;
        let variable = t.get("Variable").and_then(Value::as_i32)?;
        let colors: Vec<StateColor> = t
            .get("ColorsList")
            .and_then(Value::as_array)?
            .iter()
            .map(|e| {
                let channel = |k: &str| {
                    number(e.get(k)).map_or(0.0, |v| srgb_to_linear((v / 255.0).clamp(0.0, 1.0)))
                };
                StateColor {
                    rgb: Vec3::new(channel("Red"), channel("Green"), channel("Blue")),
                    alpha: number(e.get("Alpha")).map_or(1.0, |v| (v / 255.0).clamp(0.0, 1.0)),
                    strength: number(e.get("Strength")).unwrap_or(1.0).max(0.0),
                }
            })
            .collect();
        (!colors.is_empty()).then_some(Self { variable, colors })
    }

    /// The colour state `state` shows (the last one past the list's end).
    pub fn color(&self, state: usize) -> StateColor {
        self.colors[state.min(self.colors.len() - 1)]
    }
}

/// The meaning of the bulbs' `Variable`s, read from the names of the nodes that carry them
/// (`Bec_torp1` … `Bec_torp6`, `Bec_Fat_Lut`, `bec_tel_bab` / `bec_tel_tri`,
/// `Bec_baterii1` / `2`, `Bec_Auto_update`; `notes/formats/controllers/state-materials.md`).
pub mod lamp_variable {
    /// Tube 1's lamp; tube `n` is `TUBE_FIRST + n - 1` (0..=5).
    pub const TUBE_FIRST: i32 = 0;
    /// Tubes with a lamp variable.
    pub const TUBES: usize = 6;
    /// The pattern-running torpedo lamp (`Bec_Fat_Lut`).
    pub const PATTERN_TORPEDO: i32 = 6;
    /// The port engine telegraph's lamp (`bec_tel_bab`).
    pub const TELEGRAPH_PORT: i32 = 7;
    /// The starboard engine telegraph's lamp (`bec_tel_tri`).
    pub const TELEGRAPH_STARBOARD: i32 = 8;
    /// The first battery's lamp (`Bec_baterii1`); the second is the next.
    pub const BATTERY_FIRST: i32 = 9;
    /// The torpedo computer's automatic update lamp (`Bec_Auto_update`).
    pub const AUTO_UPDATE: i32 = 11;
}

/// `TextureChanger`: the base texture shifted by a tile offset in the changed state.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TextureChange {
    /// `Channel` (0 throughout the data: the base texture, our reading).
    pub channel: i32,
    /// `OffsetX`, `OffsetY` in texture widths (0.5, 0.5 throughout the data).
    pub offset: Vec2,
}

impl TextureChange {
    /// Decodes a `TextureChanger` controller; `None` for another class, an undecodable
    /// body or one that moves nothing.
    pub fn from_controller(c: &Controller) -> Option<Self> {
        let t = tree(c, TEXTURE_CHANGER_CLASS)?;
        let offset = Vec2::new(
            number(t.get("OffsetX")).unwrap_or(0.0),
            number(t.get("OffsetY")).unwrap_or(0.0),
        );
        (offset != Vec2::ZERO).then_some(Self {
            channel: t.get("Channel").and_then(Value::as_i32).unwrap_or(0),
            offset,
        })
    }
}

/// `CityLights` / `CityLightsR`: the material's self-illumination map is a picture of lit
/// windows, glowing when the daylight is low.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CityLights {
    /// `NightIntensity`: at this daylight level and below the lights are fully on.
    pub night: f32,
    /// `DayIntensity`: at this daylight level and above they are off.
    pub day: f32,
}

impl CityLights {
    /// Decodes a `CityLights` or `CityLightsR` controller; `None` for another class or an
    /// undecodable body.
    pub fn from_controller(c: &Controller) -> Option<Self> {
        let t = CITY_LIGHTS_CLASSES.iter().find_map(|&k| tree(c, k))?;
        Some(Self {
            night: number(t.get("NightIntensity")).unwrap_or(0.0).max(0.0),
            day: number(t.get("DayIntensity")).unwrap_or(0.0).max(0.0),
        })
    }

    /// How much the lights are on (0..1) at the daylight level `daylight` (the sine of the
    /// sun's elevation, 0 at and below the horizon; our reading): 1 at
    /// [`CityLights::night`] and below, 0 at [`CityLights::day`] and above, linear between.
    /// The shader computes the same (`forward.wgsl`, `city_lights`).
    pub fn on_at(&self, daylight: f32) -> f32 {
        let (lo, hi) = (self.night.min(self.day), self.night.max(self.day));
        if hi - lo < 1e-6 {
            return if daylight <= hi { 1.0 } else { 0.0 };
        }
        (1.0 - (daylight - lo) / (hi - lo)).clamp(0.0, 1.0)
    }

    /// The daylight level for a sun `elevation_deg` above the horizon: the sine of the
    /// elevation, 0 below the horizon.
    pub fn daylight(elevation_deg: f32) -> f32 {
        elevation_deg.to_radians().sin().max(0.0)
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use opensh_formats::container::ObjectId;
    use opensh_formats::scene::ControllerData;

    /// `u32 len` + content (the property-tree framing).
    pub(crate) fn item(content: &[u8]) -> Vec<u8> {
        let mut v = (content.len() as u32).to_le_bytes().to_vec();
        v.extend_from_slice(content);
        v
    }

    /// A named property.
    pub(crate) fn prop(name: &str, value: &[u8]) -> Vec<u8> {
        let mut c = name.as_bytes().to_vec();
        c.push(0);
        c.extend_from_slice(value);
        item(&c)
    }

    /// A controller of `class` on `target` with these properties.
    pub(crate) fn controller(class: &str, target: u64, props: &[Vec<u8>]) -> Controller {
        let mut inner = class.as_bytes().to_vec();
        inner.push(0);
        for p in props {
            inner.extend_from_slice(p);
        }
        Controller {
            id: ObjectId(1),
            sub: 0xFFFF_FFFF,
            target: ObjectId(target),
            unknown16: 0,
            class: class.into(),
            data: vec![ControllerData {
                sub: 0,
                body: item(&item(&inner)),
            }],
        }
    }

    fn i(v: i32) -> Vec<u8> {
        v.to_le_bytes().to_vec()
    }

    fn f(v: f32) -> Vec<u8> {
        v.to_le_bytes().to_vec()
    }

    /// A bulb as the data writes it: white, red, green.
    pub(crate) fn bulb(target: u64, variable: i32) -> Controller {
        let color = |r, g, b| {
            item(
                &[
                    prop("Red", &i(r)),
                    prop("Green", &i(g)),
                    prop("Blue", &i(b)),
                    prop("Alpha", &i(255)),
                    prop("Strength", &f(1.0)),
                ]
                .concat(),
            )
        };
        let list = [color(255, 255, 255), color(255, 0, 0), color(0, 255, 0)].concat();
        controller(
            SELF_COLOR_CLASS,
            target,
            &[prop("Variable", &i(variable)), prop("ColorsList", &list)],
        )
    }

    pub(crate) fn glass(target: u64) -> Controller {
        controller(
            TEXTURE_CHANGER_CLASS,
            target,
            &[
                prop("Channel", &i(0)),
                prop("OffsetX", &f(0.5)),
                prop("OffsetY", &f(0.5)),
            ],
        )
    }

    pub(crate) fn city(class: &str, target: u64, night: f32, day: f32) -> Controller {
        controller(
            class,
            target,
            &[
                prop("NightIntensity", &f(night)),
                prop("DayIntensity", &f(day)),
            ],
        )
    }

    #[test]
    fn a_bulb_decodes_its_colours_by_state() {
        let s = SelfColor::from_controller(&bulb(7, 3)).unwrap();
        assert_eq!(s.variable, 3);
        assert_eq!(s.colors.len(), 3);
        assert_eq!(s.color(0).glow(), Vec3::ONE);
        assert_eq!(s.color(1).glow(), Vec3::X);
        assert_eq!(s.color(2).glow(), Vec3::Y);
        // Past the list: the last colour.
        assert_eq!(s.color(9).glow(), Vec3::Y);
        assert_eq!(s.color(1).alpha, 1.0);
        assert!(SelfColor::from_controller(&glass(7)).is_none());
    }

    #[test]
    fn glass_moves_by_its_offset() {
        let t = TextureChange::from_controller(&glass(3)).unwrap();
        assert_eq!(t.offset, Vec2::splat(0.5));
        assert_eq!(t.channel, 0);
        let still = controller(TEXTURE_CHANGER_CLASS, 3, &[prop("Channel", &i(0))]);
        assert!(TextureChange::from_controller(&still).is_none());
    }

    #[test]
    fn city_lights_come_on_as_the_day_fades() {
        for class in CITY_LIGHTS_CLASSES {
            let c = CityLights::from_controller(&city(class, 5, 0.1, 0.22)).unwrap();
            assert_eq!((c.night, c.day), (0.1, 0.22));
            assert_eq!(c.on_at(0.5), 0.0);
            assert_eq!(c.on_at(0.22), 0.0);
            assert!((c.on_at(0.16) - 0.5).abs() < 1e-5);
            assert_eq!(c.on_at(0.1), 1.0);
            assert_eq!(c.on_at(0.0), 1.0);
        }
        // Noon is day, the sun under the horizon night.
        let c = CityLights {
            night: 0.1,
            day: 0.22,
        };
        assert_eq!(c.on_at(CityLights::daylight(60.0)), 0.0);
        assert_eq!(c.on_at(CityLights::daylight(-5.0)), 1.0);
        // Equal levels switch at once.
        let c = CityLights {
            night: 0.2,
            day: 0.2,
        };
        assert_eq!((c.on_at(0.19), c.on_at(0.21)), (1.0, 0.0));
        assert!(CityLights::from_controller(&glass(1)).is_none());
    }
}
