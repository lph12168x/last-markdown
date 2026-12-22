use super::*;
#[test]
fn bounded_cache_reuses_highlights_for_400_line_blocks() {
    let mut cache = Cache::default();
    let ctx = Context::default();
    assert!(cache
        .get(&ctx, &"code\n".repeat(513), "rust", true)
        .is_none());
    assert!(cache.slots.is_empty());
    let text = "fn hello() {}\n".repeat(400);
    let src = text.as_str();
    cache.get(&ctx, src, "rust", true);
    let slot = cache.slots[0].1.clone();
    let start = std::time::Instant::now();
    while slot.get().is_none() && start.elapsed().as_secs() < 10 {
        std::thread::sleep(std::time::Duration::from_millis(20))
    }
    assert_eq!(cache.get(&ctx, src, "rust", true).unwrap().text, src);
    assert_eq!(cache.hits, 1);
    assert_eq!(cache.slots.len(), 1);
}

#[test]
fn oversized_blocks_never_enter_the_highlight_queue() {
    let ctx = Context::default();
    let mut cache = Cache::default();
    for text in ["x".repeat(32769), "x\n".repeat(513)] {
        assert!(cache.get(&ctx, &text, "rust", false).is_none());
    }
    assert!(cache.get(&ctx, "abc", "", true).is_none());
    assert!(cache.slots.is_empty());
    let code = "let n=1;\n".repeat(512);
    for dark in [false, true, false] {
        let _ = cache.get(&ctx, &code, "rust", dark);
    }
    assert_eq!(cache.slots.len(), 2);
}
#[test]
fn highlighter_does_not_modify_the_text_for_unknown_language_or_crlf() {
    for lang in ["not-a-language", "rs"] {
        let input = "fn main() { /* 中文 */ }\r\n// 🦀";
        for dark in [false, true] {
            assert_eq!(code_job(input, lang, dark).text, input);
        }
    }
}
