use super::*;
use glam::Vec4;

#[test]
fn fly_matches_orbit_and_moves() {
    let orbit = Orbit {
        target: Vec3::new(1.0, 2.0, 3.0),
        yaw: 0.7,
        pitch: 0.4,
        distance: 10.0,
        fov_y: DEFAULT_FOV_Y,
    };
    let a = orbit.camera(5.0);
    let mut fly = FlyCamera::from_orbit(&orbit);
    let b = fly.camera(a.near, a.far);
    assert!(approx(a.position, b.position));
    assert!(approx(a.forward(), b.forward()));
    assert!(approx(a.rotation * Vec3::Y, b.rotation * Vec3::Y));
    let back = fly.to_orbit(10.0);
    assert!(approx(back.target, orbit.target));
    // Yaw 0, level: forward is −Z, right is +X; positive yaw turns left (towards −X).
    fly.yaw = 0.0;
    fly.pitch = 0.0;
    fly.position = Vec3::ZERO;
    fly.translate(2.0, 3.0, 1.0);
    assert!(approx(fly.position, Vec3::new(3.0, 1.0, -2.0)));
    fly.look(0.1, 0.0);
    assert!(fly.forward().x < 0.0);
    fly.look(0.0, 10.0);
    assert_eq!(fly.pitch, MAX_PITCH);
}

#[test]
fn ray_projects_back_to_its_screen_point() {
    let c = Camera::look_at(Vec3::new(1.0, 2.0, 5.0), Vec3::ZERO, 0.8, 0.1, 100.0);
    assert!(approx(c.ray(0.0, 0.0, 1.5), c.forward()));
    let p = c.position + c.ray(0.4, -0.3, 1.5) * 10.0;
    let clip = c.view_projection(1.5) * p.extend(1.0);
    assert!((clip.x / clip.w - 0.4).abs() < 1e-4);
    assert!((clip.y / clip.w + 0.3).abs() < 1e-4);
}

fn approx(a: Vec3, b: Vec3) -> bool {
    (a - b).abs().max_element() < 1e-4
}

#[test]
fn look_at_orientation() {
    let c = Camera::look_at(
        Vec3::new(0.0, 0.0, 5.0),
        Vec3::ZERO,
        DEFAULT_FOV_Y,
        0.1,
        100.0,
    );
    assert!(approx(c.forward(), Vec3::NEG_Z));
    assert!(approx(c.rotation * Vec3::Y, Vec3::Y));
    let c = Camera::look_at(
        Vec3::new(5.0, 0.0, 0.0),
        Vec3::ZERO,
        DEFAULT_FOV_Y,
        0.1,
        100.0,
    );
    assert!(approx(c.forward(), Vec3::NEG_X));
    // Straight down still gives a valid orientation.
    let c = Camera::look_at(
        Vec3::new(0.0, 5.0, 0.0),
        Vec3::ZERO,
        DEFAULT_FOV_Y,
        0.1,
        100.0,
    );
    assert!(approx(c.forward(), Vec3::NEG_Y));
}

#[test]
fn reverse_z_depth() {
    let c = Camera::look_at(Vec3::ZERO, Vec3::NEG_Z, DEFAULT_FOV_Y, 0.5, 100.0);
    let vp = c.view_projection(16.0 / 9.0);
    let depth = |z: f32| {
        let p = vp * Vec4::new(0.0, 0.0, z, 1.0);
        p.z / p.w
    };
    assert!((depth(-0.5) - 1.0).abs() < 1e-5, "near → 1");
    assert!(depth(-100.0).abs() < 1e-5, "far → 0");
    assert!(depth(-1.0) > depth(-2.0), "closer is greater");
}

#[test]
fn right_is_positive_x_on_screen() {
    let c = Camera::look_at(
        Vec3::new(0.0, 0.0, 5.0),
        Vec3::ZERO,
        DEFAULT_FOV_Y,
        0.1,
        100.0,
    );
    let p = c.view_projection(1.0) * Vec4::new(1.0, 1.0, 0.0, 1.0);
    assert!(p.x / p.w > 0.0 && p.y / p.w > 0.0);
}

#[test]
fn orbit_yaw_and_pitch() {
    let o = Orbit {
        target: Vec3::ZERO,
        yaw: 0.0,
        pitch: 0.0,
        distance: 2.0,
        fov_y: DEFAULT_FOV_Y,
    };
    assert!(approx(o.eye(), Vec3::new(0.0, 0.0, 2.0)));
    let o = Orbit {
        yaw: std::f32::consts::FRAC_PI_2,
        ..o
    };
    assert!(approx(o.eye(), Vec3::new(2.0, 0.0, 0.0)));
    let o = Orbit {
        pitch: std::f32::consts::FRAC_PI_2,
        ..o
    };
    assert!(
        o.eye().y > 1.99 && o.eye().y < 2.0,
        "pitch clamped below 90°"
    );
}

#[test]
fn rotate_and_zoom_clamp() {
    let mut o = Orbit {
        target: Vec3::ZERO,
        yaw: 0.0,
        pitch: 0.0,
        distance: 2.0,
        fov_y: DEFAULT_FOV_Y,
    };
    o.rotate(-1.0, 10.0);
    assert!(o.yaw > 0.0 && o.pitch == MAX_PITCH);
    o.zoom(0.0);
    assert_eq!(o.distance, 0.05);
}

#[test]
fn orbit_drag_pans_the_view_with_the_mouse() {
    let o = Orbit {
        target: Vec3::ZERO,
        yaw: 0.3,
        pitch: 0.2,
        distance: 10.0,
        fov_y: DEFAULT_FOV_Y,
    };
    let forward = |o: &Orbit| (o.target - o.eye()).normalize();
    // Looking from above: a turn to the left is anticlockwise (right × forward up).
    let f0 = forward(&o);
    let mut left = o;
    left.drag(-20.0, 0.0, 0.01);
    assert!(f0.cross(forward(&left)).y > 0.0, "left drag pans left");
    let mut right = o;
    right.drag(20.0, 0.0, 0.01);
    assert!(f0.cross(forward(&right)).y < 0.0, "right drag pans right");
    let mut up = o;
    up.drag(0.0, -20.0, 0.01);
    assert!(forward(&up).y > f0.y, "up drag looks up");
    // The fly camera alike.
    let fly = FlyCamera::from_orbit(&o);
    let f0 = fly.forward();
    let mut left = fly;
    left.drag(-20.0, 0.0, 0.01);
    assert!(
        f0.cross(left.forward()).y > 0.0,
        "fly: left drag turns left"
    );
    let mut up = fly;
    up.drag(0.0, -20.0, 0.01);
    assert!(up.forward().y > f0.y, "fly: up drag looks up");
}

#[test]
fn framing_fits_sphere() {
    let b = Aabb::new(Vec3::splat(-1.0), Vec3::splat(1.0));
    let r = b.radius();
    for aspect in [4.0 / 3.0, 16.0 / 9.0, 21.0 / 9.0, 0.5] {
        let o = Orbit::frame(b, 0.3, 0.4, DEFAULT_FOV_Y, aspect);
        let cam = o.camera(r);
        let vp = cam.view_projection(aspect);
        // Corners of the box project inside the viewport and depth range.
        for i in 0..8 {
            let c = Vec3::new(
                if i & 1 == 0 { -1.0 } else { 1.0 },
                if i & 2 == 0 { -1.0 } else { 1.0 },
                if i & 4 == 0 { -1.0 } else { 1.0 },
            );
            let p = vp * c.extend(1.0);
            let n = p.truncate() / p.w;
            assert!(n.x.abs() <= 1.0 && n.y.abs() <= 1.0, "{aspect}: {n}");
            assert!(n.z > 0.0 && n.z < 1.0);
        }
    }
}
