use super::*;
#[test]
fn ordered_contents_uses_link_text() {
    let d=Document::parse("## 目录\n\n1. [1. 图 1-1](#fig)\n2. [1. 正文](#1-正文)\n3. [2. 结语](#2-结语)\n\n# 1. 正文\n\n# 2. 结语");
    assert_eq!(d.blocks.len(), 5);
    assert!(!d.blocks.iter().any(|b| b.text.contains("图 1-1")));
    assert_eq!(d.active_section(2), None);
    assert_eq!(d.active_section(d.anchors["2-结语"]), Some(1));
}
#[test]
fn contents_only_figures() {
    let numbered = Document::parse("## 目录\n\n- [1. 图 1-1](#a)\n- [2. 表 A-1](#b)\n");
    assert_eq!(numbered.blocks.len(), 1);
    let generated = Document::parse(
        "## 目录\n\n- [1. 第一章](#a)\n- [2. 第二章](#b)\n\n# 1. 第一章\n\n# 2. 第二章",
    );
    assert_eq!(generated.active_section(2), None);
    assert_eq!(generated.active_section(generated.toc[1].block), Some(1));
    let doc = Document::parse("## 目录\n\n- [图 T-10](#a)\n- [表 B-3](#b)\n\n## 附录");
    assert_eq!(doc.blocks.len(), 2);
    assert_eq!(Document::parse("## 目录\n\n- [正文](#a)").blocks.len(), 2);
}
#[test]
fn sections_only() {
    let m=Document::parse("## 1. 开始\n### 1.2 **寄存器视图**\n~~~\n# 2. Fake\n~~~\n\n###### 图 T-10\n## 2. 表 A-1\n## 1 GHz Test\n### 1.2-3 Caption\n");
    assert_eq!(m.toc.len(), 2);
    assert_eq!(m.toc[1].level, 2);
    assert_eq!(m.blocks[m.toc[1].block].line, 1);
}
#[test]
fn navigation_and_positions() {
    let mut d = Document::parse(
        "# Contents（目录）\n\n- [图 1](#a)\n- [1. 你好](#1-你好)\n\n# 1. 你好\n\ntext",
    );
    assert_eq!(d.blocks.len(), 4);
    assert_eq!(d.anchors["1-你好"], 2);
    d.adjust(1, &[150., 300.]);
    assert_eq!(d.at(d.offsets[2] + 5.), 2);
}

#[test]
fn numbering_supports_unicode_separators_and_excludes_nonsections() {
    for (text, expected) in [
        ("１．２．３ 标题", 3),
        ("2）结论", 1),
        ("3、结果", 1),
        ("12.7.8.9 细节", 4),
        ("2．标题", 1),
        ("0. 概要", 1),
        ("2. 图形学", 1),
    ] {
        assert_eq!(section(text), Some(expected), "{text}");
    }
    for text in [
        "",
        "42",
        "2.3.4",
        "1 - 3",
        "1.2–4",
        "3 kHz value",
        "32 GT/s",
        "1.2 Table A.1",
        "0.1图",
        "A.1 附录",
        "图 1-1",
    ] {
        assert_eq!(section(text), None, "{text}");
    }
}
#[test]
fn offsets_stay_monotonic_after_resizes_and_partial_measurements() {
    let mut d = Document::parse(
        &"# 1. Header\n\nBody 🦀\n\n~~~rust\nfn main(){}\n~~~\n\n![plot](image.png)\n\n"
            .repeat(250),
    );
    for width in [180., 900., 350., 1200.] {
        d.layout(width);
        for first in (0..d.blocks.len() - 2).step_by(53) {
            d.adjust(first, &[5., 321.5, 1.]);
        }
        assert_eq!(d.offsets.len(), d.blocks.len() + 1);
        for (i, w) in d.offsets.windows(2).enumerate() {
            assert!(w[1] > w[0]);
            assert_eq!(d.at(w[0]), i);
            assert_eq!(d.at((w[0] + w[1]) * 0.5), i);
        }
        assert_eq!(d.at(-25.), 0);
        assert_eq!(d.at(f32::MAX), d.blocks.len() - 1);
    }
}
#[test]
fn unicode_inline_styles_and_link_byte_ranges_are_safe() {
    let d = Document::parse("α **粗体** *斜体* ~~删~~ [🦀](#go)  \n下一行");
    let b = &d.blocks[0];
    for (word, flag) in [("粗体", 1), ("斜体", 2), ("删", 8)] {
        assert!(b
            .runs
            .iter()
            .any(|r| b.text[r.range.clone()] == *word && r.style & flag != 0));
    }
    assert!(b.text.contains('\n'));
    assert!(b
        .runs
        .iter()
        .any(|r| r.link.as_deref() == Some("#go") && b.text[r.range.clone()] == *"🦀"));
}
#[test]
fn tables_tasks_rules_and_inline_images_keep_block_order() {
    let d=Document::parse("| a | b |\n|---|---|\n| 中 | 文 |\n\n- [x] done\n- [ ] next\n\n---\n\nbefore ![alt](a.png) after");
    assert!(matches!(&d.blocks[0].kind,Kind::Row(c,true) if c==&["a","b"]));
    assert!(matches!(&d.blocks[1].kind,Kind::Row(c,false) if c==&["中","文"]));
    assert!(d.blocks[2].text.contains("☑ done"));
    assert!(d.blocks[3].text.contains("☐ next"));
    assert!(matches!(d.blocks[4].kind, Kind::Rule));
    assert_eq!(d.blocks[5].text.trim(), "before");
    assert_eq!(d.blocks[6].image(), Some("a.png"));
    assert_eq!(d.blocks[7].text.trim(), "after");
}
#[test]
fn contents_filter_does_not_hide_ordinary_or_external_links() {
    for tail in [
        "plain text",
        "[API](https://example.org)",
        "[link](#section) with notes",
    ] {
        let d = Document::parse(&format!(
            "# Contents\n\n- [图 1](#pic)\n- [1. Intro](#intro)\n- {tail}\n\n# 1. Intro"
        ));
        assert_eq!(d.blocks.len(), 5, "{tail}");
    }
}
#[test]
fn contents_links_to_duplicate_headings_do_not_change_reading_position() {
    let d = Document::parse(
        "# 目录\n\n- [1. 一](#1-%E4%B8%80)\n- [1. 一](#1-一-1)\n\n# 1. 一\n\n# 1. 一",
    );
    assert_eq!(d.active_section(1), None);
    assert_eq!(d.active_section(2), None);
    assert_eq!(d.active_section(d.anchors["1-一"]), Some(0));
    assert_eq!(d.active_section(d.anchors["1-一-1"]), Some(1));
}
#[test]
fn empty_document_and_trailing_newline_keep_editable_line_offsets() {
    for (source, lines) in [
        ("", vec![0]),
        ("\r\n", vec![0, 2]),
        ("中\n🦀\n", vec![0, 4, 9]),
    ] {
        let d = Document::parse(source);
        assert_eq!(d.lines, lines);
        assert_eq!(d.at_line(0), 0);
        assert_eq!(d.at(0.), 0);
        assert_eq!(d.section_at(0), 0);
    }
}

#[test]
fn standalone_svg_keeps_source_bytes_and_line_positions() {
    use base64::{engine::general_purpose::STANDARD, Engine};
    let svg = "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"100%\" viewBox=\"0 0 120 40\">\r\n  <title>A%20B</title>\r\n  <text x=\"5\" y=\"20\">中文 &amp; %23</text>\r\n</svg>";
    let source = format!("前文\r\n\r\n{svg}\r\n\r\n# 1. 后文\r\n\r\n{svg}\r\n\r\n正文");
    let d = Document::parse(&source);
    assert_eq!(d.blocks.len(), 5);
    for (idx, line) in [(1, 2), (3, 9)] {
        let block = &d.blocks[idx];
        let encoded = block
            .image()
            .unwrap()
            .strip_prefix("data:image/svg+xml;base64,")
            .unwrap();
        assert_eq!(STANDARD.decode(encoded).unwrap(), svg.as_bytes());
        assert_eq!(block.line, line);
        assert_eq!(d.at_line(line + 2), idx);
        assert!(block.runs.is_empty());
    }
    assert_eq!(d.toc.len(), 1);
    assert_eq!(d.toc[0].block, 2);
    assert_eq!(d.blocks[4].text, "正文");
}

#[test]
fn svg_examples_and_unclosed_blocks_do_not_consume_the_next_paragraph() {
    for sample in [
        "~~~svg\n<svg>\n<path/>\n</svg>\n~~~",
        "示例 \x60<svg>...</svg>\x60",
        "<svg>\n<path/>",
        "<svg-icon>\n</svg-icon>",
    ] {
        let d = Document::parse(&format!("{sample}\n\n# 1. Next\n\nAfter"));
        assert!(d.blocks.iter().all(|b| b.image().is_none()), "{sample}");
        assert_eq!(d.toc.len(), 1);
        assert_eq!(d.blocks.last().unwrap().text, "After");
    }
}
