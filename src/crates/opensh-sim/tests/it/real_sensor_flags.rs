//! Real-data group `real_sensor_flags`: the six sensor crew-efficiency flags of
//! `data/Cfg/Sensors.cfg` `[SensorParameters]` (`<sensor> uses crew efficiency`) are read as
//! written in every data set, a `true` padded with tabs before its comment included, so the
//! crew's efficiency scales every sensor whose flag is true. `#[ignore]`; roots from
//! `OPENSH_DATA`, `OPENSH_DATA_OAE`, `OPENSH_DATA_GWX` (relative roots resolved against
//! `src/`).

use opensh_formats::ini::{Comments, Ini};
use opensh_sim::crew::CrewSensorSwitches;
use opensh_sim::sensors::library::ElectronicsLibrary;
use opensh_sim::sensors::radar::RadarFamily;
use opensh_sim::sensors::warning::WarningFamily;
use opensh_testkit::data_sets;

/// The six flags' sensors, as the keys name them.
const SENSORS: [&str; 6] = [
    "Visual",
    "Radar",
    "Hydrophone",
    "Sonar",
    "Radar Warning",
    "Radio DF",
];

/// The word written for `key` in the raw text: the value up to its comment, without the
/// blanks around it (`None` when the line is missing or the word is no flag).
fn written(text: &str, key: &str) -> Option<bool> {
    let line = text.lines().find(|l| {
        l.split_once('=')
            .is_some_and(|(k, _)| k.trim().eq_ignore_ascii_case(key))
    })?;
    let value = line.split_once('=')?.1;
    let word = value.split(';').next()?.trim().to_ascii_lowercase();
    match word.as_str() {
        "true" | "yes" | "1" => Some(true),
        "false" | "no" | "0" => Some(false),
        _ => None,
    }
}

#[test]
#[ignore]
fn real_sensor_flags_read_as_written() {
    for (label, vfs) in data_sets() {
        let bytes = vfs.read("data/Cfg/Sensors.cfg").expect("Sensors.cfg");
        let text = String::from_utf8_lossy(&bytes);
        let ini = Ini::parse(&bytes, Comments::Inline);
        let section = ini.section("SensorParameters").expect("[SensorParameters]");
        let mut flags = Vec::new();
        for sensor in SENSORS {
            let key = format!("{sensor} uses crew efficiency");
            let want = written(&text, &key).unwrap_or_else(|| panic!("{label}: {key}"));
            assert_eq!(section.get_bool(&key), Some(want), "{label}: {key}");
            flags.push((sensor, want));
        }
        let flag = |name: &str| flags.iter().find(|(s, _)| *s == name).unwrap().1;
        // The rules that read them take the flag as written.
        let crew = CrewSensorSwitches::load(&vfs);
        assert_eq!(crew.visual, flag("Visual"), "{label}");
        assert_eq!(crew.hydrophone, flag("Hydrophone"), "{label}");
        // The sonar follows the hydrophone's switch (both the radio room's sound man).
        assert_eq!(crew.hydrophone, flag("Sonar"), "{label}");
        assert_eq!(RadarFamily::load(&vfs).uses_crew, flag("Radar"), "{label}");
        let warning = WarningFamily::load(&vfs, &ElectronicsLibrary::default());
        assert_eq!(warning.uses_crew, flag("Radar Warning"), "{label}");
        eprintln!("{label}: {flags:?}");
    }
}
