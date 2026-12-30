//! Drive the application boundary without a window, user preferences or a live server.
use super::*;
use tempfile::{tempdir, TempDir};

fn fixture() -> (TempDir, File, App) {
    let temp = tempdir().unwrap();
    let doc = File::local(temp.path().join("doc.md").to_string_lossy());
    std::fs::write(&doc.path, "original").unwrap();
    let mut a = App::new(
        Context::default(),
        Settings::default(),
        vec![doc.clone()],
        None,
    );
    a.finish_jobs();
    (temp, doc, a)
}
fn key(a: &mut App, key: Key, modifiers: Modifiers) {
    let ctx = a.ctx.clone();
    let _ = ctx.run(
        RawInput {
            modifiers,
            events: vec![Event::Key {
                key,
                physical_key: None,
                modifiers,
                pressed: true,
                repeat: false,
            }],
            ..Default::default()
        },
        |ctx| a.shortcuts(ctx),
    );
}
#[test]
fn key_commands_drive_find_refresh_save_settings_and_close() {
    let (_dir, doc, mut a) = fixture();
    key(&mut a, Key::F, Modifiers::COMMAND);
    assert!(a.tabs[0].find_visible());
    a.tabs[0].toggle_find();
    std::fs::write(&doc.path, "new").unwrap();
    key(&mut a, Key::F5, Modifiers::NONE);
    a.finish_jobs();
    assert_eq!(a.tabs[0].source, "new");
    a.tabs[0].source = "updated".into();
    a.tabs[0].modified = true;
    key(&mut a, Key::S, Modifiers::COMMAND);
    a.finish_jobs();
    assert_eq!(doc.read_text().unwrap(), "updated");
    key(&mut a, Key::Comma, Modifiers::COMMAND);
    assert!(a.panels.settings);
    a.panels.settings = false;
    key(&mut a, Key::W, Modifiers::COMMAND);
    assert!(a.tabs.is_empty());
}
#[test]
fn delayed_save_keeps_later_edits_dirty_and_close_is_blocked() {
    let (_dir, doc, mut a) = fixture();
    a.tabs[0].source = "snapshot".into();
    a.tabs[0].modified = true;
    a.save(false);
    let saved = a.hold_result();
    a.close(0, true);
    assert_eq!(a.tabs.len(), 1);
    a.tabs[0].source = "new unsaved draft".into();
    saved(&mut a);
    assert_eq!(doc.read_text().unwrap(), "snapshot");
    assert_eq!(&*a.tabs[0].original, "snapshot");
    assert!(a.tabs[0].dirty() && !a.tabs[0].saving && a.saved_at.is_none());
    a.save(false);
    a.finish_jobs();
    assert_eq!(doc.read_text().unwrap(), "new unsaved draft");
    assert!(!a.tabs[0].dirty());
}
#[test]
fn external_conflict_retains_user_edits_and_blocks_refresh() {
    let (_dir, doc, mut a) = fixture();
    a.tabs[0].source = "local work".into();
    a.tabs[0].modified = true;
    std::fs::write(&doc.path, "external work").unwrap();
    a.refresh();
    assert_eq!(a.busy, 0);
    a.save(false);
    a.finish_jobs();
    assert!(a.status.contains(&doc.id()));
    assert_eq!(a.tabs[0].source, "local work");
    assert!(a.tabs[0].dirty() && !a.tabs[0].saving);
    assert_eq!(doc.read_text().unwrap(), "external work");
}
#[test]
fn session_restart_restores_active_document_offsets_and_omits_diff() {
    let (dir, doc, mut a) = fixture();
    let b = doc.parent().child("another.md");
    std::fs::write(&b.path, "second").unwrap();
    a.open_pinned(b.clone());
    a.finish_jobs();
    let c = doc.parent().child("third.md");
    std::fs::write(&c.path, "third\n").unwrap();
    a.open_pinned(c.clone());
    a.finish_jobs();
    std::fs::write(&doc.path, "start\n".repeat(500)).unwrap();
    a.refresh_index(0, false);
    a.finish_jobs();
    a.activate(0);
    a.tabs[0].offsets = [39., 121., 17.];
    a.tabs[0].source_line = 320;
    let mut diff = Tab::new(doc.clone(), "diff".into());
    diff.readonly = true;
    diff.id = "diff:unused".into();
    a.tabs.push(diff);
    a.record_session();
    assert_eq!(a.cfg.session.len(), 3);
    a.cfg.save_to(dir.path()).unwrap();
    let mut restored = App::new(
        Context::default(),
        Settings::load_from(dir.path()),
        vec![],
        None,
    );
    restored.restore();
    restored.finish_jobs();
    assert_eq!(
        restored
            .tabs
            .iter()
            .map(|t| t.id.clone())
            .collect::<Vec<_>>(),
        [doc.id(), b.id(), c.id()]
    );
    assert!(restored.tabs.iter().all(|t| !t.preview_tab));
    assert_eq!(restored.tabs[restored.active].id, doc.id());
    assert_eq!(restored.tabs[restored.active].offsets, [39., 121., 17.]);
    assert_eq!(restored.tabs[restored.active].source_line, 320);
}
#[test]
fn file_aliases_coalesce_while_loading_and_after_reopening() {
    let (_dir, doc, mut a) = fixture();
    let other = doc.parent().child("two.md");
    std::fs::write(&other.path, "# 1. One\n\n# 2. Two\n").unwrap();
    let alias = doc.parent().child("sub/../two.md");
    a.open(other.clone());
    a.open(alias.clone());
    assert_eq!(a.loading.len(), 1);
    a.finish_jobs();
    a.open_link(alias, Some("2-two".into()));
    assert_eq!(a.tabs.len(), 1);
    let t = &a.tabs[a.active];
    assert_eq!(t.id, other.id());
    assert_eq!(t.current, t.doc.toc[1].block);
    assert_eq!(
        a.cfg.recent.iter().filter(|r| r.id() == other.id()).count(),
        1
    );
}
#[test]
fn disabled_writes_do_not_touch_images_or_diffs() {
    let (_dir, doc, mut a) = fixture();
    let image = doc.parent().child("read-only.png");
    std::fs::write(&image.path, b"image placeholder").unwrap();
    a.open(image.clone());
    a.finish_jobs();
    assert!(a.tabs[a.active].image && a.tabs[a.active].readonly);
    a.save(false);
    assert_eq!(a.busy, 0);
    assert_eq!(image.read().unwrap(), b"image placeholder");
    let mut diff = Tab::new(doc.clone(), "changes".into());
    diff.id = format!("diff:{}", doc.id());
    diff.readonly = true;
    diff.modified = true;
    a.request_document(&diff.id);
    a.receive_diff(diff);
    a.save(false);
    assert_eq!(a.busy, 0);
    assert_eq!(doc.read_text().unwrap(), "original");
}

#[test]
fn reverse_session_delivery_keeps_the_active_tab_and_original_order() {
    let mut a = App::new(Context::default(), Settings::default(), vec![], None);
    let files = ["first.md", "second.md", "third.md"].map(File::local);
    a.cfg.session = files.to_vec();
    for file in files.iter().rev() {
        a.insert_document(Tab::new(file.clone(), String::new()), true);
    }
    assert_eq!(a.tabs[a.active].id, files[2].id());
    assert_eq!(
        a.tabs.iter().map(|t| t.id.clone()).collect::<Vec<_>>(),
        files.map(|f| f.id())
    );
}

#[test]
fn save_and_close_waits_for_write_and_honors_conflicts() {
    let (_dir, doc, mut a) = fixture();
    a.tabs[0].source = "v2".into();
    a.tabs[0].modified = true;
    a.save_then_close(doc.id());
    a.finish_close();
    assert_eq!(a.tabs.len(), 1);
    a.finish_jobs();
    a.finish_close();
    assert!(a.tabs.is_empty());
    assert_eq!(doc.read_text().unwrap(), "v2");
    a.open(doc.clone());
    a.finish_jobs();
    a.tabs[0].source = "v3".into();
    a.tabs[0].modified = true;
    std::fs::write(&doc.path, "conflict").unwrap();
    a.save_then_close(doc.id());
    a.finish_jobs();
    a.finish_close();
    assert_eq!(a.tabs.len(), 1);
    assert!(a.tabs[0].dirty());
    assert_eq!(doc.read_text().unwrap(), "conflict");
}
#[test]
fn refresh_after_confirmation_never_drops_a_newer_change() {
    let (_dir, doc, mut a) = fixture();
    a.tabs[0].source = "draft".into();
    a.tabs[0].modified = true;
    a.refresh();
    assert_eq!(a.reload_prompt.take(), Some(doc.id()));
    std::fs::write(&doc.path, "disk").unwrap();
    a.reload_index(0, true, true);
    let later = a.hold_result();
    a.tabs[0].source = "newer".into();
    later(&mut a);
    assert_eq!(a.tabs[0].source, "newer");
    a.reload_index(0, true, true);
    a.finish_jobs();
    assert_eq!(a.tabs[0].source, "disk");
    assert!(!a.tabs[0].dirty());
}
#[test]
fn mode_memory_can_be_independent_without_changing_the_follow_default() {
    let (_dir, _, mut a) = fixture();
    let t = &mut a.tabs[0];
    t.offsets = [11., 22., 77.];
    t.switch_preferred(Mode::Edit, true);
    assert_eq!(t.restore, Some(77.));
    t.switch_preferred(Mode::Source, true);
    assert_eq!(t.restore, Some(22.));
    t.switch_preferred(Mode::Preview, true);
    assert_eq!(t.restore, Some(11.));
}
