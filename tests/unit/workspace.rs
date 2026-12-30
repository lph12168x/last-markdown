use super::*;
fn app() -> App {
    App::new(Context::default(), Default::default(), vec![], None)
}
fn ssh(port: u16, path: &str) -> File {
    File {
        server: Some(Server {
            user: "demo".into(),
            host: "example.invalid".into(),
            port,
            ..Default::default()
        }),
        path: path.into(),
    }
}
#[test]
fn shell_and_sftp_do_not_share_sessions_or_retarget_documents() {
    let mut a = app();
    let shell = ssh(22, "/docs");
    let mut sftp = shell.clone();
    let server = sftp.server.as_mut().unwrap();
    server.sftp_only = true;
    let server = server.clone();
    assert_ne!(sftp.id(), shell.id());
    assert!(sftp.id().starts_with("sftp://"));
    a.register_root(shell.clone());
    let file = shell.child("doc.md");
    let mut t = Tab::new(file.clone(), "draft".into());
    t.modified = true;
    a.tabs.push(t);
    a.update_server(&server);
    a.register_root(sftp);
    a.disconnect(&server).unwrap();
    assert_eq!(a.tabs[0].id, file.id());
    assert!(a.tabs[0].dirty());
    assert!(!a.tabs[0].file.server.as_ref().unwrap().sftp_only);
    assert_eq!(a.cfg.roots[0].id(), shell.id());
}
#[test]
fn workspace_identity_and_host_last_directory_are_independent() {
    let mut a = app();
    let (first, second, other) = (ssh(22, "/a"), ssh(22, "/b"), ssh(2222, "/a"));
    for f in [&first, &second, &other, &first] {
        a.register_root(f.clone());
    }
    assert_eq!(a.cfg.roots.len(), 3);
    a.use_local();
    assert!(!a.is_remote());
    assert_eq!(
        a.preferred_dir(first.server.as_ref().unwrap())
            .unwrap()
            .id(),
        first.id()
    );
    assert_eq!(
        a.preferred_dir(other.server.as_ref().unwrap())
            .unwrap()
            .id(),
        other.id()
    );
    a.register_root(other.clone());
    let cfg = serde_json::from_str(&serde_json::to_string(&a.cfg).unwrap()).unwrap();
    let b = App::new(Context::default(), cfg, vec![], None);
    assert_eq!(b.selected_root().unwrap().id(), other.id());
}
#[test]
fn removal_does_not_recreate_root_when_switching_tabs() {
    let base = tempfile::tempdir().unwrap();
    let root = File::local(base.path().to_string_lossy());
    let f = root.child("a.md");
    f.create(false).unwrap();
    let mut a = app();
    a.open(f);
    a.finish_jobs();
    a.remove_root(&root);
    a.activate(0);
    assert!(a.cfg.roots.is_empty());
    assert_eq!(a.tabs.len(), 1);
}
#[test]
fn login_cancel_is_transactional_and_filters_ignore_hidden_rows() {
    let mut a = app();
    let root = File::local("local").normalized();
    a.register_root(root.clone());
    let dir = ssh(22, "/demo");
    a.browse(
        File {
            path: "relative".into(),
            ..dir.clone()
        },
        true,
        true,
    );
    let b = a.panels.ws.picker.as_mut().unwrap();
    assert!(!b.error.is_empty());
    b.dir = dir.clone();
    b.input = dir.path.clone();
    b.error.clear();
    b.rows = vec![
        Entry {
            file: dir.child(".hidden"),
            dir: true,
        },
        Entry {
            file: dir.child("Docs"),
            dir: true,
        },
        Entry {
            file: dir.child("Docs.md"),
            dir: false,
        },
    ];
    b.filter();
    assert_eq!(b.matches, [1]);
    b.hidden = true;
    b.filter();
    assert_eq!(b.matches, [0, 1]);
    b.folder = false;
    b.query = "dOc".into();
    b.filter();
    assert_eq!(b.matches, [1, 2]);
    b.folder = true;
    b.input = "/other".into();
    a.accept_dir();
    assert!(a.panels.ws.picker.is_some());
    a.panels.ws.picker = None;
    assert_eq!(a.selected_root().unwrap().id(), root.id());
}
#[test]
fn disconnect_protects_dirty_documents_and_forgets_live_credentials() {
    let mut a = app();
    let mut dir = ssh(22, "/documents");
    let s = dir.server.as_mut().unwrap();
    s.secret = "temporary".into();
    let s = s.clone();
    a.cfg.connections.push(s.without_secret());
    a.register_root(dir.clone());
    let f = dir.child("test.md");
    a.tabs.push(Tab::new(f.clone(), "a".into()));
    a.tabs[0].modified = true;
    a.cfg.recent.push(f.clone());
    a.cfg.session.push(f.clone());
    assert!(a.disconnect(&s).is_err());
    assert_eq!(a.tabs.len(), 1);
    a.tabs[0].modified = false;
    let mut diff = Tab::new(f, "diff".into());
    diff.readonly = true;
    diff.id = "diff:1".into();
    a.tabs.push(diff);
    a.busy = 1;
    a.disconnect(&s).unwrap();
    assert!(a.tabs.is_empty() && !a.is_remote() && a.cfg.session.is_empty());
    assert!(a.cfg.recent[0].server.as_ref().unwrap().secret.is_empty());
    assert!(a.cfg.connections[0].secret.is_empty());
    a.register_root(dir);
    a.cfg.forget_connection(&s.id());
    a.disconnect(&s).unwrap();
    assert!(a.cfg.connections.is_empty());
    assert!(!a.cfg.last_dirs.contains_key(&s.id()));
}
#[test]
fn file_actions_refresh_tree_rename_clean_tabs_and_protect_unsaved_documents() {
    let base = tempfile::tempdir().unwrap();
    let root = File::local(base.path().to_string_lossy());
    let mut a = app();
    a.root(root.clone());
    a.finish_jobs();
    let act = |a: &mut App, op, file: &File, dir, name: &str| {
        a.edit_file(Prompt {
            op,
            file: file.clone(),
            dir,
            name: name.into(),
        });
        a.finish_jobs();
    };
    act(&mut a, Action::Dir, &root, true, "sub");
    let sub = root.child("sub");
    act(&mut a, Action::File, &sub, true, "test.md");
    let f = sub.child("test.md");
    assert_eq!(a.tabs[0].id, f.id());
    a.tabs[0].modified = true;
    act(&mut a, Action::Rename, &f, false, "new.md");
    assert!(f.read_text().is_ok());
    a.tabs[0].modified = false;
    act(&mut a, Action::Rename, &f, false, "new.md");
    let dest = sub.child("new.md");
    assert!(dest.read_text().is_ok());
    assert_eq!(a.tabs[0].id, dest.id());
    assert_eq!(a.cfg.recent[0].id(), dest.id());
    assert!(f.read_text().is_err());
    a.tabs.clear();
    act(&mut a, Action::Remove, &dest, false, "");
    act(&mut a, Action::Remove, &sub, true, "");
    assert!(root.list().unwrap().is_empty());
    assert!(a.panels.entries[&root.id()].is_empty());
}

#[test]
#[ignore = "Requires LAST_MD_TEST_SSH and a remote scratch directory"]
fn ssh_and_local_same_name_save_and_late_create() {
    let host = std::env::var("LAST_MD_TEST_SSH").unwrap();
    let (user, host) = host.split_once('@').unwrap();
    let remote = File {
        path: std::env::var("LAST_MD_TEST_DIR").unwrap(),
        server: Some(Server {
            user: user.into(),
            host: host.into(),
            port: 22,
            ..Default::default()
        }),
    }
    .child(&format!("last-md-isolation-{}", std::process::id()));
    remote.create(true).unwrap();
    let file = remote.child("same.md");
    let new = remote.child("late.md");
    let result = std::panic::catch_unwind(|| {
        let temp = tempfile::tempdir().unwrap();
        let local = File::local(temp.path().to_string_lossy());
        let twin = local.child("same.md");
        twin.create(false).unwrap();
        file.create(false).unwrap();
        let mut a = app();
        a.open_pinned(file.clone());
        a.finish_jobs();
        a.open(twin.clone());
        a.finish_jobs();
        assert_eq!(a.tabs.len(), 2);
        a.activate(0);
        a.tabs[0].source = "remote-mark".into();
        a.tabs[0].modified = true;
        a.save_test_file();
        a.activate(1);
        a.tabs[1].source = "local-mark".into();
        a.tabs[1].modified = true;
        a.finish_jobs();
        assert!(a.status.is_empty(), "{}", a.status);
        assert!(!a.tabs[0].dirty() && a.tabs[1].dirty());
        assert_eq!(a.tabs[a.active].id, twin.id());
        a.save_test_file();
        a.finish_jobs();
        assert_eq!(file.read_text().unwrap(), "remote-mark");
        assert_eq!(twin.read_text().unwrap(), "local-mark");
        a.activate(0);
        file.save("remote-mark", "external-mark").unwrap();
        a.tabs[0].source = "conflicting-mark".into();
        a.tabs[0].modified = true;
        a.save_test_file();
        a.activate(1);
        a.finish_jobs();
        assert!(a.tabs[0].dirty() && !a.tabs[1].dirty());
        assert!(a.status.contains(&file.id()), "{}", a.status);
        assert_eq!(file.read_text().unwrap(), "external-mark");
        assert_eq!(twin.read_text().unwrap(), "local-mark");
        a.activate(0);
        a.edit_file(Prompt {
            op: Action::File,
            file: remote.clone(),
            dir: true,
            name: "late.md".into(),
        });
        a.activate(1);
        a.finish_jobs();
        assert_eq!(a.tabs[a.active].id, twin.id());
        assert_eq!(a.selected_root().unwrap().id(), local.id());
        assert_eq!(new.read_text().unwrap(), "");
        assert!(a.panels.entries[&remote.id()]
            .iter()
            .any(|e| e.file.id() == new.id()));
    });
    let cleanup = [new.remove(false), file.remove(false), remote.remove(true)];
    if let Err(err) = result {
        std::panic::resume_unwind(err);
    }
    for r in cleanup {
        r.unwrap();
    }
}
#[test]
#[ignore = "Requires LAST_MD_TEST_SSH and a remote scratch directory"]
fn ssh_workspace_login_navigation_cancel_reconnect_and_disconnect() {
    let host = std::env::var("LAST_MD_TEST_SSH").unwrap();
    let (user, host) = host.split_once('@').unwrap();
    let server = Server {
        user: user.into(),
        host: host.into(),
        port: 22,
        ..Default::default()
    };
    let base = File {
        path: std::env::var("LAST_MD_TEST_DIR").unwrap(),
        server: Some(server.clone()),
    };
    let dir = base.child(&format!("ws-test-{}-文档", std::process::id()));
    let child = dir.child("docs");
    let file = child.child("sample file.md");
    dir.create(true).unwrap();
    let result = std::panic::catch_unwind(|| {
        child.create(true).unwrap();
        file.create(false).unwrap();
        file.save("", "# 1. Intro\n").unwrap();
        let local = tempfile::tempdir().unwrap();
        let local = File::local(local.path().to_string_lossy());
        let mut a = app();
        a.root(local.clone());
        a.finish_jobs();
        a.ssh_dialog(Some(dir.clone()));
        a.connect();
        a.finish_jobs();
        assert_eq!(a.panels.ws.picker.as_ref().unwrap().matches.len(), 1);
        a.panels.ws.picker = None;
        assert!(!a.is_remote(), "cancel must keep the local route");
        a.ssh_dialog(Some(dir.clone()));
        a.connect();
        a.finish_jobs();
        a.accept_dir();
        assert!(a.is_remote());
        assert_eq!(a.selected_root().unwrap().id(), dir.id());
        a.click_test_command("打开目录");
        a.finish_jobs();
        let picker = a.panels.ws.picker.as_ref().unwrap();
        assert!(picker.folder && picker.error.is_empty());
        assert_eq!(picker.dir.id(), dir.id());
        a.visit("/does-not-exist-lastmd-probe".into());
        a.visit(child.path.clone());
        a.finish_jobs();
        assert_eq!(a.panels.ws.picker.as_ref().unwrap().dir.id(), child.id());
        a.accept_dir();
        a.click_test_command("打开文件");
        a.finish_jobs();
        let picker = a.panels.ws.picker.as_ref().unwrap();
        assert!(!picker.folder);
        let item = picker.rows[picker.matches[0]].file.clone();
        assert_eq!(item.id(), file.id());
        a.open_selected(item);
        a.finish_jobs();
        assert_eq!(a.tabs[0].source, "# 1. Intro\n");
        a.tabs[0].source = "# 1. 修改\n".to_owned();
        a.tabs[0].modified = true;
        a.save_test_file();
        a.finish_jobs();
        assert_eq!(file.read_text().unwrap(), "# 1. 修改\n");
        a.use_local();
        a.finish_jobs();
        assert!(!a.is_remote());
        a.activate(0);
        a.finish_jobs();
        assert!(a.is_remote());
        a.refresh_index(0, false);
        let mut rotated = server.clone();
        rotated.key = "sample-not-used".into();
        a.update_server(&rotated);
        a.finish_jobs();
        assert_eq!(a.tabs[0].file.server.as_ref().unwrap().key, rotated.key);
        a.update_server(&server);
        a.disconnect(&server).unwrap();
        a.finish_jobs();
        assert!(!a.is_remote() && a.tabs.is_empty());
        assert_eq!(a.selected_root().unwrap().id(), local.id());
    });
    let cleanup = [file.remove(false), child.remove(true), dir.remove(true)];
    if let Err(e) = result {
        std::panic::resume_unwind(e)
    }
    for r in cleanup {
        r.unwrap();
    }
}
