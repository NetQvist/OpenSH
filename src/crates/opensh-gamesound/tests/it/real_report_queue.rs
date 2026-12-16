//! Real-data tests of the crew's waiting lists (`documentation/game/sound.md`, "Voice
//! lines"): every set's six message files are read, each report's `Priority` and `Timeout`
//! as the bytes give them, the timeout taken as game minutes; the packs' values differ
//! from stock's. Roots from `OPENSH_DATA` (`_OAE`, `_GWX`).

use std::collections::BTreeMap;

use opensh_audio::speech::MESSAGE_FILES;
use opensh_audio::{MessageTable, SoundFiles};
use opensh_gamesound::speech::Report;

/// `(file code, MsgId)` → `(Priority, Timeout)` straight from the files' lines (a reading
/// of its own, not the table's parser).
fn raw_entries(files: &dyn SoundFiles) -> BTreeMap<(String, u32), (u8, f32)> {
    let mut out = BTreeMap::new();
    for (code, _) in MESSAGE_FILES {
        let path = format!("data/Cfg/Message_{code}.cfg");
        let bytes = files
            .read(&path)
            .unwrap_or_else(|| panic!("{path} is missing"));
        let text = opensh_formats::text::decode_cp1252(&bytes);
        for section in text.split('[').skip(1) {
            let value = |key: &str| {
                section.lines().find_map(|l| {
                    let l = l.split(';').next()?.trim();
                    let (k, v) = l.split_once('=')?;
                    (k.trim() == key).then(|| v.trim().to_string())
                })
            };
            let Some(id) = value("MsgId").and_then(|v| v.parse().ok()) else {
                continue;
            };
            let priority = value("Priority")
                .and_then(|v| v.parse().ok())
                .expect("Priority");
            let timeout = value("Timeout")
                .and_then(|v| v.parse().ok())
                .expect("Timeout");
            out.insert((code.to_string(), id), (priority, timeout));
        }
    }
    out
}

#[test]
#[ignore]
fn real_report_queue_reads_every_message_file() {
    let sets = opensh_testkit::data_sets();
    let mut by_set = Vec::new();
    for (label, vfs) in &sets {
        let raw = raw_entries(vfs.as_ref());
        let table = MessageTable::load(vfs.as_ref());
        assert_eq!(table.len(), raw.len(), "[{label}] every entry read");
        for ((code, id), (priority, timeout)) in &raw {
            let m = table
                .get(code, *id)
                .unwrap_or_else(|| panic!("[{label}] {code} #{id}"));
            assert_eq!(
                (m.priority, m.timeout),
                (*priority, *timeout),
                "[{label}] {code} #{id}"
            );
        }
        // A report the data lists waits its `Timeout` in game minutes.
        let critical = Report::Flooding(2).priority(&table);
        let m = table
            .find("CH", "We_have_critical_flooding_sir")
            .expect("the chief's critical flooding");
        assert_eq!(critical, (m.priority, m.timeout * 60.0), "[{label}]");
        let timeouts: std::collections::BTreeSet<u32> = raw.values().map(|v| v.1 as u32).collect();
        println!(
            "[{label}] {} reports in {} files, timeouts {timeouts:?} game minutes",
            raw.len(),
            MESSAGE_FILES.len()
        );
        by_set.push((*label, raw));
    }
    // The packs' values are their own (read, not copied from stock).
    if let Some((_, stock)) = by_set.iter().find(|(l, _)| *l == "stock") {
        for (label, raw) in by_set.iter().filter(|(l, _)| *l != "stock") {
            let differ = raw
                .iter()
                .filter(|(k, v)| stock.get(*k) != Some(*v))
                .count();
            println!("[{label}] {differ} reports differ from stock");
            assert!(differ > 0, "[{label}] the pack's values differ from stock");
        }
    }
}
