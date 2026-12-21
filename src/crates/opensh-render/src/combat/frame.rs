use super::*;

/// Derives the frame's particles and lights from the combat state at the state's time.
pub(crate) fn derive(state: &CombatState, density: f32, view: &View) -> Derived {
    let mut d = Derived::default();
    let (now, wind, cam) = (state.time, horizontal(state.wind), view.camera);
    for f in nearest(&state.flashes, |f| f.position, MAX_FLASHES, cam) {
        muzzle(f, now, view, density, wind, &mut d);
    }
    for s in nearest(&state.shells, |s| s.origin.midpoint(s.end), MAX_SHELLS, cam) {
        shell(s, now, view, wind, &mut d);
    }
    for b in nearest(&state.bursts, |b| b.position, MAX_BURSTS, cam) {
        burst(b, now, view, density, wind, &mut d);
    }
    for s in nearest(&state.stores, |s| s.position, MAX_STORES, cam) {
        store(s, view, &mut d);
    }
    for p in nearest(&state.props, |p| p.hub, MAX_PROPS, cam) {
        prop(p, view, &mut d);
    }
    for t in nearest(&state.trails, |t| t.position, MAX_TRAILS, cam) {
        trail(t, now, view, density, wind, &mut d);
    }
    for c in nearest(&state.crashes, |c| c.position, MAX_CRASHES, cam) {
        crash(c, now, view, density, wind, &mut d);
    }
    for b in nearest(&state.beams, |b| b.origin, MAX_BEAMS, cam) {
        beam(b, view, &mut d);
    }
    for s in nearest(&state.star_shells, |s| s.position, MAX_STAR_SHELLS, cam) {
        star_shell(s, view, &mut d);
    }
    d.groups.retain(|g| !g.is_empty());
    d
}

/// A rising star shell's colour (observed: a small greenish-white dot).
const STAR_RISING: Vec3 = Vec3::new(0.80, 1.0, 0.80);
/// A burning star shell's colour (observed: a neutral white glow).
const STAR_BURNING: Vec3 = Vec3::new(1.0, 1.0, 0.97);
/// The burning star shell's halo: its angular diameter (radians). Observed: a soft disc
/// about 130 px across on 768 lines from the bridge, a few km off (*fit*).
const STAR_HALO: f32 = 0.2;
/// Radiance of the rising dot's core (*fit*: a few bright pixels at night exposure).
const STAR_DOT: f32 = 3.0;
/// Radiance of the burning disc (*fit*: its middle about 80/255 grey on a night frame, as
/// observed; it lights the scene through [`STAR_LIGHT`], not through its own glare).
const STAR_GLOW: f32 = 0.0012;
/// Point-light intensity of a burning star shell (the sea and ships under it lit; the wider
/// ambient light is the game's `light_by_flares`). *Our choice.*
const STAR_LIGHT: f32 = 8000.0;

/// A star shell: a small dot with a faint glow while it rises; then a bright core in a
/// large soft halo of fixed angular size, and a light; no smoke.
fn star_shell(s: &StarShell, v: &View, d: &mut Derived) {
    let b = s.burn.clamp(0.0, 1.0);
    let colour = STAR_RISING.lerp(STAR_BURNING, b);
    let dist = (s.position - v.camera).length().max(1.0);
    let lerp = |a: f32, z: f32| a + (z - a) * b;
    // Rising: a small bright dot with a faint glow. Burning: a large soft disc with no
    // hard core (observed: a grey-white blur, its middle not blown out).
    let core = lerp(v.px(s.position, 1.5), v.px(s.position, 6.0)).max(0.5);
    let halo = lerp(v.px(s.position, 6.0), dist * STAR_HALO);
    d.groups.push(vec![
        glow(s.position, core, colour * lerp(STAR_DOT, STAR_GLOW)),
        glow(s.position, halo, colour * lerp(STAR_GLOW * 0.5, STAR_GLOW)),
    ]);
    if b > 0.0 {
        d.lights
            .push(light(s.position, STAR_BURNING, STAR_LIGHT * b));
    }
}

/// Searchlight colour (observed: a bright white lamp and beam; a faint cold tint, *guess*).
const BEAM_COLOR: Vec3 = Vec3::new(0.96, 0.98, 1.0);
/// The lamp's halo: angular diameter (radians). Observed: a bright white disc with a soft
/// halo about 120-140 px across at about 2 km on 768 lines from the bridge, the beam itself
/// pointing aside (*fit*).
const LAMP_HALO: f32 = 0.12;
/// Radiance of the lamp's halo when the beam faces the camera (*fit*: a soft grey-white
/// disc round a small blown-out core, as observed).
const LAMP_GLOW: f32 = 0.005;
/// Distance from the eye the lamp's halo is drawn at (m): nearer than the sea under it.
const LAMP_HALO_NEAR: f32 = 20.0;
/// Half-angle of the beam's cone (radians, about 0.3°, *guess*).
const BEAM_SPREAD: f32 = 0.005;
/// Glow pieces along a beam.
pub(super) const BEAM_PIECES: usize = 48;

/// A searchlight: the lamp's glare, the cone lit in the haze and fading with distance, and
/// a light where it falls on the sea or reaches its end.
fn beam(b: &SearchBeam, v: &View, d: &mut Derived) {
    let dir = b.direction.normalize();
    // Where the beam meets the mean sea, if it points down before its reach.
    let length = if dir.y < -1e-4 {
        ((b.origin.y - v.sea_level) / -dir.y).min(b.reach)
    } else {
        b.reach
    };
    if length < 1.0 {
        return;
    }
    let step = length / BEAM_PIECES as f32;
    // The lamp's own record (cone and colour) where it has one.
    let spread = if b.spread > 0.0 {
        b.spread
    } else {
        BEAM_SPREAD
    };
    let tint = if b.color == Vec3::ZERO {
        BEAM_COLOR
    } else {
        b.color
    };
    // A wider cone spreads the same light over more haze.
    let share = (BEAM_SPREAD / spread).min(1.0);
    // The lamp: a bright core and a large soft halo of fixed angular size, a little
    // stronger when the beam faces the camera.
    let to_eye = (v.camera - b.origin).normalize_or_zero();
    let facing = 0.5 + 0.5 * dir.dot(to_eye).max(0.0);
    let dist = b.origin.distance(v.camera).max(1.0);
    let halo_at = (LAMP_HALO_NEAR / dist).min(1.0);
    let mut g = vec![
        glow(
            b.origin,
            1.2f32.max(v.px(b.origin, 6.0)),
            tint * (30.0 + 30.0 * facing),
        ),
        // The halo drawn near the eye at the same angular size, so the sea in front of a
        // low lamp does not cut it.
        glow(
            v.camera.lerp(b.origin, halo_at),
            halo_at * dist * LAMP_HALO,
            tint * (LAMP_GLOW * facing),
        ),
    ];
    for k in 0..BEAM_PIECES {
        let mid = (k as f32 + 0.5) * step;
        let centre = b.origin + dir * mid;
        let width = (0.8 + 2.0 * spread * mid).max(v.px(centre, 1.5));
        // The haze glows less the farther along (the cone spreads its light).
        let fade = 1.0 / (1.0 + mid / 300.0);
        g.push(streak(
            centre,
            dir * 0.8 * step,
            width,
            tint * 0.12 * fade * share,
        ));
    }
    d.groups.push(g);
    let end = b.origin + dir * length;
    d.lights.push(light(end + Vec3::Y * 2.0, tint, 60.0));
}
