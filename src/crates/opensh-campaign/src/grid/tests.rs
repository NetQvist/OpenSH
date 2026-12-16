use super::*;

fn geo(lon: f64, lat: f64) -> GeoPos {
    GeoPos::new(lon, lat, 0.0)
}

#[test]
fn parts_are_numbered_in_reading_order() {
    assert_eq!(part_cell(1), Some((0, 0)));
    assert_eq!(part_cell(3), Some((0, 2)));
    assert_eq!(part_cell(4), Some((1, 0)));
    assert_eq!(part_cell(9), Some((2, 2)));
    assert_eq!(part_cell(0), None);
    assert_eq!(part_cell(10), None);
    for d in 1..=9 {
        let (r, c) = part_cell(d).unwrap();
        assert_eq!(part_digit(r, c), Some(d));
    }
    assert_eq!(part_digit(3, 0), None);
}

#[test]
fn names_divide_in_reading_order() {
    let be = GridSquare::parse("BE").unwrap();
    assert!((be.north - be.south - LARGE_SQUARE_LAT_DEG).abs() < 0.01);
    let b4 = GridSquare::parse("be4").unwrap();
    assert_eq!(b4.name, "BE4");
    assert!((b4.north - (be.north - (be.north - be.south) / 3.0)).abs() < 1e-9);
    assert!((b4.west - be.west).abs() < 1e-9);
    let b47 = GridSquare::parse("BE47").unwrap();
    assert!((b47.east - b47.west - (be.east - be.west) / 9.0).abs() < 1e-9);
    assert!((b47.south - (be.north - (be.north - be.south) * 6.0 / 9.0)).abs() < 1e-9);
    // The inset of the printed map: ES3 is the top right part, ES31..ES39 split it.
    let es = GridSquare::parse("ES").unwrap();
    let es3 = GridSquare::parse("ES3").unwrap();
    assert!((es3.east - es.east).abs() < 1e-9 && (es3.north - es.north).abs() < 1e-9);
    let es39 = GridSquare::parse("ES39").unwrap();
    assert!((es39.east - es.east).abs() < 1e-9);
    assert!((es39.south - (es.north - (es.north - es.south) / 3.0)).abs() < 1e-9);
    assert_eq!(GridSquare::parse("AN00").unwrap().name, "AN");
    assert!(GridSquare::parse("ZZ12").is_none());
    assert!(GridSquare::parse("AZ").is_none());
    assert_eq!(GridSquare::parse("ost").unwrap().name, "OST");
    assert!(GridSquare::parse("NOWHERE").is_none());
    assert!(GridSquare::parse("A").is_none());
}

#[test]
fn rows_are_contiguous_and_squares_fit_their_rows() {
    for b in BANDS {
        assert!(
            (b.north - b.south - LARGE_SQUARE_LAT_DEG).abs() < 0.02,
            "{b:?}"
        );
        assert!(b.width > 8.0 && b.width < 28.5, "{b:?}");
    }
    // Neighbouring squares share their edges.
    for (a, b) in [("AK", "AL"), ("AL", "AM"), ("CE", "CF"), ("CF", "CG")] {
        let (a, b) = (GridSquare::parse(a).unwrap(), GridSquare::parse(b).unwrap());
        assert!((a.east - b.west).abs() < 0.02, "{a:?} {b:?}");
    }
    for (a, b) in [("AJ", "BC"), ("BD", "CD"), ("DD", "DQ"), ("FA", "FJ")] {
        let (a, b) = (GridSquare::parse(a).unwrap(), GridSquare::parse(b).unwrap());
        assert!((a.south - b.north).abs() < 0.02, "{a:?} {b:?}");
    }
    // AK..AO meet the arctic row (within the two maps' disagreement).
    let (ae, al) = (
        GridSquare::parse("AE").unwrap(),
        GridSquare::parse("AL").unwrap(),
    );
    assert!((ae.south - al.north).abs() < 0.1);
}

#[test]
fn anchors_from_the_maps_and_history() {
    // In-game navigation map (2026-12-12): around Wilhelmshaven the two-digit squares
    // are 1.5° x 0.9° with lines at 6.5, 8.0, 9.5 E and 54.6, 53.7, 52.8 N.
    let w = GridSquare::parse("AN98").unwrap();
    assert!(
        (w.west - 8.0).abs() < 1e-9 && (w.east - 9.5).abs() < 1e-9,
        "{w:?}"
    );
    assert!(
        (w.north - 53.7).abs() < 1e-9 && (w.south - 52.8).abs() < 1e-9,
        "{w:?}"
    );
    let at2 = |lon, lat| GridSquare::name_at(geo(lon, lat), 2).unwrap();
    assert_eq!(at2(8.107, 53.510), "AN98", "Wilhelmshaven");
    assert_eq!(at2(7.325, 54.096), "AN95", "the observed boat");
    // Wilhelmshaven and Flensburg lie in AN, Hamburg and Kiel east of it in AO.
    let at0 = |lon, lat| GridSquare::name_at(geo(lon, lat), 0);
    for (lon, lat) in [(8.16, 53.55), (9.43, 54.79)] {
        assert_eq!(at0(lon, lat).as_deref(), Some("AN"));
    }
    for (lon, lat) in [(9.99, 53.55), (10.13, 54.32)] {
        assert_eq!(at0(lon, lat).as_deref(), Some("AO"));
    }
    // The patrol pools: AN16 holds Scapa Flow, AN47 and AN81 (a first career patrol)
    // lie at sea off Scotland and Holland.
    assert!(GridSquare::parse("AN16").unwrap().contains(geo(-3.1, 58.9)));
    assert!(GridSquare::parse("AN81").unwrap().contains(geo(3.0, 53.3)));
    // History: CA on the US east coast.
    assert!(GridSquare::parse("CA").unwrap().contains(geo(-74.0, 40.7)));
    // Printed map: Gibraltar in CG, the Azores in CE, Freetown in ET, Halifax in BB,
    // Reykjavik in AE, Cape Town in GQ/GR.
    let at = |lon, lat| GridSquare::name_at(geo(lon, lat), 0).unwrap();
    assert_eq!(at(-5.35, 36.14), "CG");
    assert_eq!(at(-28.0, 38.5), "CE");
    assert_eq!(at(-13.23, 8.48), "ET");
    assert_eq!(at(-63.6, 44.65), "BB");
    assert_eq!(at(-21.9, 64.15), "AE");
    assert!(matches!(at(18.42, -33.92).as_str(), "GQ" | "GR"));
}

/// The labels of the in-game navigation map (observed by an agent playing the original
/// stock game, 2026-12-12), at their screen places converted with each shot's scale.
#[test]
fn labels_match_the_observed_navigation_map() {
    // 500 km scale: 60 px per degree, x 461 = 6.5 E, y 349 = 53.7 N.
    let z2: &[(f64, f64, &str)] = &[
        (40.0, 49.0, "41"),
        (149.0, 49.0, "42"),
        (257.0, 49.0, "43"),
        (364.0, 49.0, "31"),
        (473.0, 49.0, "32"),
        (581.0, 49.0, "33"),
        (40.0, 103.0, "44"),
        (149.0, 103.0, "45"),
        (257.0, 103.0, "46"),
        (364.0, 103.0, "34"),
        (473.0, 103.0, "35"),
        (581.0, 103.0, "36"),
        (40.0, 157.0, "47"),
        (149.0, 157.0, "48"),
        (257.0, 157.0, "49"),
        (364.0, 157.0, "37"),
        (473.0, 157.0, "38"),
        (581.0, 157.0, "39"),
        (56.0, 211.0, "52"),
        (146.0, 211.0, "53"),
        (235.0, 211.0, "61"),
        (326.0, 211.0, "62"),
        (416.0, 211.0, "63"),
        (505.0, 211.0, "91"),
        (596.0, 211.0, "92"),
        (56.0, 265.0, "55"),
        (146.0, 265.0, "56"),
        (235.0, 265.0, "64"),
        (326.0, 265.0, "65"),
        (416.0, 265.0, "66"),
        (505.0, 265.0, "93"),
        (596.0, 265.0, "94"),
        (56.0, 319.0, "58"),
        (146.0, 319.0, "59"),
        (235.0, 319.0, "67"),
        (326.0, 319.0, "68"),
        (416.0, 319.0, "69"),
        (505.0, 319.0, "95"),
        (596.0, 319.0, "96"),
        (56.0, 373.0, "72"),
        (146.0, 373.0, "73"),
        (235.0, 373.0, "81"),
        (326.0, 373.0, "82"),
        (416.0, 373.0, "83"),
        (505.0, 373.0, "97"),
        (596.0, 373.0, "98"),
        (56.0, 427.0, "75"),
        (146.0, 427.0, "76"),
        (235.0, 427.0, "84"),
        (326.0, 427.0, "85"),
        (416.0, 427.0, "86"),
        (505.0, 427.0, "99"),
        (596.0, 427.0, "09"),
        (56.0, 481.0, "78"),
        (235.0, 481.0, "87"),
        (326.0, 481.0, "88"),
        (416.0, 481.0, "89"),
    ];
    for &(x, y, label) in z2 {
        let g = geo(6.5 + (x - 461.0) / 60.0, 53.7 - (y - 349.0) / 60.0);
        assert_eq!(
            GridSquare::name_at(g, 2).as_deref(),
            Some(format!("AN{label}").as_str()),
            "500 km shot at ({x}, {y})"
        );
    }
    // 125 km scale: 240 px per degree, x 313 = 6.5 E, y 207 = 54.6 N.
    let z3: &[(f64, f64, &str)] = &[
        (138.0, 94.0, "AN66"),
        (498.0, 94.0, "AN93"),
        (858.0, 94.0, "AN94"),
        (138.0, 310.0, "AN69"),
        (498.0, 310.0, "AN95"),
        (858.0, 310.0, "AN96"),
        (138.0, 526.0, "AN83"),
        (498.0, 526.0, "AN97"),
        (858.0, 526.0, "AN98"),
    ];
    for &(x, y, label) in z3 {
        let g = geo(6.5 + (x - 313.0) / 240.0, 54.6 - (y - 207.0) / 240.0);
        assert_eq!(
            GridSquare::name_at(g, 2).as_deref(),
            Some(label),
            "125 km ({x}, {y})"
        );
    }
    // The career start at Wilhelmshaven: x 486 = 8.0 E, y 281 = 53.7 N.
    let career: &[(f64, f64, &str)] = &[
        (310.0, 169.0, "AN95"),
        (670.0, 169.0, "AN96"),
        (310.0, 385.0, "AN97"),
        (670.0, 385.0, "AN98"),
        (310.0, 601.0, "AN99"),
        (670.0, 601.0, "AN09"),
    ];
    for &(x, y, label) in career {
        let g = geo(8.0 + (x - 486.25) / 240.0, 53.7 - (y - 281.25) / 240.0);
        assert_eq!(
            GridSquare::name_at(g, 2).as_deref(),
            Some(label),
            "career ({x}, {y})"
        );
    }
}

#[test]
fn irregular_names_parse_and_cover_their_square() {
    let an = Irregular::named("AN").unwrap();
    // 85 places: nine blocks of nine and four tenth places.
    assert_eq!(an.cells().count(), 85);
    let mut names: Vec<String> = an.cells().map(|c| c.name).collect();
    names.sort();
    names.dedup();
    assert_eq!(names.len(), 85, "every label once");
    for c in an.cells() {
        assert_eq!(GridSquare::parse(&c.name).as_ref(), Some(&c));
        assert_eq!(GridSquare::name_at(c.centre(), 2), Some(c.name.clone()));
    }
    assert_eq!(GridSquare::parse("an09").unwrap().name, "AN09");
    assert_eq!(GridSquare::parse("AN00").unwrap().name, "AN");
    assert_eq!(GridSquare::parse("AN0").unwrap().name, "AN");
    let whole = GridSquare::parse("AN").unwrap();
    assert_eq!(
        (whole.north, whole.south, whole.west, whole.east),
        (60.9, 51.0, -5.0, 9.5)
    );
    let block = GridSquare::parse("AN9").unwrap();
    assert!((block.west - 6.5).abs() < 1e-9 && (block.south - 51.9).abs() < 1e-9);
    assert_eq!(GridSquare::parse("AN40").unwrap().name, "AN4");
    let fine = GridSquare::parse("AN9512").unwrap();
    assert_eq!(
        GridSquare::name_at(fine.centre(), 4).as_deref(),
        Some("AN9512")
    );
    assert_eq!(
        GridSquare::name_at(fine.centre(), 1).as_deref(),
        Some("AN9")
    );
    assert!(GridSquare::parse("AN10").is_some(), "block 1, ended by 0");
    assert!(GridSquare::parse("AN03").is_none(), "no such tenth place");
    assert_eq!(GridSquare::parse("ANDAMAN").unwrap().name, "ANDAMAN");
    // The view lists each place once.
    let cells = GridSquare::cells_in(geo(5.0, 52.0), geo(11.0, 56.0));
    assert!(cells.iter().any(|c| c.name == "AN95"));
    assert!(cells.iter().any(|c| c.name.starts_with("AO")));
    let squares = GridSquare::squares_in(geo(5.0, 52.0), geo(11.0, 56.0));
    assert!(squares.iter().any(|(n, _)| n == "AN"));
}

#[test]
fn at_inverts_parse() {
    for n in [
        "AN47", "AM1234", "BF55", "CJ19", "DT62", "GR99", "AE5", "CN74", "AL11", "FW99", "AS13",
    ] {
        let sq = GridSquare::parse(n).unwrap();
        assert_eq!(GridSquare::name_at(sq.centre(), n.len() - 2).unwrap(), n);
    }
    assert!(GridSquare::at(geo(120.0, -60.0), 2).is_none());
    assert_eq!(
        GridSquare::name_at(geo(-30.0, 40.0), 0).as_deref(),
        Some("CE")
    );
}
