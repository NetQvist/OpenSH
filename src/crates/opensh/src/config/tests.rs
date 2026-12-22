use super::*;

#[test]
fn resolution_reads_and_writes() {
    let s = from_text(b"[Video]\nResolution=1600 x 900\n", Settings::default());
    assert_eq!(s.video.resolution, Some((1600, 900)));
    let again = from_text(to_text(&s).as_bytes(), Settings::default());
    assert_eq!(again.video.resolution, Some((1600, 900)));
    assert_eq!(parse_resolution("0x900"), None);
    assert_eq!(parse_resolution("wide"), None);
    let args = crate::cli::Args {
        size_given: false,
        ..clap::Parser::parse_from(["opensh"])
    };
    assert_eq!(args.window_size(Some((1600, 900))), (1600, 900));
    let given = crate::cli::Args {
        size_given: true,
        ..args
    };
    assert_eq!(given.window_size(Some((1600, 900))), (1280, 720));
}

#[test]
fn crew_look_is_on_by_default_and_round_trips() {
    let s = Settings::default();
    assert!(s.video.crew_look, "the crew looks at the view by default");
    assert!(to_text(&s).contains("CrewLook=1"));
    let off = from_text(b"[Video]\nCrewLook=0\n", Settings::default());
    assert!(!off.video.crew_look);
    let back = from_text(to_text(&off).as_bytes(), Settings::default());
    assert!(!back.video.crew_look);
    // A file without the key keeps the default.
    assert!(
        from_text(b"[Video]\nVSync=1\n", Settings::default())
            .video
            .crew_look
    );
}

#[test]
fn crew_life_is_an_extra_of_the_game_rules() {
    assert_eq!(Switch::CrewLife.kind(), SwitchKind::Extra);
    let mut o = FidelityOptions::default();
    assert!(!fidelity(&o).on(Switch::CrewLife), "off in Faithful");
    o.profile = FidelityProfile::OpenShPlus;
    assert!(fidelity(&o).on(Switch::CrewLife), "on in OpenSH+");
    o.overrides.insert("crew_life".into(), false);
    assert!(!fidelity(&o).on(Switch::CrewLife));
    assert!(offered(
        Switch::CrewLife,
        &opensh_sim::tuning::Tuning::default()
    ));
    assert!(!Fidelity::new(Profile::Faithful).on(Switch::CrewLife));
}

#[test]
fn graphics_options_round_trip_and_clamp() {
    let mut s = Settings::default();
    let g = &mut s.video.graphics;
    g.full_screen_mode = FullScreenMode::Exclusive;
    g.adaptive_vsync = true;
    g.frame_cap = 75;
    g.render_scale = 150;
    g.gamma = 1.25;
    g.anti_aliasing = AntiAliasing::Fxaa;
    g.anisotropy = 4;
    g.shadows = ShadowQuality::Low;
    g.bloom = false;
    g.fov = 70;
    g.sharpen = 40;
    g.ui_filter = opensh_ui::settings::UiFilter::Edges;
    g.crisp_text = false;
    g.surface_detail = true;
    g.flood_water = false;
    g.underwater_visibility = true;
    g.reflections = opensh_ui::settings::Reflections::Low;
    g.clouds = opensh_ui::settings::CloudQuality::Flat;
    g.upscaling = opensh_ui::settings::Upscaling::Balanced;
    g.motion_blur = true;
    g.hdr = true;
    g.paper_white = 260;
    let back = from_text(to_text(&s).as_bytes(), Settings::default());
    assert_eq!(back.video.graphics, s.video.graphics);
    let odd = from_text(
        b"[Video]\nRenderScale=900\nAnisotropy=12\nAntiAliasing=SSAA\nFieldOfView=5\n\
              Sharpen=300\nUiFilter=pixels\nReflections=low\nPaperWhite=9\nClouds=off\n",
        Settings::default(),
    );
    let g = &odd.video.graphics;
    assert_eq!((g.render_scale, g.anisotropy, g.fov), (200, 8, 30));
    let default = Settings::default().video.graphics.anti_aliasing;
    assert_eq!(g.anti_aliasing, default, "an unknown word changes nothing");
    let taa = from_text(b"[Video]\nAntiAliasing=taa\n", Settings::default());
    assert_eq!(taa.video.graphics.anti_aliasing, AntiAliasing::Taa);
    assert_eq!(g.paper_white, opensh_ui::settings::PAPER_WHITE_RANGE.0);
    assert_eq!(g.sharpen, 100);
    assert_eq!(g.ui_filter, opensh_ui::settings::UiFilter::Pixels);
    assert_eq!(g.reflections, opensh_ui::settings::Reflections::Low);
    assert_eq!(g.clouds, opensh_ui::settings::CloudQuality::Off);
    assert!(g.crisp_text, "missing keys keep the defaults");
    assert!(g.flood_water, "flood water on by default");
    let bare = from_text(b"[Video]\n", Settings::default()).video.graphics;
    assert_eq!(bare.clouds, opensh_ui::settings::CloudQuality::Volumetric);
    assert!(!g.underwater_visibility);
}

#[test]
fn video_list_sets_the_graphics_or_says_why_not() {
    let mut s = Settings::default();
    s.video.graphics.sharpen = 40;
    apply_video("AntiAliasing=taa, Shadows=Off,Gamma=1.2,Bloom=0", &mut s).unwrap();
    let g = &s.video.graphics;
    assert_eq!(g.anti_aliasing, AntiAliasing::Taa);
    assert_eq!(g.shadows, ShadowQuality::Off);
    assert!(!g.bloom && (g.gamma - 1.2).abs() < 1e-6 && g.sharpen == 40);
    apply_video("default,Reflections=Low", &mut s).unwrap();
    let want = GraphicsOptions {
        reflections: opensh_ui::settings::Reflections::Low,
        ..Default::default()
    };
    assert_eq!(s.video.graphics, want);
    for bad in ["Shadow=Off", "Shadows=Ultra", "Shadows", "RenderScale=900"] {
        assert!(apply_video(bad, &mut s).is_err(), "{bad}");
    }
}

#[test]
fn spotting_defaults_round_trip() {
    let mut s = Settings::default();
    assert!(
        !to_text(&s).contains("[Spotting]"),
        "nothing set: no section"
    );
    s.spotting
        .set(SpottedKind::Merchant, Some(SpottingChoice::Engage));
    s.spotting
        .set(SpottedKind::Aircraft, Some(SpottingChoice::Dive));
    let back = from_text(to_text(&s).as_bytes(), Settings::default());
    assert_eq!(back.spotting, s.spotting);
    let odd = from_text(b"[Spotting]\nWarship=sideways\n", back);
    assert_eq!(odd.spotting.get(SpottedKind::Warship), None);
}

#[test]
fn mod_options_round_trip() {
    let mut s = Settings::default();
    assert!(!to_text(&s).contains("[ModOptions]"));
    s.mod_options.folder = Some("mods/options".into());
    s.mod_options.chosen.insert(
        "gwx".into(),
        vec!["No Harbour Lights".into(), "No Swastikas".into()],
    );
    let back = from_text(to_text(&s).as_bytes(), Settings::default());
    assert_eq!(back.mod_options, s.mod_options);
    let m = mod_selection_of(&Ini::parse(
        b"[ModOptions]\nGWX= A | | B \noae=\n",
        Comments::LineOnly,
    ));
    assert_eq!(m.chosen.get("gwx").unwrap(), &["A", "B"]);
    assert!(!m.chosen.contains_key("oae") && m.folder.is_none());
}

#[test]
fn mod_order_and_sets_round_trip() {
    use opensh_ui::settings::ModSet;
    let mut s = Settings::default();
    s.mod_options
        .chosen
        .insert("oae".into(), vec!["No U-mark".into(), "Gramophone".into()]);
    s.mod_options.order.insert(
        "oae".into(),
        vec![
            "No U-mark".into(),
            "Gramophone".into(),
            "Frozen Harbors".into(),
        ],
    );
    s.mod_options.sets = vec![
        ModSet {
            name: "Arctic run".into(),
            profile: "oae".into(),
            chosen: vec!["New Water Arctic".into()],
            order: vec!["Frozen Harbors".into(), "New Water Arctic".into()],
        },
        ModSet {
            name: "Plain".into(),
            profile: "gwx".into(),
            chosen: Vec::new(),
            order: Vec::new(),
        },
    ];
    let text = to_text(&s);
    assert!(text.contains("Order.oae=No U-mark|Gramophone|Frozen Harbors\n"));
    assert!(text.contains("Set.Plain=gwx; ;\n"));
    let back = from_text(text.as_bytes(), Settings::default());
    assert_eq!(back.mod_options, s.mod_options);
    // Any case; blanks dropped; a set without a profile is no set.
    let m = mod_selection_of(&Ini::parse(
        b"[ModOptions]\nORDER.GWX= B | | A \norder.oae=\nset.Night = OAE ; X | Y\nSet.Bad=\n",
        Comments::LineOnly,
    ));
    assert_eq!(m.order.get("gwx").unwrap(), &["B", "A"]);
    assert!(!m.order.contains_key("oae") && m.chosen.is_empty());
    assert_eq!(m.sets.len(), 1);
    assert_eq!(
        m.sets[0],
        ModSet {
            name: "Night".into(),
            profile: "oae".into(),
            chosen: vec!["X".into(), "Y".into()],
            order: Vec::new(),
        }
    );
}

#[test]
fn academy_certificates_round_trip() {
    use opensh_ui::screens::academy::{ExamResult, Grade};
    let mut s = Settings::default();
    assert!(!to_text(&s).contains("[Academy]"));
    let r = ExamResult {
        grade: Grade::Average,
        score: 420.0,
    };
    s.academy.record("Player Two", 2, r);
    let back = from_text(to_text(&s).as_bytes(), Settings::default());
    assert_eq!(back.academy, s.academy);
    assert_eq!(back.academy.of("Player Two").0[2], Some(r));
    assert_eq!(back.academy.of("Nobody").0, [None; 5]);
}

#[test]
fn round_trip_and_defaults() {
    let mut model = RealismModel::default();
    model.presets[1][7] = true;
    let mut s = defaults(&model);
    assert!(s.realism[7] && !s.video.full_screen);
    s.languages.text = "de".into();
    s.video.vsync = true;
    s.video.particle_density = 40;
    s.audio.music = false;
    s.audio.fx = 0.25;
    s.realism[0] = true;
    s.profile.name = "Test".into();
    s.profile.names = vec!["Player".into(), "Test".into()];
    // Replays are recorded only when asked for.
    assert!(!s.replays.record);
    assert!(!to_text(&s).contains("[Replays]"));
    s.replays.record = true;
    // The debug views are written only when set.
    assert!(!to_text(&s).contains("[Debug]"));
    s.debug.enabled = true;
    s.debug.labels = opensh_ui::settings::DebugLabels::Detailed;
    s.debug.map_reveal = true;
    s.debug.range_km = 35;
    let back = from_text(to_text(&s).as_bytes(), defaults(&model));
    assert_eq!(back, s);
    let range = from_text(
        b"[Debug]\nUnitRange=9000\nUnitLabels=bogus\n",
        defaults(&model),
    );
    assert_eq!(range.debug.range_km, 500);
    assert_eq!(range.debug.labels, opensh_ui::settings::DebugLabels::Off);
    // Missing and malformed values keep the defaults.
    let partial = from_text(
        b"[Sound]\nGeneral=x\nSpeech=2\n[Realism]\nLimitedBatteries=1\n",
        defaults(&model),
    );
    assert_eq!(partial.audio.general, 1.0);
    assert_eq!(partial.audio.speech, 1.0);
    assert!(partial.realism[0] && partial.realism[7]);
    let o = audio_options(&s);
    assert_eq!((o.music, o.effects, o.ambience), (0.0, 0.25, 0.25));
}

#[test]
fn path_flag_wins() {
    let p = Path::new("x/settings.ini");
    assert_eq!(path(Some(p)).as_deref(), Some(p));
}

#[test]
fn profile_voice_default_only_without_a_file_choice() {
    use opensh_app::profile::{ProfileId, ProfileSettings};
    let model = RealismModel::default();
    let dir = std::env::temp_dir().join(format!("opensh-voice-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join(FILE_NAME);
    let oae = ProfileSettings::built_in(ProfileId::Oae);
    let stock = ProfileSettings::built_in(ProfileId::Stock);
    let no_data = opensh_vfs::Vfs::default();
    // No file: the set's default (OAE has German speech only).
    assert_eq!(
        load_for(Some(&file), &model, &oae, &no_data)
            .languages
            .voice,
        "de"
    );
    assert_eq!(
        load_for(Some(&file), &model, &stock, &no_data)
            .languages
            .voice,
        "en"
    );
    // The user's choice wins.
    std::fs::write(&file, "[Languages]\nVoice=en\n").unwrap();
    assert_eq!(
        load_for(Some(&file), &model, &oae, &no_data)
            .languages
            .voice,
        "en"
    );
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn fidelity_round_trips_and_corrected_reads_as_faithful() {
    let mut s = Settings::default();
    // The defaults: Faithful, faithful escorts, nothing set apart.
    let text = to_text(&s);
    assert!(text.contains("[Fidelity]\nProfile=faithful\nEscorts=faithful\n"));
    assert_eq!(
        from_text(text.as_bytes(), Settings::default()).fidelity,
        s.fidelity
    );
    s.fidelity.profile = FidelityProfile::OpenShPlus;
    s.fidelity.escorts = EscortChoice::Hard;
    s.fidelity
        .overrides
        .insert("charge_deafening".into(), false);
    s.fidelity
        .overrides
        .insert("pack_night_vision_cut".into(), true);
    let back = from_text(to_text(&s).as_bytes(), Settings::default());
    assert_eq!(back.fidelity, s.fidelity);
    // The earlier third profile reads as Faithful; switches of the earlier setting, unknown
    // words and values are left out; names are read as the simulation reads them.
    let old = from_text(
        b"[Fidelity]\nProfile=corrected\nEscorts=gentle\nsensor_flags_as_written=1\n\
          Air-Costs=1\nconvoy_scatter=maybe\n",
        back,
    );
    assert_eq!(old.fidelity.profile, FidelityProfile::Faithful);
    assert_eq!(old.fidelity.escorts, EscortChoice::Hard, "kept");
    assert_eq!(old.fidelity.overrides.get("air_costs"), Some(&true));
    assert!(
        !old.fidelity
            .overrides
            .contains_key("sensor_flags_as_written")
    );
    assert!(!old.fidelity.overrides.contains_key("convoy_scatter"));
}

#[test]
fn the_choice_becomes_the_simulations_setting() {
    use opensh_sim::fidelity::{EscortDoctrine, Profile, Switch};
    let mut o = FidelityOptions {
        profile: FidelityProfile::OpenShPlus,
        escorts: EscortChoice::Hard,
        ..Default::default()
    };
    o.overrides.insert("air_costs".into(), false);
    o.overrides.insert("pack_air_homing_torpedoes".into(), true);
    o.overrides.insert("no_such_switch".into(), true);
    let f = fidelity(&o);
    assert_eq!(
        (f.profile, f.escorts),
        (Profile::OpenShPlus, EscortDoctrine::Hard)
    );
    assert!(!f.on(Switch::AirCosts) && f.on(Switch::ChargeDeafening));
    assert!(f.on(Switch::PackAirHomingTorpedoes));
    assert_eq!(f.overrides.len(), 2);
    assert_eq!(fidelity(&FidelityOptions::default()), Fidelity::default());
}

#[test]
fn the_rules_page_offers_pack_options_only_with_their_values() {
    use opensh_sim::fidelity::Switch;
    use std::collections::BTreeSet;
    let names =
        |d: &FidelityData| -> Vec<String> { d.switches.iter().map(|s| s.name.clone()).collect() };
    let options = Switch::ALL
        .iter()
        .filter(|s| s.kind() == SwitchKind::PackOption)
        .count();
    let plain = opensh_sim::tuning::Tuning::default();
    let page = fidelity_page(&plain);
    assert!(page.switches.iter().all(|s| !s.pack_option));
    assert_eq!(
        page.switches.len(),
        Switch::ALL.len() - options,
        "{:?}",
        names(&page)
    );
    let mut carried = plain;
    carried.night_visibility = 0.5;
    carried.air_homing = Some(opensh_sim::tuning::AirHoming {
        from: 19430601,
        search: 600.0,
        hull_share: 0.75,
    });
    carried.boat_collision_factor = 16.0;
    let off = BTreeSet::from([Switch::PackNightVisionCut, Switch::PackAirHomingTorpedoes]);
    let pack = opensh_sim::tuning::Tuning::ship(carried, &off);
    let page = fidelity_page(&pack);
    assert_eq!(page.switches.len(), Switch::ALL.len() - options + 3);
    // Lines in their blocks, each switch its own; defaults by profile for an extra, the
    // shipped state in both for a pack option.
    let mut lines = BTreeSet::new();
    for &s in Switch::ALL {
        let (label, note) = switch_lines(s);
        assert!(
            lines.insert(label) && lines.insert(note),
            "{s}: lines taken twice"
        );
        for lang in ["en", "de"] {
            let own = opensh_formats::lines::built_in_for(lang).expect("built in");
            assert!(
                own.get(label).is_some() && own.get(note).is_some(),
                "{lang}: {s}"
            );
        }
    }
    for row in &page.switches {
        let s = Switch::parse(&row.name).unwrap();
        assert_eq!((row.label, row.note), switch_lines(s));
        let shipped_on = s == Switch::PackCollisionDamage;
        let expected = if row.pack_option {
            [shipped_on, shipped_on]
        } else {
            [false, true]
        };
        assert_eq!(row.defaults, expected, "{}", row.name);
    }
    // The switches that had their lines by their place keep them.
    use opensh_ui::screens::own::{SWITCH_LABELS, SWITCH_NOTES};
    assert_eq!(
        switch_lines(Switch::RealisticDamageFactors),
        (SWITCH_LABELS, SWITCH_NOTES)
    );
    assert_eq!(
        switch_lines(Switch::TransitCompression),
        (SWITCH_LABELS + 24, SWITCH_NOTES + 24)
    );
}

#[test]
fn pack_options_are_kept_per_data_profile() {
    let mut s = Settings::default();
    s.fidelity.data_profile = "oae".into();
    s.fidelity.overrides.insert("air_costs".into(), true);
    s.fidelity
        .overrides
        .insert("pack_collision_damage".into(), false);
    s.fidelity
        .other_packs
        .entry("gwx".into())
        .or_default()
        .insert("pack_periscope_speed".into(), true);
    let text = to_text(&s);
    assert!(text.contains("[Fidelity]\nProfile=faithful\nEscorts=faithful\nair_costs=1\n"));
    assert!(text.contains("\n[Fidelity.oae]\npack_collision_damage=0\n"));
    assert!(text.contains("\n[Fidelity.gwx]\npack_periscope_speed=1\n"));
    // Read back with OAE active: its options join the overrides.
    let mut oae = Settings::default();
    oae.fidelity.data_profile = "oae".into();
    let back = from_text(text.as_bytes(), oae);
    assert_eq!(back.fidelity, s.fidelity);
    // With GWX active: GWX's options are the overrides, OAE's kept for the file.
    let mut gwx = Settings::default();
    gwx.fidelity.data_profile = "gwx".into();
    let g = from_text(text.as_bytes(), gwx).fidelity;
    assert_eq!(g.overrides.get("pack_periscope_speed"), Some(&true));
    assert_eq!(g.overrides.get("pack_collision_damage"), None);
    assert_eq!(
        g.other_packs
            .get("oae")
            .and_then(|m| m.get("pack_collision_damage")),
        Some(&false)
    );
    assert_eq!(
        g.overrides.get("air_costs"),
        Some(&true),
        "extras are shared"
    );
    // An older file's pack option in [Fidelity] applies to the active data profile and is
    // written to its own section; an extra in a data profile's section is left out.
    let mut oae = Settings::default();
    oae.fidelity.data_profile = "oae".into();
    let old = from_text(
        b"[Fidelity]\npack_night_vision_cut=1\n[Fidelity.oae]\ncrew_life=1\n",
        oae,
    );
    assert_eq!(
        old.fidelity.overrides.get("pack_night_vision_cut"),
        Some(&true)
    );
    assert!(!old.fidelity.overrides.contains_key("crew_life"));
    assert!(to_text(&old).contains("[Fidelity.oae]\npack_night_vision_cut=1\n"));
    // Without a known data profile the options stay in [Fidelity].
    let plain = from_text(
        b"[Fidelity]\npack_night_vision_cut=1\n",
        Settings::default(),
    );
    assert!(to_text(&plain).contains("Escorts=faithful\npack_night_vision_cut=1\n"));
}

#[test]
fn interface_options_round_trip_and_default_to_the_data_look() {
    // Defaults: no section written.
    let s = Settings::default();
    assert!(!to_text(&s).contains("[Interface]"));
    // Set values come back; out-of-range ones are clamped and rounded to the step.
    let set = Settings {
        interface: InterfaceOptions {
            hud_scale: 150,
            menu_scale: 85,
            log_text: TextSize::Large,
        },
        ..Settings::default()
    };
    let text = to_text(&set);
    assert!(
        text.contains("[Interface]\nHudScale=150\nMenuScale=85\nLogTextSize=Large\n"),
        "{text}"
    );
    assert_eq!(
        from_text(text.as_bytes(), Settings::default()).interface,
        set.interface
    );
    let odd = from_text(
        b"[Interface]\nHudScale=999\nMenuScale=120\nLogTextSize=small\n",
        Settings::default(),
    );
    assert_eq!(
        odd.interface,
        InterfaceOptions {
            hud_scale: 200,
            menu_scale: 100,
            log_text: TextSize::Small,
        }
    );
    let partly = from_text(
        b"[Interface]\nHudScale=77\nLogTextSize=huge\n",
        Settings::default(),
    );
    assert_eq!(partly.interface.hud_scale, 75);
    assert_eq!(partly.interface.menu_scale, 100);
    assert_eq!(partly.interface.log_text, TextSize::Normal);
}

#[test]
fn save_options_round_trip_and_default_to_autosave_on() {
    // Defaults: autosave on, every 6 game hours, 3 kept; no section written.
    let s = Settings::default();
    assert_eq!(s.saves, SaveOptions::default());
    assert!(s.saves.autosave && s.saves.hours == 6 && s.saves.slots == 3);
    assert!(!to_text(&s).contains("[Saves]"));
    // Set values come back.
    let set = Settings {
        saves: SaveOptions {
            autosave: false,
            hours: 12,
            slots: 5,
        },
        ..Settings::default()
    };
    let text = to_text(&set);
    assert!(
        text.contains("[Saves]\nAutosave=0\nAutosaveHours=12\nAutosaveSlots=5\n"),
        "{text}"
    );
    assert_eq!(
        from_text(text.as_bytes(), Settings::default()).saves,
        set.saves
    );
    // Out of range: clamped; missing or malformed: kept.
    let odd = from_text(
        b"[Saves]\nAutosaveHours=0\nAutosaveSlots=99\nAutosave=maybe\n",
        Settings::default(),
    );
    assert_eq!(
        odd.saves,
        SaveOptions {
            autosave: true,
            hours: 1,
            slots: 10,
        }
    );
}

/// A headless menu script's settings take the active data profile's pack options, as the
/// window's do.
#[test]
fn a_profiled_load_applies_the_active_packs_options() {
    let dir = std::env::temp_dir().join(format!("opensh-profiled-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join(FILE_NAME);
    std::fs::write(&file, "[Fidelity.oae]\npack_collision_damage=0\n").unwrap();
    let model = RealismModel::default();
    let oae = load_profiled(Some(&file), &model, "oae").fidelity;
    assert_eq!(oae.overrides.get("pack_collision_damage"), Some(&false));
    let stock = load_profiled(Some(&file), &model, "stock").fidelity;
    assert!(!stock.overrides.contains_key("pack_collision_damage"));
    let _ = std::fs::remove_dir_all(&dir);
}
