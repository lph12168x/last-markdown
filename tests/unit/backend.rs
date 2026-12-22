use super::*;
#[test]
fn reconnect_is_bounded_and_authentication_is_not_retried() {
    for (e, count) in [
        ("connection reset by peer", 2),
        ("Permission denied (publickey).", 1),
        ("Permission denied", 1),
        ("Host key verification failed.", 1),
    ] {
        let mut tried = 0;
        let result = retry_read(|| {
            tried += 1;
            Err::<(), _>(e.to_string())
        });
        assert!(result.is_err());
        assert_eq!(tried, count);
    }
    let mut first = true;
    assert_eq!(
        retry_read(|| if std::mem::take(&mut first) {
            Err("broken pipe".into())
        } else {
            Ok(7)
        }),
        Ok(7)
    );
    assert!(needs_auth(
        "Connection closed: Permission denied (password)."
    ));
    assert!(!needs_auth("Permission denied"));
}
#[test]
fn explicit_authentication_and_keepalive() {
    let mut server = Server {
        user: "u".into(),
        host: "dev".into(),
        port: 22,
        auth: "agent".into(),
        key: "invalid".into(),
        secret: "ignored".into(),
        ..Default::default()
    };
    let c = server.ssh_command().unwrap();
    let args: Vec<_> = c.get_args().map(|s| s.to_string_lossy()).collect();
    for want in [
        "ServerAliveInterval=10",
        "ServerAliveCountMax=3",
        "IdentityFile=none",
        "BatchMode=yes",
    ] {
        assert!(args.iter().any(|a| a == want));
    }
    assert!(!c.get_envs().any(|(k, _)| k == "LAST_MD_ASK"));
    server.auth = "password".into();
    let c = server.ssh_command().unwrap();
    assert!(c
        .get_args()
        .any(|a| a == "PreferredAuthentications=password"));
    assert!(c.get_envs().any(|(k, _)| k == "LAST_MD_ASK"));
    server.secret.clear();
    assert!(needs_auth(&server.ssh_command().unwrap_err()));
    server.auth = "key".into();
    assert!(server.ssh_command().unwrap_err().contains("私钥"));
}
#[test]
fn discovers_nested_repos_and_worktrees_only() {
    let t = tempfile::tempdir().unwrap();
    let r = File::local(t.path().to_string_lossy());
    for p in [
        ".git",
        "src/a/.git",
        "target/skip/.git",
        "a/b/c/d/.git",
        "tree",
    ] {
        fs::create_dir_all(t.path().join(p)).unwrap()
    }
    fs::write(t.path().join("tree/.git"), "gitdir: example").unwrap();
    assert_eq!(
        r.discover_git()
            .unwrap()
            .iter()
            .map(File::id)
            .collect::<Vec<_>>(),
        [r.id(), r.child("src/a").id(), r.child("tree").id()]
    );
}
#[test]
fn same_file_aliases() {
    let a = File::local("a.md");
    let b = File::local("sub/../a.md");
    assert_eq!(a.id(), b.id());
    assert!(a.contains_id(&b.id()));
    assert_eq!(a.parent().child("图.png").id(), File::local("图.png").id());
    let root = File {
        path: "/work".into(),
        server: Some(Server::default()),
    };
    assert!(root.contains_id(&root.child("folder/../a.md").id()));
    assert!(!root.contains_id(&root.child("../work2/a.md").id()));
    assert!(!root.contains_id(&a.id()));
    assert_eq!(root.child("folder/../a.md").id(), root.child("a.md").id());
    if cfg!(windows) {
        assert_eq!(a.id(), File::local(r"SUB\..\A.md").id());
    }
}
#[test]
fn missing_explicit_key_is_rejected() {
    let s = Server {
        host: "example.invalid".into(),
        user: "test".into(),
        port: 22,
        key: "missing-test-key.invalid".into(),
        ..Default::default()
    };
    assert!(s.home().unwrap_err().contains("私钥"));
}
#[test]
fn remote_names() {
    let server = Server {
        secret: "secret".into(),
        ..Default::default()
    };
    assert!(server.without_secret().secret.is_empty());
    let remote = File {
        server: Some(server),
        path: "/home/user/doc.md".into(),
    };
    assert_eq!(remote.parent().path, "/home/user");
    assert_eq!(quote("a'b"), "'a'\\''b'");
}
#[test]
#[ignore = "requires LAST_MD_TEST_SSH=user@host and LAST_MD_TEST_DIR pointing to an existing scratch directory"]
fn ssh_roundtrip() {
    let host = std::env::var("LAST_MD_TEST_SSH").unwrap();
    let (user, host) = host.split_once('@').unwrap();
    let root = File {
        path: std::env::var("LAST_MD_TEST_DIR").unwrap(),
        server: Some(Server {
            user: user.into(),
            host: host.into(),
            port: 22,
            ..Default::default()
        }),
    };
    let f = root.child(&format!("last-md-{}-test '混合'.md", std::process::id()));
    f.create(false).unwrap();
    let result = std::panic::catch_unwind(|| {
        let data = "标题 + raw $文字\n".repeat(6000);
        f.save("", &data).unwrap();
        assert_eq!(f.read_text().unwrap(), data);
        assert!(f.save(&"x".repeat(data.len()), "outdated").is_err());
        assert_eq!(f.read_text().unwrap(), data);
        let server = f.server.as_ref().unwrap();
        server
            .ssh(&format!("chmod 444 -- {}", quote(&f.path)), None)
            .unwrap();
        assert!(f.save(&data, "overwrite").unwrap_err().contains("只读"));
        assert_eq!(f.read_text().unwrap(), data);
        server
            .ssh(&format!("chmod 600 -- {}", quote(&f.path)), None)
            .unwrap();
        f.save(&data, "").unwrap();
        assert_eq!(f.read_text().unwrap(), "");
    });
    f.remove(false).unwrap();
    assert!(result.is_ok());
}
#[test]
fn parallel_saves_with_the_same_stem_are_independent() {
    let base = tempfile::tempdir().unwrap();
    let root = File::local(base.path().to_string_lossy());
    std::thread::scope(|scope| {
        for ext in ["txt", "md", "rs", "csv"] {
            let file = root.child(&format!("spec.{ext}"));
            file.create(false).unwrap();
            scope.spawn(move || {
                let content = ext.repeat(100000);
                file.save("", &content).unwrap();
                assert_eq!(file.read_text().unwrap(), content);
            });
        }
    });
    assert_eq!(root.list().unwrap().len(), 4);
}
#[test]
fn save_rejects_stale_text() {
    let path = std::env::temp_dir().join(format!("lastmd-test-{}", std::process::id()));
    let f = File::local(path.to_string_lossy());
    f.create(false).unwrap();
    f.save("", "一").unwrap();
    assert!(f.save("", "二").is_err());
    assert_eq!(f.read_text().unwrap(), "一");
    f.remove(false).unwrap();
}

#[test]
fn remote_paths_are_posix_and_parent_checks_are_component_aware() {
    let root = File {
        server: Some(Server {
            user: "test".into(),
            host: "host".into(),
            port: 2222,
            ..Default::default()
        }),
        path: "/docs".into(),
    };
    assert_eq!(
        root.child("a/../b/./文.md").normalized().path,
        "/docs/b/文.md"
    );
    assert_eq!(root.child("../../../test").normalized().path, "/test");
    assert_eq!(root.parent().parent().path, "/");
    assert!(root.contains_id(&root.child("x").id()));
    assert!(!root.contains_id("ssh://test@host:2222/docs-archive/x"));
    assert!(!root.contains_id("ssh://test@host:22/docs/x"));
    assert!(!root.contains_id("/docs/x"));
}
#[test]
fn invalid_ssh_endpoints_fail_before_opening_a_connection() {
    for (user, host, port) in [
        ("", "host", 22),
        ("u", "", 22),
        ("-u", "host", 22),
        ("u", "-host", 22),
        ("u", "host name", 22),
        ("u", "host", 0),
    ] {
        let server = Server {
            user: user.into(),
            host: host.into(),
            port,
            ..Default::default()
        };
        assert!(server.home().unwrap_err().contains("用户名"));
    }
}
