use super::*;
#[test]
fn glyphs_are_bounded_and_deduplicated_by_style() {
    let doc = Document::parse("# 1. 中中\n\n中文中文\n");
    let chars = initial_glyphs(&doc);
    assert_eq!(chars, [(1, '中'), (0, '中'), (0, '文')]);
    let huge: String = (0x4e00..0x6800).filter_map(char::from_u32).collect();
    assert_eq!(initial_glyphs(&Document::parse(&huge)).len(), 3400);
}
