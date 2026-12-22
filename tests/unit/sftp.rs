use super::*;
#[test]
fn rejects_unsafe_paths_and_bad_packet_lengths() {
    for p in [
        "", "/", "/../x", "/a/../b", "/a\nb", "/a\r", "./x", "/x//b", "/a\\b", "/a\0b", "/x/",
    ] {
        assert!(valid(p, false).is_err(), "{p:?}")
    }
    assert!(valid("/", true).is_ok());
    assert!(valid("/test/图 ' [abc]*?.md", false).is_ok());
    let mut packet = Packet {
        kind: NAME,
        buf: u32::MAX.to_be_bytes().to_vec(),
        pos: 0,
    };
    assert!(packet.bytes().is_err());
}
#[cfg(target_os = "linux")]
#[test]
fn installed_openssh_subsystem_roundtrip() {
    use std::{
        fs,
        os::unix::fs::{symlink, PermissionsExt},
    };
    let binary = "/usr/lib/openssh/sftp-server";
    if !std::path::Path::new(binary).is_file() {
        return;
    }
    let mut c = Client::spawn(&mut Command::new(binary)).unwrap();
    let dir = tempfile::tempdir().unwrap();
    let root = File {
        path: dir.path().to_str().unwrap().into(),
        server: Some(Server::default()),
    };
    let file = root.child("sample 中文 ' * .md");
    let link = root.child("link.md");
    c.create(&file.path, false).unwrap();
    let data = "hello 中文".repeat(18000);
    c.save(&file.path, b"", data.as_bytes()).unwrap();
    assert_eq!(c.read(&file.path).unwrap(), data.as_bytes());
    symlink(&file.path, &link.path).unwrap();
    assert!(c.save(&link.path, data.as_bytes(), b"no").is_err());
    assert!(c.save(&file.path, &vec![0; data.len()], b"no").is_err());
    fs::set_permissions(&file.path, fs::Permissions::from_mode(0o444)).unwrap();
    assert!(c.save(&file.path, data.as_bytes(), b"no").is_err());
    c.replace = false;
    assert!(c
        .save(&file.path, data.as_bytes(), b"no")
        .unwrap_err()
        .contains("原子"));
    assert_eq!(c.list(&root).unwrap().len(), 2);
    assert_eq!(fs::read(&file.path).unwrap(), data.as_bytes());
    assert!(c.home().unwrap().starts_with('/'));
    let sub = root.child("renamed");
    let dest = sub.child("new.md");
    c.create(&sub.path, true).unwrap();
    assert!(c.create(&file.path, false).is_err());
    assert!(c.rename(&file.path, &link.path).is_err());
    c.rename(&file.path, &dest.path).unwrap();
    assert_eq!(c.read(&dest.path).unwrap(), data.as_bytes());
    assert!(c.remove(&sub.path, true).is_err());
    c.remove(&dest.path, false).unwrap();
    c.remove(&sub.path, true).unwrap();
    c.remove(&link.path, false).unwrap();
    assert!(c.list(&root).unwrap().is_empty());
}
