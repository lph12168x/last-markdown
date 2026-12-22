use super::*;
#[test]
fn repeated_matches_have_distinct_ordinals_in_same_line() {
    let mut t = Tab::new(File::local("find.md"), "中文 abc 中文 ABC 中文".into());
    t.query = "中文".into();
    t.search();
    assert_eq!(t.hits, [0, 0, 0]);
    t.switch(Mode::Source);
    t.query = "abc".into();
    t.search();
    assert_eq!(t.hits, [0, 0]);
    t.hit = 1;
    t.goto_hit();
    assert_eq!(t.hit, 1);
}
#[test]
fn continuous_search_preserves_widget_and_mixed_newlines() {
    let mut t = Tab::new(File::local("mixed.md"), "头\r\n第二行\n第三行\r\n".into());
    t.continuous = true;
    t.switch(Mode::Source);
    let e = t.edit.as_mut().unwrap();
    let id = e.id;
    e.value = e.value.replace("头", "首行");
    t.open_find();
    t.query = "第三".into();
    t.search();
    assert_eq!(t.edit.as_ref().unwrap().id, id);
    t.flush();
    assert_eq!(t.source, "首行\r\n第二行\n第三行\r\n");
}
#[test]
fn continuous_editor_spans_old_page_boundary_and_preserves_chinese() {
    let mut t = Tab::new(File::local("new.md"), "文档\r\n".repeat(400));
    t.continuous = true;
    t.switch(Mode::Edit);
    let e = t.edit.as_mut().unwrap();
    assert_eq!(e.value.lines().count(), 400);
    let pos = "文档\r\n".repeat(159).len();
    e.value
        .replace_range(pos..pos + "文档\r\n文档".len(), "合并行");
    t.switch(Mode::Source);
    assert_eq!(
        t.edit.as_ref().unwrap().value.lines().nth(159),
        Some("合并行")
    );
    assert_eq!(t.source.lines().count(), 399);
    assert_eq!(t.source.matches("\r\n").count(), 399);
}
