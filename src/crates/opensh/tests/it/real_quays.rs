//! The harbours' quays against the boat's hull on the real data (`#[ignore]`; `OPENSH_DATA`,
//! optionally `OPENSH_DATA_OAE` / `OPENSH_DATA_GWX`): the walls of a real harbour's placed
//! pieces (`opensh::quays`), and the data's Type VIIC driven stern first and bow first into
//! a quay face at 2 and 4 kt: she stops at the face and takes the land rule's damage
//! (`documentation/simulation/collisions.md`, "Quays and piers").
//!
//! Run: `cd src && OPENSH_DATA=../assets/stock OPENSH_DATA_GWX=../assets/gwx cargo test -p
//! opensh --release --test it real_quays -- --ignored --nocapture`.

use std::sync::Arc;
use std::time::Instant;

use glam::{DVec2, DVec3};
use opensh::land::LandData;
use opensh::quays::Quays;
use opensh_core::coords::WorldPos;
use opensh_sim::collision::hull;
use opensh_sim::collision::statics::{StaticSource, Wall};
use opensh_sim::damage::keel;
use opensh_sim::data::UnitCatalog;
use opensh_sim::physics::KNOT;
use opensh_sim::seabed::SeabedSource;
use opensh_sim::{Body, Command, Order, Side, SimEventKind, SimState, UnitKind, step};
use opensh_testkit::fresh_sets as data_sets;
use opensh_vfs::Vfs;

/// The harbour: the career's first base in every set.
const HARBOUR: &str = "Kiel";
const BOAT: &str = "SSTypeVIIC";

/// A quay face for the boat: at least 80 m long, from below her keel (5 m under the sea) to
/// above her casing, with 120 m of open water in front of its middle 80 m.
fn quay_face(walls: &[Wall], facing: Option<DVec2>) -> Option<Wall> {
    quay_faces(walls, facing).into_iter().next()
}

/// Every such face, longest first.
fn quay_faces(walls: &[Wall], facing: Option<DVec2>) -> Vec<Wall> {
    let mut faces: Vec<&Wall> = walls
        .iter()
        .filter(|w| w.a.distance(w.b) >= 80.0 && w.bottom <= -5.0 && (0.5..=8.0).contains(&w.top))
        .filter(|w| facing.is_none_or(|f| w.normal.dot(f) > 0.99))
        .collect();
    faces.sort_by(|x, y| x.a.distance(x.b).total_cmp(&y.a.distance(y.b)).reverse());
    faces
        .into_iter()
        .copied()
        .filter(|f| {
            let mid = (f.a + f.b) / 2.0;
            let along = (f.b - f.a).normalize();
            // Open water: no other wall crosses the strip in front of the face's middle.
            let corners = [
                mid - along * 40.0 + f.normal * 0.5,
                mid + along * 40.0 + f.normal * 0.5,
                mid + along * 40.0 + f.normal * 120.0,
                mid - along * 40.0 + f.normal * 120.0,
            ];
            !walls.iter().any(|w| {
                w != f
                    && (0..4).any(|k| {
                        crosses(w.a, w.b, corners[k], corners[(k + 1) % 4]) || inside(w.a, &corners)
                    })
            })
        })
        .collect()
}

fn crosses(p: DVec2, q: DVec2, r: DVec2, s: DVec2) -> bool {
    let d = |a: DVec2, b: DVec2, c: DVec2| (b - a).perp_dot(c - a);
    (d(p, q, r) > 0.0) != (d(p, q, s) > 0.0) && (d(r, s, p) > 0.0) != (d(r, s, q) > 0.0)
}

fn inside(p: DVec2, quad: &[DVec2; 4]) -> bool {
    (0..4).all(|k| (quad[(k + 1) % 4] - quad[k]).perp_dot(p - quad[k]) >= 0.0)
        || (0..4).all(|k| (quad[(k + 1) % 4] - quad[k]).perp_dot(p - quad[k]) <= 0.0)
}

/// The data's boat 50 m off the face's middle, her stern (`kt` < 0) or bow to it, held at
/// `kt` for 90 s against the quays of `quays`: (first contact speed m/s, contacts, deepest
/// any box reached behind the face (m), gap at the end, integrity lost, damaged
/// compartments).
fn drive(
    vfs: &Vfs,
    catalog: &UnitCatalog,
    quays: &Arc<Quays>,
    face: &Wall,
    kt: f64,
) -> (f64, usize, f64, f64, f64, Vec<usize>, usize) {
    let mut state = SimState::new(5);
    let class = state.add_class(catalog.load(vfs, BOAT).expect("boat"));
    // Away from the face: astern she heads away from it, ahead towards it.
    let away = if kt < 0.0 { face.normal } else { -face.normal };
    let heading = away.x.atan2(-away.y);
    let mid = (face.a + face.b) / 2.0;
    let at = mid + face.normal * 50.0;
    let boat = state.spawn(
        "boat",
        UnitKind::Submarine,
        Side::Axis,
        class,
        true,
        Body {
            position: DVec3::new(at.x, 0.0, at.y),
            heading,
            speed: kt * KNOT,
            ..Body::default()
        },
    );
    opensh_sim::damage::load_equipment(vfs, &mut state, boat).expect("boat equipment");
    keel::equip(vfs, &mut state);
    opensh_sim::fire::equip(vfs, &mut state);
    hull::equip(vfs, &mut state);
    opensh_sim::collision::statics::set_source(&mut state, Some(quays.clone()));
    let orders = [
        Order {
            unit: boat,
            command: Command::Speed(kt * KNOT),
        },
        Order {
            unit: boat,
            command: Command::Course(heading),
        },
    ];
    let mut events = Vec::new();
    step(&mut state, &orders, &mut events);
    let before = state.damage.integrity(boat);
    let shape = state
        .collisions
        .hulls
        .of_class(class)
        .and_then(|d| d.shape.clone())
        .expect("the boat's boxes");
    let mut deepest = f64::NEG_INFINITY;
    for _ in 0..90 * 20 {
        step(&mut state, &[], &mut events);
        let b = state.bodies[boat.index()];
        let f = DVec2::new(b.forward().x, b.forward().z);
        let r = f.perp();
        let o = DVec2::new(b.position.x, b.position.z);
        for bx in &shape.boxes {
            let c = o + r * bx.centre.x - f * bx.centre.z;
            for (u, v) in [(1.0, 1.0), (1.0, -1.0), (-1.0, 1.0), (-1.0, -1.0)] {
                let p = c + f * (u * bx.half.z) + r * (v * bx.half.x);
                deepest = deepest.max((face.a - p).dot(face.normal));
            }
        }
    }
    let contacts: Vec<f64> = events
        .iter()
        .filter_map(|e| match e.kind {
            SimEventKind::SeabedContact { unit, speed, .. } if unit == boat => Some(speed),
            _ => None,
        })
        .collect();
    // The compartments damaged (the crew mends them meanwhile: from the events; stern
    // first).
    let mut damaged: Vec<usize> = events
        .iter()
        .filter_map(|e| match e.kind {
            SimEventKind::CompartmentDamaged { unit, compartment } if unit == boat => {
                Some(usize::from(compartment))
            }
            _ => None,
        })
        .collect();
    damaged.sort_unstable();
    damaged.dedup();
    let d = &state.damage;
    let compartments = d.compartment_views(boat).len();
    (
        contacts.first().copied().unwrap_or(f64::NAN),
        contacts.len(),
        deepest,
        -deepest,
        before - state.damage.integrity(boat),
        damaged,
        compartments,
    )
}

#[test]
#[ignore]
fn real_quays_stop_a_boat_at_the_face() {
    for (label, vfs) in data_sets() {
        let data = LandData::open(&vfs).expect("terrain database");
        let catalog = UnitCatalog::build(&vfs);
        let loc = data
            .locations
            .locations
            .iter()
            .find(|l| !l.on_land && l.file.is_some() && l.name.as_deref() == Some(HARBOUR))
            .expect("the harbour");
        let origin: WorldPos = loc.world();
        let quays = Arc::new(Quays::new(data.clone(), origin));
        let start = Instant::now();
        let mut walls = Vec::new();
        quays.walls_near(0.0, 0.0, 8000.0, &mut walls);
        let built = start.elapsed();
        let face = quay_face(&walls, None).expect("a quay face");
        // For the headless stills (`--campaign --at`, the boat heading north): a face looking
        // north, the boat 45 m north of its middle.
        let floor = opensh::seabed::WorldSeabed::new(data.db.clone(), origin);
        let open = |p: DVec2| floor.depth_at(p.x, p.y).is_some_and(|d| d > 8.0);
        if let Some(f) = quay_faces(&walls, Some(DVec2::new(0.0, -1.0)))
            .into_iter()
            .find(|f| open((f.a + f.b) / 2.0 + f.normal * 10.0))
        {
            let at = (f.a + f.b) / 2.0 + f.normal * 45.0;
            let geo = origin.offset(DVec3::new(at.x, 0.0, at.y)).to_geo();
            println!(
                "{label}: a face looking north, {:.0} m long; 45 m off its middle: {:.6}N {:.6}E",
                f.a.distance(f.b),
                geo.lat,
                geo.lon
            );
        }
        println!(
            "{label}: {HARBOUR}: {} walls within 8 km, built in {built:.2?}; the face {:.0} m \
             long at ({:.0}, {:.0}) facing {:.0}°, from {:.1} to {:.1} m",
            walls.len(),
            face.a.distance(face.b),
            (face.a.x + face.b.x) / 2.0,
            (face.a.y + face.b.y) / 2.0,
            face.normal.x.atan2(-face.normal.y).to_degrees(),
            face.bottom,
            face.top
        );
        assert!(walls.len() > 100, "{label}: {} walls", walls.len());
        let mut losses = Vec::new();
        for kt in [-2.0, -4.0, 2.0, 4.0] {
            let (first, n, deepest, _gap, lost, damaged, compartments) =
                drive(&vfs, &catalog, &quays, &face, kt);
            // The harbour works' rule (6.18 (A), round 9): ½·v²·(1 − e²) × 10 per kg, e the
            // fixed 0.4 (not her `Rebound`).
            let figure = 0.5 * first * first * (1.0 - 0.4f64.powi(2)) * 10.0;
            println!(
                "  {kt:+} kt: {n} contacts, first at {first:.2} m/s (figure {figure:.1}), \
                 deepest {deepest:.2} m behind the face, integrity lost {lost:.3}, \
                 compartments damaged {damaged:?} of {compartments} (stern first)"
            );
            assert!(
                (first - kt.abs() * KNOT).abs() < 0.4,
                "{label} {kt}: {first}"
            );
            assert!(deepest < 0.15, "{label} {kt}: {deepest} m behind the face");
            assert!(lost > 0.0 && figure > 0.1, "{label} {kt}: {lost}");
            // The struck end: stern first only after compartments, bow first only forward
            // ones. The blow reaches a room only within 5 m of the contact (whole within 1 m,
            // a sixteenth at 5 m, 6.18 (A), round 9), so a room whose box ends further from
            // the tip than that takes nothing (the boat's after room, 5.8–6.6 m from her
            // stern tip in the three sets) and the hull alone takes the blow.
            let after = damaged.iter().all(|&c| c < compartments / 2);
            let fore = damaged.iter().all(|&c| c >= compartments / 2);
            assert!(
                if kt < 0.0 { after } else { fore },
                "{label} {kt}: {damaged:?}"
            );
            losses.push(lost);
        }
        assert!(
            losses[1] > losses[0] && losses[3] > losses[2],
            "{label}: {losses:?}"
        );
    }
}
