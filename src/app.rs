use crate::{
    backend::{File, Res},
    design::*,
    media::Media,
    panels::Panels,
    probe::Probe,
    settings::Settings,
    view::{Mode, Tab},
};
use eframe::egui::*;
use std::{
    collections::{HashMap, HashSet},
    sync::{
        mpsc::{self, Receiver, Sender},
        Arc,
    },
    time::{Duration, Instant},
};

type Done = Box<dyn FnOnce(&mut App) + Send>;

/// For colliding basenames, include just enough parent components to distinguish
/// e.g. /A/docs/README.md from /B/docs/README.md on the same host.
fn tab_origin(tab: &Tab, tabs: &[Tab]) -> String {
    let owner = tab.file.server.as_ref().map(|s| s.id());
    let path = tab.file.parent().path.replace('\\', "/");
    let components: Vec<_> = path.trim_end_matches('/').rsplit('/').collect();
    let mut count = 1;
    for other in tabs.iter().filter(|other| {
        other.id != tab.id
            && other.file.name() == tab.file.name()
            && other.file.server.as_ref().map(|s| s.id()) == owner
    }) {
        let peer = other.file.parent().path.replace('\\', "/");
        let common = components
            .iter()
            .copied()
            .zip(peer.trim_end_matches('/').rsplit('/'))
            .take_while(|(a, b)| a == b)
            .count();
        count = count.max(common + 1);
    }
    let tail = components[..count.min(components.len())]
        .iter()
        .copied()
        .rev()
        .collect::<Vec<_>>()
        .join("/");
    let tail = if tail.is_empty() { "/" } else { &tail };
    format!("{} · {tail}", owner.as_deref().unwrap_or("本机"))
}

// UI-owned request state. Multiple opens of the same path share the read,
// keeping the latest anchor and any explicit request to keep the tab.
pub(crate) struct PendingOpen {
    keep: bool,
    anchor: Option<String>,
}

pub struct App {
    pub ctx: Context,
    pub cfg: Settings,
    pub tabs: Vec<Tab>,
    pub active: usize,
    pub status: String,
    saved_at: Option<Instant>,
    pub panels: Panels,
    pub left: bool,
    pub right: bool,
    pub focus_mode: bool,
    pub busy: usize,
    pub(crate) loading: HashMap<String, PendingOpen>,
    pub(crate) unrestored: HashSet<String>,
    wanted_intent: u64,
    pub(crate) navigation_epoch: u64,
    tx: Sender<Done>,
    rx: Receiver<Done>,
    pub(crate) media: Media,
    closing: Option<String>,
    save_close: Option<String>,
    reload_prompt: Option<String>,
    checkpoint: Instant,
    focused: bool,
    about: bool,
    restore_failures: Vec<String>,
    quit: bool,
    had_document: bool,
    check: Instant,
    probe: Option<Probe>,
    wanted: String,
}
impl App {
    pub fn new(ctx: Context, mut cfg: Settings, files: Vec<File>, bench: Option<String>) -> Self {
        let (tx, rx) = mpsc::channel();
        if cfg.font < 12. {
            cfg.font = 16.
        }
        if cfg.wheel_speed < 1. {
            cfg.wheel_speed = 3.;
        }
        cfg.wheel_speed = cfg.wheel_speed.clamp(1., 6.);
        apply_theme(&ctx, &cfg);
        let mut a = Self {
            ctx,
            cfg,
            tabs: vec![],
            active: 0,
            status: String::new(),
            saved_at: None,
            panels: Panels::default(),
            left: true,
            right: true,
            focus_mode: false,
            busy: 0,
            loading: HashMap::new(),
            unrestored: HashSet::new(),
            wanted_intent: 0,
            navigation_epoch: 0,
            tx,
            rx,
            media: Media::default(),
            closing: None,
            save_close: None,
            reload_prompt: None,
            checkpoint: Instant::now(),
            focused: true,
            about: false,
            restore_failures: Vec::new(),
            quit: false,
            had_document: false,
            check: Instant::now(),
            probe: bench.map(Probe::new),
            wanted: String::new(),
        };
        a.init_workspace();
        if a.cfg.unresolved_ssh_roots > 0 {
            a.status = format!(
                "旧配置中有 {} 个 SSH 目录或会话无法唯一匹配，请手动重连",
                a.cfg.unresolved_ssh_roots
            );
        }
        a.open_files(files);
        a
    }
    pub fn job<T: Send + 'static>(
        &mut self,
        work: impl FnOnce() -> Res<T> + Send + 'static,
        done: impl FnOnce(&mut Self, T) + Send + 'static,
    ) {
        self.busy += 1;
        let (tx, ctx) = (self.tx.clone(), self.ctx.clone());
        std::thread::spawn(move || {
            let result = work();
            let _ = tx.send(Box::new(move |a| {
                a.busy -= 1;
                match result {
                    Ok(v) => done(a, v),
                    Err(e) => a.status = e,
                }
            }));
            ctx.request_repaint();
        });
    }
    pub(crate) fn handle_close_request(&mut self, ctx: &Context) {
        if !ctx.input(|i| i.viewport().close_requested()) || self.quit {
            return;
        }
        if self.panels.writing() || self.tabs.iter().any(|t| t.saving) {
            ctx.send_viewport_cmd(ViewportCommand::CancelClose);
            self.status = "正在写入文件或执行 Git 操作，请完成后再退出".into();
        } else if self.tabs.iter().any(Tab::dirty) {
            ctx.send_viewport_cmd(ViewportCommand::CancelClose);
            self.closing = Some(String::new());
        }
    }
    pub fn activate(&mut self, i: usize) {
        self.navigation_epoch += 1;
        self.saved_at = None;
        self.active = i;
        if let Some(t) = self.tabs.get_mut(i) {
            self.wanted = t.id.clone();
            t.restore = Some(t.offsets[t.mode as usize]);
            t.refresh_outline = true;
            let f = t.file.clone();
            if !t.readonly || t.image {
                self.follow_document(&f)
            }
        }
    }
    pub(crate) fn request_document(&mut self, id: &str) {
        self.navigation_epoch += 1;
        self.wanted = id.to_owned();
        self.wanted_intent = self.panels.ws.intent;
    }
    pub(crate) fn receive_diff(&mut self, t: Tab) {
        let focus = self.wanted == t.id && self.panels.ws.intent == self.wanted_intent;
        let index = if let Some(i) = self.tabs.iter().position(|x| x.id == t.id) {
            self.tabs[i] = t;
            i
        } else {
            self.tabs.push(t);
            self.tabs.len() - 1
        };
        if focus {
            self.activate(index)
        }
    }
    pub fn open(&mut self, file: File) {
        self.open_link(file, None)
    }
    fn open_files(&mut self, files: Vec<File>) {
        let keep = files.len() > 1;
        for file in files {
            self.open_document(file, None, keep);
        }
    }
    // File tree double-click, creation and session restore request a persistent tab.
    pub(crate) fn open_pinned(&mut self, file: File) {
        self.open_document(file, None, true)
    }
    fn open_link(&mut self, file: File, anchor: Option<String>) {
        self.open_document(file, anchor, false)
    }
    fn open_document(&mut self, file: File, anchor: Option<String>, keep: bool) {
        let file = file.normalized();
        if self.panels.locked(&file) {
            self.status = "文件操作进行中，请稍后再打开".into();
            return;
        }
        if file.server.is_none() && std::path::Path::new(&file.path).is_dir() {
            self.root(file);
            return;
        }
        let id = file.id();
        self.request_document(&id);
        if let Some(i) = self.tabs.iter().position(|t| t.id == id) {
            if keep {
                self.tabs[i].preview_tab = false;
            }
            self.activate(i);
            if let Some(a) = anchor {
                self.tabs[i].jump_anchor(&a);
            }
            return;
        }
        if let Some(pending) = self.loading.get_mut(&id) {
            pending.keep |= keep;
            pending.anchor = anchor;
            return;
        }
        self.loading
            .insert(id.clone(), PendingOpen { keep, anchor });
        self.status.clear();
        let owner = file.server.as_ref().map(|s| s.id()).unwrap_or_default();
        let version = self.auth_version(&owner);
        self.job(
            move || Ok(Tab::open(file)),
            move |a, r| {
                if a.auth_version(&owner) != version {
                    return;
                }
                let Some(request) = a.loading.remove(&id) else {
                    return;
                };
                let focus = a.wanted == id && a.panels.ws.intent == a.wanted_intent;
                // A late preview must not steal focus or evict a newer document.
                if !request.keep && !focus {
                    return;
                }
                match r {
                    Ok(mut tab) => {
                        let restored = a.unrestored.remove(&id);
                        a.had_document = true;
                        a.cfg.recent.retain(|f| f.id() != id);
                        a.cfg.recent.insert(0, tab.file.clone());
                        a.cfg.recent.truncate(40);
                        if let Some(&pos) = a.cfg.positions.get(&id) {
                            tab.offsets = pos;
                            tab.restore = Some(pos[0]);
                        }
                        tab.source_line = a
                            .cfg
                            .source_lines
                            .get(&id)
                            .copied()
                            .unwrap_or_default()
                            .min(tab.doc.lines.len().saturating_sub(1));
                        if let Some(anchor) = request.anchor {
                            tab.jump_anchor(&anchor);
                        }
                        tab.preview_tab = !request.keep && !restored;
                        let index = a.insert_document(tab, restored);
                        if a.wanted == id || a.tabs.len() == 1 {
                            let wanted = a.wanted.clone();
                            if a.panels.ws.intent == a.wanted_intent {
                                a.activate(index);
                            }
                            a.wanted = wanted;
                        }
                    }
                    Err(e) => {
                        if a.unrestored.contains(&id) {
                            if !a.restore_failures.contains(&id) {
                                a.restore_failures.push(id.clone());
                            }
                            a.status = format!(
                                "未能恢复 {} 项  {}　{e}",
                                a.restore_failures.len(),
                                a.restore_failures.join(" · ")
                            );
                        } else {
                            a.status = format!("打开失败  {id}   {e}");
                        }
                    }
                }
            },
        );
    }
    // Opening a session is parallel. Insert a late result before the next
    // already loaded member of that session, preserving the active tab.
    fn insert_document(&mut self, tab: Tab, restored: bool) -> usize {
        if tab.preview_tab {
            if let Some(i) = self.tabs.iter().position(|t| t.preview_tab) {
                let previous = &mut self.tabs[i];
                // The user may have typed, saved or pinned during a slow SSH read.
                previous.preview_tab = false;
                if !previous.dirty() && !previous.saving && !self.panels.locked(&previous.file) {
                    self.cfg
                        .source_lines
                        .insert(previous.id.clone(), previous.source_line);
                    self.cfg
                        .positions
                        .insert(previous.id.clone(), previous.offsets);
                    self.tabs[i] = tab;
                    return i;
                }
            }
        }
        let mut index = self.tabs.len();
        if restored {
            if let Some(rank) = self.cfg.session.iter().position(|f| f.id() == tab.id) {
                let following: HashSet<_> =
                    self.cfg.session[rank + 1..].iter().map(File::id).collect();
                index = self
                    .tabs
                    .iter()
                    .position(|t| following.contains(&t.id))
                    .unwrap_or(index);
            }
        }
        if index <= self.active && self.active < self.tabs.len() {
            self.active += 1;
        }
        self.tabs.insert(index, tab);
        index
    }
    pub fn restore(&mut self) {
        self.restore_failures.clear();
        for f in self.cfg.session.clone() {
            self.restore_location(&f);
            if !self.tabs.iter().any(|t| t.id == f.id()) {
                self.unrestored.insert(f.id());
            }
            self.open_pinned(f)
        }
        if !self.cfg.active.is_empty() {
            self.wanted = self.cfg.active.clone();
            if let Some(i) = self.tabs.iter().position(|t| t.id == self.wanted) {
                self.activate(i)
            }
        }
    }
    fn refresh(&mut self) {
        if let Some(t) = self
            .tabs
            .get(self.active)
            .filter(|t| t.dirty() && !t.saving)
        {
            self.reload_prompt = Some(t.id.clone());
            return;
        }
        self.refresh_index(self.active, true)
    }
    pub(crate) fn refresh_index(&mut self, index: usize, reset_media: bool) {
        self.reload_index(index, reset_media, false)
    }
    fn reload_index(&mut self, index: usize, reset_media: bool, discard: bool) {
        let Some(t) = self.tabs.get_mut(index) else {
            return;
        };
        if self.panels.locked(&t.file) {
            self.status = "正在切换分支，完成后将自动刷新".into();
            return;
        }
        if t.readonly && !t.image {
            return;
        }
        if (t.dirty() && !discard) || t.saving {
            self.status = "有未保存修改，请先保存或另存".into();
            return;
        }
        let expected = discard.then(|| {
            t.flush();
            t.source.clone()
        });
        let f = t.file.clone();
        t.refresh_epoch += 1;
        let epoch = t.refresh_epoch;
        let version = t.original.clone();
        let id = t.id.clone();
        if reset_media {
            self.media = Media::default()
        }
        self.job(
            move || Ok(Tab::open(f)),
            move |a, result| {
                if let Some(t) = a.tabs.iter_mut().find(|t| {
                    t.id == id && t.refresh_epoch == epoch && Arc::ptr_eq(&t.original, &version)
                }) {
                    if t.saving
                        || (if let Some(v) = &expected {
                            t.flush();
                            &t.source != v
                        } else {
                            t.dirty()
                        })
                    {
                        t.external = true;
                        return;
                    }
                    let mut fresh = match result {
                        Ok(t) => t,
                        Err(e) => {
                            t.external = true;
                            a.status = format!("刷新失败  {id}  {e}");
                            return;
                        }
                    };
                    fresh.refresh_epoch = epoch;
                    fresh.restore_from(t);
                    *t = fresh;
                    if reset_media {
                        a.status = "已刷新".into();
                    }
                }
            },
        );
    }
    pub fn refresh_branch(&mut self, root: &File) {
        self.media = Media::default();
        for i in 0..self.tabs.len() {
            let t = &mut self.tabs[i];
            if !root.contains_id(&t.file.id()) {
                continue;
            }
            if t.dirty() || t.saving {
                t.external = true;
                self.status = "分支已变化，保留未保存内容".into()
            } else {
                self.refresh_index(i, false)
            }
        }
    }
    fn save(&mut self, copy: bool) {
        self.save_index(self.active, copy)
    }
    fn save_index(&mut self, index: usize, copy: bool) {
        let Some(t) = self.tabs.get_mut(index) else {
            return;
        };
        if self.panels.locked(&t.file) && !copy {
            self.status = "正在切换分支，请稍后保存".into();
            return;
        }
        if t.saving || t.readonly {
            return;
        }
        if t.dirty() {
            t.preview_tab = false;
        }
        t.flush();
        let new: Arc<str> = Arc::from(t.source.as_str());
        if copy {
            let Some(path) = rfd::FileDialog::new()
                .set_file_name(t.file.name())
                .save_file()
            else {
                return;
            };
            t.saving = true;
            let id = t.id.clone();
            let destination = path.display().to_string();
            self.job(
                move || Ok(File::save_copy(&path, &new)),
                move |a, result| {
                    if let Some(t) = a.tabs.iter_mut().find(|t| t.id == id) {
                        t.saving = false
                    }
                    a.status = result.map_or_else(
                        |e| format!("副本保存失败  {destination}  {e}"),
                        |_| format!("副本已写入  {destination}"),
                    );
                },
            );
            return;
        }
        if !t.modified {
            return;
        }
        t.saving = true;
        let file = t.file.clone();
        let old = t.original.clone();
        let id = t.id.clone();
        self.job(
            move || Ok(file.save(&old, &new).map(|_| (new, file.stamp()))),
            move |a, r| {
                let active = a.tabs.get(a.active).is_some_and(|t| t.id == id);
                if let Some(t) = a.tabs.iter_mut().find(|t| t.id == id) {
                    t.saving = false;
                    match r {
                        Ok((src, stamp)) => {
                            t.original = src;
                            t.stamp = stamp;
                            t.modified = t.source != *t.original;
                            t.external = false;
                            if active && !t.dirty() {
                                a.saved_at = Some(Instant::now());
                                a.ctx.request_repaint_after(Duration::from_secs(3));
                            }
                        }
                        Err(e) => {
                            a.save_close = None;
                            a.status = format!("保存失败  {id}  {e}");
                        }
                    }
                }
            },
        );
    }
    fn save_then_close(&mut self, id: String) {
        self.closing = None;
        self.save_close = Some(id.clone());
        for index in 0..self.tabs.len() {
            let t = &self.tabs[index];
            if t.dirty() && (id.is_empty() || t.id == id) {
                self.save_index(index, false);
            }
        }
    }
    fn finish_close(&mut self) {
        let Some(id) = self.save_close.as_ref() else {
            return;
        };
        if self.panels.writing() || self.tabs.iter().any(|t| t.saving) {
            return;
        }
        let dirty = self
            .tabs
            .iter()
            .any(|t| t.dirty() && (id.is_empty() || t.id == *id));
        let id = self.save_close.take().unwrap();
        if dirty {
            self.status = "还有未保存的修改，已取消关闭".into();
            return;
        }
        if id.is_empty() {
            self.ctx.send_viewport_cmd(ViewportCommand::Close)
        } else if let Some(i) = self.tabs.iter().position(|t| t.id == id) {
            self.close(i, false)
        }
    }
    fn close(&mut self, i: usize, discard: bool) {
        let Some(t) = self.tabs.get(i) else { return };
        if t.saving {
            self.status = "正在保存，请稍候".into();
            return;
        }
        if t.dirty() && !discard {
            self.closing = Some(t.id.clone());
            return;
        }
        self.cfg.source_lines.insert(t.id.clone(), t.source_line);
        self.cfg.positions.insert(t.id.clone(), t.offsets);
        self.tabs.remove(i);
        if i != self.active {
            if i < self.active {
                self.active -= 1;
            }
            return;
        }
        if self.tabs.is_empty() {
            self.focus_mode = false;
        }
        self.activate(
            self.active
                .saturating_sub(usize::from(i < self.active))
                .min(self.tabs.len().saturating_sub(1)),
        );
    }
    fn record_session(&mut self) {
        if self.had_document {
            self.cfg.session = self
                .tabs
                .iter()
                .filter(|t| !t.readonly || t.image)
                .map(|t| t.file.clone())
                .chain(
                    self.cfg
                        .session
                        .iter()
                        .filter(|f| {
                            self.unrestored.contains(&f.id())
                                && !self.tabs.iter().any(|t| t.id == f.id())
                        })
                        .cloned(),
                )
                .collect();
            self.cfg.active = self
                .tabs
                .get(self.active)
                .map(|t| t.id.clone())
                .unwrap_or_default();
        }
        for t in &self.tabs {
            self.cfg.source_lines.insert(t.id.clone(), t.source_line);
            self.cfg.positions.insert(t.id.clone(), t.offsets);
        }
    }
    fn checkpoint_session(&mut self) {
        if self.probe.is_some() || !self.loading.is_empty() || self.panels.writing() {
            return;
        }
        let session = self.cfg.session.clone();
        let active = self.cfg.active.clone();
        self.persist();
        // Restore Last Session always refers to the previous launch.
        self.cfg.session = session;
        self.cfg.active = active;
    }
    fn persist(&mut self) {
        if self.probe.is_some() {
            return;
        }
        self.record_session();
        if let Err(e) = self.cfg.save() {
            self.status = e
        }
    }
    pub(crate) fn pick_local(&mut self, folder: bool) {
        let dialog = rfd::FileDialog::new();
        if folder {
            if let Some(p) = dialog.pick_folder() {
                self.root(File::local(p.to_string_lossy()))
            }
        } else if let Some(files) = dialog.pick_files() {
            self.open_files(
                files
                    .into_iter()
                    .map(|p| File::local(p.to_string_lossy()))
                    .collect(),
            );
        }
    }
    fn shortcuts(&mut self, ctx: &Context) {
        let dropped = ctx.input(|i| {
            i.raw
                .dropped_files
                .iter()
                .filter_map(|d| d.path.as_ref())
                .map(|p| File::local(p.to_string_lossy()))
                .collect()
        });
        self.open_files(dropped);
        let pressed = |m, k| ctx.input_mut(|i| i.consume_key(m, k));
        let cmd = Modifiers::COMMAND;
        let shift = cmd | Modifiers::SHIFT;
        if pressed(shift, Key::O) {
            self.pick(false)
        } else if pressed(cmd, Key::O) {
            self.pick(true)
        }
        if pressed(shift, Key::S) {
            self.save(true)
        } else if pressed(cmd, Key::S) {
            self.save(false)
        }
        if pressed(shift, Key::F11) {
            ctx.send_viewport_cmd(ViewportCommand::Fullscreen(
                !ctx.input(|i| i.viewport().fullscreen.unwrap_or(false)),
            ));
        } else if !self.tabs.is_empty() && pressed(Modifiers::NONE, Key::F11) {
            self.focus_mode = !self.focus_mode;
        }
        if pressed(shift, Key::B) {
            self.right = self.focus_mode || !self.right;
            self.focus_mode = false;
        } else if pressed(cmd, Key::B) {
            self.left = self.focus_mode || !self.left;
            self.focus_mode = false;
        }
        if pressed(cmd, Key::Comma) {
            self.panels.settings = true
        }
        if pressed(cmd, Key::W) {
            self.close(self.active, false)
        }
        if pressed(Modifiers::NONE, Key::F5) || pressed(cmd, Key::R) {
            self.refresh()
        }
        if pressed(cmd, Key::F) {
            if let Some(t) = self.tabs.get_mut(self.active) {
                t.open_find()
            }
        }
    }
    fn header(&mut self, ui: &mut Ui) {
        let p = colors(ui);
        let w = ui.available_width();
        let rect = ui.max_rect();
        bar(ui, 52., 16., |ui| {
            let (brand, menu) = ui.allocate_exact_size(vec2(172., 32.), Sense::click());
            logo(
                ui.painter(),
                Rect::from_center_size(brand.left_center() + vec2(15., 0.), vec2(30., 30.)),
            );
            fit(
                ui,
                brand.with_min_x(brand.left() + 40.),
                "Last Markdown",
                strong(ui, 17.),
                p.ink,
            );
            divider(ui);
            let menu = menu
                .on_hover_text("应用菜单")
                .on_hover_cursor(CursorIcon::PointingHand);
            glyph(
                ui.painter(),
                brand.right_center() - vec2(6., 0.),
                12.,
                p.muted,
                Icon::Down,
            );
            let app_menu = ui.make_persistent_id("app-menu");
            if menu.clicked() {
                ui.memory_mut(|m| m.toggle_popup(app_menu));
            }
            popup_below_widget(
                ui,
                app_menu,
                &menu,
                PopupCloseBehavior::CloseOnClickOutside,
                |ui| {
                    ui.set_min_width(224.);
                    for (title, k) in [
                        ("打开目录     Ctrl+O", 0),
                        ("打开文件     Ctrl+Shift+O", 1),
                        ("保存     Ctrl+S", 2),
                        ("另存副本     Ctrl+Shift+S", 3),
                        ("切换工作区栏     Ctrl+B", 4),
                        ("切换目录栏     Ctrl+Shift+B", 5),
                        ("全屏     Shift+F11", 6),
                        ("最小化", 7),
                        ("关于 Last Markdown", 8),
                        ("关闭窗口", 9),
                    ] {
                        if matches!(k, 4 | 8) {
                            ui.separator();
                        }
                        if ui.button(title).clicked() {
                            ui.memory_mut(|m| m.close_popup());
                            match k {
                                0 | 1 => self.pick(k == 0),
                                2 | 3 => self.save(k == 3),
                                4 => {
                                    self.left = self.focus_mode || !self.left;
                                    self.focus_mode = false;
                                }
                                5 => {
                                    self.right = self.focus_mode || !self.right;
                                    self.focus_mode = false;
                                }
                                6 => self.ctx.send_viewport_cmd(ViewportCommand::Fullscreen(
                                    !ui.input(|i| i.viewport().fullscreen.unwrap_or(false)),
                                )),
                                7 => self.ctx.send_viewport_cmd(ViewportCommand::Minimized(true)),
                                8 => self.about = true,
                                _ => self.ctx.send_viewport_cmd(ViewportCommand::Close),
                            }
                        }
                    }
                },
            );
            self.location_menu(ui, w < 1080.);
            let remote = self.is_remote();
            if tool(
                ui,
                Icon::Doc,
                "打开文件",
                false,
                if remote {
                    "打开远程文件   Ctrl + Shift + O"
                } else {
                    "打开本地文件   Ctrl + Shift + O"
                },
            )
            .clicked()
            {
                self.pick(false)
            }
            if tool(
                ui,
                Icon::Folder,
                "打开目录",
                false,
                if remote {
                    "打开远程目录   Ctrl + O"
                } else {
                    "打开本地目录   Ctrl + O"
                },
            )
            .clicked()
            {
                self.pick(true)
            }
            if tool(
                ui,
                Icon::Server,
                if w < 1020. { "" } else { "SSH 连接" },
                false,
                "连接远程工作区",
            )
            .clicked()
            {
                self.ssh_dialog(None)
            }
            let recent = tool(
                ui,
                Icon::Recent,
                if w < 1010. { "" } else { "最近" },
                false,
                "最近打开",
            );
            let popup = ui.make_persistent_id("recent-files");
            if recent.clicked() {
                ui.memory_mut(|m| m.toggle_popup(popup));
            }
            popup_below_widget(
                ui,
                popup,
                &recent,
                PopupCloseBehavior::CloseOnClickOutside,
                |ui| {
                    ui.set_width(315.);
                    ui.spacing_mut().item_spacing.y = 2.;
                    if tool(ui, Icon::Clock, "恢复上次会话", false, "").clicked() {
                        self.restore();
                        ui.memory_mut(|m| m.close_popup())
                    }
                    ui.separator();
                    ui.menu_button("最近本机目录", |ui| {
                        if self.cfg.recent_dirs.is_empty() {
                            ui.weak("暂无目录");
                        }
                        for dir in self.cfg.recent_dirs.clone() {
                            if ui.button(&dir).clicked() {
                                self.root(File::local(dir));
                                ui.close_menu();
                                ui.memory_mut(|m| m.close_popup());
                            }
                        }
                        if !self.cfg.recent_dirs.is_empty() && ui.button("清空目录记录").clicked()
                        {
                            self.cfg.recent_dirs.clear();
                            ui.close_menu();
                        }
                    });
                    if !self.cfg.recent.is_empty() && ui.small_button("清空最近文件记录").clicked()
                    {
                        self.cfg.recent.clear();
                    }
                    ui.separator();
                    if self.cfg.recent.is_empty() {
                        ui.weak("暂无最近文件");
                    }
                    ScrollArea::vertical()
                        .max_height(360.)
                        .id_salt("recent-menu")
                        .show(ui, |ui| {
                            for f in self.cfg.recent.clone() {
                                if file_row(
                                    ui,
                                    f.name(),
                                    file_icon(f.name()),
                                    false,
                                    -6.,
                                    ui.available_width(),
                                    None,
                                )
                                .on_hover_text(f.id())
                                .clicked()
                                {
                                    self.open(f);
                                    ui.memory_mut(|m| m.close_popup())
                                }
                            }
                        });
                },
            );
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if tool(ui, Icon::Settings, "", false, "设置   Ctrl + ,").clicked() {
                    self.panels.settings = true
                }
                if tool(
                    ui,
                    if ui.visuals().dark_mode {
                        Icon::Sun
                    } else {
                        Icon::Moon
                    },
                    "",
                    false,
                    if ui.visuals().dark_mode {
                        "切换到浅色"
                    } else {
                        "切换到深色"
                    },
                )
                .clicked()
                {
                    self.cfg.manual_theme = true;
                    self.cfg.dark = !ui.visuals().dark_mode;
                    apply_theme(&self.ctx, &self.cfg);
                    self.ctx
                        .request_discard("redraw the header and document in the same theme");
                }
                if !self.tabs.is_empty() || self.has_workspace() {
                    divider(ui);
                }
                if !self.tabs.is_empty() {
                    if tool(
                        ui,
                        if self.focus_mode {
                            Icon::Exit
                        } else {
                            Icon::Focus
                        },
                        "",
                        self.focus_mode,
                        "专注阅读   F11",
                    )
                    .clicked()
                    {
                        self.focus_mode = !self.focus_mode;
                    }
                    if tool(
                        ui,
                        Icon::Right,
                        "",
                        self.right && !self.focus_mode,
                        "文档目录   Ctrl + Shift + B",
                    )
                    .clicked()
                    {
                        self.right = self.focus_mode || !self.right;
                        self.focus_mode = false;
                    }
                }
                if (!self.tabs.is_empty() || self.has_workspace())
                    && tool(
                        ui,
                        Icon::Left,
                        "",
                        self.left && !self.focus_mode,
                        "工作区   Ctrl + B",
                    )
                    .clicked()
                {
                    self.left = self.focus_mode || !self.left;
                    self.focus_mode = false;
                }
            });
        });
        rule(ui, rect)
    }
    fn status_bar(&mut self, ui: &mut Ui) {
        let p = colors(ui);
        let r = ui.max_rect();
        ui.painter()
            .hline(r.x_range(), r.top() + 0.5, Stroke::new(1.0f32, p.border));
        let t = self.tabs.get(self.active);
        bar(ui, 31., 14., |ui| {
            if self.busy > 0 {
                ui.add(Spinner::new().size(14.));
            }
            let message = |ui: &mut Ui, text: &mut String, busy: usize| {
                if busy == 0 && tool(ui, Icon::Close, "", false, "关闭提示").clicked() {
                    text.clear()
                }
                ui.add(Label::new(RichText::new(text.as_str()).size(13.).color(p.text)).truncate())
                    .on_hover_text(text.as_str());
            };
            let Some(t) = t else {
                if !self.status.is_empty() {
                    message(ui, &mut self.status, self.busy);
                    return;
                }
                ui.label(RichText::new("Last Markdown").size(12.5).color(p.muted));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.label(
                        RichText::new(format!("v{}", env!("CARGO_PKG_VERSION")))
                            .size(12.)
                            .color(p.muted),
                    );
                });
                return;
            };
            let remote = t.file.server.as_ref();
            let (rect, _) = ui.allocate_exact_size(vec2(18., 18.), Sense::hover());
            glyph(
                ui.painter(),
                rect.center(),
                15.,
                if remote.is_some() { p.green } else { p.muted },
                if remote.is_some() {
                    Icon::Server
                } else {
                    Icon::Monitor
                },
            );
            let owner = remote.map_or_else(|| "本地文件".to_owned(), |s| s.id());
            let max = (ui.available_width() * 0.31).min(255.);
            let size = ui
                .painter()
                .layout_no_wrap(owner.clone(), FontId::proportional(12.5), p.text)
                .size();
            let (rr, resp) =
                ui.allocate_exact_size(vec2(size.x.min(max) + 2., 23.), Sense::hover());
            fit(
                ui,
                rr,
                &owner,
                FontId::proportional(12.5),
                if remote.is_some() { p.green } else { p.text },
            );
            resp.on_hover_text(&t.id);
            divider(ui);
            let saved = !t.dirty()
                && self
                    .saved_at
                    .is_some_and(|at| at.elapsed() < Duration::from_secs(3));
            let available = ui.available_width();
            let reserve = if !self.status.is_empty() {
                available * 0.55
            } else if saved {
                80.
            } else if available < 490. {
                0.
            } else {
                if available >= 710. {
                    420.
                } else {
                    332.
                }
            };
            let (rr, resp) =
                ui.allocate_exact_size(vec2((available - reserve).max(20.), 22.), Sense::hover());
            let font = FontId::proportional(12.5);
            let path = short_name(ui, &t.file.path, &font, rr.width());
            fit(ui, rr, &path, font, p.muted);
            resp.on_hover_text(&t.id);
            if !self.status.is_empty() {
                divider(ui);
                message(ui, &mut self.status, self.busy);
                return;
            }
            if saved {
                ui.label(RichText::new("已保存").size(12.5).color(p.green));
                return;
            }
            if reserve == 0. {
                return;
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let stat = |ui: &mut Ui, s: String| {
                    ui.label(RichText::new(s).size(12.5).color(p.muted));
                };
                if !t.image {
                    if t.mode != Mode::Source {
                        let fraction =
                            (t.offsets[t.mode as usize] / t.scroll_extent.max(1.)).clamp(0., 1.);
                        stat(ui, format!("{:.0}%", fraction * 100.));
                        let (line, _) = ui.allocate_exact_size(vec2(56., 4.), Sense::hover());
                        ui.painter().rect_filled(line, 2., p.border);
                        if fraction > 0. {
                            ui.painter().rect_filled(
                                line.with_max_x(line.left() + fraction * line.width()),
                                2.,
                                p.accent,
                            );
                        }
                        divider(ui);
                    }
                    stat(
                        ui,
                        if t.dirty() {
                            "已修改".into()
                        } else if t.readonly {
                            "只读".into()
                        } else {
                            "已保存".into()
                        },
                    );
                    if available >= 710. {
                        divider(ui);
                        stat(ui, format!("{} 字符", t.char_count()));
                    }
                    divider(ui);
                    stat(ui, "UTF-8".into());
                    divider(ui);
                    stat(ui, format!("{} KB", t.source.len().div_ceil(1024)));
                    divider(ui);
                    stat(ui, format!("{} 行", t.doc.lines.len()));
                } else {
                    stat(ui, "图片预览".into());
                }
            });
        });
    }
    fn tab_strip(&mut self, ui: &mut Ui) -> bool {
        let p = colors(ui);
        let w = ui.available_width();
        let mut select = None;
        let mut close = None;
        let origin = ui.next_widget_position();
        let strip = Rect::from_min_size(origin, vec2(w, 44.));
        ui.painter().rect_filled(strip, 0., p.side);
        rule(ui, strip);
        bar(ui, 44., 0., |ui| {
            ui.spacing_mut().item_spacing.x = 0.;
            ui.style_mut().always_scroll_the_only_direction = true;
            let mut counts = HashMap::new();
            for t in &self.tabs {
                *counts.entry(t.file.name()).or_insert(0usize) += 1;
            }
            let active_key = Id::new((
                "focused-tab",
                self.tabs.get(self.active).map(|t| &t.id),
                w.round() as u32,
                self.active,
            ));
            let key_id = Id::new("visible-tab");
            let reveal = ui.data(|d| d.get_temp::<Id>(key_id)) != Some(active_key);
            ScrollArea::horizontal()
                .id_salt("tabs")
                .max_width((w - 45.).max(80.))
                .auto_shrink([true, true])
                .scroll_bar_visibility(scroll_area::ScrollBarVisibility::AlwaysHidden)
                .show(ui, |ui| {
                    ui.spacing_mut().interact_size.y = 44.;
                    ui.horizontal(|ui| {
                        for (i, t) in self.tabs.iter().enumerate() {
                            let active = i == self.active;
                            let diff;
                            let name = if t.readonly && !t.image {
                                let kind =
                                    t.id.strip_prefix("diff:")
                                        .and_then(|s| s.split_once(':'))
                                        .map_or("", |(kind, _)| kind);
                                diff = format!("Δ {kind} {}", t.file.name());
                                diff.as_str()
                            } else {
                                t.file.name()
                            };
                            let font = if active {
                                strong(ui, 13.5)
                            } else {
                                FontId::proportional(13.5)
                            };
                            let duplicate = counts[t.file.name()] > 1;
                            let pinned = !t.preview_tab && (!t.readonly || t.image);
                            let pin_width = if pinned { 18. } else { 0. };
                            let width = (ui
                                .painter()
                                .layout_no_wrap(name.to_string(), font.clone(), p.ink)
                                .size()
                                .x
                                + 78.
                                + pin_width)
                                .clamp(
                                    if duplicate { 248. } else { 126. },
                                    (w - 56.).clamp(248., 300.),
                                );
                            let (tab, _) = ui.allocate_exact_size(vec2(width, 44.), Sense::hover());
                            let close_rect = Rect::from_center_size(
                                tab.right_center() - vec2(20., 0.),
                                vec2(23., 23.),
                            );
                            let r = ui
                                .interact(
                                    tab.with_max_x(close_rect.left()),
                                    ui.id().with(("tab", &t.id)),
                                    Sense::click(),
                                )
                                .on_hover_ui(|ui| {
                                    ui.label(&t.id);
                                    if t.preview_tab {
                                        ui.weak("临时标签 · 双击固定，打开其他文件时会被替换");
                                    } else if pinned {
                                        ui.weak("已固定 · 打开其他文件时保留");
                                    }
                                })
                                .on_hover_cursor(CursorIcon::PointingHand);
                            let x = ui
                                .interact(
                                    close_rect,
                                    ui.id().with(("close", &t.id)),
                                    Sense::click(),
                                )
                                .on_hover_text("关闭   Ctrl + W")
                                .on_hover_cursor(CursorIcon::PointingHand);
                            if active || r.hovered() {
                                ui.painter().rect_filled(
                                    tab,
                                    0.,
                                    if active { p.paper } else { p.hover },
                                );
                            }
                            if active {
                                ui.painter().rect_filled(
                                    tab.with_max_y(tab.top() + 2.5),
                                    1.,
                                    p.button,
                                );
                            }
                            ui.painter().vline(
                                tab.right() - 0.5,
                                tab.y_range(),
                                Stroke::new(1.0f32, p.border),
                            );
                            glyph(
                                ui.painter(),
                                tab.left_center() + vec2(21., 0.),
                                18.,
                                if active { p.accent } else { p.muted },
                                file_icon(name),
                            );
                            if pinned {
                                glyph(
                                    ui.painter(),
                                    close_rect.left_center() - vec2(10., 0.),
                                    14.,
                                    if active { p.accent } else { p.muted },
                                    Icon::Pin,
                                );
                            }
                            let mut text = tab
                                .with_min_x(tab.left() + 37.)
                                .with_max_x(close_rect.left() - 3. - pin_width);
                            if duplicate {
                                let label = tab_origin(t, &self.tabs);
                                fit(
                                    ui,
                                    text.with_min_y(tab.center().y - 2.),
                                    &label,
                                    FontId::proportional(11.5),
                                    if t.file.server.is_some() {
                                        p.green
                                    } else {
                                        p.muted
                                    },
                                );
                                text.set_bottom(tab.center().y + 4.);
                            }
                            let name = short_name(ui, name, &font, text.width());
                            fit_label(
                                ui,
                                text,
                                &name,
                                font,
                                if active { p.ink } else { p.text },
                                t.preview_tab,
                            );
                            if x.hovered() {
                                ui.painter().rect_filled(close_rect, 5., p.hover);
                            }
                            if t.dirty() && !x.hovered() {
                                ui.painter()
                                    .circle_filled(close_rect.center(), 3.5, p.accent);
                            } else {
                                glyph(ui.painter(), close_rect.center(), 15., p.muted, Icon::Close)
                            }
                            if r.clicked() {
                                select = Some((i, file_double_click(&r, &t.id)))
                            }
                            if r.middle_clicked() || x.clicked() {
                                close = Some(i)
                            }
                            if active && reveal {
                                ui.scroll_to_rect(tab, Some(Align::Center));
                                ui.data_mut(|d| d.insert_temp(key_id, active_key));
                            }
                        }
                    });
                });
            ui.add_space(6.);
            if tool(ui, Icon::Plus, "", false, "打开文件").clicked() {
                self.pick(false)
            }
        });
        if let Some((i, pin)) = select {
            if pin {
                self.tabs[i].preview_tab = false;
                ui.ctx().request_repaint();
            }
            // Pinning the current tab is not a request to cancel a pending open.
            if i != self.active || !self.loading.contains_key(&self.wanted) {
                self.activate(i)
            }
        }
        if let Some(i) = close {
            self.close(i, false);
            return true;
        }
        false
    }
    fn confirm_close(&mut self, ctx: &Context) {
        let Some(id) = self.closing.clone() else {
            return;
        };
        let dialog = modal(ctx, "discard").show(ctx, |ui| {
            ui.set_width(448.);
            let p = colors(ui);
            dialog_heading(
                ui,
                Icon::Save,
                "有未保存的修改",
                "关闭后会丢失以下文件的修改",
            );
            ScrollArea::vertical()
                .id_salt(("dirty-files", &id))
                .max_height((ctx.screen_rect().height() - 215.).clamp(60., 300.))
                .auto_shrink([false, true])
                .show(ui, |ui| {
                    for t in self
                        .tabs
                        .iter()
                        .filter(|t| t.dirty() && (id.is_empty() || t.id == id))
                    {
                        let (r, response) =
                            ui.allocate_exact_size(vec2(ui.available_width(), 44.), Sense::hover());
                        glyph(
                            ui.painter(),
                            r.left_center() + vec2(11., 0.),
                            17.,
                            p.accent,
                            file_icon(t.file.name()),
                        );
                        let text = r.with_min_x(r.left() + 31.).with_max_x(r.right() - 10.);
                        fit(
                            ui,
                            text.with_max_y(r.center().y),
                            t.file.name(),
                            strong(ui, 14.),
                            p.ink,
                        );
                        fit(
                            ui,
                            text.with_min_y(r.center().y),
                            &t.id,
                            FontId::proportional(12.),
                            p.muted,
                        );
                        response.on_hover_text(&t.id);
                    }
                });
            ui.add_space(12.);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if button(
                    ui,
                    if id.is_empty() {
                        "全部保存并退出"
                    } else {
                        "保存并关闭"
                    },
                    true,
                ) {
                    self.save_then_close(id.clone());
                }
                if button(ui, "返回编辑", false) {
                    self.closing = None;
                }
                if ui
                    .button(RichText::new("放弃修改并关闭").color(p.red))
                    .clicked()
                {
                    self.closing = None;
                    if id.is_empty() {
                        self.quit = true;
                        ctx.send_viewport_cmd(ViewportCommand::Close)
                    } else if let Some(i) = self.tabs.iter().position(|t| t.id == id) {
                        self.close(i, true)
                    }
                }
            });
        });
        if dialog.should_close() {
            self.closing = None;
        }
    }
    fn central(&mut self, ui: &mut Ui) {
        if self.tabs.is_empty() {
            self.welcome(ui);
            return;
        }
        ui.spacing_mut().item_spacing.y = 0.;
        if !self.focus_mode && self.tab_strip(ui) {
            return;
        }
        let t = &mut self.tabs[self.active];
        let mut save = false;
        let mut refresh = false;
        let p = colors(ui);
        if !t.image {
            let compact = ui.available_width() < 530.;
            let tiny = ui.available_width() < 410.;
            let r = Rect::from_min_size(ui.next_widget_position(), vec2(ui.available_width(), 50.));
            bar(ui, 50., if compact { 9. } else { 16. }, |ui| {
                let segment = |m| {
                    if tiny {
                        34.
                    } else if !compact && m == Mode::Edit {
                        98.
                    } else {
                        70.
                    }
                };
                let width = 6.
                    + segment(Mode::Preview)
                    + 2.
                    + segment(Mode::Source)
                    + if t.readonly {
                        0.
                    } else {
                        2. + segment(Mode::Edit)
                    };
                let (track, _) = ui.allocate_exact_size(vec2(width, 34.), Sense::hover());
                ui.painter().rect_filled(track, 9., p.well);
                let mut at = track.min + vec2(3., 3.);
                for (m, s, icon) in [
                    (Mode::Preview, "预览", Icon::Book),
                    (
                        Mode::Edit,
                        if t.continuous {
                            "富文本"
                        } else {
                            "段落编辑"
                        },
                        Icon::Pen,
                    ),
                    (Mode::Source, "源码", Icon::Code),
                ] {
                    if t.readonly && m == Mode::Edit {
                        continue;
                    }
                    let name = if tiny {
                        ""
                    } else if compact && m == Mode::Edit {
                        "编辑"
                    } else {
                        s
                    };
                    let on = t.mode == m;
                    let rr = Rect::from_min_size(at, vec2(segment(m), 28.));
                    at.x = rr.right() + 2.;
                    let resp = ui.interact(rr, ui.id().with(("mode", m as u8)), Sense::click());
                    let color = if on { p.accent } else { p.muted };
                    if on {
                        ui.painter().rect_filled(
                            rr.translate(vec2(0., 1.)),
                            6.,
                            Color32::from_black_alpha(16),
                        );
                        ui.painter().rect_filled(
                            rr,
                            6.,
                            if ui.visuals().dark_mode {
                                p.hover
                            } else {
                                p.paper
                            },
                        );
                    } else if resp.hovered() {
                        ui.painter().rect_filled(rr, 6., p.hover);
                    }
                    glyph(
                        ui.painter(),
                        rr.left_center() + vec2(17., 0.),
                        16.,
                        color,
                        icon,
                    );
                    if !name.is_empty() {
                        fit(
                            ui,
                            rr.with_min_x(rr.left() + 30.),
                            name,
                            if on {
                                strong(ui, 13.)
                            } else {
                                FontId::proportional(13.)
                            },
                            color,
                        );
                    }
                    if resp
                        .on_hover_text(s)
                        .on_hover_cursor(CursorIcon::PointingHand)
                        .clicked()
                    {
                        t.switch_preferred(m, self.cfg.independent_modes)
                    }
                }
                if t.external {
                    if ui.available_width() < 300. {
                        let (warning, resp) =
                            ui.allocate_exact_size(vec2(22., 22.), Sense::hover());
                        glyph(ui.painter(), warning.center(), 18., p.gold, Icon::Alert);
                        resp.on_hover_text("文件已在外部修改，重新加载前请先保存副本");
                    } else {
                        ui.label(RichText::new("外部已修改").size(12.).color(p.gold));
                    }
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if !t.readonly {
                        let dirty = t.dirty() && !t.saving;
                        let s = if compact {
                            ""
                        } else if t.saving {
                            "保存中"
                        } else {
                            "保存"
                        };
                        if tool(ui, Icon::Save, s, dirty, "保存   Ctrl + S").clicked() && dirty {
                            save = true
                        }
                        if !tiny {
                            divider(ui)
                        }
                    }
                    if tool(ui, Icon::Refresh, "", false, "重新加载   F5").clicked() {
                        refresh = true
                    }
                    if tool(ui, Icon::Search, "", t.find_visible(), "查找   Ctrl + F").clicked() {
                        t.toggle_find()
                    }
                });
            });
            rule(ui, r);
        }
        ui.spacing_mut().item_spacing.y = 5.;
        let link = t.body(ui, &mut self.media, self.cfg.font);
        if t.preview_tab && t.dirty() {
            t.preview_tab = false;
            ui.ctx().request_repaint();
        }
        if let Some((file, anchor)) = link {
            self.open_link(file, anchor)
        }
        if save {
            self.save(false)
        }
        if refresh {
            self.refresh()
        }
    }
}

// Preserve precision trackpad input, horizontal gestures and Ctrl-wheel zoom.
fn scale_wheel(raw: &mut RawInput, factor: f32) {
    for event in &mut raw.events {
        if let Event::MouseWheel {
            unit: MouseWheelUnit::Line,
            delta,
            modifiers,
        } = event
        {
            if !(modifiers.command || modifiers.ctrl || modifiers.mac_cmd || modifiers.shift) {
                delta.y *= factor;
            }
        }
    }
}
impl eframe::App for App {
    fn raw_input_hook(&mut self, _ctx: &Context, raw: &mut RawInput) {
        #[cfg(target_os = "linux")]
        crate::system_theme::fill(_ctx, raw);
        if let Some(p) = &self.probe {
            p.inject(raw, self.tabs.get(self.active))
        }
        // epaint uses this limit as the glyph atlas width, doubling the
        // height on growth. Bound the common 256-row upload to 12 MiB
        // instead of 16 MiB on high-end GPUs. Never raise the device limit.
        raw.max_texture_side = raw.max_texture_side.map(|v| v.min(12 * 1024));
        scale_wheel(raw, self.cfg.wheel_speed);
    }
    fn update(&mut self, ctx: &Context, _frame: &mut eframe::Frame) {
        while let Ok(done) = self.rx.try_recv() {
            done(self)
        }
        self.finish_close();
        self.media.poll(ctx);
        self.handle_close_request(ctx);
        if self.closing.is_none()
            && self.reload_prompt.is_none()
            && !self.about
            && !self.panels.modal()
        {
            self.shortcuts(ctx)
        }
        if self.check.elapsed() > Duration::from_secs(2) {
            self.check = Instant::now();
            if let Some(t) = self.tabs.get_mut(self.active) {
                if t.file.server.is_none() {
                    t.external = t.file.stamp() != t.stamp;
                }
            }
        }
        ctx.request_repaint_after(Duration::from_secs(2));
        if let Some(p) = &mut self.probe {
            p.before(ctx, self.tabs.get_mut(self.active), self.busy, &self.status)
        }
        let p = active_palette(ctx, ctx.style().visuals.dark_mode).colors;
        let panel = |fill| Frame::NONE.fill(fill);
        TopBottomPanel::top("header")
            .frame(panel(p.paper))
            .exact_height(52.)
            .show(ctx, |ui| self.header(ui));
        TopBottomPanel::bottom("status")
            .frame(panel(p.side))
            .exact_height(32.)
            .show(ctx, |ui| self.status_bar(ui));
        let w = ctx.screen_rect().width();
        let with_doc = !self.tabs.is_empty();
        let focused = self.focus_mode && with_doc;
        let right = self.right && !focused && self.tabs.get(self.active).is_some_and(|t| !t.image);
        if self.left && !focused && (with_doc || self.has_workspace()) {
            let cap = if right {
                (w * 0.225).clamp(178., 480.)
            } else {
                (w - 390.).clamp(178., 520.)
            };
            let left = SidePanel::left("workspace")
                .frame(panel(p.side))
                .show_separator_line(false)
                .default_width(if self.cfg.left > 0. {
                    self.cfg.left
                } else {
                    247.
                })
                .width_range(174.0..=cap)
                .show(ctx, |ui| {
                    let rect = ui.max_rect();
                    self.sidebar(ui);
                    ui.painter().vline(
                        rect.right() - 0.5,
                        rect.y_range(),
                        Stroke::new(1.0f32, p.border),
                    );
                });
            self.cfg.left = left.response.rect.width();
            if ctx.input(|i| {
                i.pointer.button_double_clicked(PointerButton::Primary)
                    && i.pointer.interact_pos().is_some_and(|p| {
                        left.response.rect.y_range().contains(p.y)
                            && (left.response.rect.right() - p.x).abs() < 4.
                    })
            }) && !self.panels.modal()
            {
                self.left = false;
            }
        }
        if right {
            let cap = (ctx.available_rect().width() - 356.)
                .min(w * 0.31)
                .clamp(197., 560.);
            if let Some(t) = self.tabs.get_mut(self.active) {
                let side = SidePanel::right("outline")
                    .frame(panel(p.side))
                    .show_separator_line(false)
                    .default_width(if self.cfg.right > 0. {
                        self.cfg.right
                    } else {
                        292.
                    })
                    .width_range(193.0..=cap)
                    .show(ctx, |ui| {
                        let r = ui.max_rect();
                        t.outline(ui);
                        ui.painter().vline(
                            r.left() + 0.5,
                            r.y_range(),
                            Stroke::new(1.0f32, p.border),
                        );
                    });
                self.cfg.right = side.response.rect.width();
                if ctx.input(|i| {
                    i.pointer.button_double_clicked(PointerButton::Primary)
                        && i.pointer.interact_pos().is_some_and(|p| {
                            side.response.rect.y_range().contains(p.y)
                                && (side.response.rect.left() - p.x).abs() < 4.
                        })
                }) && !self.panels.modal()
                {
                    self.right = false;
                }
            }
        }
        CentralPanel::default()
            .frame(panel(p.paper))
            .show(ctx, |ui| self.central(ui));
        if self.probe.as_ref().is_some_and(Probe::picker_sample) && self.is_remote() {
            self.pick(true);
        }
        if self.probe.as_ref().is_some_and(Probe::settings_sample) {
            self.panels.settings = true;
        }
        if self.probe.as_ref().is_some_and(Probe::login_sample) {
            let server = crate::backend::Server {
                host: "192.0.2.10".into(),
                user: "demo".into(),
                port: 22,
                ..Default::default()
            };
            self.ssh_dialog(Some(File {
                server: Some(server),
                path: "/home/demo".into(),
            }));
        }
        self.dialogs(ctx);
        self.confirm_close(ctx);
        if self.about {
            modal(ctx, "about").show(ctx, |ui| {
                dialog_heading(
                    ui,
                    Icon::Book,
                    "Last Markdown",
                    concat!("Rust 原生版  ", env!("CARGO_PKG_VERSION")),
                );
                ui.label("AGPL-3.0  ·  Markdown 阅读与编辑");
                if ui.button("关闭").clicked() || ui.input(|i| i.key_pressed(Key::Escape)) {
                    self.about = false;
                }
            });
        }
        if let Some(id) = self.reload_prompt.clone() {
            modal(ctx, "reload").show(ctx, |ui| {
                ui.set_width(405.);
                ui.heading("重新加载会丢弃未保存的修改");
                ui.label(&id);
                ui.horizontal(|ui| {
                    if ui.button("取消").clicked() || ui.input(|i| i.key_pressed(Key::Escape)) {
                        self.reload_prompt = None;
                    }
                    if ui.button("放弃修改并重新加载").clicked() {
                        self.reload_prompt = None;
                        if let Some(i) = self.tabs.iter().position(|t| t.id == id) {
                            self.reload_index(i, true, true);
                        }
                    }
                });
            });
        }
        if !ctx.input(|i| i.viewport().fullscreen.unwrap_or(false)) {
            self.cfg.maximized = ctx.input(|i| i.viewport().maximized.unwrap_or(false));
            if !self.cfg.maximized {
                self.cfg.size = ctx.screen_rect().size().into();
            }
        }
        let focused = ctx.input(|i| i.focused);
        if self.checkpoint.elapsed() > Duration::from_secs(3) || (!focused && self.focused) {
            self.checkpoint = Instant::now();
            self.checkpoint_session();
        }
        self.focused = focused;
        if let (Some(p), Some(t)) = (&mut self.probe, self.tabs.get(self.active)) {
            p.after(ctx, t, self.media.syntax.hits, &self.panels)
        }
    }
    fn on_exit(&mut self, _: Option<&eframe::glow::Context>) {
        self.persist()
    }
}

#[cfg(test)]
#[path = "../tests/unit/app_regression.rs"]
mod app_regression;
#[cfg(test)]
#[path = "../tests/unit/preview_tabs.rs"]
mod preview_tabs;
#[cfg(test)]
#[path = "../tests/unit/app_refresh.rs"]
mod refresh_tests;
#[cfg(test)]
#[path = "../tests/support/app.rs"]
mod test_support;
#[cfg(test)]
#[path = "../tests/unit/themes.rs"]
mod theme_tests;
#[cfg(test)]
#[path = "../tests/unit/app_workspace.rs"]
mod workspace_tests;
