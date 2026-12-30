use super::*;
fn app() -> App {
    App::new(Context::default(), Settings::default(), vec![], None)
}
#[test]
fn physical_wheel_does_not_rescale_touchpad_zoom_or_horizontal_gestures() {
    let a = app();
    assert_eq!(a.cfg.wheel_speed, 3.);
    let mut raw = RawInput::default();
    for (unit, modifiers) in [
        (MouseWheelUnit::Line, Modifiers::NONE),
        (MouseWheelUnit::Line, Modifiers::CTRL),
        (MouseWheelUnit::Line, Modifiers::SHIFT),
        (MouseWheelUnit::Point, Modifiers::NONE),
        (MouseWheelUnit::Page, Modifiers::NONE),
    ] {
        raw.events.push(Event::MouseWheel {
            unit,
            delta: vec2(1., -1.),
            modifiers,
        });
    }
    scale_wheel(&mut raw, a.cfg.wheel_speed);
    for (i, e) in raw.events.iter().enumerate() {
        if let Event::MouseWheel { delta, .. } = e {
            assert_eq!(*delta, vec2(1., if i == 0 { -3. } else { -1. }));
        }
    }
}
#[test]
fn explicitly_switching_directory_wins_over_pending_file_and_reopening_wins_again() {
    let base = tempfile::tempdir().unwrap();
    let root = File::local(base.path().to_string_lossy());
    let old = root.child("old.md");
    let new = root.child("new.md");
    let other = root.child("other");
    for f in [&old, &new] {
        f.create(false).unwrap();
    }
    other.create(true).unwrap();
    let mut a = app();
    a.open(old.clone());
    a.finish_jobs();
    a.open(new.clone());
    a.root(other.clone());
    a.finish_jobs();
    assert_eq!(a.tabs[a.active].id, old.id());
    assert_eq!(a.cfg.active_root.clone().unwrap(), other.id());
    assert_eq!(a.tabs.len(), 1);
    a.open(new.clone());
    a.finish_jobs();
    assert_eq!(a.tabs[a.active].id, new.id());
    assert_eq!(a.tabs.len(), 1);
    a.close(a.active, false);
    a.open(new.clone());
    a.root(other);
    a.open(new.clone());
    a.finish_jobs();
    assert_eq!(a.tabs[a.active].id, new.id());
    assert_eq!(a.cfg.roots.len(), 2);
}
#[test]
fn restored_loose_tab_does_not_recreate_removed_root() {
    let dir = tempfile::tempdir().unwrap();
    let f = File::local(dir.path().join("loose.md").to_string_lossy());
    f.create(false).unwrap();
    let mut a = app();
    a.cfg.session = vec![f.clone()];
    a.restore();
    a.finish_jobs();
    assert_eq!(a.tabs[0].id, f.id());
    assert!(a.cfg.roots.is_empty());
}
#[test]
fn old_git_diff_cannot_take_focus_or_change_active_index() {
    let mut a = app();
    let diff = || {
        let mut t = Tab::new(File::local("example.md"), "diff".into());
        t.id = "diff:example".into();
        t.readonly = true;
        t
    };
    a.request_document("diff:example");
    a.tabs
        .push(Tab::new(File::local("notes.md"), "edit".into()));
    a.activate(0);
    a.receive_diff(diff());
    assert_eq!(a.tabs[a.active].file.name(), "notes.md");
    a.request_document("diff:example");
    a.receive_diff(diff());
    assert_eq!(a.tabs.len(), 2);
    assert_eq!(a.active, 1);
    a.finish_jobs();
}
#[test]
fn failed_session_items_survive_successful_partial_restore_and_close() {
    let temp = tempfile::tempdir().unwrap();
    let root = File::local(temp.path().to_string_lossy());
    let f = root.child("open.md");
    f.create(false).unwrap();
    let missing = root.child("missing.md");
    let mut a = app();
    a.cfg.session = vec![f.clone(), missing.clone()];
    a.restore();
    a.finish_jobs();
    a.record_session();
    assert_eq!(a.cfg.session.len(), 2);
    a.close(0, false);
    a.record_session();
    assert_eq!(a.cfg.session.len(), 1);
    assert_eq!(a.cfg.session[0].id(), missing.id());
    missing.create(false).unwrap();
    a.restore();
    a.finish_jobs();
    assert!(a.unrestored.is_empty());
    a.close(0, false);
    a.record_session();
    assert!(a.cfg.session.is_empty());
}
#[test]
fn drag_drop_shortcuts_and_preferences() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("drag.md");
    std::fs::write(&path, "# 1. Test\n\nHello").unwrap();
    let mut a = app();
    let ctx = a.ctx.clone();
    let _ = ctx.run(
        RawInput {
            dropped_files: vec![DroppedFile {
                path: Some(path.clone()),
                ..Default::default()
            }],
            ..Default::default()
        },
        |ctx| a.shortcuts(ctx),
    );
    a.finish_jobs();
    assert_eq!(a.tabs.len(), 1);
    let press = |a: &mut App, key, modifiers| {
        let raw = RawInput {
            events: vec![Event::Key {
                key,
                modifiers,
                pressed: true,
                physical_key: None,
                repeat: false,
            }],
            modifiers,
            ..Default::default()
        };
        let _ = ctx.run(raw, |ctx| a.shortcuts(ctx));
    };
    press(&mut a, Key::B, Modifiers::COMMAND);
    assert!(!a.left && a.right);
    press(&mut a, Key::B, Modifiers::COMMAND | Modifiers::SHIFT);
    assert!(!a.right);
    press(&mut a, Key::F, Modifiers::COMMAND);
    assert!(a.tabs[0].find_visible());
    press(&mut a, Key::Comma, Modifiers::COMMAND);
    assert!(a.panels.settings);
    a.cfg.wheel_speed = 4.5;
    a.cfg.dark = true;
    let loaded: Settings = serde_json::from_str(&serde_json::to_string(&a.cfg).unwrap()).unwrap();
    assert_eq!(loaded.wheel_speed, 4.5);
    assert!(loaded.dark);
    let copy = dir.path().join("copy.md");
    File::save_copy(&copy, &a.tabs[0].source).unwrap();
    assert_eq!(std::fs::read(&copy).unwrap(), std::fs::read(&path).unwrap());
    assert!(File::save_copy(&copy, "overwrite").is_err());
    a.panels.settings = false;
    press(&mut a, Key::W, Modifiers::COMMAND);
    assert!(a.tabs.is_empty());
}
#[test]
fn app_save_close_refresh_and_recent_on_local_file() {
    let dir = tempfile::tempdir().unwrap();
    let f = File::local(dir.path().join("测试.md").to_string_lossy());
    f.create(false).unwrap();
    let mut a = app();
    a.open(f.clone());
    a.finish_jobs();
    a.tabs[0].source = "内容\n".into();
    a.tabs[0].modified = true;
    a.close(0, false);
    assert_eq!(a.closing.take(), Some(f.id()));
    a.save(false);
    a.finish_jobs();
    assert_eq!(f.read_text().unwrap(), "内容\n");
    assert!(!a.tabs[0].dirty());
    f.save("内容\n", "外部\n").unwrap();
    a.refresh();
    a.finish_jobs();
    assert_eq!(a.tabs[0].source, "外部\n");
    a.close(0, false);
    a.open(a.cfg.recent[0].clone());
    a.finish_jobs();
    assert_eq!(a.tabs[0].id, f.id());
    assert_eq!(a.cfg.recent.len(), 1);
}
