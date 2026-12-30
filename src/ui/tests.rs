use super::*;
use wot_insights::store::Store;
fn sample() -> Battle {
    let mut b=wot_insights::replay::from_json(&serde_json::json!({"playerName":"Test","playerID":1,"playerVehicle":"usa-A07_T20","dateTime":"08.11.2026 12:00:00","mapName":"map","mapDisplayName":"Karte","battleType":1}),None,&Default::default()).unwrap();
    b.result = Some("win".into());
    b.damage = Some(1200);
    b.assist = Some(300);
    b.received = Some(800);
    b.kills = Some(2);
    b.class = "mediumTank".into();
    b.tier = 7;
    b.shots = Some(10);
    b.hits = Some(6);
    b.penetrations = Some(4);
    b.explosion_hits = Some(2);
    b.economy = Some(wot_insights::economy::parse(
        &serde_json::json!({"credits":2000,"originalCredits":1000,"subtotalCredits":1500,"appliedPremiumCreditsFactor100":150,"boosterCredits":500,"orderCredits":0,"eventCredits":0,"autoRepairCost":100,"autoLoadCost":[200,0],"autoEquipCost":[300,0,0]}),
    ));
    b
}
#[test]
fn preferences_roundtrip_keeps_favorites_columns_and_filters() {
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("settings.json");
    let mut p = Preferences::default();
    p.favorites.insert("usa-A07_T20".into());
    p.columns.credits = true;
    p.filter.days = -1;
    p.language = "pl".into();
    p.font_size = 19.;
    p.view = 8;
    p.sql_enabled = true;
    p.save(&path).unwrap();
    assert_eq!(Preferences::load(&path).unwrap(), p);
    p.filter.days = 7;
    p.save(&path).unwrap();
    assert_eq!(Preferences::load(&path).unwrap().filter.days, 7);
}
#[test]
fn every_view_renders_with_data_at_supported_window_sizes() {
    let temp = tempfile::tempdir().unwrap();
    Store::open(&temp.path().join("stats.db")).unwrap();
    for size in [Vec2::new(1000., 620.), Vec2::new(1280., 820.)] {
        for (code, _) in crate::i18n::LANGUAGES {
            for view in 0..VIEWS.len() {
                let ctx = egui::Context::default();
                configure(&ctx);
                let mut app = App {
                    logo: None,
                    preferences: Preferences {
                        view,
                        language: code.to_string(),
                        font_size: if size.x > 1000. { 22. } else { 17. },
                        automatic: false,
                        sql_enabled: view == 8,
                        finance_minimum: 1,
                        finance_mode: usize::from(size.x > 1000.),
                        tank_mode: usize::from(size.x > 1000.),
                        ..Default::default()
                    },
                    settings_path: temp.path().join("settings.json"),
                    database: temp.path().join("stats.db"),
                    battles: vec![sample()],
                    worker: Default::default(),
                    receiver: None,
                    last_scan: Instant::now(),
                    last_success: None,
                    message: "Testdaten".into(),
                    import_failed: false,
                    errors: Vec::new(),
                    tank_sort: Sorting {
                        column: Sort::Battles,
                        descending: true,
                    },
                    battle_sort: Sorting {
                        column: Sort::Date,
                        descending: true,
                    },
                    finance_sort: Sorting {
                        column: Sort::CleanNet,
                        descending: true,
                    },
                    page: 0,
                    selected: (view == 2).then(|| sample().key),
                    details: Default::default(),
                    match_view: Default::default(),
                    cleanup_candidates: Vec::new(),
                    cleanup_folder: String::new(),
                    cleanup_confirmed: false,
                    cleanup_message: String::new(),
                    cleanup_receiver: None,
                    sql: Default::default(),
                    damage_view: Default::default(),
                    player_view: Default::default(),
                };
                let output = ctx.run(
                    egui::RawInput {
                        screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, size)),
                        ..Default::default()
                    },
                    |ctx| app.render(ctx),
                );
                assert!(!output.shapes.is_empty(), "view {view}");
                assert!(
                    output.shapes.iter().all(|s| s.clip_rect.is_finite()),
                    "view {view}"
                );
            }
        }
    }
}

#[test]
fn added_tank_map_and_trend_modes_render() {
    let temp = tempfile::tempdir().unwrap();
    let database = temp.path().join("stats.db");
    Store::open(&database).unwrap();
    let ctx = egui::Context::default();
    configure(&ctx);
    let mut app = App {
        logo: None,
        preferences: Preferences {
            language: "de".into(),
            automatic: false,
            tank_mode: 2,
            map_mode: 2,
            trend_metric: 5,
            open_results_only: true,
            compare_count: 5,
            platoon_minimum: 1,
            ..Default::default()
        },
        settings_path: temp.path().join("settings.json"),
        database,
        battles: vec![sample()],
        worker: Default::default(),
        receiver: None,
        last_scan: Instant::now(),
        last_success: None,
        message: String::new(),
        import_failed: false,
        errors: Vec::new(),
        tank_sort: Sorting {
            column: Sort::DeltaDamage,
            descending: true,
        },
        battle_sort: Sorting {
            column: Sort::Duration,
            descending: true,
        },
        finance_sort: Sorting {
            column: Sort::CleanNet,
            descending: true,
        },
        page: 0,
        selected: None,
        details: Default::default(),
        match_view: Default::default(),
        cleanup_candidates: Vec::new(),
        cleanup_folder: String::new(),
        cleanup_confirmed: false,
        cleanup_message: String::new(),
        cleanup_receiver: None,
        sql: Default::default(),
        damage_view: Default::default(),
        player_view: Default::default(),
    };
    for (view, mode) in [(1, 2), (1, 3), (1, 4), (1, 5), (3, 2), (4, 5), (13, 0), (14, 0), (15, 0)] {
        app.preferences.view = view;
        if view == 1 {
            app.preferences.tank_mode = mode;
        }
        let output = ctx.run(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    Vec2::new(1280., 820.),
                )),
                ..Default::default()
            },
            |ctx| app.render(ctx),
        );
        assert!(!output.shapes.is_empty(), "view {view} mode {mode}");
    }
}

#[test]
fn navigation_groups_cover_every_view_once() {
    let mut seen = vec![false; VIEWS.len()];
    for (_, views) in NAV {
        for view in *views {
            assert!(!seen[*view], "view {view} is listed twice");
            seen[*view] = true;
        }
    }
    assert!(seen.iter().all(|seen| *seen));
}
#[test]
fn old_settings_default_to_german_and_reject_unknown_languages() {
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("settings.json");
    std::fs::write(&path, r#"{}"#).unwrap();
    assert_eq!(Preferences::load(&path).unwrap().language, "de");
    std::fs::write(&path, r#"{"language":"unknown"}"#).unwrap();
    assert_eq!(Preferences::load(&path).unwrap().language, "de");
}

#[test]
fn first_view_is_battles_but_saved_overview_is_preserved() {
    assert_eq!(NAV[0].1[0], BATTLES_VIEW);
    assert_eq!(Preferences::default().view, BATTLES_VIEW);
    let saved: Preferences = serde_json::from_str(r#"{"view":0}"#).unwrap();
    assert_eq!(saved.view, 0);
}

#[test]
fn detail_window_controls() {
    let ctx = egui::Context::default();
    configure(&ctx);
    let battle = sample();
    let mut state = crate::details_view::State::default();
    state.key = battle.key.clone();
    let mut restored = None;
    for icon in ["□", "❐", "−", "▣"] {
        let mut pos = egui::Pos2::ZERO;
        for frame in 0..3 {
            let mut input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    Vec2::new(1280., 820.),
                )),
                ..Default::default()
            };
            if frame == 2 {
                input.events.push(egui::Event::PointerMoved(pos));
                for pressed in [true, false] {
                    input.events.push(egui::Event::PointerButton {
                        pos,
                        button: egui::PointerButton::Primary,
                        pressed,
                        modifiers: Default::default(),
                    });
                }
            }
            let out = ctx.run(input, |ctx| {
                if state.minimized {
                    restored = state.restore_bar(ctx);
                } else {
                    state.window(ctx, &battle, &Default::default());
                }
            });
            if frame == 1 {
                pos = out
                    .shapes
                    .iter()
                    .find_map(|shape| match &shape.shape {
                        egui::Shape::Text(t) if t.galley.job.text.starts_with(icon) => {
                            Some(t.pos + t.galley.size() * 0.5)
                        }
                        _ => None,
                    })
                    .unwrap();
            }
        }
        assert_eq!(state.maximized, icon == "□", "{icon}");
        assert_eq!(state.minimized, icon == "−", "{icon}");
    }
    assert_eq!(restored, Some(battle.key));
}
