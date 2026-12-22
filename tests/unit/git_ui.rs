use super::*;
use std::fs;
fn repository() -> (tempfile::TempDir, File) {
    let temp = tempfile::tempdir().unwrap();
    let root = File::local(temp.path().to_string_lossy());
    root.git(&["init", "-q", "-b", "main"]).unwrap();
    for (key, value) in [
        ("user.name", "Local Reviewer"),
        ("user.email", "review@test.invalid"),
        ("commit.gpgSign", "false"),
        ("core.autocrlf", "false"),
    ] {
        root.git(&["config", "--local", key, value]).unwrap();
    }
    (temp, root)
}

#[test]
fn git_discovery_init_and_switch_repository() {
    let temp = tempfile::tempdir().unwrap();
    let dir = File::local(temp.path().to_string_lossy());
    let mut app = App::new(Context::default(), Default::default(), vec![], None);
    app.git_status(dir.clone());
    app.finish_jobs();
    assert!(app.panels.git.paths.is_empty());
    app.git_op(dir.clone(), vec!["init".into()]);
    app.finish_jobs();
    assert!(app.panels.git.unborn);
    let inner = dir.child("sub dir").child("repo");
    fs::create_dir_all(&inner.path).unwrap();
    inner.git(&["init", "-q", "-b", "inner"]).unwrap();
    app.git_status(dir.clone());
    app.finish_jobs();
    assert_eq!(app.panels.git.paths.len(), 2);
    app.select_repo(inner.clone());
    app.finish_jobs();
    assert_eq!(app.panels.branch, "inner");
    app.git_status(dir.clone());
    app.finish_jobs();
    assert_eq!(app.panels.repo.unwrap().id(), inner.id());
    let sub = inner.child("docs");
    sub.create(true).unwrap();
    let parent = discover(&sub).unwrap();
    // Git expands Windows 8.3 temp paths and may resolve symlinks on macOS.
    assert_eq!(
        fs::canonicalize(&parent[0]).unwrap(),
        fs::canonicalize(&inner.path).unwrap()
    );
}

#[test]
fn git_unborn_reset_multiline_commit_history_and_rename() {
    let (_temp, repo) = repository();
    let old = "old [1].md";
    let new = "new [2].md";
    let f = repo.child(old);
    fs::write(&f.path, "A\nB").unwrap();
    assert!(diff_text(&repo, old, None, Compare::Added)
        .unwrap()
        .contains("+A\n+B\n\\ No newline"));
    assert!(added("empty", vec![]).contains("空文件"));
    assert!(added("binary", vec![0]).contains("二进制"));
    let mut app = App::new(Context::default(), Default::default(), vec![], None);
    app.git_status(repo.clone());
    app.finish_jobs();
    assert!(app.panels.git.unborn);
    app.show_diff(repo.clone(), old.into(), Compare::Added);
    app.finish_jobs();
    assert!(app.tabs[0].readonly);
    assert!(app.tabs[0].source.contains("+A\n+B"));
    app.git_op(repo.clone(), stage_args(false, old, None));
    app.finish_jobs();
    assert!(app.panels.changes[0].2);
    app.git_op(repo.clone(), stage_args(true, old, None));
    app.finish_jobs();
    assert!(!app.panels.changes[0].2);
    assert_eq!(f.read_text().unwrap(), "A\nB");
    app.git_op(repo.clone(), stage_args(false, old, None));
    app.finish_jobs();
    app.git_op(
        repo.clone(),
        vec![
            "commit".into(),
            "-m".into(),
            "标题\n\n正文两行\n第二行".into(),
        ],
    );
    app.finish_jobs();
    assert!(app.panels.changes.is_empty(), "{}", app.status);
    assert!(repo
        .git(&["log", "-1", "--format=%B"])
        .unwrap()
        .contains("正文两行\n第二行"));
    assert!(app.panels.git.history[0].summary.contains("标题"));
    assert!(app.panels.git.history[0].detail.contains("Local Reviewer"));
    repo.git(&["branch", "topic/v2"]).unwrap();
    assert_eq!(branches(&repo).unwrap(), ["main", "topic/v2"]);
    repo.git(&["mv", "--", old, new]).unwrap();
    let snapshot = status(&repo).unwrap();
    assert_eq!(snapshot.renamed[new], old);
    assert!(diff_text(&repo, new, Some(old), Compare::Index)
        .unwrap()
        .contains("rename from"));
    app.git_op(repo.clone(), stage_args(true, new, Some(old)));
    app.finish_jobs();
    assert!(repo
        .git(&["diff", "--cached", "--name-only"])
        .unwrap()
        .is_empty());
    assert!(repo.child(new).read().is_ok());
}

#[test]
fn git_partial_and_combined_diffs_and_history_limit() {
    let (_tmp, repo) = repository();
    let f = repo.child("partial.md");
    fs::write(&f.path, "before\n").unwrap();
    repo.git(&["add", "--", "partial.md"]).unwrap();
    for message in ["one", "two", "three", "four", "five", "six"] {
        repo.git(&["commit", "--allow-empty", "-m", message])
            .unwrap();
    }
    let history = recent(&repo).unwrap();
    assert_eq!(history.len(), 5);
    assert!(history[0].summary.ends_with("six"));
    assert!(history[4].summary.ends_with("two"));
    fs::write(&f.path, "staged\n").unwrap();
    repo.git(&["add", "--", "partial.md"]).unwrap();
    fs::write(&f.path, "working\n").unwrap();
    assert_eq!(status(&repo).unwrap().changes.len(), 2);
    for (mode, content) in [
        (Compare::Index, "-before\n+staged"),
        (Compare::Worktree, "-staged\n+working"),
        (Compare::Head, "-before\n+working"),
    ] {
        assert!(diff_text(&repo, "partial.md", None, mode)
            .unwrap()
            .contains(content));
    }
}

#[test]
fn git_highlights_preserve_text_and_distinguish_added_deleted_lines() {
    let ctx = Context::default();
    for dark in [false, true] {
        ctx.set_visuals(if dark {
            Visuals::dark()
        } else {
            Visuals::light()
        });
        let _ = ctx.run(RawInput::default(), |ctx| {
            CentralPanel::default().show(ctx, |ui| {
                let s = "@@ -1 +1 @@\n-old\n+new\n";
                let g = diff_layout(ui, s, 320.);
                assert_eq!(g.text(), s);
                assert_eq!(g.job.sections[1].format.color, colors(ui).red);
                assert_eq!(g.job.sections[2].format.color, colors(ui).green);
            });
        });
    }
}

#[test]
#[ignore = "Requires LAST_MD_TEST_SSH and an isolated LAST_MD_TEST_DIR"]
fn ssh_git_status_diff_commit_and_checkout() {
    let address = std::env::var("LAST_MD_TEST_SSH").unwrap();
    let (user, host) = address.split_once('@').unwrap();
    let parent = std::env::var("LAST_MD_TEST_DIR").unwrap();
    assert!(parent.starts_with('/') && !parent.trim_matches('/').is_empty());
    let nonce = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let root = File {
        path: parent,
        server: Some(Server {
            user: user.into(),
            host: host.into(),
            port: 22,
            ..Default::default()
        }),
    }
    .child(&format!("last-md-git-{}-{nonce}", std::process::id()));
    // An exclusive mkdir must succeed before the cleanup below is permitted.
    root.create(true).unwrap();
    let test = std::panic::catch_unwind(|| {
        root.git(&["init", "-q", "--template=", "-b", "main"])
            .unwrap();
        assert_eq!(discover(&root).unwrap(), [root.path.as_str()]);
        let path = "spec [1] 'one'.md";
        let file = root.child(path);
        file.create(false).unwrap();
        file.save("", "first\n").unwrap();
        let s = status(&root).unwrap();
        assert!(s.unborn);
        assert_eq!(s.changes[0].1, path);
        assert!(diff_text(&root, path, None, Compare::Added)
            .unwrap()
            .contains("+first"));
        root.git(&["add", "--", path]).unwrap();
        assert!(diff_text(&root, path, None, Compare::Index)
            .unwrap()
            .contains("+first"));
        root.git(&[
            "-c",
            "user.name=Review",
            "-c",
            "user.email=review@example.invalid",
            "-c",
            "commit.gpgSign=false",
            "-c",
            "core.hooksPath=/dev/null",
            "commit",
            "-m",
            "first\n\nbody 'quoted'",
        ])
        .unwrap();
        assert!(status(&root).unwrap().changes.is_empty());
        assert!(recent(&root).unwrap()[0].summary.ends_with("first"));
        root.git(&["-c", "core.hooksPath=/dev/null", "switch", "-c", "topic"])
            .unwrap();
        assert_eq!(branches(&root).unwrap(), ["main", "topic"]);
        root.git(&["-c", "core.hooksPath=/dev/null", "switch", "--", "main"])
            .unwrap();
        file.save("first\n", "second\n").unwrap();
        assert!(diff_text(&root, path, None, Compare::Head)
            .unwrap()
            .contains("-first\n+second"));
        let mut app = App::new(Context::default(), Default::default(), vec![], None);
        app.git_status(root.clone());
        app.finish_jobs();
        assert_eq!(app.panels.branch, "main");
        assert_eq!(app.panels.changes[0].1, path);
        app.git_op(root.clone(), stage_args(false, path, None));
        app.finish_jobs();
        assert!(app.panels.changes[0].2);
        app.git_op(root.clone(), stage_args(true, path, None));
        app.finish_jobs();
        assert!(!app.panels.changes[0].2);
    });
    // File::list skips .git and reports links as files. Never follow a symlink.
    fn clean(dir: &File, owner: &File) -> Res<()> {
        assert!(owner.contains_id(&dir.id()));
        for entry in dir.list()? {
            if entry.dir {
                clean(&entry.file, owner)?
            } else {
                entry.file.remove(false)?
            }
        }
        dir.remove(true)
    }
    let metadata = root.child(".git");
    if metadata.list().is_ok() {
        clean(&metadata, &root).unwrap();
    }
    clean(&root, &root).unwrap();
    if let Err(e) = test {
        std::panic::resume_unwind(e)
    }
}

#[test]
fn git_sidebar_fits_narrow_workspace() {
    let ctx = Context::default();
    let mut app = App::new(ctx.clone(), Default::default(), vec![], None);
    let root = File::local("workspace");
    app.panels.repo = Some(root.clone());
    app.panels.git.scope = root.id();
    app.panels.git.workspace = root.id();
    app.panels.git.paths = vec![root.path.clone(), "other/subproject".into()];
    app.panels.branch = "feature/long_branch_name_that_must_fit_in_the_sidebar".into();
    app.panels.changes = vec![
        (
            "暂存 M".into(),
            "changes/long/path/document.md".into(),
            true,
        ),
        ("修改 M".into(), "other/doc.md".into(), false),
    ];
    for _ in 0..2 {
        let _ = ctx.run(
            RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(172., 500.))),
                ..Default::default()
            },
            |ctx| {
                CentralPanel::default().show(ctx, |ui| {
                    let width = ui.available_width();
                    app.git_bar(ui, &root);
                    assert!(
                        ui.min_rect().width() <= width + 2.,
                        "{width} < {:?}",
                        ui.min_rect()
                    );
                });
            },
        );
    }
}
