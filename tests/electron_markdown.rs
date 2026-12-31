//! Behavioral equivalents of the seven scripts/markdown.test.mjs cases in 56fe34a.
//! Block indexes and source offsets replace the old HTML batch boundaries.
use last_markdown::document::{section, Document, Kind};

#[test]
fn markdown_syntax_and_zero_based_source_lines() {
    let doc = Document::parse(
        &[
            "**标题** [link](https://example.com)",
            "===",
            "",
            "   ### A `code` ###",
            "",
            "~~~md",
            "# not a heading",
            "~~~",
            "",
            "````",
            "```",
            "# still code",
            "````",
            "",
            "    # indented code",
            "",
            "> ## Quote",
            "",
            "## Quote",
            "",
            "#no-space",
            "",
            "End",
            "---",
        ]
        .join("\r\n"),
    );
    let headings: Vec<_> = doc
        .blocks
        .iter()
        .filter_map(|b| match b.kind {
            Kind::Title(level) => Some((level, b.text.as_str(), b.line)),
            _ => None,
        })
        .collect();
    assert_eq!(
        headings,
        [
            (1, "标题 link", 0),
            (3, "A code", 3),
            (2, "Quote", 16),
            (2, "Quote", 18),
            (2, "End", 22)
        ]
    );
    assert!(doc.toc.is_empty());
}
#[test]
fn large_preview_preserves_duplicate_ids_references_and_nested_blocks() {
    let source = "<!-- index -->\n\n".to_owned()
        + &"## Same\n\n> [ref]\n\n~~~js\nconst n = 1\n~~~\n\n".repeat(1800)
        + "[ref]: https://example.org\n";
    let d = Document::parse(&source);
    assert_eq!(d.anchors.len(), 1800);
    for i in 0..1800 {
        let name = if i == 0 {
            "same".to_owned()
        } else {
            format!("same-{i}")
        };
        let index = d.anchors[&name];
        let quote = &d.blocks[index + 1];
        assert!(quote.quote);
        assert_eq!(quote.runs[0].link.as_deref(), Some("https://example.org"));
        assert!(matches!(&d.blocks[index+2].kind,Kind::Code(lang) if lang=="js"));
    }
    assert_eq!(Document::parse("## Same").anchors["same"], 0);
}
#[test]
fn outline_depth_uses_numbering_not_heading_markup() {
    let d=Document::parse("## Preface\n## 1. Introduction\n###### Figure 1-1\n###### 图 1-2\n#### 注意\n##### 1 GHz 时钟频率\n### 1.2 **Overview**\n## 1.2.3 Detail\n## 2、结论\n## 3 Summary\n## 4-1 Caption\n## 表 2-1");
    assert_eq!(
        d.blocks
            .iter()
            .map(|b| section(&b.text).unwrap_or(0))
            .collect::<Vec<_>>(),
        [0, 1, 0, 0, 0, 0, 2, 3, 1, 1, 0, 0]
    );
    assert_eq!(
        d.toc.iter().map(|s| s.level).collect::<Vec<_>>(),
        [1, 2, 3, 1, 1]
    );
}
#[test]
fn ranges_alt_text_measurements_and_code_do_not_create_sections() {
    let d = Document::parse(
        &[
            "## Contents（目录）",
            "- [图 1-3](#img)",
            "",
            "## 1. 产品概述",
            "###### 图 1-1 例子",
            "## 1.1 **一般产品说明**",
            "### 1.1-2 Invalid",
            "### 1. 图 4-1 流程",
            "## 3.1 Table 5: limits",
            "### 1. [Figure 2](#fig)",
            "## 1.1.1 寄存器视图与访问",
            "## 1 GHz 频率",
            "## ![3. Figure](im.png)",
            "## 2. ![3. Figure](im.png)",
            "## 3.2.3",
            "### 2.4abc",
            "## 2. 实现",
            "~~~",
            "### 2.1 Hidden",
            "~~~",
            "",
            "2.1 配置",
            "---",
        ]
        .join("\r\n"),
    );
    let got: Vec<_> = d
        .toc
        .iter()
        .map(|s| {
            let b = &d.blocks[s.block];
            (b.line, s.level, b.text.as_str())
        })
        .collect();
    assert_eq!(
        got,
        [
            (3, 1, "1. 产品概述"),
            (5, 2, "1.1 一般产品说明"),
            (10, 3, "1.1.1 寄存器视图与访问"),
            (16, 1, "2. 实现"),
            (21, 2, "2.1 配置")
        ]
    );
}
#[test]
fn source_map_survives_two_thousand_duplicate_references() {
    let d = Document::parse(
        &("## 2.1 [重复][ref]\n\n###### 图 2-1 流程\n\n".repeat(2000)
            + "[ref]: https://example.org"),
    );
    assert_eq!(d.toc.len(), 2000);
    for (i, s) in d.toc.iter().enumerate() {
        let b = &d.blocks[s.block];
        assert_eq!((b.line, s.level, b.text.as_str()), (i * 4, 2, "2.1 重复"));
        assert_eq!(d.at_line(b.line), s.block);
        assert_eq!(d.section_at(s.block + 1), i);
    }
}
#[test]
fn appendix_captions_are_not_sections() {
    for label in [
        "3.2 图 T-10 队列",
        "2.4 表B-3",
        "1.2 Table A.1",
        "1. 图：示例",
        "3.1 Figure A-1",
        "3.2.1 Fig. T–12",
        "6.2 表 1",
        "1.2-1 图",
        "1 GHz 频率",
    ] {
        assert_eq!(section(label), None, "{label}");
    }
    assert_eq!(section("3.5.1.2 寄存器视图与访问"), Some(4));
    assert_eq!(section("1. 图形处理"), Some(1));
}
#[test]
fn caption_only_lists_are_filtered_but_normal_links_survive() {
    for (label, expected) in [
        ("图 T-10", 1),
        ("1. 图 1-1", 1),
        ("2. 表 A-1", 1),
        ("4.3.2 Fig. 3", 1),
        ("3.5.1.2 寄存器视图与访问", 2),
        ("1. 图形处理", 2),
    ] {
        let d = Document::parse(&format!("# Contents\n\n- [{label}](#target)"));
        assert_eq!(d.blocks.len(), expected, "{label}");
    }
}

#[test]
fn double_numbered_captions_never_enter_the_generated_index() {
    let source = "# 目录\n\n1. [1. 3.1 图 4-2](#f)\n2. [2. 3.2 Figure T-10](#g)\n\n# 1. 3.1 图 4-2\n# 1.2 02、Table A.1 Queue\n# ３．１ ２）表 2-1\n# 3. 4.2 图形处理\n# 4. 2026 年概览";
    let d = Document::parse(source);
    assert_eq!(d.blocks.len(), 6);
    assert_eq!(
        d.toc
            .iter()
            .map(|s| d.blocks[s.block].text.as_str())
            .collect::<Vec<_>>(),
        ["3. 4.2 图形处理", "4. 2026 年概览"]
    );
    assert_eq!(d.blocks[d.toc[0].block].line, 8);
}

#[test]
fn all_five_container_types_have_a_styled_title_and_markdown_body() {
    use last_markdown::document::Admonition::*;
    for (name, kind) in [
        ("tip", Tip),
        ("warning", Warning),
        ("danger", Danger),
        ("info", Info),
        ("details", Details),
    ] {
        let source = format!("before\r\n:::{name}\r\n**说明** [a](#go)\r\n:::\r\nafter");
        let d = Document::parse(&source);
        let b = &d.blocks;
        assert_eq!(b.len(), 4);
        assert_eq!(b[0].admonition, None);
        assert_eq!(b[1].text, name.to_uppercase());
        assert!(b[1].admonition_title && b[1].runs[0].style & 1 != 0);
        assert_eq!((b[1].admonition, b[2].admonition), (Some(kind), Some(kind)));
        assert!(!b[2].admonition_title);
        assert_eq!(b[2].runs.last().unwrap().link.as_deref(), Some("#go"));
        assert!(source[d.lines[b[2].line]..].starts_with("**说明**"));
        assert_eq!((b[3].admonition, b[3].line), (None, 4));
    }
}

#[test]
fn nested_container_markers_do_not_consume_fenced_or_indented_examples() {
    use last_markdown::document::Admonition::*;
    let source = ":::: warning 外层 <literal>\n::: info 说明\n# 1. 标题\n:::\n~~~md\n::: danger\n:::\n~~~\n::::\n\n    ::: tip\n\n::: unknown\n";
    let d = Document::parse(source);
    let b = &d.blocks;
    assert_eq!(b[0].text, "外层 <literal>");
    assert_eq!(b[1].text, "说明");
    assert_eq!(b[2].admonition, Some(Info));
    assert_eq!(d.toc[0].block, 2);
    assert_eq!(d.at_line(2), 2);
    assert_eq!(b[3].admonition, Some(Warning));
    assert_eq!(b[3].text, "::: danger\n:::\n");
    assert_eq!(b[4].admonition, None);
    assert!(b[4].text.contains("::: tip"));
    assert_eq!(b[5].text, "::: unknown");
}

#[test]
fn prose_links_keep_url_bytes_boundaries_and_explicit_markdown_destinations() {
    let d=Document::parse("中文 https://example.org/a--b_(x)?v=1&k=2，(www.example.com). demo.dev/path foo+bar@example.org <mail@example.org> [https://other.org](#local) "
        );
    let b = &d.blocks[0];
    let targets = b
        .runs
        .iter()
        .filter_map(|r| r.link.as_deref())
        .collect::<Vec<_>>();
    assert_eq!(
        targets,
        [
            "https://example.org/a--b_(x)?v=1&k=2",
            "http://www.example.com",
            "http://demo.dev/path",
            "mailto:foo+bar@example.org",
            "mailto:mail@example.org",
            "#local"
        ]
    );
    assert_eq!(
        b.runs
            .iter()
            .filter(|r| r.link.is_some())
            .map(|r| &b.text[r.range.clone()])
            .nth(1),
        Some("www.example.com")
    );
}

#[test]
fn bare_links_keep_their_host_when_the_rest_contains_a_url_or_email() {
    for (label, target) in [
        (
            "example.org?next=https://other.org",
            "http://example.org?next=https://other.org",
        ),
        (
            "www.example.org/web/https://other.org/a",
            "http://www.example.org/web/https://other.org/a",
        ),
        (
            "example.org?to=me@example.net",
            "http://example.org?to=me@example.net",
        ),
        ("example.org#@user", "http://example.org#@user"),
        (
            "HTTPS://example.org?to=me@example.net",
            "https://example.org?to=me@example.net",
        ),
        ("me+tag@example.org", "mailto:me+tag@example.org"),
    ] {
        let d = Document::parse(&format!("参见 {label}。"));
        let b = &d.blocks[0];
        let mut links = b.runs.iter().filter(|r| r.link.is_some());
        let run = links.next().expect("expected a link");
        assert_eq!(&b.text[run.range.clone()], label);
        assert_eq!(run.link.as_deref(), Some(target), "{label}");
        assert!(links.next().is_none());
    }
}

#[test]
fn preview_typography_never_changes_code_or_explicit_links() {
    let source = "\"hello\" -- don't... (C) (r) (TM) +- --- 'test'\n\n~~~txt\n... (c) https://example.com\n~~~\n\n<code>literal...</code>\n\n[raw...](https://example.com/a--b)";
    let d = Document::parse(source);
    assert_eq!(d.blocks[0].text, "“hello” – don’t… © ® ™ ± — ‘test’");
    assert_eq!(d.blocks[1].text, "... (c) https://example.com\n");
    assert!(d.blocks[1].runs.iter().all(|r| r.link.is_none()));
    assert_eq!(d.blocks[2].text, "literal...");
    assert_eq!(d.blocks[3].text, "raw...");
    assert_eq!(
        d.blocks[3].runs[0].link.as_deref(),
        Some("https://example.com/a--b")
    );
    assert_eq!(
        &source[d.lines[d.blocks[3].line]..],
        "[raw...](https://example.com/a--b)"
    );
}

#[test]
fn inline_html_style_link_and_image_are_preview_only() {
    let d=Document::parse("前 <strong>粗</strong> <em>斜</em> <del>删</del><BR/>后 <a href='#doc'>目录</a> <a href='javascript:ignored'>文本</a> <img alt='a' src='x.png'>");
    let b = &d.blocks[0];
    for (label, flag) in [("粗", 1), ("斜", 2), ("删", 8)] {
        assert!(b
            .runs
            .iter()
            .any(|r| r.style & flag != 0 && &b.text[r.range.clone()] == label));
    }
    assert!(b.text.contains("删\n后"));
    assert_eq!(
        b.runs
            .iter()
            .filter_map(|r| r.link.as_deref())
            .collect::<Vec<_>>(),
        ["#doc"]
    );
    assert_eq!(d.blocks[1].image(), Some("x.png"));
}
