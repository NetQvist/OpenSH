//! The breathing-air model of each data set on the real data (`opensh::profile::air_model`,
//! ADR 0019; `opensh_sim::supplies`; `documentation/simulation/supplies.md`, "Supplies"): stock's CO2
//! build-up, the OAE and GWX oxygen timelines (renewable air to 17 %, then the bottles) for
//! the data's Type VIIC with its roster crew. `#[ignore]`; `OPENSH_DATA`, `OPENSH_DATA_OAE`,
//! `OPENSH_DATA_GWX` (relative roots against `src/`). Run with
//! `cargo test -p opensh --release --test real_supplies -- --ignored --nocapture`.

use std::path::PathBuf;

use glam::DVec3;

use opensh::profile::{CompressionLimits, load_tuning};
use opensh_app::profile::{self, ProfileId, ProfileSettings};
use opensh_sim::data::UnitCatalog;
use opensh_sim::supplies::atmosphere::{
    O2_BOTTLED, O2_NORMAL, OXYGEN_BOTTLED_HOURS, OXYGEN_RENEWABLE_HOURS, REF_CREW, STOCK_CO2_HOURS,
};
use opensh_sim::supplies::{AirModel, Atmosphere};
use opensh_sim::{
    Body, Command, Order, Realism, Side, SimEvent, SimState, TICKS_PER_SECOND, UnitId, UnitKind,
    step,
};
use opensh_vfs::Vfs;

fn root(var: &str) -> Option<PathBuf> {
    let root = PathBuf::from(std::env::var_os(var)?);
    Some(if root.is_relative() {
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../..")
            .join(root)
    } else {
        root
    })
}

fn run(s: &mut SimState, orders: &[Order], seconds: f64) {
    let mut events: Vec<SimEvent> = Vec::new();
    step(s, orders, &mut events);
    for _ in 1..(seconds * TICKS_PER_SECOND as f64) as usize {
        events.clear();
        step(s, &[], &mut events);
    }
}

/// The data set's VIIC with its crew at 50 m keel, stopped, with the set's tuning; the air
/// after an hour from `start`, and the men aboard.
fn hour_dived(vfs: &Vfs, model: AirModel, start: Atmosphere) -> (Atmosphere, f64) {
    let catalog = UnitCatalog::build(vfs);
    let class = catalog.load(vfs, "SSTypeVIIC").expect("Type VIIC");
    let mut s = SimState::new(5);
    let c = s.add_class(class);
    let id: UnitId = s.spawn(
        "u",
        UnitKind::Submarine,
        Side::Axis,
        c,
        true,
        Body {
            position: DVec3::new(0.0, -45.0, 0.0),
            ..Body::default()
        },
    );
    opensh_sim::crew::load_player_crew(vfs, &mut s, 0).expect("crew");
    let men = s.crew.get(id).map_or(REF_CREW, |c| {
        c.members
            .iter()
            .filter(|m| m.alive() && m.compartment.is_some())
            .count() as f64
    });
    s.physics.set_crew_orders(false);
    s.set_realism(Realism::realistic());
    s.tuning.air = model;
    s.supplies.set_atmosphere(id, start);
    let hold = Order {
        unit: id,
        command: Command::Depth(50.0),
    };
    run(&mut s, &[hold], 3600.0);
    (s.supplies.atmosphere(id), men)
}

fn check(var: &str, expected: ProfileId) {
    let Some(root) = root(var) else {
        eprintln!("skipped: {var} not set");
        return;
    };
    let vfs = Vfs::new([root]).expect("data root readable");
    let p = profile::detect(&vfs);
    assert_eq!(p.id, expected);
    let settings = ProfileSettings::built_in(p.id);
    let limits = CompressionLimits::load(&vfs, &settings);
    let model = load_tuning(&vfs, &settings, &limits).air;
    println!("{var}: {model:?}");
    // The VIIC's volume is the reference's in all three sets; the rate scales with the crew.
    let (a, men) = hour_dived(&vfs, model, Atmosphere::default());
    let crew = men / REF_CREW;
    match (expected, model) {
        (ProfileId::Stock, AirModel::Co2 { hours }) => {
            assert_eq!(hours, STOCK_CO2_HOURS);
            let to_limit = 1.0 / a.co2;
            println!("{var}: {men} men, CO2 limit after {to_limit:.1} h");
            let want = STOCK_CO2_HOURS / crew;
            assert!(
                (to_limit - want).abs() < 0.01 * want,
                "{to_limit} vs {want}"
            );
        }
        (ProfileId::Oae | ProfileId::Gwx, AirModel::Oxygen { .. }) => {
            let (renewable, bottled) = if expected == ProfileId::Oae {
                (3.5, 1.0)
            } else {
                (2.0, 2.5)
            };
            let to17 = (O2_NORMAL - O2_BOTTLED) / (O2_NORMAL - a.oxygen);
            let (b, _) = hour_dived(
                &vfs,
                model,
                Atmosphere {
                    oxygen: O2_BOTTLED,
                    ..Atmosphere::default()
                },
            );
            let bottles = 1.0 / (1.0 - b.bottled);
            println!("{var}: {men} men, 17 % after {to17:.1} h, then bottles {bottles:.1} h");
            let want17 = OXYGEN_RENEWABLE_HOURS * renewable / crew;
            let want_bottles = OXYGEN_BOTTLED_HOURS * bottled / crew;
            assert!((to17 - want17).abs() < 0.01 * want17, "{to17} vs {want17}");
            assert!(
                (bottles - want_bottles).abs() < 0.01 * want_bottles,
                "{bottles} vs {want_bottles}"
            );
        }
        other => panic!("{var}: unexpected air model {other:?}"),
    }
}

#[test]
#[ignore = "needs OPENSH_DATA"]
fn real_supplies_stock_co2() {
    check("OPENSH_DATA", ProfileId::Stock);
}

#[test]
#[ignore = "needs OPENSH_DATA_OAE"]
fn real_supplies_oae_oxygen() {
    check("OPENSH_DATA_OAE", ProfileId::Oae);
}

#[test]
#[ignore = "needs OPENSH_DATA_GWX"]
fn real_supplies_gwx_oxygen() {
    check("OPENSH_DATA_GWX", ProfileId::Gwx);
}
