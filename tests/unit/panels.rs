use super::*;
#[test]
fn checkout_refreshes_tabs_and_preserves_the_selected_repository() {
    let base = tempfile::tempdir().unwrap();
    let a = File::local(base.path().join("a").to_string_lossy());
    let b = File::local(base.path().join("b").to_string_lossy());
    for root in [&a, &b] {
        root.create(true).unwrap();
        root.git(&["init", "-q", "-b", "first"]).unwrap();
    }
    let f = a.child("file.md");
    for content in ["first", "second"] {
        if content == "second" {
            a.git(&["switch", "-c", "second"]).unwrap();
        }
        std::fs::write(&f.path, content).unwrap();
        a.git(&["add", "--", "file.md"]).unwrap();
        a.git(&[
            "-c",
            "user.name=Test",
            "-c",
            "user.email=test@example.invalid",
            "-c",
            "commit.gpgSign=false",
            "commit",
            "-q",
            "-m",
            content,
        ])
        .unwrap();
    }
    let mut app = App::new(Context::default(), Default::default(), vec![f], None);
    app.git_status(a.clone());
    app.finish_jobs();
    assert_eq!(app.tabs[0].source, "second");
    app.refresh_index(0, false);
    let old_dir = a.child("old-subdir");
    let obsolete = old_dir.id();
    app.finish_jobs();
    app.list(old_dir, true);
    let stale = app.hold_result();
    app.refresh_index(0, false);
    app.panels
        .ws
        .failures
        .insert(obsolete.clone(), "old branch".into());
    app.git_op(
        a.clone(),
        vec!["switch".into(), "--".into(), "first".into()],
    );
    assert!(app.panels.locked(&app.tabs[0].file));
    app.git_status(b.clone());
    app.finish_jobs();
    stale(&mut app);
    assert!(!app.panels.ws.tickets.contains_key(&obsolete));
    assert!(!app.panels.ws.failures.contains_key(&obsolete));
    assert_eq!(app.tabs[0].source, "first", "{}", app.status);
    assert_eq!(app.panels.repo.as_ref().unwrap().id(), b.id());
    assert!(!app.panels.locked(&app.tabs[0].file));
    a.child("notes").create(true).unwrap();
    for name in ["notes/[a].md", "notes/a.md"] {
        a.child(name).create(false).unwrap();
    }
    app.git_status(a.clone());
    app.finish_jobs();
    assert_eq!(app.panels.changes.len(), 2);
    app.git_op(
        a.clone(),
        vec!["add".into(), "--".into(), "notes/[a].md".into()],
    );
    app.finish_jobs();
    assert_eq!(
        a.git(&["diff", "--cached", "--name-only"]).unwrap().trim(),
        "notes/[a].md"
    );
}
#[test]
fn repository_callbacks_and_drafts_are_isolated() {
    let a = File::local("A");
    let b = File::local("B");
    let mut p = Panels {
        git_epoch: 1,
        repo: Some(a.clone()),
        ..Default::default()
    };
    p.drafts.entry(a.id()).or_default().message = "Only A".into();
    assert!(p.selected(&a.id(), 1));
    p.repo = Some(b.clone());
    p.git_epoch += 1;
    assert!(!p.selected(&a.id(), 1));
    assert!(p.drafts.entry(b.id()).or_default().message.is_empty());
    p.repo = Some(a.clone());
    p.git_epoch += 1;
    assert!(!p.selected(&a.id(), 1));
    assert_eq!(p.drafts[&a.id()].message, "Only A");
}
#[test]
fn git_stage_diff_unstage_and_commit_in_scratch_repo() {
    let dir = tempfile::tempdir().unwrap();
    let repo = File::local(dir.path().to_string_lossy());
    repo.git(&["init", "-q", "-b", "main"]).unwrap();
    for (key, value) in [
        ("user.name", "Test"),
        ("user.email", "test@example.invalid"),
        ("commit.gpgSign", "false"),
    ] {
        repo.git(&["config", "--local", key, value]).unwrap();
    }
    let file = repo.child("sample.md");
    std::fs::write(&file.path, "original\n").unwrap();
    let mut a = App::new(Context::default(), Default::default(), vec![], None);
    a.root(repo.clone());
    a.git_status(repo.clone());
    a.finish_jobs();
    let mut run = |cmd: &[&str]| {
        a.git_op(repo.clone(), cmd.iter().map(|s| s.to_string()).collect());
        a.finish_jobs();
        a.panels.changes.clone()
    };
    assert!(run(&["add", "--", "sample.md"])[0].2);
    assert!(run(&["commit", "-m", "first"]).is_empty());
    std::fs::write(&file.path, "edited\n").unwrap();
    assert!(repo
        .git(&["diff", "--", "sample.md"])
        .unwrap()
        .contains("+edited"));
    assert!(run(&["add", "--", "sample.md"])[0].2);
    assert!(!run(&["restore", "--staged", "--", "sample.md"])[0].2);
}
#[test]
fn close_event_waits_for_writes_but_not_reads() {
    let ctx = Context::default();
    let mut a = App::new(ctx.clone(), Default::default(), vec![], None);
    let request = |a: &mut App| {
        let mut raw = RawInput::default();
        raw.viewports
            .get_mut(&ViewportId::ROOT)
            .unwrap()
            .events
            .push(ViewportEvent::Close);
        let out = ctx.run(raw, |ctx| a.handle_close_request(ctx));
        out.viewport_output[&ViewportId::ROOT]
            .commands
            .iter()
            .any(|c| matches!(c, ViewportCommand::CancelClose))
    };
    a.busy = 1;
    assert!(!request(&mut a));
    a.panels.mutations.push(File::local("test"));
    assert!(request(&mut a));
    a.panels.mutations.clear();
    a.panels.git_busy.insert("repo".into());
    assert!(request(&mut a));
    a.panels.git_busy.clear();
    assert!(!request(&mut a));
}
#[test]
fn late_create_does_not_override_root_or_file_selection() {
    let base = tempfile::tempdir().unwrap();
    let root = File::local(base.path().to_string_lossy());
    let other = root.child("other");
    other.create(true).unwrap();
    let mut a = App::new(Context::default(), Default::default(), vec![], None);
    a.root(root.clone());
    a.finish_jobs();
    for (i, name) in ["a.md", "b.md"].into_iter().enumerate() {
        a.edit_file(Prompt {
            op: Action::File,
            file: root.clone(),
            dir: true,
            name: name.into(),
        });
        if i == 0 {
            a.root(other.clone())
        } else {
            a.open(root.child("a.md"))
        }
        a.finish_jobs();
        assert!(a.panels.entries[&root.id()]
            .iter()
            .any(|e| e.file.name() == name));
        if i == 0 {
            assert!(a.tabs.is_empty());
            assert_eq!(a.selected_root().unwrap().id(), other.id());
            a.root(root.clone());
            a.finish_jobs();
        } else {
            assert_eq!(a.tabs.len(), 1);
            assert_eq!(a.tabs[a.active].file.name(), "a.md");
        }
    }
}
#[test]
fn invalidation_blocks_stale_listing_and_reused_directory() {
    let base = tempfile::tempdir().unwrap();
    let root = File::local(base.path().to_string_lossy());
    let sub = root.child("sub");
    sub.create(true).unwrap();
    sub.child("obsolete.md").create(false).unwrap();
    let mut a = App::new(Context::default(), Default::default(), vec![], None);
    a.root(root.clone());
    a.finish_jobs();
    a.list(sub.clone(), true);
    let stale = a.hold_result();
    a.panels.invalidate_tree(&sub);
    assert!(!a.panels.entries.contains_key(&sub.id()));
    a.list(sub.clone(), true);
    a.finish_jobs();
    assert_eq!(a.panels.entries[&sub.id()].len(), 1);
    for (op, file, name) in [
        (Action::Rename, &sub, "old"),
        (Action::Dir, &root, "sub"),
        (Action::Remove, &sub, ""),
    ] {
        a.edit_file(Prompt {
            op,
            file: file.clone(),
            dir: true,
            name: name.into(),
        });
        a.finish_jobs();
        assert!(!a.panels.expanded.contains(&sub.id()));
        assert!(!a.panels.entries.contains_key(&sub.id()));
        if op == Action::Dir {
            a.list(sub.clone(), false);
            a.finish_jobs();
            assert!(a.panels.entries[&sub.id()].is_empty());
        }
    }
    stale(&mut a);
    assert!(!a.panels.entries.contains_key(&sub.id()));
    assert!(root.child("old/obsolete.md").read_text().is_ok());
    assert!(sub.list().is_err());
}
#[test]
fn staged_and_unstaged_changes_are_distinct() {
    let rows =
        git_ui::parse_status("1 MM N... 100644 100644 100644 a b a.md\0? dir/b.md\0").changes;
    assert_eq!(rows.len(), 3);
    assert!(rows[0].2);
    assert!(!rows[1].2);
    assert_eq!(rows[2].1, "dir/b.md");
}

#[test]
fn tree_double_click_keeps_the_same_file_under_the_pointer() {
    let temp = tempfile::tempdir().unwrap();
    let root = File::local(temp.path().to_string_lossy());
    for i in 0..36 {
        std::fs::write(&root.child(&format!("doc-{i:02}.md")).path, "test").unwrap();
    }
    let ctx = Context::default();
    let mut app = App::new(ctx.clone(), Default::default(), vec![], None);
    app.root(root.clone());
    app.finish_jobs();
    let draw = |a: &mut App, time: f64, events| {
        ctx.run(
            RawInput {
                time: Some(time),
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(340., 360.))),
                events,
                ..Default::default()
            },
            |ctx| {
                CentralPanel::default().show(ctx, |ui| {
                    ui.spacing_mut().item_spacing.y = 0.;
                    a.tree(ui, root.clone());
                });
            },
        )
    };
    let out = draw(&mut app, 0., vec![]);
    let pos = out
        .shapes
        .iter()
        .find_map(|shape| {
            let Shape::Text(text) = &shape.shape else {
                return None;
            };
            (text.galley.text() == "doc-07.md").then(|| text.pos + text.galley.size() * 0.5)
        })
        .unwrap();
    for i in 0..2 {
        let time = 1. + i as f64 * 0.12;
        draw(&mut app, time, vec![Event::PointerMoved(pos)]);
        for pressed in [true, false] {
            draw(
                &mut app,
                time + if pressed { 0.01 } else { 0.03 },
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
        app.finish_jobs();
        assert_eq!(app.tabs.len(), 1);
        assert_eq!(app.tabs[0].file.name(), "doc-07.md");
        assert_eq!(app.tabs[0].preview_tab, i == 0);
    }
}
