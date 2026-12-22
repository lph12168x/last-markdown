use super::*;
#[test]
fn identical_parent_names_include_the_distinguishing_directory() {
    let tabs: Vec<_> = [
        "/A/docs/README.md",
        "/B/docs/README.md",
        "/B/extra/README.md",
    ]
    .into_iter()
    .map(|path| {
        Tab::new(
            File {
                path: path.into(),
                server: Some(crate::backend::Server {
                    user: "u".into(),
                    host: "host".into(),
                    port: 22,
                    ..Default::default()
                }),
            },
            String::new(),
        )
    })
    .collect();
    for (i, expected) in ["A/docs", "B/docs", "extra"].iter().enumerate() {
        assert_eq!(
            tab_origin(&tabs[i], &tabs),
            format!("u@host:22 · {expected}")
        );
    }
}
#[test]
fn narrow_tabs_and_status_identify_remote_and_local_targets() {
    let ctx = Context::default();
    let mut a = App::new(ctx.clone(), Settings::default(), vec![], None);
    let remote = File {
        path: "/docs/same.md".into(),
        server: Some(crate::backend::Server {
            user: "test".into(),
            host: "server".into(),
            port: 2222,
            ..Default::default()
        }),
    };
    for f in [File::local("local/same.md"), remote] {
        a.tabs.push(Tab::new(f, String::new()));
    }
    a.status = "background operation".into();
    for active in [0, 1] {
        a.active = active;
        let out = ctx.run(
            RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(760., 450.))),
                ..Default::default()
            },
            |ctx| {
                TopBottomPanel::top("tab")
                    .exact_height(44.)
                    .show(ctx, |ui| {
                        a.tab_strip(ui);
                    });
                TopBottomPanel::bottom("status")
                    .exact_height(31.)
                    .show(ctx, |ui| a.status_bar(ui));
                CentralPanel::default().show(ctx, |ui| {
                    let font = FontId::proportional(13.5);
                    for variant in ["ep", "rc", "cxl"] {
                        let file = format!("dwc_pcie_ctl_{variant}_databook.md");
                        for width in [70., 90., 120., 150.] {
                            assert!(short_name(ui, &file, &font, width).contains(variant));
                        }
                    }
                });
            },
        );
        let labels: Vec<_> = out
            .shapes
            .iter()
            .filter_map(|s| {
                if let Shape::Text(t) = &s.shape {
                    Some(t.galley.text())
                } else {
                    None
                }
            })
            .collect();
        assert!(
            labels.iter().any(|x| x.starts_with("本机 · ")),
            "{labels:?}"
        );
        assert!(
            labels.iter().any(|x| x.starts_with("test@server:2222 · ")),
            "{labels:?}"
        );
        assert!(
            labels.contains(&["本地文件", "test@server:2222"][active]),
            "{labels:?}"
        );
        assert!(
            labels.contains(&a.tabs[active].file.path.as_str()),
            "{labels:?}"
        );
    }
}
#[test]
fn focus_shortcut_preserves_sidebar_preferences_and_active_file() {
    let ctx = Context::default();
    let mut app = App::new(ctx.clone(), Settings::default(), vec![], None);
    app.left = false;
    app.tabs
        .push(Tab::new(File::local("sample.md"), "# 1. Hello\n".into()));
    for (n, focus) in [true, false].into_iter().enumerate() {
        let press = Event::Key {
            key: Key::F11,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::NONE,
        };
        let _ = ctx.run(
            RawInput {
                events: vec![press],
                ..Default::default()
            },
            |ctx| app.shortcuts(ctx),
        );
        assert_eq!(app.focus_mode, focus, "F11 press {n}");
        assert!(!app.left && app.right);
        assert_eq!(app.tabs[app.active].file.name(), "sample.md");
    }
}
#[test]
fn tab_strip_reveals_selected_tab_after_resize_and_responds_to_mouse_wheel() {
    let ctx = Context::default();
    let mut app = App::new(ctx.clone(), Settings::default(), vec![], None);
    for i in 0..8 {
        app.tabs.push(Tab::new(
            File::local(format!("chapter-{i}.md")),
            "data".into(),
        ));
    }
    app.active = 7;
    let mut visible = vec![];
    for frame in 0..50 {
        let width = if frame < 15 { 1250. } else { 390. };
        let mut input = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(width, 200.))),
            time: Some(frame as f64 / 30.),
            ..Default::default()
        };
        if frame >= 30 {
            input.events.push(Event::PointerMoved(pos2(134., 25.)));
            input.events.push(Event::MouseWheel {
                unit: MouseWheelUnit::Point,
                delta: vec2(0., 90.),
                modifiers: Modifiers::NONE,
            });
        }
        let out = ctx.run(input, |ctx| {
            CentralPanel::default().show(ctx, |ui| {
                app.tab_strip(ui);
            });
        });
        visible.clear();
        for shape in out.shapes {
            if let Shape::Text(text) = shape.shape {
                if shape.clip_rect.contains(text.pos + vec2(1., 1.)) {
                    visible.push(text.galley.text().to_string());
                }
            }
        }
        if frame == 29 {
            assert!(visible.iter().any(|s| s == "chapter-7.md"), "{visible:?}");
        }
    }
    assert!(visible.iter().any(|s| s == "chapter-0.md"), "{visible:?}");
}
#[test]
fn discard_modal_remains_dismissible_with_many_files() {
    let ctx = Context::default();
    let mut app = App::new(ctx.clone(), Settings::default(), vec![], None);
    for i in 0..40 {
        let mut t = Tab::new(File::local(format!("folder-{i}/notes.md")), "data".into());
        t.modified = true;
        app.tabs.push(t);
    }
    app.closing = Some(String::new());
    let screen = Rect::from_min_size(Pos2::ZERO, vec2(850., 560.));
    for i in 0..4 {
        let mut raw = RawInput {
            screen_rect: Some(screen),
            ..Default::default()
        };
        if i == 3 {
            raw.events.push(Event::Key {
                key: Key::Escape,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: Modifiers::NONE,
            });
        }
        let _ = ctx.run(raw, |ctx| app.confirm_close(ctx));
        if i == 2 {
            let dialog = ctx.memory(|m| m.area_rect(Id::new("discard"))).unwrap();
            assert!(screen.contains_rect(dialog), "{dialog:?}");
            assert!(app.closing.is_some());
        }
    }
    assert!(app.closing.is_none() && !app.quit);
    assert_eq!(app.tabs.iter().filter(|t| t.dirty()).count(), 40);
}
#[test]
fn delayed_reload_cannot_overwrite_a_later_read() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("refresh.md");
    std::fs::write(&path, "old").unwrap();
    let mut app = App::new(
        Context::default(),
        Settings::default(),
        vec![File::local(path.to_string_lossy())],
        None,
    );
    app.finish_jobs();
    app.refresh_index(0, false);
    let old = app.rx.recv_timeout(Duration::from_secs(5)).unwrap();
    std::fs::write(&path, "new").unwrap();
    app.refresh_index(0, false);
    old(&mut app);
    app.finish_jobs();
    assert_eq!(app.tabs[0].source, "new");
    app.refresh_index(0, false);
    app.tabs[0].modified = true;
    app.finish_jobs();
    assert!(app.tabs[0].external && app.tabs[0].modified);
}
