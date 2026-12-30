//! The selected directory controls the tree, Git panel and every open action.
//! A document keeps its original File even when browsing another computer.
use super::*;

#[derive(Default)]
pub(crate) struct Workspace {
    pub(super) location: Option<File>,
    pub(super) picker: Option<Browser>,
    pub(super) logout: Option<Server>,
    pub(super) login_folder: bool,
    pub(super) last_local: Option<String>,
    live_dirs: HashMap<String, String>,
    pub(super) generation: u64,
    pub(crate) intent: u64,
    auth_versions: HashMap<String, u64>,
    detached: HashSet<String>,
    pub(super) serial: u64,
    pub(super) failures: HashMap<String, String>,
    pub(super) tickets: HashMap<String, u64>,
}
pub(super) struct Browser {
    dir: File,
    folder: bool,
    input: String,
    query: String,
    rows: Vec<Entry>,
    matches: Vec<usize>,
    hidden: bool,
    loading: bool,
    error: String,
    login: bool,
    ticket: u64,
}
impl Browser {
    fn filter(&mut self) {
        self.matches.clear();
        let q = self.query.trim().to_lowercase();
        self.matches
            .extend(self.rows.iter().enumerate().filter_map(|(i, e)| {
                let name = e.file.name();
                ((!self.folder || e.dir)
                    && (self.hidden || !name.starts_with('.'))
                    && (q.is_empty() || name.to_lowercase().contains(&q)))
                .then_some(i)
            }));
    }
}

impl Panels {
    pub(crate) fn ready_remote_folder(&self) -> Option<String> {
        self.ws
            .picker
            .as_ref()
            .filter(|b| {
                b.folder
                    && !b.loading
                    && b.error.is_empty()
                    && b.dir.server.is_some()
                    && b.input == b.dir.path
            })
            .map(|b| b.dir.id())
    }
}

impl App {
    pub(crate) fn init_workspace(&mut self) {
        let mut seen = HashSet::new();
        self.cfg.roots.retain(|r| seen.insert(r.id()));
        let current = self
            .cfg
            .active_root
            .as_ref()
            .map(|id| self.cfg.roots.iter().find(|r| r.id() == *id))
            .unwrap_or_else(|| self.cfg.roots.first())
            .cloned();
        if let Some(f) = &current {
            if f.server.is_none() {
                self.panels.ws.last_local = Some(f.id());
            }
        }
        self.panels.ws.location = current;
    }
    pub(crate) fn is_remote(&self) -> bool {
        self.panels
            .ws
            .location
            .as_ref()
            .is_some_and(|f| f.server.is_some())
    }
    pub(crate) fn has_workspace(&self) -> bool {
        !self.cfg.roots.is_empty() || self.is_remote()
    }
    pub(super) fn selected_root(&self) -> Option<File> {
        let f = self.panels.ws.location.as_ref()?;
        let id = f.id();
        self.cfg.roots.iter().find(|r| r.id() == id).cloned()
    }
    fn select_location(&mut self, loc: Option<File>) {
        self.panels.ws.generation += 1;
        self.panels.ws.intent += 1;
        let id = loc.as_ref().map(File::id).unwrap_or_default();
        if loc.as_ref().is_some_and(|f| f.server.is_none()) {
            self.panels.ws.last_local = Some(id.clone());
        }
        if let Some(f) = &loc {
            if let Some(s) = &f.server {
                self.panels.ws.live_dirs.insert(s.id(), f.path.clone());
                if self.cfg.connections.iter().any(|c| c.id() == s.id()) {
                    self.cfg.last_dirs.insert(s.id(), f.path.clone());
                }
            }
        }
        self.cfg.active_root = Some(id);
        self.panels.ws.location = loc;
        self.panels.reveal = None;
        self.panels.flat = None;
        if let Some(repo) = &self.panels.repo {
            if !self
                .panels
                .ws
                .location
                .as_ref()
                .is_some_and(|root| within(repo, root))
            {
                self.panels.repo = None;
                self.panels.git_epoch += 1;
                self.panels.changes.clear();
                self.panels.branch.clear();
            }
        }
    }
    fn register_root(&mut self, f: File) {
        let id = f.id();
        if let Some(r) = self.cfg.roots.iter_mut().find(|r| r.id() == id) {
            *r = f.clone();
        } else {
            self.cfg.roots.push(f.clone());
        }
        self.panels.ws.detached.remove(&id);
        self.select_location(Some(f));
    }
    pub(crate) fn root(&mut self, f: File) {
        let f = f.normalized();
        self.cfg.remember_dir(&f);
        self.cfg.collapsed_roots.remove(&f.id());
        self.register_root(f.clone());
        self.left = true;
        self.focus_mode = false;
        self.list(f, true);
    }
    pub(crate) fn restore_location(&mut self, f: &File) {
        if !self.cfg.roots.iter().any(|r| within(f, r)) {
            self.panels.ws.detached.insert(f.parent().id());
        }
    }
    pub(crate) fn follow_document(&mut self, f: &File) {
        if !self.selected_root().is_some_and(|root| within(f, &root)) {
            let root = self
                .cfg
                .roots
                .iter()
                .filter(|r| within(f, r))
                .max_by_key(|r| r.path.len())
                .cloned()
                .unwrap_or_else(|| f.parent());
            let intent = self.panels.ws.intent;
            if self
                .panels
                .ws
                .detached
                .iter()
                .any(|d| f.id().starts_with(&format!("{}/", d.trim_end_matches('/'))))
                && !self.cfg.roots.iter().any(|r| within(f, r))
            {
                self.select_location(Some(root));
            } else {
                self.register_root(root);
            }
            self.panels.ws.intent = intent;
        }
        if let Some(root) = self.selected_root() {
            self.cfg.collapsed_roots.remove(&root.id());
        }
        self.reveal(f)
    }
    fn use_local(&mut self) {
        let local = self
            .cfg
            .roots
            .iter()
            .find(|r| Some(r.id()) == self.panels.ws.last_local)
            .or_else(|| self.cfg.roots.iter().find(|r| r.server.is_none()))
            .cloned();
        if let Some(f) = local {
            self.root(f)
        } else {
            self.select_location(None);
        }
    }
    pub(super) fn remove_root(&mut self, f: &File) {
        let id = f.id();
        let current = self
            .panels
            .ws
            .location
            .as_ref()
            .is_some_and(|r| r.id() == id);
        self.panels.ws.detached.insert(id.clone());
        self.cfg.collapsed_roots.remove(&id);
        self.cfg.roots.retain(|r| r.id() != id);
        self.panels.invalidate_tree(f);
        if current {
            let peer = self
                .cfg
                .roots
                .iter()
                .find(|r| r.server.as_ref().map(Server::id) == f.server.as_ref().map(Server::id))
                .cloned();
            if let Some(r) = peer {
                self.root(r)
            } else {
                self.use_local();
            }
        } else if let Some(root) = self.selected_root().filter(|r| within(r, f)) {
            self.list(root, true);
        }
    }
    pub(crate) fn pick(&mut self, folder: bool) {
        if let Some(dir) = self
            .panels
            .ws
            .location
            .clone()
            .filter(|f| f.server.is_some())
        {
            self.browse(dir, folder, false);
        } else {
            self.pick_local(folder);
        }
    }
    pub(super) fn browse(&mut self, dir: File, folder: bool, login: bool) {
        let input = dir.path.clone();
        self.panels.ws.picker = Some(Browser {
            dir,
            folder,
            input: input.clone(),
            query: String::new(),
            rows: vec![],
            matches: vec![],
            hidden: false,
            loading: false,
            error: String::new(),
            login,
            ticket: 0,
        });
        self.visit(input);
    }
    fn visit(&mut self, path: String) {
        let Some(b) = &mut self.panels.ws.picker else {
            return;
        };
        let Some(server) = b.dir.server.clone() else {
            return;
        };
        b.input = path.clone();
        b.error.clear();
        self.panels.ws.serial += 1;
        let ticket = self.panels.ws.serial;
        b.ticket = ticket;
        b.loading = false;
        if !(path.starts_with('/') || path.is_empty() || path == "~" || path.starts_with("~/")) {
            b.error = "请输入远程绝对路径或以 ~/ 开头的路径".into();
            return;
        }
        b.loading = true;
        self.job(
            move || {
                let load = || {
                    let path = if path.starts_with('/') {
                        path
                    } else {
                        format!("{}{}", server.home()?, path.trim_start_matches('~'))
                    };
                    let dir = File {
                        server: Some(server),
                        path,
                    }
                    .normalized();
                    let entries = dir.list()?;
                    Ok::<_, String>((dir, entries))
                };
                Ok(load())
            },
            move |a, result| {
                let Some(b) = a.panels.ws.picker.as_mut().filter(|b| b.ticket == ticket) else {
                    return;
                };
                b.loading = false;
                match result {
                    Err(message) if !b.login && crate::backend::needs_auth(&message) => {
                        let mut dir = b.dir.clone();
                        let folder = b.folder;
                        dir.path = b.input.clone();
                        a.panels.ws.picker = None;
                        a.ssh_dialog(Some(dir));
                        a.panels.ws.login_folder = folder;
                        a.status = "登录已失效，请重新认证".into();
                    }
                    Err(message) => b.error = message,
                    Ok((dir, rows)) => {
                        b.dir = dir.clone();
                        b.input = dir.path.clone();
                        b.query.clear();
                        b.rows = rows;
                        b.filter();
                    }
                }
            },
        );
    }
    pub(crate) fn auth_version(&self, owner: &str) -> u64 {
        self.panels
            .ws
            .auth_versions
            .get(owner)
            .copied()
            .unwrap_or_default()
    }
    fn update_server(&mut self, s: &Server) {
        let id = s.id();
        *self.panels.ws.auth_versions.entry(id.clone()).or_default() += 1;
        self.cfg.connections.retain(|c| c.id() != id);
        self.cfg.connections.insert(0, s.without_secret());
        self.cfg.connections.truncate(24);
        let update = |f: &mut File| {
            if f.server.as_ref().is_some_and(|c| c.id() == id) {
                f.server = Some(s.clone());
            }
        };
        for f in self
            .cfg
            .recent
            .iter_mut()
            .chain(&mut self.cfg.session)
            .chain(&mut self.cfg.roots)
            .chain(&mut self.panels.repo)
        {
            update(f)
        }
        if let Some(r) = &mut self.panels.ws.location {
            update(r);
        }
        if self
            .panels
            .repo
            .as_ref()
            .and_then(|f| f.server.as_ref())
            .is_some_and(|r| r.id() == id)
        {
            self.panels.git_epoch += 1;
            self.panels.repo = None;
            self.panels.changes.clear();
            self.panels.branch.clear();
        }
        for t in &mut self.tabs {
            if t.file.server.as_ref().is_some_and(|r| r.id() == id) {
                t.refresh_epoch += 1;
            }
            update(&mut t.file);
        }
        let prefix = format!("{}/", s.uri());
        self.loading.retain(|k, _| !k.starts_with(&prefix));
        self.panels.entries.retain(|k, _| !k.starts_with(&prefix));
        self.panels.expanded.retain(|k| !k.starts_with(&prefix));
        self.panels
            .ws
            .tickets
            .retain(|k, _| !k.starts_with(&prefix));
        self.panels
            .ws
            .failures
            .retain(|k, _| !k.starts_with(&prefix));
        self.panels.flat = None;
    }
    fn accept_dir(&mut self) {
        let Some(b) = self.panels.ws.picker.as_ref() else {
            return;
        };
        if b.loading || !b.error.is_empty() || b.input != b.dir.path || !b.folder {
            return;
        }
        let b = self.panels.ws.picker.take().unwrap();
        let id = b.dir.id();
        if b.login {
            self.update_server(b.dir.server.as_ref().unwrap());
        }
        self.cfg.collapsed_roots.remove(&id);
        self.register_root(b.dir);
        self.left = true;
        self.focus_mode = false;
        self.panels.expanded.insert(id.clone());
        self.panels.ws.tickets.remove(&id);
        self.panels.ws.failures.remove(&id);
        self.panels.entries.insert(id, b.rows);
        self.status.clear();
    }
    fn open_selected(&mut self, f: File) {
        if self.panels.ws.picker.take().is_some_and(|b| b.login) {
            self.update_server(f.server.as_ref().unwrap());
        }
        self.focus_mode = false;
        self.left = true;
        self.open(f);
    }
    pub(super) fn server_writing(&self, s: &Server) -> bool {
        let prefix = format!("{}/", s.uri());
        self.panels
            .git_busy
            .iter()
            .any(|id| id.starts_with(&prefix))
            || self
                .panels
                .mutations
                .iter()
                .any(|f| f.id().starts_with(&prefix))
            || self
                .tabs
                .iter()
                .any(|t| t.saving && t.file.id().starts_with(&prefix))
    }
    fn disconnect(&mut self, s: &Server) -> Result<(), String> {
        let key = s.id();
        let belongs = |f: &File| f.server.as_ref().is_some_and(|x| x.id() == key);
        let prefix = format!("{}/", s.uri());
        if self.server_writing(s) {
            return Err("有操作尚未完成，请稍后重试".into());
        }
        if self
            .tabs
            .iter()
            .any(|t| belongs(&t.file) && (t.saving || t.dirty()))
        {
            return Err("请先处理这台主机上尚未保存的文件".into());
        }
        let active = self.tabs.get(self.active).map(|t| t.id.clone());
        for t in self.tabs.iter().filter(|t| belongs(&t.file)) {
            self.cfg.positions.insert(t.id.clone(), t.offsets);
            self.cfg.source_lines.insert(t.id.clone(), t.source_line);
        }
        self.tabs.retain(|t| !belongs(&t.file));
        self.active = self
            .tabs
            .iter()
            .position(|t| Some(&t.id) == active.as_ref())
            .unwrap_or(0);
        self.cfg.roots.retain(|f| !belongs(f));
        self.cfg.session.retain(|f| !belongs(f));
        self.unrestored.retain(|id| !id.starts_with(&prefix));
        if self.cfg.active.starts_with(&prefix) {
            self.cfg.active.clear();
        }
        self.loading.retain(|id, _| !id.starts_with(&prefix));
        self.panels.drafts.retain(|id, _| !id.starts_with(&prefix));
        let remembered = std::mem::take(&mut self.cfg.connections);
        self.update_server(&s.without_secret());
        self.cfg.connections = remembered;
        self.panels.ws.live_dirs.remove(&key);
        self.panels.server = Server::default();
        self.panels.cancel_secret();
        self.media = Default::default();
        self.focus_mode = false;
        self.use_local();
        self.status = format!("已断开  {key}");
        Ok(())
    }
    fn preferred_dir(&self, s: &Server) -> Option<File> {
        let path = self
            .panels
            .ws
            .live_dirs
            .get(&s.id())
            .or_else(|| self.cfg.last_dirs.get(&s.id()))?;
        self.cfg
            .roots
            .iter()
            .find(|f| &f.path == path && f.server.as_ref().is_some_and(|r| r.id() == s.id()))
            .cloned()
    }
    pub(crate) fn location_menu(&mut self, ui: &mut Ui, compact: bool) {
        let p = colors(ui);
        let current = self
            .panels
            .ws
            .location
            .as_ref()
            .and_then(|f| f.server.clone());
        let (fg, bg, icon) = if current.is_some() {
            (p.green, p.mint, Icon::Server)
        } else {
            (p.accent, p.selected, Icon::Monitor)
        };
        let long = current
            .as_ref()
            .map_or_else(|| "本机".to_owned(), Server::id);
        let name = match &current {
            Some(_) if compact => "SSH".to_owned(),
            Some(s) if s.port == 22 => s.host.clone(),
            _ => long.clone(),
        };
        let font = strong(ui, 13.);
        let width = ui
            .painter()
            .layout_no_wrap(name.clone(), font.clone(), fg)
            .size()
            .x
            .min(151.)
            + 56.;
        let (r, response) = ui.allocate_exact_size(vec2(width, 31.), Sense::click());
        let popup = ui.make_persistent_id("location");
        let response = response
            .on_hover_text(format!("当前打开位置  {long}\n切换本机或 SSH 主机"))
            .on_hover_cursor(CursorIcon::PointingHand);
        if response.clicked() {
            ui.memory_mut(|m| m.toggle_popup(popup))
        }
        ui.painter().rect_filled(r, 8., bg);
        if response.hovered() || ui.memory(|m| m.is_popup_open(popup)) {
            ui.painter()
                .rect_stroke(r, 8., Stroke::new(1.0_f32, fg), StrokeKind::Inside);
        }
        glyph(ui.painter(), r.left_center() + vec2(17., 0.), 16., fg, icon);
        fit(
            ui,
            r.with_min_x(r.left() + 31.).with_max_x(r.right() - 21.),
            &name,
            font,
            fg,
        );
        glyph(
            ui.painter(),
            r.right_center() - vec2(13., 0.),
            13.,
            fg,
            Icon::Down,
        );
        popup_below_widget(
            ui,
            popup,
            &response,
            PopupCloseBehavior::CloseOnClickOutside,
            |ui| {
                ui.set_width(294.);
                ui.spacing_mut().item_spacing.y = 3.;
                label(ui, "打开位置");
                if file_row(
                    ui,
                    "本机",
                    Icon::Monitor,
                    current.is_none(),
                    -6.,
                    ui.available_width(),
                    None,
                )
                .clicked()
                {
                    self.use_local();
                    ui.memory_mut(|m| m.close_popup());
                }
                let mut seen = HashSet::new();
                let mut choices = vec![];
                for f in self
                    .cfg
                    .roots
                    .iter()
                    .chain(self.panels.ws.location.iter())
                    .rev()
                {
                    if let Some(s) = &f.server {
                        if seen.insert(s.id()) {
                            let last = self.preferred_dir(s).unwrap_or_else(|| f.clone());
                            choices.push((s.clone(), Some(last)))
                        }
                    }
                }
                for s in &self.cfg.connections {
                    if seen.insert(s.id()) {
                        choices.push((s.clone(), None))
                    }
                }
                ScrollArea::vertical()
                    .id_salt("hosts")
                    .max_height(202.)
                    .show(ui, |ui| {
                        for (s, f) in choices {
                            let on = current.as_ref().is_some_and(|c| c.id() == s.id());
                            let caption = if f.is_some() {
                                s.id()
                            } else {
                                format!("{}  ·  最近", s.id())
                            };
                            if file_row(
                                ui,
                                &caption,
                                Icon::Server,
                                on,
                                -6.,
                                ui.available_width(),
                                None,
                            )
                            .on_hover_text(s.id())
                            .clicked()
                            {
                                ui.memory_mut(|m| m.close_popup());
                                if let Some(f) = f {
                                    if self.cfg.roots.iter().any(|r| r.id() == f.id()) {
                                        self.root(f)
                                    } else {
                                        self.browse(f, true, false)
                                    }
                                } else {
                                    let path = self
                                        .cfg
                                        .last_dirs
                                        .get(&s.id())
                                        .cloned()
                                        .unwrap_or_default();
                                    self.ssh_dialog(Some(File {
                                        server: Some(s),
                                        path,
                                    }));
                                }
                            }
                        }
                    });
                ui.separator();
                if tool(ui, Icon::Plus, "连接 SSH 主机", false, "").clicked() {
                    self.ssh_dialog(None);
                    ui.memory_mut(|m| m.close_popup());
                }
                if let Some(s) = current {
                    if tool(ui, Icon::Refresh, "重新认证", false, "").clicked() {
                        self.ssh_dialog(self.panels.ws.location.clone());
                        ui.memory_mut(|m| m.close_popup());
                    }
                    if tool(
                        ui,
                        Icon::Exit,
                        "断开当前主机",
                        false,
                        "关闭这台主机的文件与工作区",
                    )
                    .clicked()
                    {
                        self.panels.ws.logout = Some(s.without_secret());
                        ui.memory_mut(|m| m.close_popup());
                    }
                }
            },
        );
    }
    pub(super) fn roots_ui(&mut self, ui: &mut Ui) {
        let p = colors(ui);
        let current = self.panels.ws.location.as_ref().map(File::id);
        let mut pick = None;
        let mut remove = None;
        let mut reauth = None;
        let roots = &self.cfg.roots;
        let mut area = ScrollArea::vertical()
            .auto_shrink([false, true])
            .max_height((ui.available_height() * 0.32).clamp(56., 176.))
            .id_salt("roots");
        let id = ui.make_persistent_id("root-selection");
        if ui.data(|d| d.get_temp::<u64>(id)) != Some(self.panels.ws.generation) {
            ui.data_mut(|d| d.insert_temp(id, self.panels.ws.generation));
            if let Some(i) = roots.iter().position(|r| Some(r.id()) == current) {
                area = area.vertical_scroll_offset((i as f32 * 54. - 48.).max(0.));
            }
        }
        area.show_rows(ui, 52., roots.len(), |ui, rows| {
            for i in rows {
                let f = &roots[i];
                let on = Some(f.id()) == current;
                let (r, _) =
                    ui.allocate_exact_size(vec2(ui.available_width(), 52.), Sense::hover());
                let close =
                    Rect::from_center_size(r.right_center() - vec2(16., 0.), vec2(22., 22.));
                let row = ui
                    .interact(
                        r.with_min_x(r.left() + 32.).with_max_x(close.left()),
                        ui.id().with(("root", i)),
                        Sense::click(),
                    )
                    .on_hover_cursor(CursorIcon::PointingHand)
                    .on_hover_text(f.id());
                let x = ui
                    .interact(close, row.id.with("remove"), Sense::click())
                    .on_hover_cursor(CursorIcon::PointingHand)
                    .on_hover_text("移出工作区，保留文件");
                let (fg, bg, icon) = if f.server.is_some() {
                    (p.green, p.mint, Icon::Server)
                } else {
                    (p.accent, p.selected, Icon::Monitor)
                };
                if on || row.hovered() || x.hovered() {
                    ui.painter()
                        .rect_filled(r, 8., if on { p.paper } else { p.hover });
                    if on {
                        ui.painter().rect_stroke(
                            r,
                            8.,
                            Stroke::new(1.0_f32, p.border),
                            StrokeKind::Inside,
                        );
                    }
                }
                let badge = Rect::from_center_size(r.left_center() + vec2(23., 0.), vec2(29., 29.));
                ui.painter().rect_filled(badge, 7., bg);
                let collapsed = self.cfg.collapsed_roots.contains(&f.id());
                let fold = ui
                    .interact(badge, row.id.with("fold"), Sense::click())
                    .on_hover_cursor(CursorIcon::PointingHand)
                    .on_hover_text(if collapsed {
                        "展开工作区"
                    } else {
                        "折叠文件树与 Git"
                    });
                glyph(
                    ui.painter(),
                    badge.center(),
                    17.,
                    fg,
                    if collapsed {
                        Icon::Chevron
                    } else if fold.hovered() {
                        Icon::Down
                    } else {
                        icon
                    },
                );
                if fold.clicked() {
                    if collapsed {
                        self.cfg.collapsed_roots.remove(&f.id());
                        pick = Some(f.clone());
                    } else {
                        self.cfg.collapsed_roots.insert(f.id());
                    }
                }
                let rr = r.with_min_x(r.left() + 45.).with_max_x(close.left() - 1.);
                fit(
                    ui,
                    rr.with_min_y(rr.top() + 4.).with_max_y(rr.center().y + 1.),
                    f.name(),
                    strong(ui, 13.5),
                    if on { p.ink } else { p.text },
                );
                let title = f
                    .server
                    .as_ref()
                    .map_or_else(|| format!("本机 · {}", f.path), Server::id);
                fit(
                    ui,
                    rr.with_min_y(rr.center().y - 1.)
                        .with_max_y(rr.bottom() - 4.),
                    &title,
                    FontId::proportional(11.5),
                    if on { fg } else { p.muted },
                );
                if x.hovered() || row.hovered() {
                    glyph(ui.painter(), close.center(), 15., p.muted, Icon::Close)
                } else if on {
                    glyph(ui.painter(), close.center(), 16., fg, Icon::Check)
                }
                if row.clicked() {
                    pick = Some(f.clone())
                }
                if x.clicked() {
                    remove = Some(f.clone())
                }
                row.context_menu(|ui| {
                    if ui.button("刷新并切换").clicked() {
                        pick = Some(f.clone());
                        ui.close_menu()
                    }
                    if f.server.is_some() && ui.button("重新连接 SSH").clicked() {
                        reauth = Some(f.clone());
                        ui.close_menu()
                    }
                    if ui.button("移出工作区").clicked() {
                        remove = Some(f.clone());
                        ui.close_menu()
                    }
                });
            }
        });
        if let Some(f) = pick {
            self.root(f)
        }
        if let Some(f) = remove {
            self.remove_root(&f)
        }
        if let Some(f) = reauth {
            self.ssh_dialog(Some(f))
        }
        ui.add_space(7.);
        ui.separator();
        ui.add_space(5.);
    }
    pub(super) fn remote_dialogs(&mut self, ctx: &Context) {
        if let Some(server) = self.panels.ws.logout.clone() {
            let mut confirm = false;
            let reply = modal(ctx, "logout").show(ctx, |ui| {
                ui.set_width(398.);
                dialog_heading(ui, Icon::Server, "断开 SSH 主机", &server.id());
                ui.label("将关闭这台主机的标签和工作区，清除本次登录凭据。最近连接会保留。");
                ui.add_space(8.);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if button(ui, "取消", true) {
                        self.panels.ws.logout = None
                    }
                    confirm = button(ui, "断开", false);
                });
            });
            if reply.should_close() || confirm {
                self.panels.ws.logout = None
            }
            if confirm {
                if let Err(e) = self.disconnect(&server) {
                    self.status = e
                }
            }
        }
        let Some(b) = &mut self.panels.ws.picker else {
            return;
        };
        let Some(server) = b.dir.server.as_ref().map(Server::id) else {
            return;
        };
        let mut navigate = None;
        let mut open = None;
        let mut cancel = false;
        let mut accept = false;
        let mut reauth = false;
        let dialog = modal(ctx, "remote-browser").show(ctx, |ui| {
            ui.set_width(572.);
            let p = colors(ui);
            ui.spacing_mut().item_spacing.y = 6.;
            dialog_heading(
                ui,
                Icon::Server,
                if b.folder {
                    "打开远程目录"
                } else {
                    "打开远程文件"
                },
                &server,
            );
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 4.;
                if tool(ui, Icon::Up, "", false, "上一级").clicked() {
                    navigate = Some(b.dir.parent().path)
                }
                if tool(ui, Icon::Home, "", false, "远程主目录").clicked() {
                    navigate = Some("~".to_owned())
                }
                let path = ui.add_enabled(
                    !b.loading,
                    field(&mut b.input, "远程绝对路径", 417.).id(Id::new(("remote-dir", b.ticket))),
                );
                if tool(ui, Icon::Arrow, "", false, "前往此路径   Enter").clicked()
                    || (path.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)))
                {
                    navigate = Some(b.input.clone());
                }
                if tool(ui, Icon::Refresh, "", false, "重新加载").clicked() {
                    navigate = Some(b.dir.path.clone());
                }
            });
            ui.horizontal(|ui| {
                let changed = ui
                    .add_enabled(
                        !b.loading,
                        field(&mut b.query, "按名称筛选", 394.)
                            .id(Id::new(("dir-filter", b.ticket))),
                    )
                    .changed();
                let hidden = ui.checkbox(&mut b.hidden, "显示隐藏项").changed();
                if changed || hidden {
                    b.filter()
                }
            });
            let h = (ctx.screen_rect().height() - 338.).clamp(145., 335.);
            Frame::NONE
                .fill(p.side)
                .corner_radius(9)
                .stroke(Stroke::new(1.0_f32, p.border))
                .inner_margin(6)
                .show(ui, |ui| {
                    ui.set_width(558.);
                    ui.set_height(h);
                    if b.loading {
                        ui.vertical_centered(|ui| {
                            ui.add_space(h * 0.32);
                            ui.spinner();
                            ui.label("正在读取远程目录…");
                        });
                    } else if !b.error.is_empty() {
                        ui.add_space(6.);
                        ui.label(
                            RichText::new("无法打开远程目录")
                                .font(strong(ui, 14.))
                                .color(p.red),
                        );
                        ScrollArea::vertical()
                            .id_salt("remote-error")
                            .max_height(h - 80.)
                            .show(ui, |ui| {
                                ui.label(&b.error);
                            });
                        ui.horizontal(|ui| {
                            if button(ui, "重试", false) {
                                navigate = Some(b.input.clone())
                            }
                            if button(ui, "重新认证", false) {
                                reauth = true;
                            }
                        });
                    } else if b.input != b.dir.path {
                        ui.vertical_centered(|ui| {
                            ui.add_space(h * 0.36);
                            ui.label("按 Enter 前往输入的目录");
                            if ui.link("返回当前目录").clicked() {
                                b.input = b.dir.path.clone();
                            }
                        });
                    } else if b.matches.is_empty() {
                        ui.vertical_centered(|ui| {
                            ui.add_space(h * 0.4);
                            ui.label(
                                RichText::new(if !b.query.is_empty() {
                                    "未找到匹配项"
                                } else if b.folder {
                                    "没有可见子目录，可直接打开当前目录"
                                } else {
                                    "没有可见文件"
                                })
                                .color(p.muted),
                            );
                        });
                    } else {
                        ui.spacing_mut().item_spacing.y = 2.;
                        let mut area = ScrollArea::vertical()
                            .id_salt(("browse", b.ticket))
                            .max_height(h)
                            .auto_shrink([false, false]);
                        let key = Id::new(("picker-filter", b.ticket));
                        let filter = Id::new((&b.query, b.hidden));
                        if ui.data(|d| d.get_temp::<Id>(key)) != Some(filter) {
                            area = area.vertical_scroll_offset(0.);
                            ui.data_mut(|d| d.insert_temp(key, filter));
                        }
                        area.show_rows(ui, 32., b.matches.len(), |ui, range| {
                            for &pos in &b.matches[range] {
                                let item = &b.rows[pos];
                                let r = file_row(
                                    ui,
                                    item.file.name(),
                                    if item.dir {
                                        Icon::Folder
                                    } else {
                                        file_icon(item.file.name())
                                    },
                                    false,
                                    -6.,
                                    ui.available_width(),
                                    None,
                                )
                                .on_hover_text(&item.file.path);
                                if item.dir {
                                    glyph(
                                        ui.painter(),
                                        r.rect.right_center() - vec2(13., 0.),
                                        14.,
                                        p.muted,
                                        Icon::Chevron,
                                    )
                                }
                                if r.clicked() {
                                    if item.dir {
                                        navigate = Some(item.file.path.clone())
                                    } else {
                                        open = Some(item.file.clone())
                                    }
                                }
                            }
                        });
                    }
                });
            ui.add_space(4.);
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(if b.folder {
                        "进入目录后，点击右侧按钮确认"
                    } else {
                        "点击文件打开，点击目录进入"
                    })
                    .size(12.5)
                    .color(p.muted),
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let pending = b.input != b.dir.path || !b.error.is_empty();
                    if pending || b.folder {
                        ui.add_enabled_ui(!b.loading, |ui| {
                            if button(ui, if pending { "前往" } else { "打开此目录" }, true)
                            {
                                if pending {
                                    navigate = Some(b.input.clone())
                                } else {
                                    accept = true
                                }
                            }
                        });
                    }
                    cancel = button(ui, "取消", false);
                });
            });
        });
        if cancel || dialog.should_close() {
            self.panels.ws.picker = None
        } else if reauth {
            let mut f = b.dir.clone();
            f.path = b.input.clone();
            let folder = b.folder;
            self.panels.ws.picker = None;
            self.ssh_dialog(Some(f));
            self.panels.ws.login_folder = folder;
        } else if let Some(path) = navigate {
            self.visit(path)
        } else if let Some(f) = open {
            self.open_selected(f)
        } else if accept {
            self.accept_dir()
        }
    }
}

#[cfg(test)]
#[path = "../tests/unit/workspace_refresh_suite.rs"]
mod refresh_suite;
#[cfg(test)]
#[path = "../tests/unit/workspace.rs"]
mod tests;
