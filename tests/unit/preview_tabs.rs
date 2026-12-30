use super::*;

fn sample() -> (tempfile::TempDir, App, [File; 3]) {
    let dir = tempfile::tempdir().unwrap();
    let root = File::local(dir.path().to_string_lossy());
    let files = ["first.md", "second.md", "third.md"].map(|name| {
        let file = root.child(name);
        std::fs::write(&file.path, "# 1. First\n\ntext\n\n# 2. Last\n").unwrap();
        file
    });
    let mut app = App::new(
        Context::default(),
        Settings::default(),
        vec![files[0].clone()],
        None,
    );
    app.finish_jobs();
    (dir, app, files)
}

fn click_tab(app: &mut App, x: f32, time: f64) {
    let ctx = app.ctx.clone();
    let pos = pos2(x, 28.);
    for (i, pressed) in [None, Some(true), Some(false)].into_iter().enumerate() {
        let mut events = vec![Event::PointerMoved(pos)];
        if let Some(pressed) = pressed {
            events.push(Event::PointerButton {
                pos,
                button: PointerButton::Primary,
                pressed,
                modifiers: Modifiers::NONE,
            });
        }
        let _ = ctx.run(
            RawInput {
                time: Some(time + i as f64 * 0.01),
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(950., 360.))),
                events,
                ..Default::default()
            },
            |ctx| {
                CentralPanel::default().show(ctx, |ui| app.tab_strip(ui));
            },
        );
    }
}

#[test]
fn preview_is_reused_until_tab_double_click_and_keeps_reading_position() {
    let (_dir, mut app, [a, b, c]) = sample();
    app.tabs[0].offsets = [75., 4., 7.];
    app.tabs[0].source_line = 2;
    app.open(b.clone());
    app.finish_jobs();
    assert_eq!(app.tabs.len(), 1);
    assert_eq!(app.tabs[0].id, b.id());
    click_tab(&mut app, 60., 1.);
    assert!(app.tabs[0].preview_tab);
    click_tab(&mut app, 60., 1.15);
    assert!(!app.tabs[0].preview_tab);
    app.open(a.clone());
    app.finish_jobs();
    assert_eq!(app.tabs[1].offsets, [75., 4., 7.]);
    assert_eq!(app.tabs[1].source_line, 2);
    app.activate(0);
    app.open(c.clone());
    app.finish_jobs();
    assert_eq!(app.tabs.len(), 2);
    assert_eq!(app.tabs[0].id, b.id());
    assert_eq!(app.tabs[app.active].id, c.id());
    assert!(app.tabs[1].preview_tab);
    app.open(b);
    app.finish_jobs();
    assert_eq!(app.active, 0);
    assert!(!app.tabs[0].preview_tab);
}

#[test]
fn late_reads_and_failed_opens_leave_the_visible_document_alone() {
    let (_dir, mut app, [a, b, c]) = sample();
    app.open(b.clone());
    let delayed = app.hold_result();
    app.open(c.clone());
    app.finish_jobs();
    delayed(&mut app);
    assert_eq!(app.tabs.len(), 1);
    assert_eq!(app.tabs[0].id, c.id());
    assert!(!app.cfg.recent.iter().any(|f| f.id() == b.id()));
    app.open(a.parent().child("missing.md"));
    app.finish_jobs();
    assert!(app.status.contains("打开失败"));
    assert_eq!(app.tabs[0].id, c.id());
    assert!(app.tabs[0].preview_tab);
    app.open(b.clone());
    let late = app.hold_result();
    click_tab(&mut app, 60., 1.);
    click_tab(&mut app, 60., 1.15);
    late(&mut app);
    app.finish_jobs();
    assert_eq!(app.tabs.len(), 2);
    assert_eq!(app.tabs[0].id, c.id());
    assert!(!app.tabs[0].preview_tab);
    assert_eq!(app.tabs[1].id, b.id());
}

#[test]
fn dirty_saving_and_saved_files_are_never_recycled() {
    let (_dir, mut app, [a, b, c]) = sample();
    app.open(b.clone());
    let late = app.hold_result();
    app.tabs[0].source = "local draft".into();
    app.tabs[0].modified = true;
    late(&mut app);
    app.finish_jobs();
    assert_eq!(app.tabs[0].source, "local draft");
    assert_eq!(app.tabs[0].id, a.id());
    assert!(!app.tabs[0].preview_tab);
    app.tabs[1].source = "saving".into();
    app.tabs[1].modified = true;
    app.save(false);
    let saved = app.hold_result();
    app.open(c.clone());
    app.finish_jobs();
    assert_eq!(app.tabs.len(), 3);
    assert_eq!(app.tabs[1].id, b.id());
    assert!(app.tabs[1].saving);
    saved(&mut app);
    assert!(!app.tabs[1].dirty() && !app.tabs[1].preview_tab);
    assert_eq!(b.read_text().unwrap(), "saving");
    assert_eq!(app.tabs[app.active].id, c.id());
}

#[test]
fn multi_open_and_reload_keep_files_and_promote_pending_requests() {
    let (_dir, mut app, [a, b, c]) = sample();
    app.open(b.clone());
    let late = app.hold_result();
    app.open_files(vec![a.clone(), b.clone(), c.clone()]);
    app.finish_jobs();
    late(&mut app);
    app.finish_jobs();
    assert_eq!(app.tabs.len(), 3);
    assert_eq!(app.tabs[app.active].id, c.id());
    assert!(app.tabs.iter().all(|t| !t.preview_tab));
    app.refresh();
    app.finish_jobs();
    assert!(!app.tabs[app.active].preview_tab);
    app.close(app.active, false);
    app.open(c);
    app.finish_jobs();
    app.refresh();
    app.finish_jobs();
    assert!(app.tabs[app.active].preview_tab);
}

#[test]
fn an_inflight_link_uses_latest_anchor_and_keeps_one_read() {
    let (_dir, mut app, [_, b, _]) = sample();
    app.open(b.clone());
    let loaded = app.hold_result();
    app.open_link(b.clone(), Some("2-last".into()));
    assert_eq!(app.loading.len(), 1);
    loaded(&mut app);
    app.finish_jobs();
    let tab = &app.tabs[app.active];
    assert_eq!(app.tabs.len(), 1);
    assert_eq!(tab.current, tab.doc.toc[1].block);
    assert_eq!(tab.id, b.id());
}

#[test]
fn typing_in_preview_pins_it_before_opening_another_file() {
    let (_dir, mut app, [a, b, _]) = sample();
    let ctx = app.ctx.clone();
    app.tabs[0].switch(Mode::Source);
    for events in [vec![], vec![Event::Text("draft".into())]] {
        let _ = ctx.run(
            RawInput {
                events,
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(960., 600.))),
                ..Default::default()
            },
            |ctx| {
                CentralPanel::default().show(ctx, |ui| app.central(ui));
            },
        );
    }
    assert!(app.tabs[0].dirty());
    assert!(!app.tabs[0].preview_tab);
    app.open(b);
    app.finish_jobs();
    assert_eq!(app.tabs.len(), 2);
    assert_eq!(app.tabs[0].id, a.id());
    assert!(app.tabs[0].dirty());
    assert!(!a.read_text().unwrap().contains("draft"));
}

#[test]
fn rapid_clicks_on_different_tabs_do_not_pin_a_preview() {
    let (_dir, mut app, [_, b, c]) = sample();
    app.open_pinned(b.clone());
    app.finish_jobs();
    click_tab(&mut app, 212., 1.);
    click_tab(&mut app, 60., 1.12);
    assert!(app.tabs[0].preview_tab);
    app.open(c.clone());
    app.finish_jobs();
    assert_eq!(app.tabs.len(), 2);
    assert_eq!(app.tabs[0].id, c.id());
    assert_eq!(app.tabs[1].id, b.id());
}
