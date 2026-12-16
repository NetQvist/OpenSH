use super::*;
use opensh_core::angle::compass_degrees;

/// The data's telegraph step (0..10) of an order. *Guess*: stop in the middle (5), the
/// ahead steps above, astern below (the data does not order the steps; the viewer's slow
/// ahead is 6).
pub fn telegraph_step(t: EngineOrder) -> f32 {
    match t {
        EngineOrder::EmergencyAstern => 1.0,
        EngineOrder::FullAstern => 2.0,
        EngineOrder::HalfAstern => 3.0,
        EngineOrder::SlowAstern => 4.0,
        EngineOrder::Stop => 5.0,
        EngineOrder::Slow => 6.0,
        EngineOrder::OneThird => 7.0,
        EngineOrder::Standard => 8.0,
        EngineOrder::Full => 9.0,
        EngineOrder::Flank => 10.0,
    }
}

pub(super) fn astern(t: EngineOrder) -> bool {
    matches!(
        t,
        EngineOrder::SlowAstern
            | EngineOrder::HalfAstern
            | EngineOrder::FullAstern
            | EngineOrder::EmergencyAstern
    )
}

/// The gauges of the player's boat (`boat`: its unit view) at `clock_hours` local time.
pub fn gauges(p: &PlayerView, boat: Option<&UnitView>, clock_hours: f64) -> InteriorState {
    let speed_kn = boat.map_or(0.0, |b| (b.speed * MS_TO_KNOTS) as f32);
    let max = if p.surfaced {
        p.max_speed_surfaced
    } else {
        p.max_speed_submerged
    };
    let share = boat.map_or(0.0, |b| {
        if max > 0.0 {
            (b.speed.abs() / max).clamp(0.0, 1.0) as f32
        } else {
            0.0
        }
    });
    let sign = if astern(p.answered_telegraph) {
        -1.0
    } else {
        1.0
    };
    let rpm = if p.answered_telegraph == EngineOrder::Stop {
        0.0
    } else {
        sign * share * MAX_RPM
    };
    let step = telegraph_step(p.answered_telegraph);
    let mut switches = [0.0; 5];
    for (s, t) in switches.iter_mut().zip(&p.tubes) {
        *s = if t.loaded.is_some() { 1.0 } else { 0.0 };
    }
    InteriorState {
        depth_m: p.keel_depth.max(0.0) as f32,
        speed_kn,
        rpm: [rpm, rpm],
        rudder_deg: p.rudder.to_degrees() as f32,
        planes_deg: [0.0, 0.0],
        course_deg: boat.map_or(0.0, |b| compass_degrees(b.heading) as f32),
        telegraph: [step, step],
        battery: p.battery.clamp(0.0, 1.0) as f32,
        compressed_air: p.supplies.map_or(1.0, |s| s.compressed_air) as f32,
        co2: p.supplies.map_or(0.0, |s| s.air_gauge) as f32,
        fuel: p.supplies.map_or(1.0, |s| s.fuel) as f32,
        under_keel_m: p.depth_under_keel.map_or(500.0, |d| d.max(0.0) as f32),
        clock_hours: clock_hours.rem_euclid(24.0) as f32,
        tube_switches: switches,
        lamps: lamp_states(p),
        glass_cracked: glass_cracked(p),
        ..InteriorState::default()
    }
}

/// The indicator bulbs' states (`SelfColor`, `opensh_assets::statetex::lamp_variable`;
/// what drives each is our reading, `notes/formats/controllers/state-materials.md`):
/// - a tube's lamp: 0 (its first colour, white) empty, 1 (red) reloading, 2 (green)
///   loaded, as the attack panels' tube lamps show reloading red and loaded green;
/// - the pattern-torpedo lamp: 1 (green) when the selected tube holds a FaT or LuT;
/// - the telegraph lamps: 1 when that engine runs astern;
/// - the battery lamps: 1 while the electric motors draw on the battery;
/// - the torpedo computer's automatic update: 1 off, 2 on (0 without a computer).
pub fn lamp_states(p: &PlayerView) -> std::collections::HashMap<i32, usize> {
    use opensh_assets::statetex::lamp_variable as v;
    use opensh_sim::weapons::GuidanceKind;
    let mut lamps = std::collections::HashMap::new();
    for t in &p.tubes {
        let i = usize::from(t.index);
        if i >= v::TUBES {
            continue;
        }
        let state = if t.reload_seconds > 0.0 {
            1
        } else if t.loaded.is_some() {
            2
        } else {
            0
        };
        lamps.insert(v::TUBE_FIRST + i as i32, state);
    }
    let selected = p
        .tdc
        .as_ref()
        .and_then(|tdc| p.tubes.iter().find(|t| t.index == tdc.tdc.tube));
    let pattern =
        selected.is_some_and(|t| matches!(t.guidance, Some(GuidanceKind::Fat | GuidanceKind::Lut)));
    lamps.insert(v::PATTERN_TORPEDO, usize::from(pattern));
    let astern = usize::from(astern(p.answered_telegraph));
    lamps.insert(v::TELEGRAPH_PORT, astern);
    lamps.insert(v::TELEGRAPH_STARBOARD, astern);
    let drawing = usize::from(!p.on_diesels && p.shaft_share > 0.0);
    lamps.insert(v::BATTERY_FIRST, drawing);
    lamps.insert(v::BATTERY_FIRST + 1, drawing);
    let auto = p
        .tdc
        .as_ref()
        .map_or(0, |t| if t.tdc.auto_update { 2 } else { 1 });
    lamps.insert(v::AUTO_UPDATE, auto);
    lamps
}

/// The gauge glass of the rooms is cracked (`TextureChanger`) while the command room is
/// heavily damaged or worse (the damage page's level; our reading).
pub fn glass_cracked(p: &PlayerView) -> bool {
    use opensh_sim::crew::Compartment;
    use opensh_sim::damage::DamageLevel;
    p.damage.as_ref().is_some_and(|d| {
        d.locations
            .iter()
            .any(|l| l.location == Compartment::CommandRoom && l.level >= DamageLevel::Heavy)
    })
}

/// The rooms' hatches (the hatch order, `opensh_sim::fittings`): open, and the simulation
/// seconds since they last changed at `now` (s); `None` while they never did.
pub fn hatches_of(p: &PlayerView, now: f64) -> Option<(bool, f64)> {
    use opensh_sim::fittings::Fitting;
    let since = p.fittings.since(Fitting::Hatches, now);
    since
        .is_finite()
        .then_some((p.fittings.hatches_open, since))
}

/// The hull's roll and pitch for the room's sway.
pub fn hull_of(boat: Option<&UnitView>) -> HullAttitude {
    boat.map_or(
        HullAttitude {
            roll: 0.0,
            pitch: 0.0,
        },
        |b| HullAttitude {
            roll: b.roll as f32,
            pitch: b.pitch as f32,
        },
    )
}
