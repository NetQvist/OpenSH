use super::*;

/// The data set's sensor factors from its global tuning file (OAE's; `notes/content/rules/misc.md`,
/// "OAE-only global tuning file"; `opensh_sim::sensors::factors`): each group only when
/// its switch is on and its keys are there.
pub fn sensor_factors(g: &GlobalTuning) -> SensorFactors {
    let num = |k: &str| g.get_f64(k).map(|r| r.value);
    let on = |k: &str| g.get_switch(k).is_some_and(|r| r.value);
    let mut f = SensorFactors::default();
    if on("Switch year of the war impacts sensors on or off") {
        f.year_effect = (1939..=1945)
            .filter_map(|y| num(&format!("Effect year on sensors {y}")).map(|v| (y, v)))
            .collect();
    }
    if on("Switch impact U-boot near surface on sensors on or off") {
        f.near_surface = depth_effect(
            num("Effect of disturbance of Hydrophone when the u-boat is near the surface"),
            num("Effect of disturbance of Sonar when the u-boat is near the surface"),
            num("Maximum depth impact sensors when uboat is near the surface"),
        );
    }
    if on("Switch impact Shallow water on sensors on or off") {
        let effect = depth_effect(
            num("Effect of disturbance of Hydrophone in shallow water"),
            num("Effect of disturbance of Sonar in shallow water"),
            num("Maximum depth impact of sensors in shallow water"),
        );
        f.shallow_water = (|| {
            Some(opensh_sim::sensors::impairment::ShallowWater {
                effect: effect?,
                linear: num("Percentage lineair handling of effect with depth")?,
                exponential: num("Percentage exponential factor (h) from seadepth")?,
            })
        })();
    }
    // The enemy impairment's charge disturbance and out-of-charges rule
    // (`opensh_sim::sensors::impairment`).
    if on(DATA_DISTURBANCE_SWITCH) {
        f.charge_disturbance = (|| {
            Some(opensh_sim::sensors::impairment::ChargeDisturbance {
                duration: num(DATA_DISTURBANCE_TIME)?,
                fading_point: num("Fading point of duration water disturbance DC (% of Duration)")?,
                hydrophone: num("Effect of disturbance of Hydrophone per DC")?,
                sonar: num("Effect of disturbance of Sonar per DC")?,
                own_hydrophone: num("Effect of disturbance of Hydrophone uboat per DC")
                    .unwrap_or(0.0),
            })
        })();
    }
    if on("Switch out of depth charge messages on or off") {
        let whole = |v: f64| v.max(0.0).round() as u32;
        f.out_of_charges = (|| {
            Some(opensh_sim::sensors::impairment::OutOfCharges {
                attempts: whole(num(
                    "When out of DC's the destroyers will give up after this number of attempts",
                )?),
                hours: num(
                    "Number of hours during which their sensors are not working and the u-boat can escape",
                )?,
                message: num("Menu id (en_menu.txt) for message out of Dc's").map_or(0, whole),
            })
        })();
    }
    if on("Switch Thermal layers or off") {
        let region = |name: &str| -> Option<ThermalRegion> {
            Some(ThermalRegion {
                hydrophone: num(&format!(
                    "Max impact on Hydrophone from thermal layers in {name} region"
                ))?,
                sonar: num(&format!(
                    "Max impact on Sonar from thermal layers in {name} region"
                ))?,
                amplitude: num(&format!(
                    "Amplitude (m) of thermal layer in the {name} region"
                ))?,
                offset: num(&format!(
                    "Offset depth (m) of thermal layer in the {name} region"
                ))?,
                spread: num(&format!(
                    "Maximum random spread (m) of thermal layer in the {name} region"
                ))
                .unwrap_or(0.0),
                k: num(&format!(
                    "{name} sharpness factor sound deflection thermal (k-factor)"
                ))?,
            })
        };
        if let (Some(polar), Some(season), Some(tropical), Some(p), Some(s)) = (
            region("Polar"),
            region("Season"),
            region("Tropical"),
            num("Start lattitude of the Polar region in meter"),
            num("Start lattitude of the Season region in meter"),
        ) {
            f.thermal = Some(ThermalLayers {
                polar_start_m: p,
                season_start_m: s,
                transition: num("Gradient * start lattitude is size of the transition zone")
                    .unwrap_or(0.0),
                move_days: num(
                    "Avarage number of days between a random movement of the thermal layer (spread)",
                )
                .unwrap_or(1.0),
                wind_depth: num("Max depth impact wind on thermal layers").unwrap_or(0.0),
                // A whole percentage in the file.
                interior_attenuation: num(
                    "Max % interior ambiant sound attenuation when passing a thermal layer",
                )
                .map_or(0.0, |p| (p / 100.0).clamp(0.0, 1.0)),
                polar,
                season,
                tropical,
            });
        }
    }
    // The crew visuals switch: the moon on detection, the night's fog factors and fog
    // distances. The moon light multiplier (what is drawn, "not so much detection") stands
    // outside the switch in the file.
    let visuals = on("Switch crew visuals correction on or off");
    let impact = num("Impact full moon on light factor").filter(|_| visuals);
    let multiplier = num("Moon light multiplier");
    if impact.is_some() || multiplier.is_some() {
        f.moonlight = Some(Moonlight {
            full_moon_impact: impact.unwrap_or(0.0),
            cloudy_share: num("Moon light intensity cloudy as % from clear wheather")
                .unwrap_or(0.0),
            fade_elevation_deg: num("Start fading Moonlight degree above horizon").unwrap_or(0.0),
            light_multiplier: multiplier.unwrap_or(1.0),
        });
    }
    if impact.is_some() {
        let by_level = |key: &str, moon: &str| -> Vec<f64> {
            (0..4)
                .map_while(|i| num(&format!("{key} {moon} {i}")))
                .collect()
        };
        let fog = "Night visual fog factor";
        let (full_moon, new_moon) = (by_level(fog, "FM"), by_level(fog, "NM"));
        if !(full_moon.is_empty() && new_moon.is_empty()) {
            f.night_fog = Some(opensh_sim::sensors::factors::NightFog {
                full_moon,
                new_moon,
            });
        }
        let zmax = "Night ObjectsRelativeZMax";
        let (full_moon, new_moon) = (by_level(zmax, "FM"), by_level(zmax, "NM"));
        if !(full_moon.is_empty() && new_moon.is_empty()) {
            f.night_fog_distance = Some(opensh_sim::sensors::factors::NightFogDistance {
                full_moon,
                new_moon,
                new_moon_impact: num("Impact new moon on ObjectsRelativeZMax").unwrap_or(1.0),
                // The day's values come from the sky scene (`day_fog_distances`).
                day: Vec::new(),
            });
        }
    }
    tracing::info!(?f, "sensor factors from the data's global tuning file");
    f
}

/// The day's fog distances for objects by fog level (`ObjectsRelativeZMax` of the sky
/// scene's `EnvSim.FogDistances[]`, `notes/formats/env.md`), which the night's replace;
/// empty (logged) without the scene.
pub fn day_fog_distances(vfs: &Vfs) -> Vec<f64> {
    match opensh_world::SeaConstants::load(vfs) {
        Ok(sea) => sea
            .fog_distances
            .iter()
            .map(|d| f64::from(d.objects.1))
            .collect(),
        Err(e) => {
            tracing::warn!("night fog distances: no day fog distances: {e}");
            Vec::new()
        }
    }
}

pub(super) fn depth_effect(
    h: Option<f64>,
    s: Option<f64>,
    max: Option<f64>,
) -> Option<DepthEffect> {
    Some(DepthEffect {
        hydrophone: h?,
        sonar: s?,
        max_depth: max?,
    })
}

/// `from:impact:magnetic` entries (`from` = `YYYYMMDD`, rates 0..1), sorted by date;
/// unreadable entries are dropped.
pub fn parse_failure_periods(entries: &[String]) -> Vec<FailurePeriod> {
    let mut periods: Vec<FailurePeriod> = entries
        .iter()
        .filter_map(|e| {
            let mut parts = e.split(':').map(str::trim);
            let from = parts.next()?.parse::<u32>().ok()?;
            let impact = parts.next()?.parse::<f64>().ok()?;
            let magnetic = parts.next()?.parse::<f64>().ok()?;
            let rate = |x: f64| (0.0..=1.0).contains(&x).then_some(x);
            parts.next().is_none().then_some(())?;
            Some(FailurePeriod {
                from,
                impact_dud: rate(impact)?,
                magnetic_failure: rate(magnetic)?,
            })
        })
        .collect();
    periods.sort_by_key(|p| p.from);
    periods
}

pub(super) fn log_value<T: std::fmt::Debug>(key: &str, r: &Resolved<T>) {
    tracing::debug!("tuning {key} = {:?} ({})", r.value, source(&r.source));
}

pub(super) fn source(s: &Source) -> String {
    match s {
        Source::Data(p) => format!("data {p}"),
        other => format!("{other:?}"),
    }
}

/// Optic camera nodes of the camera library.
pub(super) const OPTIC_NODES: [&str; 4] = [
    "_Dummy_Cam_Periscope",
    "_Dummy_Cam_Obs_Periscope",
    "_Dummy_Cam_UZO",
    "_Dummy_Cam_Binocular",
];

/// The optics of a data set: zoom levels (`Optical.ZoomLevels`) and field angle
/// (`CameraParams.AngularAngle`) of the optic camera nodes of `data/Library/Cameras.dat`
/// (`notes/formats/controllers/dat-cameras.md`, `Optical`), each over the stock values it replaces;
/// the stock values where the data has none.
pub fn read_optics(vfs: &Vfs) -> OpticSet {
    let mut set = OpticSet::default();
    let Ok(bytes) = vfs.read(opensh_assets::interior::CAMERA_LIBRARY) else {
        tracing::warn!("no camera library: optics keep the stock values");
        return set;
    };
    let scene = match Scene::parse(&bytes) {
        Ok(s) => s,
        Err(e) => {
            tracing::warn!("camera library: {e}; optics keep the stock values");
            return set;
        }
    };
    let slots: [&mut Optic; 4] = [
        &mut set.attack,
        &mut set.observation,
        &mut set.uzo,
        &mut set.binoculars,
    ];
    for (name, optic) in OPTIC_NODES.iter().zip(slots) {
        let (zoom, angle) = optic_values(&scene, name);
        if let Some(z) = zoom.filter(|z| !z.is_empty()) {
            optic.zoom_levels = z.into();
        }
        if let Some(a) = angle {
            optic.field_deg = f64::from(a);
        }
        tracing::debug!(
            "optic {}: zoom {:?}, field {} deg",
            optic.name,
            optic.zoom_levels,
            optic.field_deg
        );
    }
    set
}

/// `Optical.ZoomLevels` and `CameraParams.AngularAngle` along the node `name` and its
/// single-child chain.
pub(super) fn optic_values(scene: &Scene, name: &str) -> (Option<Vec<f32>>, Option<f32>) {
    let (mut zoom, mut angle) = (None, None);
    let Some(mut node) = scene.node_by_name(name) else {
        return (None, None);
    };
    for _ in 0..8 {
        for c in scene.controllers_of(node.id) {
            let Ok(ControllerBody::Tree(t)) = controllers::decode(c) else {
                continue;
            };
            match c.class.as_str() {
                "Optical" if zoom.is_none() => {
                    zoom = t.get("ZoomLevels").and_then(|v| match v {
                        Value::Floats(f) => Some(f.clone()),
                        Value::Array(a) => a.iter().map(Value::as_f32).collect(),
                        _ => None,
                    });
                    zoom = zoom.map(|z| z.into_iter().filter(|x| *x > 0.0).collect());
                }
                "CameraParams" if angle.is_none() => {
                    angle = t
                        .get("AngularAngle")
                        .and_then(Value::as_f32)
                        .filter(|a| *a > 1.0 && *a < 180.0);
                }
                _ => {}
            }
        }
        let mut children = scene.children(node.id);
        match (children.next(), children.next()) {
            (Some(child), None) => node = child,
            _ => break,
        }
    }
    (zoom, angle)
}
