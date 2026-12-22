use super::*;
#[test]
fn block_format_honors_exclusive_selection_and_toggles_start() {
    let mut text = "甲\n乙".to_owned();
    format_selection(&mut text, 0..2, "# ", "");
    assert_eq!(text, "# 甲\n乙");
    format_selection(&mut text, 0..0, "# ", "");
    assert_eq!(text, "甲\n乙");
}
#[test]
fn preserving_markdown_with_rich_editing_across_lines() {
    let mut text = "甲乙\n丙\n\n未知 <tag>".to_string();
    let range = format_selection(&mut text, 0..2, "**", "**");
    assert_eq!(text, "**甲乙**\n丙\n\n未知 <tag>");
    let s = marks(&text);
    assert_eq!(s[0] & MARK, MARK);
    assert_eq!(s[2] & BOLD, BOLD);
    format_selection(&mut text, range, "**", "**");
    format_selection(&mut text, 0..4, "- ", "");
    assert_eq!(text, "- 甲乙\n- 丙\n\n未知 <tag>");
}
#[test]
fn multiple_hit_styles_preserve_unicode_and_run_boundaries() {
    let mut j = LayoutJob::default();
    for t in ["你", "好你好"] {
        j.append(t, 0., TextFormat::default());
    }
    highlight(&mut j, &[0..6, 6..12], 1, false);
    assert_eq!(j.sections.len(), 3);
    assert_ne!(
        j.sections[0].format.background,
        j.sections[2].format.background
    );
    assert_eq!(j.text, "你好你好");
}
