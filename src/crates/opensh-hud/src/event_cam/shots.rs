use super::*;

/// Ahead and starboard unit vectors of a compass heading (engine frame: north −Z, east +X).
pub(super) fn axes(heading: f64) -> (DVec3, DVec3) {
    let (s, c) = heading.sin_cos();
    (DVec3::new(s, 0.0, -c), DVec3::new(c, 0.0, s))
}

/// The running shot `elapsed` seconds after the launch: (eye, look-at), mission frame.
pub fn run_shot(
    position: DVec3,
    heading: f64,
    elapsed: f64,
    sea: &dyn Fn(f64, f64) -> f64,
) -> (DVec3, DVec3) {
    let shot = SHOTS
        .iter()
        .rev()
        .find(|s| elapsed >= s.start_s)
        .unwrap_or(&SHOTS[0]);
    let (ahead, right) = axes(heading);
    let [a, r, u] = shot.eye;
    let mut eye = position + ahead * a + right * r + DVec3::Y * u;
    let surface = sea(position.x, position.z);
    // Under water while the torpedo is: below the waves over the eye.
    if position.y < surface - 0.3 {
        eye.y = eye.y.min(sea(eye.x, eye.z) - UNDER_SURFACE_M);
    }
    (eye, position)
}

/// The launch shot from a boat at `boat` on `heading` for the tube mouth `m`: (eye,
/// look-at), mission frame; the eye stays under the waves.
pub(super) fn launch_shot(
    boat: DVec3,
    heading: f64,
    m: Mouth,
    sea: &dyn Fn(f64, f64) -> f64,
) -> (DVec3, DVec3) {
    let (b_ahead, b_right) = axes(heading);
    let mouth = boat + b_ahead * m.offset.x + b_right * m.offset.y + DVec3::Y * m.offset.z;
    let (ahead, right) = axes(heading + m.course);
    let at = |o: [f64; 3]| mouth + ahead * o[0] + right * o[1] + DVec3::Y * o[2];
    let mut eye = at(LAUNCH_EYE);
    eye.y = eye.y.min(sea(eye.x, eye.z) - UNDER_SURFACE_M);
    (eye, at(LAUNCH_LOOK))
}

/// The hit shot at `impact` for a torpedo on `heading`: (eye, look-at), mission frame.
pub fn hit_shot(impact: DVec3, heading: f64, sea: &dyn Fn(f64, f64) -> f64) -> (DVec3, DVec3) {
    let (ahead, right) = axes(heading);
    let [a, r, up] = HIT_EYE;
    let mut eye = impact + ahead * a + right * r;
    eye.y = sea(eye.x, eye.z) + up;
    let target = DVec3::new(impact.x, sea(impact.x, impact.z) + HIT_LOOK_UP, impact.z);
    (eye, target)
}
