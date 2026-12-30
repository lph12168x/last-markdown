//! Opt-in window benchmark. Uses the same layout, renderer and SSH path as the UI.
use crate::view::Tab;
use eframe::egui::{Context, Event, ViewportCommand};
use serde_json::json;
use std::{fs, time::Instant};

// Called before window creation, on isolated benchmark settings only.
pub(crate) fn configure(report: &str, cfg: &mut crate::settings::Settings) {
    cfg.manual_theme = !report.contains("follow-system");
    cfg.dark = report.contains("dark");
    if report.contains("wheel-1x") {
        cfg.wheel_speed = 1.;
    }
    if let Some((_, name)) = report.rsplit_once("palette-") {
        let id = name.split(['-', '.']).next().unwrap_or_default();
        if cfg.dark {
            id.clone_into(&mut cfg.dark_palette);
        } else {
            id.clone_into(&mut cfg.light_palette);
        }
    }
}

pub struct Probe {
    report: String,
    dialog: serde_json::Value,
    screenshots: Vec<std::thread::JoinHandle<image::ImageResult<()>>>,
    start: Instant,
    prev: Option<Instant>,
    open: f64,
    samples: Vec<f64>,
    layout: Vec<f64>,
    atlases: Vec<(usize, [usize; 2])>,
    max_blocks: usize,
    empty: usize,
    drag_peak: f32,
    drag_samples: usize,
    drag_returned: bool,
    front_rows: Vec<(usize, f32, Option<usize>)>,
    first_visible: Option<f64>,
    transitions: Vec<serde_json::Value>,
    frame: usize,
}
impl Probe {
    pub fn new(report: String) -> Self {
        let _ = fs::write(&report, "opening");
        Self {
            report,
            dialog: serde_json::Value::Null,
            screenshots: vec![],
            start: Instant::now(),
            prev: None,
            open: 0.,
            samples: vec![],
            layout: vec![],
            atlases: vec![],
            max_blocks: 0,
            empty: 0,
            drag_peak: 0.,
            drag_samples: 0,
            drag_returned: false,
            front_rows: Vec::new(),
            first_visible: None,
            transitions: vec![],
            frame: 0,
        }
    }
    // Encode off-thread, then wait at the end of the measured run. Fast Xvfb
    // sessions can otherwise exit with the last PNG only partly written.
    fn finish_screenshots(&mut self) {
        for task in self.screenshots.drain(..) {
            match task.join() {
                Ok(Ok(())) => (),
                Ok(Err(error)) => eprintln!("screenshot: {error}"),
                Err(_) => eprintln!("screenshot worker failed"),
            }
        }
    }
    pub fn picker_sample(&self) -> bool {
        self.frame == 3 && self.report.contains("snap-picker")
    }
    pub fn settings_sample(&self) -> bool {
        self.frame == 3 && self.report.contains("snap-settings")
    }
    fn quick(&self) -> bool {
        self.report.contains("wheel")
            || self.report.contains("snap-palette-")
            || self.report.contains("snap-picker")
            || self.report.contains("snap-settings")
            || self.report.contains("snap-rich")
            || self.report.contains("snap-login")
    }
    pub fn login_sample(&self) -> bool {
        if self.report.contains("snap-login") {
            return self.frame == 3;
        }
        self.report.contains("snap") && !self.report.contains("snap-source") && self.frame == 474
    }
    /// Feed pointer events to the actual scroll bar via eframe. No OS pointer moves.
    pub fn inject(&self, raw: &mut eframe::egui::RawInput, tab: Option<&Tab>) {
        use eframe::egui::{pos2, Modifiers, PointerButton};
        let Some(t) = tab else { return };
        if self.quick() {
            if self.report.contains("wheel") && t.viewport.is_positive() && self.frame == 6 {
                use eframe::egui::{vec2, MouseWheelUnit};
                raw.events.push(Event::PointerMoved(t.viewport.center()));
                raw.events.push(Event::MouseWheel {
                    unit: MouseWheelUnit::Line,
                    delta: vec2(0., -1.),
                    modifiers: Modifiers::NONE,
                });
            }
            return;
        }
        if !(2..=151).contains(&self.frame) || !t.viewport.is_positive() {
            return;
        }
        let ratio = if self.frame <= 77 {
            (self.frame.saturating_sub(5) as f32) / 72.
        } else {
            (149usize.saturating_sub(self.frame) as f32) / 72.
        };
        let pos = pos2(
            t.scroll_bar_x,
            t.viewport.top() + 6. + ratio * (t.viewport.height() - 7.),
        );
        raw.events.push(Event::PointerMoved(pos));
        if matches!(self.frame, 4 | 150) {
            raw.events.push(Event::PointerButton {
                pos,
                button: PointerButton::Primary,
                pressed: self.frame == 4,
                modifiers: Modifiers::default(),
            });
        }
        if self.frame == 151 {
            raw.events.push(Event::PointerGone)
        }
    }
    pub fn before(&mut self, ctx: &Context, t: Option<&mut Tab>, busy: usize, error: &str) {
        ctx.request_repaint();
        let Some(t) = t else {
            if self.report.contains("snap-home") && busy == 0 {
                self.frame += 1;
                if self.frame == 5 {
                    ctx.send_viewport_cmd(ViewportCommand::Screenshot(Default::default()))
                }
                let pic = ctx.input(|i| {
                    i.events.iter().find_map(|e| {
                        if let Event::Screenshot { image, .. } = e {
                            Some(image.clone())
                        } else {
                            None
                        }
                    })
                });
                if let Some(image) = pic {
                    let bytes: Vec<_> = image.pixels.iter().flat_map(|c| c.to_array()).collect();
                    let _ = image::save_buffer(
                        format!("{}.png", self.report),
                        &bytes,
                        image.size[0] as u32,
                        image.size[1] as u32,
                        image::ColorType::Rgba8,
                    );
                    let _ = fs::write(&self.report, "{}");
                    ctx.send_viewport_cmd(ViewportCommand::Close)
                } else if self.frame > 120 {
                    ctx.send_viewport_cmd(ViewportCommand::Close)
                }
                return;
            }
            if busy == 0 || self.start.elapsed().as_secs() > 60 {
                let _ = fs::write(&self.report, format!("no file: {error}"));
                ctx.send_viewport_cmd(ViewportCommand::Close)
            }
            return;
        };
        ctx.input(|i| {
            for e in &i.events {
                if let Event::Screenshot { image, .. } = e {
                    let image = image.clone();
                    let path = if self.quick() {
                        format!("{}-dialog.png", self.report)
                    } else {
                        format!("{}-{}.png", self.report, self.frame)
                    };
                    self.screenshots.push(std::thread::spawn(move || {
                        let bytes: Vec<_> =
                            image.pixels.iter().flat_map(|c| c.to_array()).collect();
                        image::save_buffer(
                            path,
                            &bytes,
                            image.size[0] as u32,
                            image.size[1] as u32,
                            image::ColorType::Rgba8,
                        )
                    }));
                }
            }
        });
        let now = Instant::now();
        if let Some(prev) = self.prev {
            self.samples.push((now - prev).as_secs_f64() * 1000.)
        } else {
            self.open = self.start.elapsed().as_secs_f64() * 1000.
        }
        self.prev = Some(now);
        if self.quick() {
            if self.report.contains("snap-rich") && self.frame == 3 {
                t.switch(crate::view::Mode::Edit);
            }
            if self.report.contains("snap") && self.frame == 80 {
                ctx.send_viewport_cmd(ViewportCommand::Screenshot(Default::default()));
            }
            return;
        }
        let i = self.frame % 155;
        match self.frame / 155 {
            0 => {}
            1 => t.restore = Some(i as f32 * 78.),
            2 => {
                if i.is_multiple_of(10) {
                    let n = (i * 17) % 107;
                    let block = if t.doc.toc.is_empty() {
                        n * t.doc.blocks.len() / 107
                    } else {
                        t.doc.toc[n * t.doc.toc.len() / 107].block
                    };
                    t.jump(block)
                }
            }
            _ => {
                if self.frame == 465 {
                    if let Some(last) = t.doc.toc.last() {
                        t.jump(last.block)
                    }
                }
            }
        }
        if self.report.contains("snap-source") {
            if self.frame == 470 {
                t.switch(crate::view::Mode::Source);
            }
            if self.frame == 472 {
                t.restore = Some(890.);
            }
            if matches!(self.frame, 470 | 472 | 474) {
                ctx.send_viewport_cmd(ViewportCommand::Screenshot(Default::default()));
            }
            if self.frame == 474 {
                t.switch(crate::view::Mode::Preview);
            }
            if self.frame == 477 {
                if let Some(last) = t.doc.toc.last() {
                    t.jump(last.block)
                }
            }
        }
        if self.report.contains("snap") && matches!(self.frame, 0 | 199 | 468 | 478) {
            ctx.send_viewport_cmd(ViewportCommand::Screenshot(Default::default()))
        }
    }
    pub fn after(
        &mut self,
        ctx: &Context,
        t: &Tab,
        syntax_hits: usize,
        panels: &crate::panels::Panels,
    ) {
        self.layout
            .push(self.prev.unwrap().elapsed().as_secs_f64() * 1000.);
        let size = ctx.fonts(|f| f.font_image_size());
        if self.atlases.last().is_none_or(|x| x.1 != size) {
            self.atlases.push((self.frame, size))
        }
        self.max_blocks = self.max_blocks.max(t.rendered);
        self.empty += usize::from(t.in_view == 0);
        if t.in_view > 0 && self.first_visible.is_none() {
            self.first_visible = Some(self.start.elapsed().as_secs_f64() * 1000.)
        }
        if self.frame < 155 {
            let extent = t.scroll_extent.max(1.);
            let ratio = (t.offsets[0] / extent).clamp(0., 1.);
            self.drag_peak = self.drag_peak.max(ratio);
            self.drag_samples += usize::from(ratio > 0.05);
            if self.frame > 148 && ratio < 0.03 && self.drag_peak > 0.90 {
                self.drag_returned = true
            }
        }
        // Sample steady reading after the scrollbar drag has returned to the top.
        if (158..310).contains(&self.frame)
            && t.doc
                .toc
                .first()
                .is_some_and(|first| t.current < first.block)
        {
            self.front_rows
                .push((t.current, t.outline_y, t.highlighted));
        }
        if self.report.contains("snap-source") && (469..=476).contains(&self.frame) {
            let source = t.mode == crate::view::Mode::Source;
            let line = if source {
                t.visible_source_line
            } else {
                t.doc.blocks.get(t.current).map_or(0, |b| b.line)
            };
            self.transitions.push(json!({"frame":self.frame, "source":source, "line":line+1,
"block":t.current, "from_line":t.doc.at_line(line), "section":t.doc.active_section(t.current).map(|i|t.doc.toc[i].block),
"highlight":t.highlighted, "visible":t.in_view,"ui_ms":self.layout.last()}));
        }
        // Do not sample a still-loading directory on a high-refresh display.
        if self.frame == 79
            && self.report.contains("snap-picker")
            && panels.ready_remote_folder().is_none()
            && self.start.elapsed().as_secs() < 20
        {
            return;
        }
        if self.frame == 80 && self.quick() {
            self.dialog =
                json!({"settings":panels.settings,"remote_folder":panels.ready_remote_folder()});
        }
        self.frame += 1;
        if self.quick() && self.frame == 110 {
            self.finish_screenshots();
            let result = json!({
                "rich":t.mode==crate::view::Mode::Edit && t.continuous,
                "dialog":self.dialog,"open_ms":self.open,"scroll_y":t.offsets[0],
                "empty":self.empty,"sections":t.doc.toc.len(),
                "preview_tab": t.preview_tab,
                "follows_system": ctx.options(|o| o.theme_preference == eframe::egui::ThemePreference::System),
                "system_dark":ctx.system_theme().map(|t|t==eframe::egui::Theme::Dark),
                "dark":ctx.style().visuals.dark_mode,
            });
            let _ = fs::write(&self.report, result.to_string());
            ctx.send_viewport_cmd(ViewportCommand::Close);
        }
        if self.frame == 495 {
            self.finish_screenshots();
            let mut phases = vec![];
            for chunk in self.samples[..465].chunks(155) {
                let mut v = chunk.to_vec();
                v.sort_by(f64::total_cmp);
                phases.push(json!({"p95_ms":v[147],"worst_ms":v[154],"over_50":v.iter().filter(|&&x|x>50.).count(),"over_100":v.iter().filter(|&&x|x>100.).count(),"total_ms":v.iter().sum::<f64>()}));
            }
            let slow: Vec<_> = self
                .samples
                .iter()
                .enumerate()
                .filter(|(_, v)| **v > 32.)
                .map(|(i, v)| (i, v, self.layout[i]))
                .collect();
            let report = json!({"front_rows":self.front_rows,"transitions":self.transitions,"syntax_cache_hits":syntax_hits,"first_visible_layout_ms":self.first_visible,"drag_peak":self.drag_peak,"drag_samples":self.drag_samples,"drag_returned":self.drag_returned,"highlighted":t.highlighted,"atlas":self.atlases,"slow":slow,"peak_ui_ms":self.layout.iter().copied().fold(0.,f64::max),"open_ms":self.open,"lines":t.doc.lines.len(),"sections":t.doc.toc.len(),"blocks":t.doc.blocks.len(),"max_visible":self.max_blocks,"empty":self.empty,"drag_read_jump":phases,"last_section":t.doc.toc.last().map(|s|s.block),"landed":t.current});
            let _ = fs::write(&self.report, report.to_string());
            let _ = fs::write(
                format!("{}.toc", self.report),
                t.doc
                    .toc
                    .iter()
                    .map(|s| t.doc.blocks[s.block].text.clone())
                    .collect::<Vec<_>>()
                    .join("\n"),
            );
            ctx.send_viewport_cmd(ViewportCommand::Close);
        }
    }
}
