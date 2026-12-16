use super::*;

/// A propeller of a model: its instances in the uploaded scene and the hub and shaft it
/// turns about.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Propeller {
    pub(super) instances: Range<usize>,
    /// Hub (model space).
    pub(super) hub: Vec3,
    /// Shaft axis (model space, unit, pointing aft).
    pub(super) axis: Vec3,
    /// Blade length (m).
    pub(super) radius: f32,
    /// +1 or −1: the port screw of a twin-screw ship turns the other way.
    pub(super) sense: f32,
}

/// A propeller node's turning geometry in model space.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PropellerAxis {
    /// Node index.
    pub node: usize,
    /// Hub: the node's origin (the stock screws are pivoted at their hub), else the centroid
    /// of its vertices.
    pub hub: Vec3,
    /// Shaft axis: the node's Z axis, pointing aft (+Z); the stock boats' shafts are toed
    /// out by about 3°, some ships' inclined by about 3.6°. Aircraft (`helix`): model Z.
    pub axis: Vec3,
    /// Blade radius (m): the farthest vertex from the shaft line.
    pub radius: f32,
    /// +1 / −1 (port screw `…_l` / `… l` / `…_L0…`: −1).
    pub sense: f32,
    /// The centre of the node's bounding box (the pivot OpenSH used before; it lies off
    /// the hub because the node includes the shaft and the blades are not symmetric).
    pub bounds_centre: Vec3,
}

/// A node name for matching: lower case, trimmed, spaces as `_`.
pub(super) fn propeller_name(name: &str) -> String {
    name.trim().to_ascii_lowercase().replace(' ', "_")
}

pub(super) fn is_propeller_node(name: &str) -> bool {
    (name.contains("propeller") || name.contains("helix")) && !name.starts_with("aud_")
}

/// The propeller nodes of a model with their hub and shaft axis: nodes whose name contains
/// `propeller` (the stock screws, e.g. `…_propeller_L`/`_R`, `…_PROPELLER L`; `aud_…`
/// sound anchors excluded) or `helix` (aircraft: the drawn blur disc `…fake_helix…`).
/// A matching node with a matching node below it (a shaft bracket such as
/// `…_sup_propellerL` holding `…_propeller_L`) is not a screw and is skipped.
pub fn propeller_axes(model: &Model) -> Vec<PropellerAxis> {
    let names: Vec<String> = model
        .nodes
        .iter()
        .map(|n| propeller_name(&n.name))
        .collect();
    let matching: Vec<usize> = (0..model.nodes.len())
        .filter(|&i| is_propeller_node(&names[i]))
        .collect();
    let mut out = Vec::new();
    for &i in &matching {
        if matching
            .iter()
            .any(|&j| j != i && model.is_descendant(j, i))
        {
            continue;
        }
        let Some(opensh_core::bounds::Aabb { min, max }) = model.subtree_bounds(i) else {
            continue;
        };
        let name = &names[i];
        let mut pts: Vec<Vec3> = Vec::new();
        let mut own: Option<Mat4> = None;
        for p in model
            .parts
            .iter()
            .filter(|p| model.is_descendant(p.node, i))
        {
            if p.node == i {
                own = Some(p.transform);
            }
            pts.extend(
                p.mesh
                    .positions
                    .iter()
                    .map(|&v| p.transform.transform_point3(v)),
            );
        }
        if pts.is_empty() {
            continue;
        }
        let centroid = pts.iter().copied().sum::<Vec3>() / pts.len() as f32;
        let aircraft = name.contains("helix");
        let (hub, axis) = match own {
            Some(m) if !aircraft => {
                let z = m.z_axis.truncate().normalize_or_zero();
                let z = if z == Vec3::ZERO {
                    Vec3::Z
                } else if z.z < 0.0 {
                    -z
                } else {
                    z
                };
                (m.w_axis.truncate(), z)
            }
            _ if aircraft => (0.5 * (min + max), Vec3::Z),
            _ => (centroid, Vec3::Z),
        };
        let radius = pts
            .iter()
            .map(|p| (*p - hub).reject_from_normalized(axis).length())
            .fold(0.0, f32::max);
        let sense = if name.ends_with("_l") || name.contains("_l0") {
            -1.0
        } else {
            1.0
        };
        out.push(PropellerAxis {
            node: i,
            hub,
            axis,
            radius,
            sense,
            bounds_centre: 0.5 * (min + max),
        });
    }
    out
}

/// Propeller parts of a model ([`propeller_axes`]) with their scene instances. With
/// `contra` (a torpedo's two screws on one shaft) both turn about the body's axis: model Z
/// through the centre of the model's bounds across (the torpedo screws' node origins lie
/// off the shaft, `notes/content/units/weapon-models.md`), at the screw's own bounds' centre
/// along; a screw whose node name ends in `2` (`…_propeller02`) turns the other way.
pub(super) fn propellers(model: &Model, parts: &[Range<usize>], contra: bool) -> Vec<Propeller> {
    let mut out = Vec::new();
    let body = model.bounds().map_or(Vec3::ZERO, |b| 0.5 * (b.min + b.max));
    for a in propeller_axes(model) {
        let (hub, axis, sense) = if contra {
            let second = model.nodes[a.node].name.trim_end().ends_with('2');
            let hub = Vec3::new(body.x, body.y, a.bounds_centre.z);
            (hub, Vec3::Z, if second { -1.0 } else { 1.0 })
        } else {
            (a.hub, a.axis, a.sense)
        };
        for (p, range) in model.parts.iter().zip(parts) {
            if model.is_descendant(p.node, a.node) && !range.is_empty() {
                out.push(Propeller {
                    instances: range.clone(),
                    hub,
                    axis,
                    radius: a.radius,
                    sense,
                });
            }
        }
    }
    out
}

/// The turn of a propeller by `angle` (radians) about its shaft through the hub.
pub(super) fn propeller_spin(hub: Vec3, axis: Vec3, angle: f32) -> Mat4 {
    Mat4::from_translation(hub) * Mat4::from_axis_angle(axis, angle) * Mat4::from_translation(-hub)
}
