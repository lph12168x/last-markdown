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
    highlight(&mut j, &[0..6, 6..12], 1, false, &palettes(false)[0]);
    assert_eq!(j.sections.len(), 3);
    assert_ne!(
        j.sections[0].format.background,
        j.sections[2].format.background
    );
    assert_eq!(j.text, "你好你好");
}

#[test]
fn search_in_colored_text_uses_paired_colors_and_keeps_hidden_marks_hidden() {
    for dark in [false, true] {
        for palette in &palettes(dark)[1..] {
            let p = palette.colors;
            let mut job = LayoutJob::default();
            for (text, color) in [("A", p.muted), ("*", Color32::TRANSPARENT), ("B", p.accent)] {
                job.append(
                    text,
                    0.,
                    TextFormat {
                        color,
                        ..Default::default()
                    },
                );
            }
            highlight(&mut job, &[0..1, 1..3], 1, dark, palette);
            let pair = |i: usize| {
                let fmt = &job.sections[i].format;
                (fmt.color, fmt.background)
            };
            assert_eq!(pair(0), (p.ink, p.selected));
            assert_eq!(pair(1), (Color32::TRANSPARENT, Color32::TRANSPARENT));
            assert_eq!(pair(2), (p.paper, p.accent));
            assert_eq!(job.text, "A*B");
        }
    }
}
