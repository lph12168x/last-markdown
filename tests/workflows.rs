//! Round trips through the real filesystem, markdown parser, settings and Git.
//! All mutating tests own a fresh directory. No user's profile or repository is used.
use last_markdown::{
    backend::{File, Server},
    document::Document,
    settings::Settings,
};
use std::fs;
use tempfile::{tempdir, TempDir};

fn tree() -> (TempDir, File) {
    let temp = tempdir().unwrap();
    let root = File::local(temp.path().to_string_lossy());
    (temp, root)
}

#[test]
fn create_edit_parse_rename_and_remove_unicode_document() {
    let (_temp, root) = tree();
    let folder = root.child("用户's notes");
    folder.create(true).unwrap();
    let file = folder.child("[manual] #1.md");
    file.create(false).unwrap();
    let text = "# 1. 第一章\r\n\r\n🦀 café\r\n\r\n## 1.1 第二节\r\n";
    file.save("", text).unwrap();
    assert_eq!(file.read().unwrap(), text.as_bytes());
    let d = Document::parse(&file.read_text().unwrap());
    assert_eq!(d.toc.len(), 2);
    assert_eq!(
        &text[d.lines[d.blocks[d.toc[1].block].line]..],
        "## 1.1 第二节\r\n"
    );
    let target = folder.child("新版.md");
    file.rename(&target).unwrap();
    assert!(file.read().is_err());
    assert_eq!(folder.list().unwrap()[0].file.id(), target.id());
    target.save(text, "").unwrap();
    assert!(target.read().unwrap().is_empty());
    target.remove(false).unwrap();
    folder.remove(true).unwrap();
    assert!(root.list().unwrap().is_empty());
}
#[test]
fn file_collisions_and_nonempty_deletion_are_non_destructive() {
    let (_temp, root) = tree();
    let dir = root.child("work");
    dir.create(true).unwrap();
    let a = dir.child("a.md");
    let b = dir.child("b.md");
    fs::write(&a.path, "draft").unwrap();
    fs::write(&b.path, "published").unwrap();
    assert!(a.create(false).is_err());
    assert!(dir.create(true).is_err());
    assert!(a.rename(&b).is_err());
    assert!(File::save_copy(std::path::Path::new(&b.path), "oops").is_err());
    assert!(dir.remove(true).is_err());
    assert_eq!(a.read_text().unwrap(), "draft");
    assert_eq!(b.read_text().unwrap(), "published");
}
#[test]
fn stale_same_size_write_can_be_rescued_to_a_new_copy() {
    let (temp, root) = tree();
    let file = root.child("notes.md");
    fs::write(&file.path, "first").unwrap();
    let loaded = file.read_text().unwrap();
    fs::write(&file.path, "later").unwrap();
    assert!(file.save(&loaded, "mine!").is_err());
    assert_eq!(file.read_text().unwrap(), "later");
    let backup = temp.path().join("recovered.md");
    File::save_copy(&backup, "mine!").unwrap();
    assert_eq!(fs::read(backup).unwrap(), b"mine!");
    assert_eq!(fs::read_dir(temp.path()).unwrap().count(), 2);
}
#[test]
fn binary_input_is_never_lossily_decoded() {
    let (_temp, root) = tree();
    let f = root.child("not-utf8.md");
    fs::write(&f.path, [0xff, 0xfe, 0x41, 0x00]).unwrap();
    assert!(f.read_text().is_err());
    assert_eq!(f.read().unwrap(), [0xff, 0xfe, 0x41, 0x00]);
}
#[test]
fn sorted_tree_includes_dotfiles_but_excludes_git_metadata() {
    let (_temp, root) = tree();
    for name in ["z", "A", ".git"] {
        root.child(name).create(true).unwrap();
    }
    for name in ["B.md", "a.md", ".notes"] {
        root.child(name).create(false).unwrap();
    }
    let rows = root.list().unwrap();
    assert_eq!(
        rows.iter()
            .map(|e| (e.dir, e.file.name()))
            .collect::<Vec<_>>(),
        [
            (true, "A"),
            (true, "z"),
            (false, ".notes"),
            (false, "a.md"),
            (false, "B.md")
        ]
    );
}
#[test]
fn native_settings_roundtrip_keeps_paths_and_modes_but_not_credentials() {
    let (temp, local) = tree();
    let s = Server {
        user: "demo".into(),
        host: "example.invalid".into(),
        port: 2222,
        key: "keys/staging".into(),
        secret: "do-not-persist".into(),
        ..Default::default()
    };
    let remote = File {
        server: Some(s.clone()),
        path: "/docs".into(),
    };
    let f = remote.child("same.md");
    let mut cfg = Settings {
        roots: vec![local.clone(), remote.clone()],
        connections: vec![s.clone()],
        active_root: Some(remote.id()),
        session: vec![local.child("same.md"), f.clone()],
        recent: vec![f.clone()],
        active: f.id(),
        dark: true,
        font: 18.,
        wheel_speed: 4.,
        size: [910., 625.],
        left: 180.,
        right: 230.,
        ..Default::default()
    };
    cfg.positions.insert(f.id(), [123., 234., 345.]);
    cfg.source_lines.insert(f.id(), 640);
    cfg.last_dirs.insert(s.id(), remote.path.clone());
    cfg.save_to(temp.path()).unwrap();
    cfg.font = 20.;
    cfg.save_to(temp.path()).unwrap();
    let raw = fs::read_to_string(temp.path().join("native.json")).unwrap();
    assert!(!raw.contains("do-not-persist") && !raw.contains("\"secret\""));
    let restored = Settings::load_from(temp.path());
    assert_eq!(restored.active, f.id());
    assert_eq!(restored.active_root, Some(remote.id()));
    assert_eq!(restored.session[1].id(), f.id());
    assert_ne!(restored.session[0].id(), f.id());
    assert_eq!(restored.last_dirs[&s.id()], "/docs");
    assert_eq!(restored.positions[&f.id()], [123., 234., 345.]);
    assert_eq!(restored.source_lines[&f.id()], 640);
    assert!(restored.connections[0].secret.is_empty());
    assert_eq!(restored.connections[0].key, s.key);
    assert!(restored.dark);
    assert_eq!(
        (
            restored.size,
            restored.font,
            restored.left,
            restored.right,
            restored.wheel_speed
        ),
        ([910., 625.], 20., 180., 230., 4.)
    );
}
#[test]
fn electron_migration_preserves_host_port_active_tab_and_scroll() {
    let (temp, local) = tree();
    let legacy = temp.path().join("composer-markdown-editor-settings.json");
    let doc = serde_json::json!({"id":"old:readme","rootId":"ssh-r","type":"ssh","path":"/r/a.md","name":"a.md"});
    let raw=serde_json::json!({"theme":"dark",
"workspaceRoots":[{"id":"local","type":"local","path":local.path},{"id":"ssh-r","type":"ssh","path":"/r","host":"host","username":"u","port":2222}],
"recentSshConnections":[{"host":"host","port":22,"username":"u","privateKeyPath":"other"},{"host":"host","port":2222,"username":"u","privateKeyPath":"k"}],
"recentFiles":[doc,{"type":"ssh","rootId":"missing","path":"/orphan.md"}],
"readingSession":{"documents":[doc],"activeId":"old:readme","scroll":{"old:readme:preview":99.5,"old:readme:source":100,"old:readme:edit":77,"old:readme:wysiwyg":55}}}).to_string();
    fs::write(&legacy, &raw).unwrap();
    let mut cfg = Settings::load_from(temp.path());
    assert!(cfg.dark);
    assert_eq!(cfg.roots.len(), 2);
    assert_eq!(cfg.active, "ssh://u@host:2222/r/a.md");
    assert_eq!(cfg.positions[&cfg.active], [99.5, 100., 77.]);
    assert_eq!(cfg.recent.len(), 1);
    assert_eq!(cfg.recent[0].id(), cfg.session[0].id());
    assert_eq!(cfg.session[0].server.as_ref().unwrap().key, "k");
    cfg.dark = false;
    cfg.save_to(temp.path()).unwrap();
    assert!(!Settings::load_from(temp.path()).dark);
    assert_eq!(fs::read_to_string(legacy).unwrap(), raw);
}
#[test]
fn missing_and_corrupted_settings_recover_without_rewriting_input() {
    let temp = tempdir().unwrap();
    assert!(Settings::load_from(temp.path()).roots.is_empty());
    let native = temp.path().join("native.json");
    fs::write(&native, "{broken").unwrap();
    assert!(Settings::load_from(temp.path()).session.is_empty());
    fs::write(
        temp.path().join("composer-markdown-editor-settings.json"),
        r#"{"theme":"dark"}"#,
    )
    .unwrap();
    assert!(Settings::load_from(temp.path()).dark);
    assert_eq!(fs::read_to_string(native).unwrap(), "{broken");
}
#[test]
fn mixed_staged_and_worktree_diffs_use_literal_paths_and_keep_their_versions() {
    let (_temp, repo) = tree();
    repo.git(&["init", "-q", "-b", "main"]).unwrap();
    let f = repo.child("spec[1].md");
    let twin = repo.child("spec1.md");
    for file in [&f, &twin] {
        fs::write(&file.path, "base\n").unwrap();
    }
    repo.git(&["add", "--", "."]).unwrap();
    repo.git(&[
        "-c",
        "user.name=Regression",
        "-c",
        "user.email=test@example.invalid",
        "-c",
        "commit.gpgSign=false",
        "commit",
        "-qm",
        "base",
    ])
    .unwrap();
    fs::write(&twin.path, "excluded\n").unwrap();
    fs::write(&f.path, "stage\n").unwrap();
    repo.git(&["add", "--", f.name()]).unwrap();
    fs::write(&f.path, "working\n").unwrap();
    let index = repo
        .git(&["diff", "--cached", "--no-color", "--", f.name()])
        .unwrap();
    let working = repo.git(&["diff", "--no-color", "--", f.name()]).unwrap();
    assert!(index.contains("-base") && index.contains("+stage") && !index.contains("excluded"));
    assert!(
        working.contains("-stage") && working.contains("+working") && !working.contains("excluded")
    );
    assert_eq!(
        repo.git(&["diff", "--cached", "--name-only"])
            .unwrap()
            .trim(),
        f.name()
    );
}

#[test]
fn real_electron_root_without_port_is_bound_to_its_connection() {
    for legacy_dir in [
        "Last Markdown",
        "Composer Markdown Editor",
        "composer-markdown-editor",
    ] {
        let temp = tempdir().unwrap();
        let legacy = temp.path().join(legacy_dir);
        fs::create_dir(&legacy).unwrap();
        let settings = serde_json::json!({"windowState":{"width":1270,"height":760,"maximized":true},
"recentSshConnections":[{"host":"dev","username":"u","port":2222,"authType":"key","privateKeyPath":"keys/dev","lastPath":"/work"}],
"workspaceRoots":[{"id":"ssh-work","name":"work","type":"ssh","path":"/work","host":"dev","username":"u"}],
"readingSession":{"documents":[{"id":"A","type":"ssh","path":"/work/item.md","rootId":"ssh-work"}],"activeId":"A","scroll":{"A:source":50}}});
        fs::write(
            legacy.join("composer-markdown-editor-settings.json"),
            settings.to_string(),
        )
        .unwrap();
        let cfg = Settings::load_from(&temp.path().join("Last Markdown"));
        assert_eq!(cfg.size, [1270., 760.]);
        assert_eq!(cfg.last_dirs["u@dev:2222"], "/work");
        assert_eq!(cfg.roots[0].id(), "ssh://u@dev:2222/work");
        assert_eq!(cfg.active, "ssh://u@dev:2222/work/item.md");
        assert_eq!(cfg.session[0].server.as_ref().unwrap().key, "keys/dev");
        assert_eq!(cfg.positions[&cfg.active], [0., 50., 0.]);
    }
}
#[test]
fn ambiguous_legacy_roots_require_one_unique_matching_path() {
    let temp = tempdir().unwrap();
    for other in ["/other", "/work"] {
        let settings = serde_json::json!({"recentSshConnections":[{"host":"dev","username":"u","port":22,"lastPath":other},{"host":"dev","username":"u","port":2222,"lastPath":"/work"}],
"workspaceRoots":[{"id":"r","type":"ssh","path":"/work","host":"dev","username":"u"}],
"recentFiles":[{"rootId":"r","type":"ssh","path":"/work/same.md"}]});
        fs::write(
            temp.path().join("composer-markdown-editor-settings.json"),
            settings.to_string(),
        )
        .unwrap();
        let cfg = Settings::load_from(temp.path());
        if other == "/work" {
            assert!(cfg.roots.is_empty() && cfg.recent.is_empty());
            assert_eq!(cfg.connections.len(), 2);
        } else {
            assert_eq!(cfg.recent[0].id(), "ssh://u@dev:2222/work/same.md");
        }
    }
}

#[test]
fn invalid_or_missing_connection_never_guesses_a_remote_endpoint() {
    let tmp = tempdir().unwrap();
    for port in ["null", "0", "-1", "65536", "\"2222\""] {
        let data = serde_json::json!({"recentSshConnections":[{"host":"dev","username":"u","port":serde_json::from_str::<serde_json::Value>(port).unwrap()}],
"workspaceRoots":[{"id":"lost","type":"ssh","path":"/docs","host":"dev","username":"u"}],
"readingSession":{"documents":[{"type":"ssh","rootId":"lost","path":"/docs/x.md"}]}});
        fs::write(
            tmp.path().join("composer-markdown-editor-settings.json"),
            data.to_string(),
        )
        .unwrap();
        let cfg = Settings::load_from(tmp.path());
        assert_eq!(cfg.unresolved_ssh_roots, 1);
        assert!(cfg.connections.is_empty() && cfg.roots.is_empty() && cfg.session.is_empty());
    }
}

#[test]
fn migrate_real_edit_key_and_repair_previous_import_only_once() {
    let temp = tempdir().unwrap();
    let root = temp.path();
    let file = File::local("notes.md");
    let v = serde_json::json!({"recentLocalDirs":["docs","docs2"],"windowState":{"maximized":true},
 "recentSshConnections":[{"username":"test","host":"example","port":22,"authType":"agent"}],
 "readingSession":{"documents":[{"id":"d","path":"notes.md"}],"scroll":{"d:preview":4,"d:source":5,"d:edit":77}}});
    fs::write(
        root.join("composer-markdown-editor-settings.json"),
        v.to_string(),
    )
    .unwrap();
    let mut cfg = Settings::load_from(root);
    assert!(cfg.maximized);
    assert_eq!(cfg.connections[0].auth, "agent");
    assert_eq!(cfg.recent_dirs, ["docs", "docs2"]);
    assert_eq!(cfg.positions[&file.id()], [4., 5., 77.]);
    cfg.migration_revision = 0;
    cfg.positions.get_mut(&file.id()).unwrap()[2] = 0.;
    cfg.save_to(root).unwrap();
    let mut repaired = Settings::load_from(root);
    assert_eq!(repaired.positions[&file.id()][2], 77.);
    repaired.positions.get_mut(&file.id()).unwrap()[2] = 0.;
    repaired.recent_dirs.clear();
    repaired.save_to(root).unwrap();
    let after = Settings::load_from(root);
    assert!(after.recent_dirs.is_empty());
    assert_eq!(after.positions[&file.id()][2], 0.);
}
#[test]
fn directory_and_host_history_are_independent_from_workspace_and_each_other() {
    let mut cfg = Settings::default();
    for i in 0..12 {
        cfg.remember_dir(&File::local(format!("dir{i}")));
    }
    cfg.remember_dir(&File::local("dir5"));
    assert_eq!(cfg.recent_dirs.len(), 10);
    assert_eq!(cfg.recent_dirs[0], "dir5");
    for port in [22, 2222] {
        let s = Server {
            host: "h".into(),
            user: "u".into(),
            port,
            ..Default::default()
        };
        cfg.last_dirs.insert(s.id(), "/docs".into());
        cfg.connections.push(s);
    }
    let id = cfg.connections[0].id();
    cfg.forget_connection(&id);
    assert_eq!(cfg.connections.len(), 1);
    assert_eq!(cfg.connections[0].port, 2222);
    assert!(!cfg.last_dirs.contains_key(&id));
    assert_eq!(cfg.recent_dirs.len(), 10);
}

#[test]
fn duplicate_remote_root_ids_and_unrelated_key_paths_are_never_reused() {
    let tmp = tempdir().unwrap();
    let v = serde_json::json!({
    "recentSshConnections":[{"username":"u","host":"h","port":22,"authType":"password","privateKeyPath":"unrelated-key"}],
    "workspaceRoots":[{"id":"duplicate","type":"ssh","host":"h","username":"u","path":"/a"},{"id":"duplicate","type":"ssh","host":"h","username":"u","path":"/b"},{"type":"ssh","host":"h","username":"u","path":"/c"}],
    "readingSession":{"documents":[{"rootId":"duplicate","type":"ssh","path":"/doc.md"},{"type":"ssh","path":"/missing.md"}]}
    });
    fs::write(
        tmp.path().join("composer-markdown-editor-settings.json"),
        v.to_string(),
    )
    .unwrap();
    let s = Settings::load_from(tmp.path());
    assert_eq!(s.connections[0].auth, "password");
    assert!(s.connections[0].key.is_empty());
    assert!(s.session.is_empty());
    assert!(s.unresolved_ssh_roots > 0);
}
