//! Run only against a disposable, writable remote directory:
//! cargo test --test sftp_workflows -- --ignored --nocapture
use last_markdown::backend::{File, Server};

#[test]
#[ignore = "Requires LAST_MD_TEST_SSH=user@host and LAST_MD_TEST_DIR on an OpenSSH SFTP endpoint"]
fn sftp_only_roundtrip() {
    let endpoint = std::env::var("LAST_MD_TEST_SSH").unwrap();
    let (user, host) = endpoint.split_once('@').unwrap();
    let base = File {
        server: Some(Server {
            user: user.into(),
            host: host.into(),
            port: 22,
            sftp_only: true,
            ..Default::default()
        }),
        path: std::env::var("LAST_MD_TEST_DIR").unwrap(),
    };
    assert!(base
        .server
        .as_ref()
        .unwrap()
        .home()
        .unwrap()
        .starts_with('/'));
    assert!(base.git(&["status"]).unwrap_err().contains("SFTP"));
    let root = base.child(&format!("sftp-test-{}-子目录", std::process::id()));
    root.create(true).unwrap();
    let src = root.child("a ' 文 [1] *.md");
    let dest = root.child("renamed.md");
    let other = root.child("existing.md");
    let result = std::panic::catch_unwind(|| {
        assert!(base
            .list()
            .unwrap()
            .iter()
            .any(|e| e.dir && e.file.id() == root.id()));
        src.create(false).unwrap();
        other.create(false).unwrap();
        assert!(src.create(false).is_err());
        let content = "# 1. 标题\n中文\t$1*\r\n".repeat(14000);
        src.save("", &content).unwrap();
        assert_eq!(src.read_text().unwrap(), content);
        let conflict = src.save(&"x".repeat(content.len()), "stale").unwrap_err();
        assert!(conflict.contains("外部"), "{conflict}");
        assert!(src.rename(&other).is_err());
        assert_eq!(other.read_text().unwrap(), "");
        assert_eq!(src.read_text().unwrap(), content);
        assert_eq!(root.list().unwrap().len(), 2);
        assert!(root.remove(true).is_err());
        src.rename(&dest).unwrap();
        assert_eq!(dest.read_text().unwrap(), content);
        dest.save(&content, "").unwrap();
        assert!(dest.read_text().unwrap().is_empty());
        assert!(root.child("test\ninvalid").create(false).is_err());
        dest.remove(false).unwrap();
        other.remove(false).unwrap();
        assert!(root.list().unwrap().is_empty());
    });
    if let Err(e) = result {
        for f in [&src, &dest, &other] {
            let _ = f.remove(false);
        }
        let _ = root.remove(true);
        std::panic::resume_unwind(e);
    }
    root.remove(true).unwrap();
}
