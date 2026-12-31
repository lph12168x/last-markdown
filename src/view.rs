#[path = "editor.rs"]
mod editor;
use crate::design::*;
use crate::{
    backend::{File, Res},
    document::{slug, Block, Document, Kind},
    media::{picture, Media},
};
use eframe::egui::{text::LayoutJob, *};
use std::{ops::Range, sync::Arc, time::SystemTime};
const CHUNK: usize = 160;
#[derive(Clone, Copy, PartialEq)]
pub enum Mode {
    Preview,
    Source,
    Edit,
}
static EDIT_SESSION: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
struct Editor {
    id: Id,
    range: Range<usize>,
    value: String,
    original: String,
    line: usize,
    focus: bool,
}
pub struct Tab {
    pub file: File,
    pub id: String,
    pub source: String,
    pub original: Arc<str>,
    pub doc: Document,
    pub mode: Mode,
    pub offsets: [f32; 3],
    pub current: usize,
    pub restore: Option<f32>,
    // File preview lifetime is independent of Preview / Edit / Source mode.
    pub preview_tab: bool,
    pub modified: bool,
    pub readonly: bool,
    pub saving: bool,
    pub external: bool,
    pub stamp: Option<SystemTime>,
    pub image: bool,
    pub rendered: usize,
    pub in_view: usize,
    pub highlighted: Option<usize>,
    pub outline_y: f32,
    pub viewport: Rect,
    pub scroll_extent: f32,
    pub refresh_epoch: u64,
    pub scroll_bar_x: f32,
    pending_block: Option<usize>,
    pub refresh_outline: bool,
    pub source_line: usize,
    pub(crate) visible_source_line: usize,
    edit: Option<Editor>,
    find: bool,
    query: String,
    hits: Vec<usize>,
    matcher: Option<regex::Regex>,
    pub continuous: bool,
    scroll_line: Option<usize>,
    scroll_hit: bool,
    utf16_len: usize,
    warm_glyphs: Vec<(u8, char)>,
    layout_cache: Option<(u64, Arc<Galley>)>,
    full_editor_id: Option<Id>,
    outline_query: String,
    outline_hits: Vec<usize>,
    hit: usize,
    focus: bool,
}
// Collect actual glyphs on the document worker. Avoid atlas reallocation during
// the first drag, while keeping first-paint work bounded for arbitrary files.
fn initial_glyphs(doc: &Document) -> Vec<(u8, char)> {
    let mut pairs = std::collections::HashSet::new();
    let mut glyphs = Vec::new();
    let mut budget = 480_000;
    for b in &doc.blocks {
        let variant = match &b.kind {
            Kind::Title(n) => *n,
            Kind::Text => 0,
            Kind::Row(..) => 7,
            _ => continue,
        };
        for c in b.text.chars() {
            if budget == 0 || glyphs.len() >= 3400 {
                return glyphs;
            }
            budget -= 1;
            if !c.is_ascii() && !c.is_control() && pairs.insert((variant, c)) {
                glyphs.push((variant, c));
            }
        }
    }
    glyphs
}
impl Tab {
    pub fn open(file: File) -> Res<Self> {
        if picture(&file.path) {
            let mut t = Self::new(file, String::new());
            t.image = true;
            t.readonly = true;
            return Ok(t);
        }
        let src = file.read_text()?;
        let mut tab = Self::new(file, src);
        tab.continuous = tab.source.len() <= 64 * 1024;
        if !tab.continuous {
            tab.warm_glyphs = initial_glyphs(&tab.doc);
        }
        Ok(tab)
    }
    pub fn new(file: File, source: String) -> Self {
        let doc = Document::parse(&source);
        let id = file.id();
        let stamp = file.stamp();
        Self {
            file,
            id,
            original: Arc::from(source.as_str()),
            utf16_len: source.encode_utf16().count(),
            warm_glyphs: Vec::new(),
            source,
            doc,
            stamp,
            readonly: false,
            preview_tab: false,
            modified: false,
            saving: false,
            external: false,
            image: false,
            mode: Mode::Preview,
            offsets: [0.; 3],
            current: 0,
            restore: Some(0.),
            rendered: 0,
            in_view: 0,
            highlighted: None,
            outline_y: 0.,
            viewport: Rect::NOTHING,
            scroll_extent: 0.,
            refresh_epoch: 0,
            scroll_bar_x: 0.,
            pending_block: None,
            refresh_outline: true,
            edit: None,
            source_line: 0,
            visible_source_line: 0,
            find: false,
            query: String::new(),
            hits: vec![],
            matcher: None,
            continuous: false,
            scroll_line: None,
            scroll_hit: false,
            layout_cache: None,
            full_editor_id: None,
            outline_query: String::new(),
            outline_hits: vec![],
            hit: 0,
            focus: false,
        }
    }
    /// Preserve destinations after the edited range when it gains or loses lines.
    fn flush_to(&mut self, line: usize) -> usize {
        let len = self.doc.lines.len();
        let after = self.edit.as_ref().is_some_and(|e| {
            line > e.line
                && self
                    .doc
                    .lines
                    .get(line)
                    .copied()
                    .unwrap_or(self.source.len())
                    >= e.range.end
        });
        self.flush();
        let mapped = if after {
            line.saturating_add(self.doc.lines.len())
                .saturating_sub(len)
        } else {
            line
        };
        mapped.min(self.doc.lines.len().saturating_sub(1))
    }
    pub fn flush(&mut self) {
        if let Some(e) = self.edit.take() {
            if e.value != e.original {
                let mut value = e.value;
                if e.range.end < self.source.len() && !value.ends_with('\n') {
                    value.push('\n')
                }
                if self.source.contains("\r\n")
                    && self.source.as_bytes().iter().enumerate().all(|(i, b)| {
                        *b != b'\n' || (i > 0 && self.source.as_bytes()[i - 1] == b'\r')
                    })
                {
                    value = value.replace("\r\n", "\n").replace('\n', "\r\n")
                }
                self.source.replace_range(e.range, &value);
                self.modified = self.source != *self.original;
                let width = self.doc.width;
                self.doc = Document::parse(&self.source);
                self.utf16_len = self.source.encode_utf16().count();
                self.outline_query.clear();
                self.outline_hits.clear();
                self.refresh_outline = true;
                self.doc.layout(width);
                self.current = self.doc.at_line(e.line);
                self.hits.clear();
            }
        }
    }
    fn begin(&mut self, first: usize, end: usize) {
        let first = first.min(self.doc.lines.len().saturating_sub(1));
        if self.mode == Mode::Source {
            self.source_line = first;
            self.visible_source_line = first;
        }
        let pos = |n| self.doc.lines.get(n).copied().unwrap_or(self.source.len());
        let range = pos(first)..pos(end);
        let original = self.source[range.clone()].to_owned();
        let fresh = || {
            Id::new((
                "editor",
                EDIT_SESSION.fetch_add(1, std::sync::atomic::Ordering::Relaxed),
            ))
        };
        let id = if self.continuous && self.mode != Mode::Preview {
            *self.full_editor_id.get_or_insert_with(fresh)
        } else {
            fresh()
        };
        self.edit = Some(Editor {
            id,
            value: original.clone(),
            original,
            range,
            line: first,
            focus: true,
        });
    }
    pub fn char_count(&self) -> usize {
        if let Some(e) = &self.edit {
            if e.original != e.value {
                return self
                    .utf16_len
                    .saturating_sub(e.original.encode_utf16().count())
                    + e.value.encode_utf16().count();
            }
        }
        self.utf16_len
    }
    pub fn switch_preferred(&mut self, mode: Mode, independent: bool) {
        if self.mode == mode {
            return;
        }
        let restore = self.offsets[mode as usize];
        let page = self.source_line;
        if self.find {
            self.toggle_find();
        }
        self.switch(mode);
        if independent {
            if mode == Mode::Source && !self.continuous {
                self.source_at(page);
            }
            self.pending_block = None;
            self.scroll_line = None;
            self.restore = Some(restore);
        }
    }
    pub fn dirty(&self) -> bool {
        self.modified || self.edit.as_ref().is_some_and(|e| e.value != e.original)
    }
    pub fn switch(&mut self, mode: Mode) {
        if self.mode == mode {
            return;
        }
        // A source page and the first visible source line are different anchors.
        let was_source = self.mode == Mode::Source || self.continuous && self.mode == Mode::Edit;
        let line = if was_source {
            let line = self.visible_source_line;
            self.flush();
            line.min(self.doc.lines.len().saturating_sub(1))
        } else {
            self.flush_to(self.doc.blocks.get(self.current).map_or(0, |b| b.line))
        };
        self.mode = mode;
        self.pending_block = None;
        self.refresh_outline = true;
        if mode == Mode::Source || (self.continuous && mode == Mode::Edit) {
            self.source_at(line);
        } else {
            self.current = self.doc.at_line(line);
            self.pending_block = Some(self.current);
        }
        if self.find {
            self.rebuild_hits();
            let position = if mode == Mode::Source {
                line
            } else {
                self.current
            };
            self.hit = self
                .hits
                .partition_point(|&hit| hit < position)
                .min(self.hits.len().saturating_sub(1));
        }
    }
    pub fn restore_from(&mut self, previous: &Self) {
        self.preview_tab = previous.preview_tab;
        self.mode = previous.mode;
        self.continuous = previous.continuous;
        self.offsets = previous.offsets;
        self.restore = Some(self.offsets[self.mode as usize]);
        self.source_line = previous
            .source_line
            .min(self.doc.lines.len().saturating_sub(1));
        self.visible_source_line = previous
            .visible_source_line
            .min(self.doc.lines.len().saturating_sub(1));
        self.current = if self.mode == Mode::Source {
            self.doc.at_line(self.visible_source_line)
        } else {
            previous
                .current
                .min(self.doc.blocks.len().saturating_sub(1))
        };
    }
    pub fn jump(&mut self, i: usize) {
        // A source page may contain both the edits and the heading clicked in the outline.
        // Re-find that heading in the rebuilt index instead of relying on its old line number.
        let dest = self.doc.blocks.get(i);
        let heading = dest
            .filter(|b| self.dirty() && matches!(b.kind, Kind::Title(_)))
            .map(|b| b.text.clone());
        let line = dest.map_or(0, |b| b.line);
        let mapped = self.flush_to(line);
        let line = heading
            .and_then(|name| {
                self.doc
                    .blocks
                    .iter()
                    .filter(|b| matches!(b.kind, Kind::Title(_)) && b.text == name)
                    .min_by_key(|b| b.line.abs_diff(mapped))
                    .map(|b| b.line)
            })
            .unwrap_or(mapped);
        let i = self.doc.at_line(line);
        self.current = i;
        if self.mode == Mode::Source || (self.mode == Mode::Edit && self.continuous) {
            self.source_at(line)
        } else {
            self.pending_block = Some(i);
        }
        self.refresh_outline = true;
    }
    pub fn jump_anchor(&mut self, raw: &str) {
        if let Some(&i) = self
            .doc
            .anchors
            .get(raw)
            .or_else(|| self.doc.anchors.get(&slug(raw)))
        {
            self.jump(i)
        }
    }
    fn source_at(&mut self, line: usize) {
        let start = self.flush_to(line);
        if self.continuous {
            self.begin(0, self.doc.lines.len());
            self.scroll_line = Some(start);
            self.source_line = start;
            self.visible_source_line = start;
        } else {
            self.begin(start, start + CHUNK);
            self.scroll_line = Some(start);
        }
        self.restore = Some(0.);
        self.current = self.doc.at_line(start);
    }
    pub fn open_find(&mut self) {
        self.flush();
        self.find = true;
        self.focus = true;
        if self.mode == Mode::Source {
            self.source_at(self.doc.blocks.get(self.current).map_or(0, |b| b.line))
        }
    }
    fn search(&mut self) {
        if self.edit.as_ref().is_some_and(|e| e.value != e.original) {
            self.flush();
        }
        self.rebuild_hits();
        self.goto_hit()
    }
    fn rebuild_hits(&mut self) {
        self.hit = 0;
        self.hits.clear();
        self.matcher = None;
        if self.query.is_empty() {
            return;
        }
        let Ok(re) = regex::RegexBuilder::new(&regex::escape(&self.query))
            .case_insensitive(true)
            .build()
        else {
            return;
        };
        if self.mode == Mode::Source || (self.mode == Mode::Edit && self.continuous) {
            let rich = self.mode == Mode::Edit;
            let styles = rich.then(|| editor::marks(&self.source));
            for m in re.find_iter(&self.source) {
                if styles
                    .as_ref()
                    .is_some_and(|v| v[m.range()].iter().any(|f| f & editor::MARK != 0))
                {
                    continue;
                }
                self.hits.push(
                    self.doc
                        .lines
                        .partition_point(|o| *o <= m.start())
                        .saturating_sub(1),
                );
            }
        } else {
            for (i, b) in self.doc.blocks.iter().enumerate() {
                self.hits.extend(re.find_iter(&b.text).map(|_| i));
            }
        }
        self.matcher = Some(re);
    }
    fn goto_hit(&mut self) {
        if self.edit.as_ref().is_some_and(|e| e.value != e.original) {
            let rank = self.hit;
            self.flush();
            self.rebuild_hits();
            self.hit = rank.min(self.hits.len().saturating_sub(1));
        }
        if let Some(&i) = self.hits.get(self.hit) {
            if self.mode == Mode::Source || (self.mode == Mode::Edit && self.continuous) {
                self.source_at(i)
            } else {
                self.jump(i)
            }
            self.scroll_hit = true;
        }
    }

    fn filter_outline(&mut self) {
        self.outline_hits.clear();
        self.refresh_outline = true;
        let q = self.outline_query.trim().to_lowercase();
        if !q.is_empty() {
            self.outline_hits
                .extend(self.doc.toc.iter().enumerate().filter_map(|(i, chapter)| {
                    self.doc.blocks[chapter.block]
                        .text
                        .to_lowercase()
                        .contains(&q)
                        .then_some(i)
                }));
        }
    }

    pub fn outline(&mut self, ui: &mut Ui) {
        let p = colors(ui);
        let mut locate = false;
        let previous = self.highlighted;
        let active = self.doc.active_section(self.current);
        self.highlighted = active.map(|i| self.doc.toc[i].block);
        ui.spacing_mut().item_spacing.y = 0.;
        let r = Rect::from_min_size(ui.next_widget_position(), vec2(ui.available_width(), 44.));
        bar(ui, 44., 13., |ui| {
            section(ui, Icon::Tree, "文档目录", self.doc.toc.len());
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if tool(ui, Icon::Locate, "", false, "定位当前章节").clicked() {
                    locate = true;
                    self.outline_query.clear();
                    self.filter_outline();
                }
            });
        });
        rule(ui, r);
        Frame::NONE
            .inner_margin(Margin::symmetric(10, 10))
            .show(ui, |ui| {
                if self.doc.toc.is_empty() {
                    ui.add_space(30.);
                    ui.vertical_centered(|ui| {
                        let (r, _) = ui.allocate_exact_size(vec2(40., 40.), Sense::hover());
                        ui.painter().rect_filled(r, 12., p.well);
                        glyph(ui.painter(), r.center(), 21., p.muted, Icon::Tree);
                        ui.add_space(10.);
                        ui.label(RichText::new("暂无编号章节").color(p.muted));
                    });
                    return;
                }
                let available = ui.available_width();
                let response = ui.add(
                    TextEdit::singleline(&mut self.outline_query)
                        .id(Id::new(("outline-search", &self.id)))
                        .margin(Margin {
                            left: 32,
                            right: 25,
                            top: 7,
                            bottom: 7,
                        })
                        .font(FontId::proportional(13.))
                        .background_color(p.paper)
                        .hint_text("搜索章节")
                        .desired_width((available - 57.).max(90.)),
                );
                glyph(
                    ui.painter(),
                    response.rect.left_center() - vec2(16., 0.),
                    15.,
                    p.muted,
                    Icon::Search,
                );
                let enter = response.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
                let escape = ui.memory(|m| m.is_above_modal_layer(ui.layer_id()))
                    && (response.has_focus() || response.lost_focus())
                    && ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape));
                if !self.outline_query.is_empty() {
                    let clear = Rect::from_center_size(
                        response.rect.right_center() + vec2(12., 0.),
                        vec2(23., 23.),
                    );
                    let x = ui.interact(clear, response.id.with("clear"), Sense::click());
                    glyph(ui.painter(), clear.center(), 14., p.muted, Icon::Close);
                    if x.on_hover_cursor(CursorIcon::PointingHand).clicked() || escape {
                        self.outline_query.clear();
                        self.filter_outline();
                    }
                }
                let filtering = !self.outline_query.trim().is_empty();
                if response.changed() {
                    self.filter_outline();
                }
                let count = if filtering {
                    self.outline_hits.len()
                } else {
                    self.doc.toc.len()
                };
                ui.add_space(9.);
                if count == 0 {
                    ui.label(RichText::new("没有匹配的章节").size(13.).color(p.muted));
                    return;
                }
                let mut target = if enter && filtering {
                    self.outline_hits.first().map(|&i| self.doc.toc[i].block)
                } else {
                    None
                };
                let height = 29.;
                let spacing = 2.;
                ui.spacing_mut().item_spacing.y = spacing;
                let stride = height + spacing;
                let viewport = ui.available_height();
                // Match show_rows: the final row has no trailing gap. egui clamps
                // after painting, so an excessive offset would flash for one frame.
                let max_y = (count as f32 * stride - spacing - viewport).max(0.);
                let mut y = self.outline_y.clamp(0., max_y);
                let refresh = std::mem::take(&mut self.refresh_outline);
                if refresh || previous != self.highlighted {
                    // Returning to the preface clears the highlight without
                    // moving a manually scrolled list. Locate still resets it.
                    let row = if (filtering && response.changed()) || (refresh && active.is_none())
                    {
                        Some(0)
                    } else if filtering {
                        active.and_then(|i| self.outline_hits.binary_search(&i).ok())
                    } else {
                        active
                    };
                    if let Some(row) = row {
                        let top = stride * row as f32;
                        if locate || top < y || top + height > y + viewport {
                            y = (top - viewport * 0.37).clamp(0., max_y);
                        }
                    }
                }
                let area = ScrollArea::vertical()
                    .id_salt(("outline", &self.id))
                    .auto_shrink([false, false])
                    .vertical_scroll_offset(y);
                let list = area.show_rows(ui, height, count, |ui, rows| {
                    for visual in rows {
                        let i = if filtering {
                            self.outline_hits[visual]
                        } else {
                            visual
                        };
                        let h = &self.doc.toc[i];
                        let name = self.doc.blocks[h.block].text.trim();
                        let (rect, resp) = ui.allocate_exact_size(
                            vec2(ui.available_width(), height),
                            Sense::click(),
                        );
                        let on = active == Some(i);
                        let depth = if filtering { 0 } else { (h.level - 1).min(6) };
                        let inset = 11. + depth as f32 * 13.;
                        if on || resp.hovered() {
                            ui.painter().rect_filled(
                                rect,
                                6.,
                                if on { p.selected } else { p.hover },
                            );
                        }
                        if on {
                            ui.painter().rect_filled(
                                Rect::from_center_size(
                                    rect.left_center() + vec2(2., 0.),
                                    vec2(3., 16.),
                                ),
                                2.,
                                p.accent,
                            );
                        } else if depth > 0 {
                            ui.painter().vline(
                                rect.left() + inset - 9.,
                                (rect.top() - 1.)..=(rect.bottom() + 1.),
                                Stroke::new(1.0f32, p.border),
                            );
                        }
                        let color = if on {
                            p.accent
                        } else if h.level == 1 {
                            p.ink
                        } else {
                            p.text
                        };
                        let font = if on || h.level == 1 {
                            strong(ui, 13.5)
                        } else {
                            FontId::proportional(13.5)
                        };
                        let mut body = rect
                            .with_min_x(rect.left() + inset)
                            .with_max_x(rect.right() - 7.);
                        if let Some((number, rest)) =
                            name.split_once(char::is_whitespace).filter(|(n, _)| {
                                n.chars().all(|x| x.is_numeric() || ".．、)）".contains(x))
                            })
                        {
                            let g = ui.painter().layout_no_wrap(
                                number.to_string(),
                                if on {
                                    strong(ui, 13.)
                                } else {
                                    FontId::proportional(13.)
                                },
                                if on { p.accent } else { p.muted },
                            );
                            let pos = body.left_center() - vec2(0., g.size().y / 2.);
                            body.min.x += g.size().x + 7.;
                            ui.painter().with_clip_rect(rect).galley(pos, g, color);
                            fit(ui, body, rest.trim(), font, color);
                        } else {
                            fit(ui, body, name, font, color);
                        }
                        if resp
                            .on_hover_cursor(CursorIcon::PointingHand)
                            .on_hover_text(name)
                            .clicked()
                        {
                            target = Some(h.block)
                        }
                    }
                });
                self.outline_y = list.state.offset.y;
                if let Some(i) = target {
                    self.jump(i)
                }
            });
    }
    pub fn find_visible(&self) -> bool {
        self.find
    }
    pub fn toggle_find(&mut self) {
        if self.find {
            self.find = false;
            self.scroll_hit = false;
            self.hits.clear();
            self.matcher = None;
            self.query.clear()
        } else {
            self.open_find()
        }
    }
    pub fn body(
        &mut self,
        ui: &mut Ui,
        media: &mut Media,
        font: f32,
    ) -> Option<(File, Option<String>)> {
        if !self.warm_glyphs.is_empty() {
            let fonts = [
                FontId::proportional(font),
                strong(ui, font + 8.),
                strong(ui, font + 6.),
                strong(ui, font + 4.),
                strong(ui, font + 2.),
                strong(ui, font),
                strong(ui, font),
                FontId::proportional((font - 1.).max(12.)),
            ];
            ui.fonts(|f| {
                // Limit speculative work per frame. Visible glyphs always load normally.
                let started = std::time::Instant::now();
                for _ in 0..160 {
                    let Some((variant, c)) = self.warm_glyphs.pop() else {
                        break;
                    };
                    f.glyph_width(&fonts[usize::from(variant.min(7))], c);
                    if started.elapsed() >= std::time::Duration::from_micros(950) {
                        break;
                    }
                }
            });
            if !self.warm_glyphs.is_empty() {
                ui.ctx().request_repaint();
            }
        }
        if self.image {
            ui.centered_and_justified(|ui| media.fit(ui, &self.file));
            return None;
        }
        if self.find {
            let width = ui.available_width();
            let p = colors(ui);
            bar(ui, 40., 10., |ui| {
                let r = ui.add(field(
                    &mut self.query,
                    "查找文本",
                    (width - 217.).clamp(100., 400.),
                ));
                if self.focus {
                    r.request_focus();
                    self.focus = false;
                }
                if r.changed() {
                    self.search()
                }
                ui.label(
                    RichText::new(if self.hits.is_empty() {
                        "0 / 0".into()
                    } else {
                        format!("{} / {}", self.hit + 1, self.hits.len())
                    })
                    .size(12.)
                    .color(p.muted),
                );
                let enter = r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
                let prev = tool(ui, Icon::Up, "", false, "上一个   Shift + Enter").clicked()
                    || enter && ui.input(|i| i.modifiers.shift);
                let next = tool(ui, Icon::Down, "", false, "下一个   Enter").clicked() || enter;
                if (prev || next) && !self.hits.is_empty() {
                    self.hit =
                        (self.hit + if prev { self.hits.len() - 1 } else { 1 }) % self.hits.len();
                    self.goto_hit();
                    self.focus = true;
                }
                if tool(ui, Icon::Close, "", false, "关闭查找").clicked()
                    || (ui.memory(|m| m.is_above_modal_layer(ui.layer_id()))
                        && ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape)))
                {
                    self.toggle_find()
                }
            });
        }
        if self.mode != Mode::Preview && !self.readonly {
            bar(ui, 32., 9., |ui| {
                let whole = ui
                    .selectable_label(self.continuous, "连续")
                    .on_hover_text("全选、跨段修改与撤销。大文档会占用更多内存。");
                let page = ui
                    .selectable_label(!self.continuous, "分段")
                    .on_hover_text("分段编辑，降低大文件内存占用");
                ui.separator();
                if (whole.clicked() && !self.continuous) || (page.clicked() && self.continuous) {
                    let line = if self.mode == Mode::Source || self.continuous {
                        self.visible_source_line
                    } else {
                        self.doc.blocks.get(self.current).map_or(0, |b| b.line)
                    };
                    let line = self.flush_to(line);
                    self.continuous = !self.continuous;
                    self.scroll_line = None;
                    if self.continuous || self.mode == Mode::Source {
                        self.source_at(line)
                    } else {
                        self.pending_block = Some(self.doc.at_line(line));
                    }
                }
                if (self.mode == Mode::Source || self.continuous) && self.edit.is_none() {
                    let first = if self.continuous { 0 } else { self.source_line };
                    self.begin(
                        first,
                        if self.continuous {
                            self.doc.lines.len()
                        } else {
                            first + CHUNK
                        },
                    );
                }
                if let Some(e) = &mut self.edit {
                    ScrollArea::horizontal()
                        .id_salt("editing-tools")
                        .scroll_bar_visibility(scroll_area::ScrollBarVisibility::AlwaysHidden)
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                editor::controls(ui, e, self.mode == Mode::Edit && self.continuous)
                            })
                        });
                } else {
                    ui.weak("选择正文段落进行编辑");
                }
            });
        }
        if self.mode == Mode::Source || (self.continuous && self.mode == Mode::Edit) {
            self.source_view(ui);
            return None;
        }
        if self.mode == Mode::Edit && self.edit.is_some() {
            bar(ui, 40., 12., |ui| {
                ui.label("编辑当前段落");
                if tool(ui, Icon::Check, "应用", true, "Ctrl + Enter").clicked()
                    || ui.input(|i| i.modifiers.command && i.key_pressed(Key::Enter))
                {
                    self.flush()
                }
                if ui.button("取消").clicked() {
                    self.edit = None
                }
            });
        }
        // Keep the top inset outside the scroller so offset lookup, clipping
        // and drawing all refer to the same document coordinates.
        ui.add_space(20.);
        let full = ui.available_width();
        let padding = (full * 0.055).clamp(17., 58.);
        let width = (full - 2. * padding).clamp(80., 900.);
        let x = ((full - width) * 0.5).max(0.);

        if self.viewport.is_positive()
            && (self.doc.width - width).abs() >= 1.
            && self.restore.is_none()
        {
            self.pending_block = Some(self.current)
        }
        self.doc.layout(width);
        if let Some(i) = self.pending_block.take() {
            self.restore = self.doc.offsets.get(i).copied();
            ui.ctx().request_repaint();
        }
        let mut area = ScrollArea::vertical()
            .auto_shrink([false, false])
            .id_salt((&self.id, self.mode as u8));
        let height = *self.doc.offsets.last().unwrap_or(&0.);
        let last = self
            .doc
            .toc
            .last()
            .map_or(0., |s| self.doc.offsets[s.block]);
        if let Some(offset) = self.restore.take() {
            // egui normally clamps after painting. A stale saved position must
            // not result in a blank first frame if the document got shorter.
            let extent = (height + 48. - ui.available_height()).max(last);
            area = area.vertical_scroll_offset(offset.clamp(0., extent))
        }
        let mut target = None;
        let mut edit_line = None;
        let mut visible = 0;
        let previous = self.current;
        let mut intersections = 0;
        let mut editor_shown = false;
        let mut measured = vec![];
        let mut first = 0;
        let query = if self.find {
            self.query.to_lowercase()
        } else {
            String::new()
        };
        let out = area.show_viewport(ui, |ui, vp| {
            ui.set_min_height((height + 48.).max(last + vp.height()));
            if self.doc.blocks.is_empty() {
                if self.mode == Mode::Edit {
                    if self.edit.is_none() {
                        self.begin(0, 1)
                    }
                    if let Some(e) = &mut self.edit {
                        ui.add(
                            TextEdit::multiline(&mut e.value)
                                .id(e.id)
                                .desired_width(width),
                        );
                    }
                } else {
                    ui.weak("空白文档");
                }
                return;
            }
            self.current = self.doc.at(vp.top() + 3.);
            // Measuring an offscreen image must never move the reading anchor.
            first = self.doc.at(vp.top());
            let mut y = self.doc.offsets[first];
            let origin = ui.max_rect().min;
            for index in first..self.doc.blocks.len() {
                if y > vp.bottom() + 140. {
                    break;
                }
                let b = &self.doc.blocks[index];
                let indent = b.indent.min(8) as f32 * 15.;
                let rect = Rect::from_min_size(
                    origin + vec2(x + indent, y),
                    vec2((width - indent).max(64.), 10.),
                );
                let mut child = ui.new_child(
                    UiBuilder::new()
                        .id_salt(index)
                        .max_rect(rect)
                        .layout(Layout::top_down(Align::Min)),
                );
                if let Some(e) = self.edit.as_mut().filter(|e| e.line == b.line) {
                    // Inline images split a single source line into several blocks.
                    // Only one widget may consume keyboard input for this session.
                    if editor_shown {
                        measured.push(1.);
                        y += 1.;
                        continue;
                    }
                    editor_shown = true;
                    let r = child.add(
                        TextEdit::multiline(&mut e.value)
                            .id(e.id)
                            .desired_width(rect.width())
                            .desired_rows(3),
                    );
                    if e.focus {
                        r.request_focus();
                        e.focus = false
                    }
                } else {
                    let active_hit = if self.hits.get(self.hit) == Some(&index) {
                        self.hit - self.hits.partition_point(|i| *i < index)
                    } else {
                        usize::MAX
                    };
                    let matches: Vec<_> = self
                        .matcher
                        .as_ref()
                        .into_iter()
                        .flat_map(|re| re.find_iter(&b.text).map(|m| m.range()))
                        .collect();
                    let reveal = self.scroll_hit && active_hit != usize::MAX;
                    if reveal {
                        self.scroll_hit = false;
                    }
                    let hit = if let Some(kind) = b.admonition {
                        use crate::document::Admonition::*;
                        let p = colors(&child);
                        let c = match kind {
                            Tip => p.green,
                            Warning => p.gold,
                            Danger => p.red,
                            Info => p.accent,
                            Details => p.muted,
                        };
                        let frame = Frame::new()
                            .inner_margin(9)
                            .fill(c.gamma_multiply(if b.admonition_title { 0.18 } else { 0.08 }))
                            .corner_radius(5)
                            .show(&mut child, |ui| {
                                ui.set_width((rect.width() - 18.).max(40.));
                                if b.admonition_title {
                                    ui.visuals_mut().override_text_color = Some(c);
                                }
                                paint(
                                    ui,
                                    b,
                                    &self.file,
                                    media,
                                    font,
                                    (&query, &matches, active_hit, reveal),
                                )
                            });
                        let r = frame.response.rect;
                        child
                            .painter()
                            .line_segment([r.left_top(), r.left_bottom()], Stroke::new(3.0_f32, c));
                        frame.inner
                    } else {
                        paint(
                            &mut child,
                            b,
                            &self.file,
                            media,
                            font,
                            (&query, &matches, active_hit, reveal),
                        )
                    };
                    if let Some(u) = hit {
                        target = Some(u);
                    }
                    if self.mode == Mode::Edit
                        && !self.readonly
                        && ui
                            .interact(
                                child.min_rect(),
                                ui.id().with(("edit", index)),
                                Sense::click(),
                            )
                            .clicked()
                    {
                        edit_line = Some(b.line)
                    }
                }
                let h = child.min_rect().height().max(4.)
                    + match b.kind {
                        Kind::Row(..) => 1.,
                        Kind::Title(_) => 19.,
                        _ => 11.,
                    };
                if y < vp.bottom() && y + h > vp.top() {
                    intersections += 1
                }
                y += h;
                visible += 1;
                measured.push(h);
            }
        });
        self.viewport = out.inner_rect;
        self.scroll_extent = (out.content_size.y - out.inner_rect.height()).max(0.);
        let bar = ui.spacing().scroll;
        self.scroll_bar_x = out.inner_rect.right()
            + if bar.floating {
                -bar.bar_outer_margin - 1.0
            } else {
                bar.bar_inner_margin + bar.bar_width / 2.0
            };
        self.in_view = intersections;
        if previous != self.current {
            ui.ctx().request_repaint()
        }
        self.rendered = visible;
        if !measured.is_empty() {
            self.doc.adjust(first, &measured)
        }
        self.offsets[self.mode as usize] = out.state.offset.y;
        if let Some(line) = edit_line {
            let line = self.flush_to(line);
            let end = self
                .doc
                .blocks
                .iter()
                .find(|b| b.line > line)
                .map_or(self.doc.lines.len(), |b| b.line);
            self.begin(line, end)
        }
        if let Some(url) = target {
            if url.starts_with("https://")
                || url.starts_with("http://")
                || url.starts_with("mailto:")
            {
                ui.ctx().open_url(OpenUrl::new_tab(url));
            } else {
                let (path, fragment) = url
                    .split_once('#')
                    .map_or((url.as_str(), None), |(p, a)| (p, Some(a)));
                let decode = |s: &str| {
                    percent_encoding::percent_decode_str(s)
                        .decode_utf8_lossy()
                        .into_owned()
                };
                let anchor = fragment.map(decode);
                if path.is_empty() {
                    if let Some(a) = anchor {
                        self.jump_anchor(&a);
                    }
                } else if !path.contains(':') {
                    return Some((self.file.parent().child(&decode(path)), anchor));
                }
            }
        }
        None
    }
    fn source_view(&mut self, ui: &mut Ui) {
        if self.edit.is_none() {
            self.begin(self.source_line, self.source_line + CHUNK)
        }
        let start = self.edit.as_ref().unwrap().line;
        let len = self.doc.lines.len();
        let p = colors(ui);
        if !self.continuous && (start > 0 || len > CHUNK) {
            let r = Rect::from_min_size(ui.next_widget_position(), vec2(ui.available_width(), 42.));
            ui.painter().rect_filled(r, 0., p.side);
            bar(ui, 42., 12., |ui| {
                if ui.add_enabled(start > 0, Button::new("上一段")).clicked() {
                    self.source_at(start.saturating_sub(CHUNK))
                }
                ui.add_space(4.);
                let label = format!("{} – {} / {} 行", start + 1, (start + CHUNK).min(len), len);
                let (r, response) = ui.allocate_exact_size(
                    vec2((ui.available_width() - 94.).clamp(60., 176.), 24.),
                    Sense::hover(),
                );
                fit(ui, r, &label, FontId::proportional(13.), p.muted);
                response.on_hover_text(label);
                if ui
                    .add_enabled(start + CHUNK < len, Button::new("下一段"))
                    .clicked()
                {
                    self.source_at(start + CHUNK)
                }
            });
            rule(ui, r);
        }
        let e = self.edit.as_mut().unwrap();
        let rich = self.mode == Mode::Edit;
        let diff = self.readonly && self.id.starts_with("diff:");
        let first_hit = self
            .hits
            .partition_point(|v| *v < if self.mode == Mode::Source { e.line } else { 0 });
        let active_hit = self.hit.saturating_sub(first_hit);
        let find = self.matcher.as_ref().map(|re| (re, active_hit));
        let target = self.scroll_line.take().map(|line| {
            let base = self
                .doc
                .lines
                .get(line)
                .copied()
                .unwrap_or(self.source.len())
                .saturating_sub(e.range.start);
            let mut byte = base;
            if self.scroll_hit {
                self.scroll_hit = false;
                if let Some((re, index)) = find {
                    let styles = rich.then(|| editor::marks(&e.value));
                    if let Some(m) = re
                        .find_iter(&e.value)
                        .filter(|m| {
                            styles.as_ref().is_none_or(|st| {
                                st[m.range()].iter().all(|f| f & editor::MARK == 0)
                            })
                        })
                        .nth(index)
                    {
                        byte = m.start();
                    }
                }
            }
            let pos = eframe::egui::text::CCursor::new(
                e.value.get(..byte).unwrap_or_default().chars().count(),
            );
            let mut state = TextEdit::load_state(ui.ctx(), e.id).unwrap_or_default();
            state
                .cursor
                .set_char_range(Some(eframe::egui::text::CCursorRange::one(pos)));
            state.store(ui.ctx(), e.id);
            pos
        });
        let cache = &mut self.layout_cache;
        let mut layouter = |ui: &Ui, text: &str, width: f32| {
            use std::hash::{Hash, Hasher};
            let mut h = std::hash::DefaultHasher::new();
            (
                text,
                width.to_bits(),
                rich,
                diff,
                p,
                ui.ctx().pixels_per_point().to_bits(),
                find.map(|(re, index)| (re.as_str(), index)),
            )
                .hash(&mut h);
            let key = h.finish();
            if let Some((prev, g)) = cache {
                if *prev == key {
                    return g.clone();
                }
            }
            let g = if diff {
                crate::panels::diff_layout(ui, text, width)
            } else {
                editor::layout(ui, text, width, rich, 16., find)
            };
            *cache = Some((key, g.clone()));
            g
        };
        let mut area = ScrollArea::both().auto_shrink([false, false]).id_salt((
            &self.id,
            e.line,
            self.mode as u8,
            self.continuous,
        ));
        if let Some(y) = self.restore.take() {
            area = area.vertical_scroll_offset(y)
        }
        let out = area.show(ui, |ui| {
            let w = ui.available_width();
            let gutter = if rich {
                0
            } else {
                ((len.max(100).ilog10() + 1) * 8 + 23).min(108) as i8
            };
            let origin = ui.next_widget_position();
            let clip = ui.clip_rect();
            let numbers = Rect::from_min_size(
                pos2(origin.x, clip.top()),
                vec2(gutter as f32, clip.height()),
            );
            ui.painter().rect_filled(numbers, 0., p.side);
            ui.painter().vline(
                numbers.right(),
                numbers.y_range(),
                Stroke::new(1.0_f32, p.border),
            );
            let output = TextEdit::multiline(&mut e.value)
                .id(e.id)
                .code_editor()
                .layouter(&mut layouter)
                .frame(false)
                .margin(Margin {
                    left: gutter + 16,
                    right: 12,
                    top: 10,
                    bottom: 10,
                })
                .text_color(p.text)
                .font(FontId::monospace(15.))
                .desired_width(f32::INFINITY)
                .min_size(vec2(
                    (w - gutter as f32 - 28.).max(80.),
                    (ui.available_height() - 20.).max(40.),
                ))
                .interactive(!self.readonly)
                .show(ui);
            if !self.readonly {
                output.response.context_menu(|ui| {
                    for (label, cmd) in [
                        ("剪切", ViewportCommand::RequestCut),
                        ("复制", ViewportCommand::RequestCopy),
                        ("粘贴", ViewportCommand::RequestPaste),
                    ] {
                        if ui.button(label).clicked() {
                            ui.close_menu();
                            output.response.request_focus();
                            ui.ctx().send_viewport_cmd(cmd);
                        }
                    }
                    if ui.button("全选").clicked() {
                        use eframe::egui::text::{CCursor, CCursorRange};
                        let mut st = output.state.clone();
                        st.cursor.set_char_range(Some(CCursorRange::two(
                            CCursor::new(0),
                            CCursor::new(e.value.chars().count()),
                        )));
                        st.store(ui.ctx(), e.id);
                        ui.close_menu();
                        output.response.request_focus();
                    }
                });
            }
            if e.focus && !self.find {
                output.response.request_focus();
                e.focus = false;
            }
            let mut line = e.line + 1;
            let mut first = true;
            // A page ending on a newline shares its trailing empty row with
            // the next page. Number that line only where it is editable.
            let shared_end = !self.continuous && e.line + CHUNK < len && e.value.ends_with('\n');
            for (index, row) in output.galley.rows.iter().enumerate() {
                if shared_end && index + 1 == output.galley.rows.len() {
                    break;
                }
                let y = output.galley_pos.y + row.rect.center().y;
                if y > ui.clip_rect().bottom() + 12. {
                    break;
                }
                if !rich && first && y >= ui.clip_rect().top() - 12. {
                    ui.painter().text(
                        pos2(numbers.right() - 10., y),
                        Align2::RIGHT_CENTER,
                        line.to_string(),
                        FontId::monospace(13.),
                        p.muted,
                    );
                }
                first = row.ends_with_newline;
                line += usize::from(first);
            }
            output.galley
        });
        let visible_line = out
            .inner
            .rows
            .iter()
            .take_while(|r| r.rect.bottom() + 10. <= out.state.offset.y + 1.)
            .filter(|r| r.ends_with_newline)
            .count();
        let previous = self.current;
        self.visible_source_line = e.line + visible_line;
        self.current = self.doc.at_line(self.visible_source_line);
        let y = out.state.offset.y - 10.;
        self.in_view = out
            .inner
            .rows
            .iter()
            .filter(|r| r.rect.bottom() > y && r.rect.top() < y + out.inner_rect.height())
            .count();
        self.rendered = out.inner.rows.len();
        if previous != self.current {
            ui.ctx().request_repaint();
        }
        self.offsets[self.mode as usize] = out.state.offset.y;
        if self.continuous {
            self.source_line = self.visible_source_line;
        }
        self.scroll_extent = (out.content_size.y - out.inner_rect.height()).max(0.);
        if let Some(pos) = target {
            let y = out
                .inner
                .pos_from_ccursor(pos)
                .top()
                .clamp(0., self.scroll_extent);
            if (y - out.state.offset.y).abs() > 1. {
                self.restore = Some(y);
                ui.ctx().request_repaint();
            }
        }
    }
}

fn clicked_link(b: &Block, galley: &Galley, pos: Vec2) -> Option<String> {
    let mut index = 0;
    for row in &galley.rows {
        for glyph in &row.glyphs {
            if glyph.logical_rect().contains(pos.to_pos2()) {
                return b
                    .runs
                    .iter()
                    .find(|r| r.range.contains(&index))?
                    .link
                    .clone();
            }
            index += glyph.chr.len_utf8();
        }
        index += usize::from(row.ends_with_newline);
    }
    None
}
fn paint(
    ui: &mut Ui,
    b: &Block,
    file: &File,
    media: &mut Media,
    font: f32,
    search: (&str, &[Range<usize>], usize, bool),
) -> Option<String> {
    let (query, matches, active, reveal) = search;
    let width = ui.available_width();
    let dark = ui.visuals().dark_mode;
    let palette = active_palette(ui.ctx(), dark);
    let classic = palette.id == "classic";
    let fg = ui.visuals().text_color();
    let accent = ui.visuals().hyperlink_color;
    let muted = ui.visuals().faint_bg_color;
    let hit = !query.is_empty() && b.text.to_lowercase().contains(query);
    let highlight = if !classic {
        palette.colors.selected
    } else if dark {
        Color32::from_rgb(105, 75, 8)
    } else {
        Color32::from_rgb(255, 231, 141)
    };
    if let Some(url) = b.image() {
        if url.starts_with("data:image/") {
            media.paint(ui, &File::local(url), None, width);
        } else if url.contains("://") || url.starts_with("data:") {
            ui.weak("外部图片");
        } else {
            let decoded = percent_encoding::percent_decode_str(url).decode_utf8_lossy();
            media.paint(ui, &file.parent().child(&decoded), None, width);
        }
        return None;
    }
    match &b.kind {
        Kind::Rule => {
            ui.separator();
        }
        Kind::Code(s) if s == "mermaid" => media.paint(ui, file, Some(&b.text), width),
        Kind::Code(lang) => {
            let bg = if !classic {
                ui.visuals().code_bg_color
            } else if dark {
                Color32::from_rgb(43, 48, 59)
            } else {
                Color32::from_rgb(239, 241, 245)
            };
            let code = Frame::new()
                .fill(if hit && classic { highlight } else { bg })
                .inner_margin(10)
                .corner_radius(5)
                .show(ui, |ui| {
                    ui.set_width((width - 20.).max(30.));
                    if let Some(job) = media.syntax.get(ui.ctx(), &b.text, lang, dark) {
                        ui.add(Label::new(job).wrap());
                    } else {
                        ui.add(Label::new(RichText::new(&b.text).monospace()).wrap());
                    }
                });
            if hit && !classic {
                ui.painter().rect_stroke(
                    code.response.rect,
                    5.,
                    Stroke::new(1.5_f32, accent),
                    StrokeKind::Inside,
                );
            }
        }
        Kind::Row(cells, head) => {
            let cols = cells.len().max(1);
            let w = (width / cols as f32).max(1.);
            let font = FontId::proportional((font - 1.).max(12.));
            let text: Vec<_> = cells
                .iter()
                .map(|c| {
                    ui.painter().layout(
                        c.clone(),
                        font.clone(),
                        if *head { accent } else { fg },
                        (w - 13.).max(12.),
                    )
                })
                .collect();
            let h = text.iter().map(|g| g.size().y).fold(18., f32::max) + 13.;
            let (rect, _) = ui.allocate_exact_size(vec2(width, h), Sense::hover());
            ui.painter().rect_filled(
                rect,
                0.,
                if hit {
                    highlight
                } else if *head {
                    ui.visuals().selection.bg_fill.gamma_multiply(0.28)
                } else {
                    muted
                },
            );
            for (i, g) in text.into_iter().enumerate() {
                let min = rect.min + vec2(i as f32 * w, 0.);
                ui.painter().line_segment(
                    [min, min + vec2(0., h)],
                    ui.visuals().widgets.noninteractive.bg_stroke,
                );
                ui.painter().galley(min + vec2(6., 6.), g, fg);
            }
        }
        _ => {
            let heading = if let Kind::Title(n) = b.kind {
                Some(n)
            } else {
                None
            };
            let mut job = LayoutJob::default();
            let size = match heading {
                Some(1) => font + 8.,
                Some(2) => font + 6.,
                Some(3) => font + 4.,
                Some(4) => font + 2.,
                _ => font,
            };
            if heading.is_some() {
                ui.add_space(5.)
            }
            let mut has_links = false;
            for run in &b.runs {
                let code = run.style & 4 != 0;
                let color = if run.link.is_some() {
                    has_links = true;
                    accent
                } else if heading.is_some() || run.style & 1 != 0 {
                    palette.colors.ink
                } else if code {
                    if !classic {
                        palette.colors.red
                    } else if dark {
                        Color32::LIGHT_RED
                    } else {
                        Color32::from_rgb(177, 52, 79)
                    }
                } else if b.quote {
                    if classic {
                        ui.visuals().weak_text_color()
                    } else {
                        palette.colors.muted
                    }
                } else {
                    fg
                };
                let format = TextFormat {
                    font_id: if code {
                        FontId::monospace(size - 1.)
                    } else {
                        if heading.is_some() || run.style & 1 != 0 {
                            strong(ui, size)
                        } else {
                            FontId::proportional(size)
                        }
                    },
                    color,
                    line_height: Some(size * if heading.is_some() { 1.4 } else { 1.65 }),
                    italics: run.style & 2 != 0,
                    strikethrough: if run.style & 8 != 0 {
                        Stroke::new(1.0f32, color)
                    } else {
                        Stroke::NONE
                    },
                    background: if code {
                        ui.visuals().code_bg_color
                    } else {
                        Color32::TRANSPARENT
                    },
                    ..Default::default()
                };
                job.append(&b.text[run.range.clone()], 0., format);
            }
            if job.text.is_empty() {
                job.append(
                    &b.text,
                    0.,
                    TextFormat::simple(FontId::proportional(size), fg),
                )
            }
            editor::highlight(&mut job, matches, active, dark, palette);
            let label = Label::new(job).wrap();
            let mut link = None;
            let r = if has_links || reveal {
                let (origin, galley, response) = label.sense(Sense::click()).layout_in_ui(ui);
                ui.painter().galley(origin, galley.clone(), fg);
                if reveal {
                    if let Some(hit) = matches.get(active) {
                        let ch =
                            eframe::egui::text::CCursor::new(b.text[..hit.start].chars().count());
                        let target = galley.pos_from_ccursor(ch).translate(origin.to_vec2());
                        if !ui.clip_rect().contains_rect(target) {
                            ui.scroll_to_rect(target, Some(Align::Center));
                        }
                    }
                }
                if let Some(pos) = response
                    .interact_pointer_pos()
                    .or_else(|| response.hover_pos())
                {
                    link = clicked_link(b, &galley, pos - origin);
                }
                if link.is_some() {
                    response.on_hover_cursor(CursorIcon::PointingHand)
                } else {
                    response
                }
            } else {
                ui.add(label)
            };
            if b.quote {
                ui.painter().line_segment(
                    [
                        r.rect.left_top() - vec2(6., 0.),
                        r.rect.left_bottom() - vec2(6., 0.),
                    ],
                    Stroke::new(3.0f32, accent),
                );
            }
            if heading.is_some_and(|l| l == 1) {
                ui.separator();
            }
            if r.clicked() {
                return link;
            }
        }
    }
    None
}

#[cfg(test)]
#[path = "../tests/unit/view_continuous.rs"]
mod continuous_tests;
#[cfg(test)]
#[path = "../tests/unit/view_editor_navigation.rs"]
mod editor_navigation;
#[cfg(test)]
#[path = "../tests/unit/view_preload.rs"]
mod preload_tests;
#[cfg(test)]
#[path = "../tests/unit/view.rs"]
mod tests;
