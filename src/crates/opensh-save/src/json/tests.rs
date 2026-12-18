//! Exact round trips, in-place loading and errors of the JSON values.

use std::collections::{BTreeMap, HashMap, VecDeque};
use std::sync::Arc;

use serde::{Deserialize, Serialize};

use super::*;

#[derive(Debug, Default, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
struct Inner {
    a: f64,
    list: Vec<u32>,
    /// Set by the rebuild, never saved.
    #[serde(skip)]
    table: u32,
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Serialize, Deserialize)]
enum Mode {
    #[default]
    Idle,
    Run,
}

#[derive(Debug, Default, Clone, PartialEq, Serialize, Deserialize)]
enum Course {
    #[default]
    Straight,
    Turn {
        rate: f64,
        left: bool,
    },
    Hold(f32),
}

#[derive(
    Debug, Default, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize,
)]
struct Id(u32);

#[derive(Debug, Default, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
struct Outer {
    x: f64,
    flag: bool,
    name: String,
    shared: Arc<str>,
    inner: Inner,
    rows: Vec<Inner>,
    maybe: Option<Inner>,
    none: Option<f64>,
    mode: Mode,
    course: Course,
    id: Id,
    pair: (u8, i64),
    map: BTreeMap<String, f32>,
    hash: HashMap<Id, f64>,
    pairs: HashMap<(Id, Id), u8>,
    queue: VecDeque<u16>,
    arr: [f64; 3],
    f: f32,
    #[serde(skip)]
    cache: u32,
}

fn sample() -> Outer {
    Outer {
        x: 0.1 + 0.2,
        flag: true,
        name: "Type VIIC".into(),
        shared: "Type271".into(),
        inner: Inner {
            a: f64::NEG_INFINITY,
            list: vec![3, 1, 4],
            table: 0,
        },
        rows: vec![
            Inner {
                a: -0.0,
                ..Inner::default()
            },
            Inner {
                a: 1e-300,
                list: vec![9],
                table: 0,
            },
        ],
        maybe: Some(Inner {
            a: f64::INFINITY,
            ..Inner::default()
        }),
        none: None,
        mode: Mode::Run,
        course: Course::Turn {
            rate: 0.25,
            left: true,
        },
        id: Id(7),
        pair: (255, -9),
        map: [("b".to_string(), 0.5), ("a".to_string(), f32::MAX)].into(),
        hash: (0..40)
            .map(|i| (Id(i * 7 % 41), f64::from(i) / 3.0))
            .collect(),
        pairs: [((Id(1), Id(2)), 3), ((Id(10), Id(0)), 4)].into(),
        queue: [5, 6].into(),
        arr: [1.0, 2.0, std::f64::consts::PI],
        f: 0.1,
        cache: 99,
    }
}

fn bits(o: &Outer) -> Vec<u64> {
    let mut v = vec![o.x.to_bits(), o.inner.a.to_bits()];
    v.extend(o.rows.iter().map(|r| r.a.to_bits()));
    v.extend(o.arr.iter().map(|a| a.to_bits()));
    v
}

#[test]
fn round_trip_is_exact_through_text() {
    let a = sample();
    let text = to_text(&to_value(&a));
    let back: Outer = from_value(&serde_json::from_str(&text).unwrap()).unwrap();
    let mut expect = a.clone();
    expect.cache = 0;
    assert_eq!(back, expect);
    assert_eq!(bits(&back), bits(&a));
    // A second save of the loaded state is byte-identical (sorted keys, the same numbers).
    assert_eq!(to_text(&to_value(&back)), text);
    assert!(text.contains("\"a\": \"-inf\""), "{text}");
    assert!(text.contains("\"f\": 0.1,"), "{text}");
    assert!(text.contains("\"[1,2]\": 3"), "{text}");
}

#[test]
fn hash_maps_write_the_same_text_every_time() {
    let a = sample();
    let mut b = sample();
    let mut entries: Vec<(Id, f64)> = a.hash.iter().map(|(k, v)| (*k, *v)).collect();
    entries.reverse();
    b.hash = entries.into_iter().collect();
    b.hash.reserve(1000);
    assert_eq!(to_text(&to_value(&a)), to_text(&to_value(&b)));
}

#[test]
fn loading_in_place_keeps_unsaved_fields() {
    let a = sample();
    let v = to_value(&a);
    let mut b = Outer {
        cache: 5,
        inner: Inner {
            table: 11,
            ..Inner::default()
        },
        rows: vec![
            Inner {
                table: 1,
                ..Inner::default()
            },
            Inner {
                table: 2,
                ..Inner::default()
            },
            Inner {
                table: 3,
                ..Inner::default()
            },
        ],
        ..Outer::default()
    };
    load_into(&mut b, &v).unwrap();
    assert_eq!(b.cache, 5, "a skipped field keeps its value");
    assert_eq!(b.inner.table, 11, "in a record below too");
    assert_eq!(b.rows.len(), 2, "a list is cut to the saved length");
    assert_eq!(
        (b.rows[0].table, b.rows[1].table),
        (1, 2),
        "its items load in place"
    );
    let mut expect = a;
    expect.cache = 5;
    expect.inner.table = 11;
    expect.rows[0].table = 1;
    expect.rows[1].table = 2;
    assert_eq!(b, expect);
    // A longer saved list grows with fresh items.
    let mut c = Outer::default();
    load_into(&mut c, &v).unwrap();
    assert_eq!(c.rows.len(), 2);
}

#[test]
fn missing_keys_take_their_default_and_unknown_are_ignored() {
    let mut v = to_value(&sample());
    let obj = v.as_object_mut().unwrap();
    obj.remove("name");
    obj.insert("from_a_later_build".into(), serde_json::json!([1, 2]));
    let back: Outer = from_value(&v).unwrap();
    assert_eq!(back.name, "");
    assert_eq!(back.x, sample().x);
}

#[test]
fn bad_values_name_their_path() {
    let mut v = to_value(&sample());
    v["rows"][1]["list"][0] = serde_json::json!("many");
    let e = from_value::<Outer>(&v).unwrap_err();
    assert_eq!(e.path, "rows[1].list[0]");
    assert!(
        e.message.starts_with("invalid type: string \"many\""),
        "{e}"
    );
    let mut v = to_value(&sample());
    v["mode"] = serde_json::json!("Flying");
    let e = from_value::<Outer>(&v).unwrap_err().to_string();
    assert!(e.starts_with("mode: unknown variant `Flying`"), "{e}");
}

#[test]
fn variants_and_options() {
    for c in [
        Course::Straight,
        Course::Hold(-2.5),
        Course::Turn {
            rate: 1.0 / 3.0,
            left: false,
        },
    ] {
        let v = to_value(&c);
        assert_eq!(from_value::<Course>(&v).unwrap(), c);
    }
    assert_eq!(to_value(&Course::Straight), serde_json::json!("Straight"));
    let none: Option<f64> = None;
    assert_eq!(to_value(&none), serde_json::Value::Null);
    let nan = from_value::<Option<f64>>(&to_value(&Some(f64::NAN))).unwrap();
    assert!(nan.unwrap().is_nan());
}

#[test]
fn every_f32_and_f64_comes_back_bit_for_bit() {
    // A fixed pseudo-random walk over the bit patterns (no extra dependency).
    let mut s: u64 = 0x9e37_79b9_7f4a_7c15;
    let mut next = || {
        s ^= s << 13;
        s ^= s >> 7;
        s ^= s << 17;
        s
    };
    let mut f32s = Vec::new();
    let mut f64s = Vec::new();
    for _ in 0..200_000 {
        let r = next();
        let f = f32::from_bits(r as u32);
        let d = f64::from_bits(r);
        if f.is_finite() {
            f32s.push(f);
        }
        if d.is_finite() {
            f64s.push(d);
        }
    }
    f32s.extend([
        f32::MIN_POSITIVE,
        f32::MAX,
        f32::MIN,
        f32::EPSILON,
        -0.0,
        1e-45,
    ]);
    f64s.extend([f64::MIN_POSITIVE, f64::MAX, f64::MIN, 5e-324, -0.0]);
    let text = to_text(&to_value(&(&f32s, &f64s)));
    let (b32, b64): (Vec<f32>, Vec<f64>) =
        from_value(&serde_json::from_str(&text).unwrap()).unwrap();
    for (a, b) in f32s.iter().zip(&b32) {
        assert_eq!(a.to_bits(), b.to_bits(), "{a:e}");
    }
    for (a, b) in f64s.iter().zip(&b64) {
        assert_eq!(a.to_bits(), b.to_bits(), "{a:e}");
    }
}
