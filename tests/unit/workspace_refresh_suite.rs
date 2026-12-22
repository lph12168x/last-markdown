use super::*;
#[test]
fn refresh_also_rereads_expanded_children_and_keeps_collapsed_ones_closed() {
    let tmp = tempfile::tempdir().unwrap();
    let root = File::local(tmp.path().to_string_lossy());
    let child = root.child("open");
    let closed = root.child("closed");
    child.create(true).unwrap();
    closed.create(true).unwrap();
    let mut app = App::new(Context::default(), Default::default(), vec![], None);
    app.root(root.clone());
    app.list(child.clone(), true);
    app.finish_jobs();
    child.child("new.md").create(false).unwrap();
    app.refresh_expanded(&root);
    app.finish_jobs();
    assert_eq!(app.panels.entries[&child.id()][0].file.name(), "new.md");
    assert!(!app.panels.expanded.contains(&closed.id()));
    app.remove_root(&root);
    assert_eq!(app.cfg.recent_dirs, [root.path]);
}
