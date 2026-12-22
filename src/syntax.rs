//! Keep syntax parsing off the UI thread. While a job is pending or too
//! large for interactive highlighting, show the original readable code.
use eframe::egui::{text::LayoutJob, Color32, Context, FontId, TextFormat};
use std::{
    collections::VecDeque,
    sync::{mpsc, Arc, LazyLock, OnceLock},
};
use syntect::{easy::HighlightLines, highlighting::ThemeSet, parsing::SyntaxSet};
type ResultSlot = Arc<OnceLock<LayoutJob>>;
struct Work {
    source: String,
    lang: String,
    dark: bool,
    slot: ResultSlot,
    ctx: Context,
}
pub struct Cache {
    pub hits: usize,
    tx: mpsc::SyncSender<Work>,
    slots: VecDeque<(eframe::egui::Id, ResultSlot)>,
}
impl Default for Cache {
    fn default() -> Self {
        let (tx, rx) = mpsc::sync_channel::<Work>(6);
        std::thread::spawn(move || {
            while let Ok(req) = rx.recv() {
                if Arc::strong_count(&req.slot) == 1 {
                    continue;
                }
                let job = code_job(&req.source, &req.lang, req.dark);
                if job.text == req.source {
                    let _ = req.slot.set(job);
                }
                req.ctx.request_repaint();
            }
        });
        Self {
            tx,
            slots: VecDeque::new(),
            hits: 0,
        }
    }
}
impl Cache {
    pub fn get(&mut self, ctx: &Context, src: &str, lang: &str, dark: bool) -> Option<LayoutJob> {
        if lang.is_empty() || src.len() > 32 * 1024 || src.lines().take(513).count() > 512 {
            return None;
        }
        let key = eframe::egui::Id::new((lang, dark, src));
        if let Some(pos) = self.slots.iter().position(|(id, _)| *id == key) {
            let slot = self.slots.remove(pos).unwrap();
            let job = slot.1.get().cloned();
            self.hits += usize::from(job.is_some());
            self.slots.push_back(slot);
            return job;
        }
        let slot = ResultSlot::default();
        let work = Work {
            source: src.into(),
            lang: lang.into(),
            dark,
            slot: slot.clone(),
            ctx: ctx.clone(),
        };
        if self.tx.try_send(work).is_ok() {
            if self.slots.len() >= 24 {
                self.slots.pop_front();
            }
            self.slots.push_back((key, slot));
        }
        None
    }
}
static SYNTAX: LazyLock<SyntaxSet> = LazyLock::new(SyntaxSet::load_defaults_newlines);
static THEMES: LazyLock<ThemeSet> = LazyLock::new(ThemeSet::load_defaults);
fn code_job(src: &str, lang: &str, dark: bool) -> LayoutJob {
    let mut job = LayoutJob::default();
    let syntax = SYNTAX
        .find_syntax_by_token(lang)
        .unwrap_or_else(|| SYNTAX.find_syntax_plain_text());
    let theme = &THEMES.themes[if dark {
        "base16-ocean.dark"
    } else {
        "base16-ocean.light"
    }];
    let mut high = HighlightLines::new(syntax, theme);
    for line in src.split_inclusive('\n') {
        if let Ok(parts) = high.highlight_line(line, &SYNTAX) {
            for (style, part) in parts {
                let c = style.foreground;
                // The stock light palette has pale tokens on a nearly white page.
                let color = if dark {
                    Color32::from_rgb(c.r, c.g, c.b)
                } else {
                    let shade = |v: u8| (u16::from(v) * 74 / 100) as u8;
                    Color32::from_rgb(shade(c.r), shade(c.g), shade(c.b))
                };
                if let Some(last) = job.sections.last_mut().filter(|s| s.format.color == color) {
                    job.text.push_str(part);
                    last.byte_range.end = job.text.len();
                    continue;
                }
                job.append(
                    part,
                    0.,
                    TextFormat {
                        font_id: FontId::monospace(14.),
                        color,
                        ..Default::default()
                    },
                );
            }
        }
    }
    job
}

#[cfg(test)]
#[path = "../tests/unit/syntax.rs"]
mod tests;
