use super::*;

/// The weapon-model key of a torpedo unit (its library file and class).
pub(super) fn torpedo_key(unit: &UnitView) -> String {
    format!("torpedo:{}#{}", unit.model, unit.class)
}

/// The model slot key of a ship of model `path` with deck cargo `cargo` (a slot per hull
/// and cargo model; the cargo hangs in the model, `opensh_assets::cargo`).
pub(super) fn cargo_key(path: &str, cargo: &str) -> String {
    format!("{path}#cargo={cargo}")
}

/// The first day of the stretch of `days` (`opensh_assets::unit::equipment_days`, ascending)
/// that `date` lies in, 0 before them all: units fitted on two days of one stretch carry the
/// same equipment and share a model.
pub(super) fn fit_day(days: &[u32], date: u32) -> u32 {
    match days.partition_point(|&d| d <= date) {
        0 => 0,
        n => days[n - 1],
    }
}

/// The model slot key `key` of a unit fitted for `date` (`YYYYMMDD`; its [`fit_day`]), when
/// that is not the world's: a slot per model and fit, as the `.eqp` picks by date.
pub(super) fn date_key(key: &str, date: u32) -> String {
    format!("{key}#date={date}")
}

/// The weapon-model key of a charge or store.
pub(super) fn weapon_key(name: &str) -> String {
    format!("store:{}", name.to_ascii_lowercase())
}

pub(super) fn push_scene(out: &mut Vec<DrawInstance>, scene: &UploadedScene, transform: Mat4) {
    out.extend(scene.instances.iter().map(|i| DrawInstance {
        transform: transform * i.transform,
        ..*i
    }));
}

/// A model's instances at `transform`, its hull halves hidden; a ship broken in two
/// (`ship`) shows the halves instead of the whole hull, each part with its half. Every
/// instance of the model's own parts keeps its index (the halves come after them), so the
/// propeller ranges stay valid when nothing is skipped.
pub(super) fn push_model(
    out: &mut Vec<DrawInstance>,
    m: &LoadedModel,
    transform: Mat4,
    ship: Option<&crate::sinking::ShipEntry>,
) {
    if m.roles.is_empty() {
        push_scene(out, &m.scene, transform);
        return;
    }
    let broken = ship.filter(|s| s.broken());
    let visual = broken.map(|s| s.visual());
    let halves = visual.as_ref().map(|v| v.half_poses());
    for (d, role) in m.scene.instances.iter().zip(&m.roles) {
        let pose = match (*role, &halves, &visual) {
            (Role::WholeHull, Some(_), _) => continue,
            (Role::Half(h), Some(hp), _) => hp.of(h),
            (Role::Half(_), None, _) => continue,
            (Role::Body { half: Some(h), .. }, Some(hp), _) => hp.of(h),
            (Role::Body { z, .. }, Some(_), Some(v)) => v.part_pose(z),
            _ => transform,
        };
        out.push(DrawInstance {
            transform: pose * d.transform,
            ..*d
        });
    }
}

/// [`push_model`] with the model's propellers turned to shaft angle `angle`; a ship broken
/// in two (`ship`) keeps its screws still at the whole-ship pose.
pub(super) fn push_spinning(
    out: &mut Vec<DrawInstance>,
    m: &LoadedModel,
    transform: Mat4,
    ship: Option<&crate::sinking::ShipEntry>,
    angle: f32,
) {
    let first = out.len();
    push_model(out, m, transform, ship);
    if ship.is_some_and(|s| s.broken()) {
        return;
    }
    for p in &m.propellers {
        // Turn about the hub around the shaft.
        let spin = propeller_spin(p.hub, p.axis, angle * p.sense);
        for i in p.instances.clone() {
            if let (Some(d), Some(rest)) = (out.get_mut(first + i), m.scene.instances.get(i)) {
                d.transform = transform * spin * rest.transform;
            }
        }
    }
}
