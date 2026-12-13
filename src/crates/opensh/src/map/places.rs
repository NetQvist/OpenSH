//! The named places on the navigation map: the campaign's naval bases, else the
//! harbours of `Locations.cfg`.

use opensh_core::coords::GeoPos;
use opensh_vfs::Vfs;

/// A named place on the chart.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Place {
    pub(super) name: String,
    pub(super) pos: GeoPos,
    /// An enemy port (its name in red).
    pub(super) enemy: bool,
}

/// The campaign's land layer (naval bases and their sides).
pub(super) const LAND_LAYER: &str = "data/Campaigns/Campaign/Campaign_LND.mis";
/// A naval base this close to a harbour of `Locations.cfg` gives the harbour its side
/// (degrees; *ours*).
pub(super) const BASE_RADIUS_DEG: f64 = 0.3;

/// The naval bases active at `start` (name, place, enemy): the campaign's land layer bases,
/// those of side 0 being the enemy's (`Origin` British, American, Canadian, Russian ...;
/// German bases are side 2). As observed, the navigation map's ports are these bases, under
/// their names there: Dover and Southend in red, Wilhelmshaven, Hamburg, Kiel, Flensburg and
/// Kristiansand in blue.
pub(super) fn naval_bases(
    vfs: &Vfs,
    start: opensh_core::astro::UtcDateTime,
) -> Vec<(String, GeoPos, bool)> {
    let Ok(bytes) = vfs.read(LAND_LAYER) else {
        return Vec::new();
    };
    let Ok(layer) = opensh_campaign::layers::parse_layer(&bytes, opensh_campaign::Layer::Land)
    else {
        return Vec::new();
    };
    let now = opensh_campaign::CampaignTime::from_ymd_hm(
        start.year,
        u32::from(start.month),
        u32::from(start.day),
        u32::from(start.hour),
        u32::from(start.minute),
    );
    let mpd = opensh_core::coords::METRES_PER_DEGREE;
    layer
        .groups
        .iter()
        .flat_map(|g| g.units.iter())
        .filter(|u| u.unit.class.eq_ignore_ascii_case("NavalBase"))
        .filter(|u| now.is_none_or(|t| u.extras.window.contains(t)))
        .map(|u| {
            (
                u.unit.name.clone(),
                GeoPos::new(u.unit.long / mpd, u.unit.lat / mpd, 0.0),
                u.unit.side == 0,
            )
        })
        .collect()
}

/// The harbours of `Locations.cfg` shown on the map (the fallback when the data has no
/// campaign land layer), one label per name; `bases` (name-less base places and sides) colour
/// the enemy's: the nearest base within [`BASE_RADIUS_DEG`].
pub(super) fn location_places(vfs: &Vfs, bases: &[(GeoPos, bool)]) -> Vec<Place> {
    let Some(l) = opensh_world::Locations::open(vfs)
        .inspect_err(|e| tracing::warn!("map: no locations: {e}"))
        .ok()
    else {
        return Vec::new();
    };
    let mut seen = std::collections::HashSet::new();
    l.locations
        .into_iter()
        .filter(|l| l.show_on_map && !l.on_land)
        .filter_map(|l| {
            let name = l.name?;
            let enemy = bases
                .iter()
                .map(|(p, e)| ((p.lon - l.pos.lon).hypot(p.lat - l.pos.lat), *e))
                .filter(|(d, _)| *d < BASE_RADIUS_DEG)
                .min_by(|a, b| a.0.total_cmp(&b.0))
                .is_some_and(|(_, e)| e);
            seen.insert(name.to_ascii_lowercase()).then_some(Place {
                name,
                pos: l.pos,
                enemy,
            })
        })
        .collect()
}
