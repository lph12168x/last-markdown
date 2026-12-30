//! Full-document editing with a 1:1 Markdown buffer. Layout never serializes
//! the document, so untouched HTML, tables, unknown extensions and links survive.
use super::*;
use eframe::egui::text::{CCursor, CCursorRange};
use pulldown_cmark::{Event as Md, Options, Parser, Tag};
pub(super) const MARK: u16 = 1;
const BOLD: u16 = 2;
const SLANT: u16 = 4;
const CODE: u16 = 8;
const STRIKE: u16 = 16;
const LINK: u16 = 32;
const LEVEL: u16 = 256;

pub(super) fn marks(text: &str) -> Vec<u16> {
    let mut styles = vec![0; text.len()];
    let mut set = |r: Range<usize>, style: u16| {
        for s in &mut styles[r] {
            *s |= style;
        }
    };
    for (ev, r) in Parser::new_ext(
        text,
        Options::ENABLE_STRIKETHROUGH | Options::ENABLE_TABLES | Options::ENABLE_TASKLISTS,
    )
    .into_offset_iter()
    {
        let raw = &text[r.clone()];
        let (flag, n) = match ev {
            Md::Start(Tag::Strong) => (BOLD, 2),
            Md::Start(Tag::Emphasis) => (SLANT, 1),
            Md::Start(Tag::Strikethrough) => (STRIKE, if raw.starts_with("~~") { 2 } else { 1 }),
            Md::Start(Tag::Heading { level, .. }) => {
                let n = raw.bytes().take_while(|c| *c == b'#').count();
                if n > 0 && raw.as_bytes().get(n) == Some(&b' ') {
                    set(r.start..r.start + n + 1, MARK);
                }
                set(r, (level as u16 * LEVEL) | BOLD);
                continue;
            }
            Md::Start(Tag::CodeBlock(_)) => {
                set(r, CODE);
                continue;
            }
            Md::Code(_) => (CODE, raw.bytes().take_while(|c| *c == 96).count()),
            Md::Start(Tag::Link { .. }) => {
                set(r.clone(), LINK);
                if raw.starts_with('[') && raw.ends_with(')') {
                    if let Some(end) = raw.rfind("](") {
                        set(r.start..r.start + 1, MARK);
                        set(r.start + end..r.end, MARK);
                    }
                }
                continue;
            }
            _ => continue,
        };
        set(r.clone(), flag);
        if n > 0 && raw.len() >= 2 * n {
            set(r.start..r.start + n, MARK);
            set(r.end - n..r.end, MARK);
        }
    }
    styles
}

pub(super) fn highlight(
    job: &mut LayoutJob,
    ranges: &[Range<usize>],
    active: usize,
    dark: bool,
    palette: &Palette,
) {
    if ranges.is_empty() {
        return;
    }
    let mut n = 0;
    for part in std::mem::take(&mut job.sections) {
        let mut start = part.byte_range.start;
        let end = part.byte_range.end;
        while start < end {
            while n < ranges.len() && ranges[n].end <= start {
                n += 1;
            }
            let mut piece = part.clone();
            let limit = if let Some(hit) = ranges.get(n) {
                if start < hit.start {
                    hit.start.min(end)
                } else {
                    let f = &mut piece.format;
                    if palette.id == "classic" {
                        f.background = match (n == active, dark) {
                            (true, true) => Color32::from_rgb(175, 79, 13),
                            (false, true) => Color32::from_rgb(90, 76, 23),
                            (true, false) => Color32::from_rgb(255, 167, 83),
                            _ => Color32::from_rgb(255, 234, 150),
                        };
                    } else if f.color != Color32::TRANSPARENT {
                        let p = palette.colors;
                        (f.color, f.background) = if n == active {
                            (p.paper, p.accent)
                        } else {
                            (p.ink, p.selected)
                        };
                        f.underline.color = f.color;
                        f.strikethrough.color = f.color;
                    }
                    hit.end.min(end)
                }
            } else {
                end
            };
            piece.byte_range = start..limit;
            job.sections.push(piece);
            start = limit;
        }
    }
}
pub(super) fn layout(
    ui: &Ui,
    text: &str,
    width: f32,
    rich: bool,
    font: f32,
    find: Option<(&regex::Regex, usize)>,
) -> Arc<Galley> {
    let mut job = LayoutJob::default();
    let p = colors(ui);
    job.wrap.max_width = width;
    let styles = marks(text);
    let mut i = 0;
    while i < text.len() {
        let flag = styles[i];
        let start = i;
        while i < text.len() && styles[i] == flag {
            i += 1;
        }
        let level = flag / LEVEL;
        let marked = flag & MARK != 0;
        let size = if !rich {
            15.
        } else {
            font + match level {
                1 => 9.,
                2 => 6.,
                3 => 4.,
                4 => 2.,
                _ => 0.,
            }
        };
        let ink = if flag & LINK != 0 || (!rich && marked) {
            p.accent
        } else if flag & CODE != 0 {
            p.green
        } else if level > 0 {
            p.ink
        } else {
            p.text
        };
        let color = if marked && rich {
            Color32::TRANSPARENT
        } else {
            ink
        };
        let f = TextFormat {
            font_id: if marked && rich {
                FontId::proportional(0.1)
            } else if !rich || flag & CODE != 0 {
                FontId::monospace(size)
            } else if flag & BOLD != 0 {
                strong(ui, size)
            } else {
                FontId::proportional(size)
            },
            color,
            italics: rich && flag & SLANT != 0,
            line_height: Some(size * if rich { 1.65 } else { 1.25 }),
            strikethrough: if rich && flag & STRIKE != 0 {
                Stroke::new(1.0_f32, color)
            } else {
                Stroke::NONE
            },
            underline: if rich && flag & LINK != 0 {
                Stroke::new(1.0_f32, color)
            } else {
                Stroke::NONE
            },
            background: if rich && flag & CODE != 0 {
                p.well
            } else {
                Color32::TRANSPARENT
            },
            ..Default::default()
        };
        job.append(&text[start..i], 0., f);
    }
    if let Some((re, current)) = find {
        let hits: Vec<_> = re
            .find_iter(text)
            .filter(|m| !rich || styles[m.range()].iter().all(|f| f & MARK == 0))
            .map(|m| m.range())
            .collect();
        let dark = ui.visuals().dark_mode;
        highlight(
            &mut job,
            &hits,
            current,
            dark,
            active_palette(ui.ctx(), dark),
        );
    }
    if text.is_empty() {
        job.append(
            "",
            0.,
            TextFormat::simple(FontId::proportional(font), p.text),
        );
    }
    ui.fonts(|f| f.layout_job(job))
}

fn format_selection(
    text: &mut String,
    range: Range<usize>,
    prefix: &str,
    suffix: &str,
) -> Range<usize> {
    let byte = |index| {
        text.char_indices()
            .nth(index)
            .map_or(text.len(), |(b, _)| b)
    };
    let (mut a, mut b) = (byte(range.start), byte(range.end));
    if suffix.is_empty() {
        a = text[..a].rfind('\n').map_or(0, |x| x + 1);
        if !range.is_empty() && b > a && text[..b].ends_with('\n') {
            b -= 1;
        } else {
            b += text[b..].find('\n').unwrap_or(text.len() - b);
        }
        let start = text[..a].chars().count();
        let old = &text[a..b];
        let remove = old.lines().all(|s| s.starts_with(prefix)) && !old.is_empty();
        let mut new = String::new();
        for (i, line) in old.split('\n').enumerate() {
            if i != 0 {
                new.push('\n');
            }
            if !remove {
                new.push_str(prefix);
            }
            new.push_str(if remove {
                line.strip_prefix(prefix).unwrap_or(line)
            } else {
                line
            });
        }
        let end = start + new.chars().count();
        text.replace_range(a..b, &new);
        return if range.is_empty() {
            let caret = if remove {
                range
                    .start
                    .saturating_sub(prefix.chars().count())
                    .max(start)
            } else {
                range.start + prefix.chars().count()
            };
            caret..caret
        } else {
            start..end
        };
    }
    let n = prefix.chars().count();
    if text[..a].ends_with(prefix) && text[b..].starts_with(suffix) {
        text.replace_range(b..b + suffix.len(), "");
        text.replace_range(a - prefix.len()..a, "");
        return range.start - n..range.end - n;
    }
    let mut end = range.end + n;
    if a == b {
        text.insert_str(a, "文本");
        end += 2;
    }
    let tail = if a == b { b + "文本".len() } else { b };
    text.insert_str(tail, suffix);
    text.insert_str(a, prefix);
    range.start + n..end
}

pub(super) fn controls(ui: &mut Ui, e: &mut Editor, rich: bool) {
    let mut state = TextEdit::load_state(ui.ctx(), e.id).unwrap_or_default();
    let selected = state.cursor.char_range().map_or(0..0, |v| {
        v.primary.index.min(v.secondary.index)..v.primary.index.max(v.secondary.index)
    });
    for (name, redo) in [("撤销", false), ("重做", true)] {
        if ui
            .small_button(name)
            .on_hover_text(if redo { "Ctrl + Shift + Z" } else { "Ctrl + Z" })
            .clicked()
        {
            let mut history = state.undoer();
            let here = (
                state.cursor.char_range().unwrap_or_default(),
                e.value.clone(),
            );
            let result = if redo {
                history.redo(&here)
            } else {
                history.undo(&here)
            };
            if let Some((selection, text)) = result {
                state.cursor.set_char_range(Some(*selection));
                e.value.clone_from(text);
                state.set_undoer(history);
                state.store(ui.ctx(), e.id);
            }
            e.focus = true;
            return;
        }
    }
    ui.separator();
    let tick = "\u{60}";
    for (title, hint, pre, post) in [
        ("H1", "一级标题", "# ", ""),
        ("H2", "二级标题", "## ", ""),
        ("B", "粗体", "**", "**"),
        ("I", "斜体", "*", "*"),
        ("S", "删除线", "~~", "~~"),
        ("‹›", "行内代码", tick, tick),
        ("引用", "引用", "> ", ""),
        ("列表", "无序列表", "- ", ""),
        ("任务", "任务列表", "- [ ] ", ""),
        ("链接", "插入链接", "[", "](https://)"),
    ] {
        if ui
            .small_button(match title {
                "B" => RichText::new(title).font(strong(ui, 13.)),
                "I" => RichText::new(title).italics().size(13.),
                "S" => RichText::new(title).strikethrough().size(13.),
                _ => RichText::new(title).size(13.),
            })
            .on_hover_text(hint)
            .clicked()
        {
            let dest = format_selection(&mut e.value, selected.clone(), pre, post);
            state.cursor.set_char_range(Some(CCursorRange::two(
                CCursor::new(dest.start),
                CCursor::new(dest.end),
            )));
            state.store(ui.ctx(), e.id);
            e.focus = true;
            break;
        }
    }
    if rich {
        ui.weak("即时排版");
    }
}
#[cfg(test)]
#[path = "../tests/unit/editor.rs"]
mod tests;
