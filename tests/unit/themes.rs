use super::*;

fn frame(app: &mut App, events: Vec<Event>, system_theme: Option<Theme>) -> FullOutput {
    let ctx = app.ctx.clone();
    ctx.run(
        RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(850., 560.))),
            events,
            system_theme,
            ..Default::default()
        },
        |ctx| app.dialogs(ctx),
    )
}

fn click(app: &mut App, label: &str) {
    click_in_theme(app, label, None);
}

fn click_in_theme(app: &mut App, label: &str, system: Option<Theme>) {
    let frame = |app: &mut App, events| frame(app, events, system);
    frame(app, vec![]);
    let out = frame(app, vec![]);
    let pos = out
        .shapes
        .iter()
        .find_map(|s| {
            let Shape::Text(text) = &s.shape else {
                return None;
            };
            (text.galley.text() == label).then(|| text.pos + text.galley.size() * 0.5)
        })
        .unwrap_or_else(|| panic!("missing control: {label}"));
    assert!(
        Rect::from_min_size(Pos2::ZERO, vec2(850., 560.)).contains(pos),
        "{label} at {pos:?}"
    );
    frame(app, vec![Event::PointerMoved(pos)]);
    for pressed in [true, false] {
        frame(
            app,
            vec![
                Event::PointerMoved(pos),
                Event::PointerButton {
                    pos,
                    button: PointerButton::Primary,
                    pressed,
                    modifiers: Modifiers::NONE,
                },
            ],
        );
    }
    frame(app, vec![]);
}

#[test]
fn settings_clicks_change_both_modes_and_survive_restart_at_minimum_size() {
    let ctx = Context::default();
    crate::fonts(&ctx);
    let mut app = App::new(ctx.clone(), Settings::default(), vec![], None);
    app.cfg.recent = (0..10)
        .map(|i| File::local(format!("recent-{i}.md")))
        .collect();
    app.panels.settings = true;
    for (name, id, dark) in [
        ("暖纸", "paper", false),
        ("青瓷", "celadon", false),
        ("雾紫", "mist", false),
        ("深色", "classic", true),
        ("炭黑", "charcoal", true),
        ("松林", "pine", true),
        ("靛夜", "indigo", true),
        ("浅色", "mist", false),
        ("经典", "classic", false),
        ("暖纸", "paper", false),
        ("深色", "indigo", true),
    ] {
        click(&mut app, name);
        let palette = selected_palette(&app.cfg, app.cfg.dark);
        assert_eq!(palette.id, id, "{name}");
        assert_eq!(app.cfg.dark, dark);
        let v = &ctx.style().visuals;
        assert_eq!(v.dark_mode, dark);
        assert_eq!(v.panel_fill, palette.colors.paper);
        assert_eq!(v.window_fill, palette.colors.paper);
        assert_eq!(v.text_color(), palette.colors.text);
        assert_eq!(v.hyperlink_color, palette.colors.accent);
        assert_eq!(v.code_bg_color, palette.colors.well);
        assert_eq!(active_palette(&ctx, dark).colors.side, palette.colors.side);
    }
    click(&mut app, "完成");
    assert!(!app.panels.settings);
    let dir = tempfile::tempdir().unwrap();
    app.cfg.save_to(dir.path()).unwrap();
    let mut loaded = Settings::load_from(dir.path());
    assert!(loaded.dark);
    assert_eq!(selected_palette(&loaded, loaded.dark).id, "indigo");
    loaded.dark = false;
    assert_eq!(selected_palette(&loaded, loaded.dark).id, "paper");
    assert_eq!(loaded.recent.len(), 10);
}

#[test]
fn old_or_unknown_palette_preserves_other_settings() {
    for config in [
        r#"{"dark":true,"font":19}"#,
        r#"{"dark":true,"font":19,"dark_palette":"paper"}"#,
        r#"{"dark":true,"font":19,"dark_palette":"future","light_palette":"mist"}"#,
        r#"{"dark":true,"font":19,"dark_palette":null}"#,
    ] {
        let cfg: Settings = serde_json::from_str(config).unwrap();
        assert!(cfg.dark);
        assert_eq!(cfg.font, 19.);
        assert_eq!(selected_palette(&cfg, cfg.dark).id, "classic");
    }
}

#[test]
fn palettes_keep_text_links_and_controls_legible() {
    fn luminance(color: Color32) -> f32 {
        let [r, g, b, _] = color.to_array().map(|v| {
            let value = f32::from(v) / 255.;
            if value <= 0.04045 {
                value / 12.92
            } else {
                ((value + 0.055) / 1.055).powf(2.4)
            }
        });
        0.2126 * r + 0.7152 * g + 0.0722 * b
    }
    for dark in [false, true] {
        let mut ids = HashSet::new();
        for palette in palettes(dark) {
            assert!(ids.insert(palette.id));
            let p = palette.colors;
            for (fg, bg) in [
                (p.text, p.paper),
                (p.ink, p.side),
                (p.text, p.well),
                (p.accent, p.paper),
                (p.accent, p.selected),
                (Color32::WHITE, p.button),
            ] {
                let (a, b) = (luminance(fg), luminance(bg));
                let ratio = (a.max(b) + 0.05) / (a.min(b) + 0.05);
                assert!(ratio >= 4.5, "{} {fg:?} on {bg:?}: {ratio}", palette.name);
            }
        }
    }
}

#[test]
fn toolbar_toggle_restores_preference_for_each_mode() {
    let ctx = Context::default();
    let mut app = App::new(
        ctx.clone(),
        Settings {
            light_palette: "celadon".into(),
            dark_palette: "pine".into(),
            ..Default::default()
        },
        vec![],
        None,
    );
    let mut draw = |events| {
        let _ = ctx.run(
            RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1080., 720.))),
                events,
                ..Default::default()
            },
            |ctx| {
                TopBottomPanel::top("header")
                    .frame(Frame::NONE)
                    .exact_height(52.)
                    .show(ctx, |ui| app.header(ui));
            },
        );
    };
    // The sun/moon control is immediately to the left of Settings.
    let pos = pos2(1080. - 68., 26.);
    draw(vec![]);
    for (dark, paper) in [
        (true, Color32::from_rgb(18, 36, 31)),
        (false, Color32::from_rgb(237, 248, 242)),
    ] {
        draw(vec![Event::PointerMoved(pos)]);
        for pressed in [true, false] {
            draw(vec![
                Event::PointerMoved(pos),
                Event::PointerButton {
                    pos,
                    button: PointerButton::Primary,
                    pressed,
                    modifiers: Modifiers::NONE,
                },
            ]);
        }
        draw(vec![]);
        let v = &ctx.style().visuals;
        assert_eq!(v.dark_mode, dark);
        assert_eq!(v.panel_fill, paper);
    }
}

#[test]
fn system_updates_follow_the_desktop_and_manual_choice_opts_out() {
    let ctx = Context::default();
    crate::fonts(&ctx);
    let cfg: Settings =
        serde_json::from_str(r#"{"dark":true,"light_palette":"paper","dark_palette":"pine"}"#)
            .unwrap();
    assert!(!cfg.manual_theme);
    let mut app = App::new(ctx.clone(), cfg, vec![], None);
    let check = |system: Option<Theme>, expected: Theme, name: &str| {
        let _ = ctx.run(
            RawInput {
                system_theme: system,
                ..Default::default()
            },
            |ctx| {
                assert_eq!(ctx.theme(), expected);
                let p = active_palette(ctx, expected == Theme::Dark);
                assert_eq!(p.id, name);
                assert_eq!(ctx.style().visuals.panel_fill, p.colors.paper);
            },
        );
    };
    check(None, Theme::Dark, "pine");
    check(Some(Theme::Light), Theme::Light, "paper");
    check(Some(Theme::Dark), Theme::Dark, "pine");
    check(Some(Theme::Light), Theme::Light, "paper");
    app.panels.settings = true;
    click(&mut app, "浅色");
    assert!(app.cfg.manual_theme);
    check(Some(Theme::Dark), Theme::Light, "paper");
    click(&mut app, "跟随系统");
    assert!(!app.cfg.manual_theme);
    check(Some(Theme::Dark), Theme::Dark, "pine");
    check(None, Theme::Light, "paper");
    let tmp = tempfile::tempdir().unwrap();
    app.cfg.save_to(tmp.path()).unwrap();
    assert!(!Settings::load_from(tmp.path()).manual_theme);
}

#[test]
fn color_cards_edit_the_effective_system_mode_without_disabling_auto() {
    let ctx = Context::default();
    crate::fonts(&ctx);
    let mut app = App::new(ctx.clone(), Settings::default(), vec![], None);
    app.panels.settings = true;
    click_in_theme(&mut app, "松林", Some(Theme::Dark));
    assert_eq!(app.cfg.dark_palette, "pine");
    assert!(app.cfg.light_palette.is_empty());
    assert!(!app.cfg.manual_theme && !app.cfg.dark);
    assert_eq!(ctx.theme(), Theme::Dark);
}
