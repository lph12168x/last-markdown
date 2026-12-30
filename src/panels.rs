#[path = "workspace.rs"]
mod workspace;
use crate::{
    app::App,
    backend::{Entry, File, Server},
    design::*,
    view::{Mode, Tab},
};
use eframe::egui::*;
use std::collections::{HashMap, HashSet};

const PALETTE_HEIGHT: f32 = 66.;

fn palette_picker(ui: &mut Ui, cfg: &mut crate::settings::Settings) {
    let dark = ui.ctx().theme() == Theme::Dark;
    let selected = selected_palette(cfg, dark);
    let options = palettes(dark);
    let gap = 8.;
    let width = (ui.available_width() + gap) / options.len() as f32 - gap;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = gap;
        for option in options {
            let p = option.colors;
            let active = selected.id == option.id;
            let (r, response) = ui.allocate_exact_size(vec2(width, PALETTE_HEIGHT), Sense::click());
            response.widget_info(|| {
                WidgetInfo::selected(WidgetType::SelectableLabel, true, active, option.name)
            });
            let hot = response.hovered() || response.has_focus();
            let painter = ui.painter();
            let stroke = if active {
                Stroke::new(2.0_f32, p.accent)
            } else if hot {
                Stroke::new(1.5_f32, p.accent)
            } else {
                Stroke::new(1.0_f32, p.border)
            };
            painter.rect(r, 9., p.paper, stroke, StrokeKind::Inside);
            let origin = r.min + vec2(12., 8.);
            painter.text(origin, Align2::LEFT_TOP, "Aa", strong(ui, 19.), p.ink);
            let at = origin + vec2(32., 8.);
            for (dy, length, color) in [(0., 25., p.accent), (6., 17., p.muted)] {
                painter.rect_filled(
                    Rect::from_min_size(at + vec2(0., dy), vec2(length, 2.5)),
                    1.,
                    color,
                );
            }
            painter.text(
                r.left_bottom() + vec2(12., -9.),
                Align2::LEFT_BOTTOM,
                option.name,
                strong(ui, 13.),
                p.text,
            );
            if active {
                let pos = r.right_bottom() - vec2(17., 17.);
                painter.circle_filled(pos, 8., p.accent);
                glyph(painter, pos, 12., p.paper, Icon::Check);
            }
            if response.on_hover_cursor(CursorIcon::PointingHand).clicked() && !active {
                let id = if dark {
                    &mut cfg.dark_palette
                } else {
                    &mut cfg.light_palette
                };
                option.id.clone_into(id);
                apply_theme(ui.ctx(), cfg);
            }
        }
    });
}

#[derive(Clone, Copy, PartialEq)]
enum Action {
    File,
    Dir,
    Rename,
    Remove,
}
struct Prompt {
    file: File,
    dir: bool,
    op: Action,
    name: String,
}
#[derive(Default)]
struct GitInput {
    message: String,
    to_branch: String,
}
#[derive(Default)]
pub struct Panels {
    pub(crate) ws: workspace::Workspace,
    pub settings: bool,
    history_tab: usize,
    ssh: bool,
    server: Server,
    path: String,
    flat: Option<std::sync::Arc<Vec<(File, bool, usize)>>>,
    entries: HashMap<String, Vec<Entry>>,
    expanded: HashSet<String>,
    prompt: Option<Prompt>,
    reveal: Option<String>,
    repo: Option<File>,
    git: git_ui::Browser,
    changes: Vec<(String, String, bool)>,
    git_epoch: u64,
    drafts: HashMap<String, GitInput>,
    git_busy: HashSet<String>,
    mutations: Vec<File>,
    secret_session: u64,
    branch: String,
}
impl Panels {
    pub(crate) fn writing(&self) -> bool {
        !self.mutations.is_empty() || !self.git_busy.is_empty()
    }
    fn invalidate_tree(&mut self, root: &File) {
        self.entries.retain(|k, _| !root.contains_id(k));
        self.expanded.retain(|k| !root.contains_id(k));
        self.ws.tickets.retain(|k, _| !root.contains_id(k));
        self.ws.failures.retain(|k, _| !root.contains_id(k));
        if self.reveal.as_ref().is_some_and(|id| root.contains_id(id)) {
            self.reveal = None;
        }
        self.flat = None;
    }
    pub fn locked(&self, file: &File) -> bool {
        let id = file.id();
        self.mutations.iter().any(|r| r.contains_id(&id))
    }
    fn selected(&self, id: &str, epoch: u64) -> bool {
        self.git_epoch == epoch && self.repo.as_ref().is_some_and(|r| r.id() == id)
    }
    fn cancel_secret(&mut self) {
        self.server.secret.clear();
        self.secret_session += 1;
    }

    pub fn modal(&self) -> bool {
        self.ssh
            || self.settings
            || self.prompt.is_some()
            || self.ws.picker.is_some()
            || self.ws.logout.is_some()
    }
    fn rows(&self, f: &File, dir: bool, depth: usize, out: &mut Vec<(File, bool, usize)>) {
        out.push((f.clone(), dir, depth));
        if dir && self.expanded.contains(&f.id()) {
            if let Some(list) = self.entries.get(&f.id()) {
                for e in list {
                    self.rows(&e.file, e.dir, depth + 1, out)
                }
            }
        }
    }
}
fn within(f: &File, root: &File) -> bool {
    root.contains_id(&f.id())
}
#[path = "git_ui.rs"]
mod git_ui;
pub(crate) use git_ui::diff_layout;
impl App {
    fn refresh_expanded(&mut self, root: &File) {
        let mut rows = Vec::new();
        self.panels.rows(root, true, 0, &mut rows);
        for (dir, is_dir, _) in rows {
            if is_dir && (dir.id() == root.id() || self.panels.expanded.contains(&dir.id())) {
                self.list(dir, true);
            }
        }
    }
    fn list(&mut self, f: File, refresh: bool) {
        let id = f.id();
        self.panels.flat = None;
        self.panels.expanded.insert(id.clone());
        if !refresh
            && (self.panels.entries.contains_key(&id) || self.panels.ws.tickets.contains_key(&id))
        {
            return;
        }
        self.panels.ws.failures.remove(&id);
        self.panels.ws.serial += 1;
        let ticket = self.panels.ws.serial;
        self.panels.ws.tickets.insert(id.clone(), ticket);
        self.job(
            move || Ok((f.list(), f)),
            move |a, (result, dir)| {
                if a.panels.ws.tickets.get(&id) != Some(&ticket) {
                    return;
                }
                a.panels.ws.tickets.remove(&id);
                a.panels.flat = None;
                match result {
                    Ok(rows) => {
                        a.panels.entries.insert(id, rows);
                    }
                    Err(e) => {
                        a.panels.entries.remove(&id);
                        a.panels.expanded.remove(&id);
                        a.panels.ws.failures.insert(id.clone(), e.clone());
                        if a.panels
                            .ws
                            .location
                            .as_ref()
                            .is_some_and(|r| r.contains_id(&id))
                        {
                            if dir.server.is_some()
                                && crate::backend::needs_auth(&e)
                                && !a.panels.modal()
                            {
                                a.ssh_dialog(Some(dir));
                            }
                            a.status = e;
                        }
                    }
                }
            },
        );
    }
    pub fn reveal(&mut self, f: &File) {
        let Some(root) = self.selected_root().filter(|r| within(f, r)) else {
            return;
        };
        let mut dir = f.parent();
        for _ in 0..64 {
            if !within(&dir, &root) {
                break;
            }
            self.list(dir.clone(), false);
            if dir.id() == root.id() {
                break;
            }
            let p = dir.parent();
            if p.id() == dir.id() {
                break;
            }
            dir = p;
        }
        self.panels.reveal = Some(f.id());
    }
    pub fn ssh_dialog(&mut self, f: Option<File>) {
        self.panels.server = f.as_ref().and_then(|r| r.server.clone()).unwrap_or(Server {
            port: 22,
            ..Default::default()
        });
        self.panels.cancel_secret();
        self.panels.path = f.map(|r| r.path).unwrap_or_default();
        self.panels.ws.login_folder = true;
        self.panels.ssh = true;
    }
    fn connect(&mut self) {
        let mut s = self.panels.server.clone();
        s.host = s.host.trim().into();
        s.user = s.user.trim().into();
        let mut path = self.panels.path.trim().trim_end_matches('/').to_owned();
        if self.panels.path.trim() == "/" {
            path = "/".into()
        }
        if self.server_writing(&s) {
            self.status = "请等待该主机的写入完成后再连接".into();
            return;
        }
        self.panels.ssh = false;
        self.panels.cancel_secret();
        self.status.clear();
        self.browse(
            File {
                server: Some(s),
                path,
            },
            self.panels.ws.login_folder,
            true,
        );
    }
    fn edit_file(&mut self, p: Prompt) {
        let Prompt {
            file,
            dir,
            op,
            name,
        } = p;
        if op != Action::Remove
            && (name.trim().is_empty()
                || name.contains(['\\', '/', '\0'])
                || name == "."
                || name == "..")
        {
            self.status = "名称无效".into();
            return;
        }
        let parent = if matches!(op, Action::File | Action::Dir) {
            file.clone()
        } else {
            file.parent()
        };
        let dest = parent.child(&name);
        if matches!(op, Action::Rename | Action::Remove)
            && self.cfg.roots.iter().any(|r| within(r, &file))
        {
            self.status = "请先移出受影响的工作区目录".into();
            return;
        }
        let affected = match op {
            Action::Rename => vec![file.clone(), dest.clone()],
            Action::Remove => vec![file.clone()],
            _ => vec![dest.clone()],
        };
        let rename_open = op == Action::Rename
            && !dir
            && file.id() != dest.id()
            && crate::media::picture(&file.path) == crate::media::picture(&dest.path);
        if affected.iter().any(|f| {
            self.tabs.iter().any(|t| {
                within(&t.file, f)
                    && !(rename_open && t.id == file.id() && !t.dirty() && !t.saving && !t.readonly)
            }) || self.loading.keys().any(|id| f.contains_id(id))
                || self
                    .panels
                    .mutations
                    .iter()
                    .any(|m| within(m, f) || within(f, m))
        }) {
            self.status = "相关文件正在打开、编辑或操作中，请先关闭".into();
            return;
        }
        let navigation = (self.panels.ws.intent, self.navigation_epoch);
        self.panels.mutations.extend(affected.iter().cloned());
        self.job(
            move || {
                let result = match op {
                    Action::Remove => file.remove(dir),
                    Action::Rename => file.rename(&dest),
                    _ => dest.create(op == Action::Dir),
                };
                Ok((result, parent, dest))
            },
            move |a, (result, parent, dest)| {
                a.panels
                    .mutations
                    .retain(|m| !affected.iter().any(|f| f.id() == m.id()));
                if let Err(e) = result {
                    a.status = e;
                    return;
                }
                if rename_open {
                    let old = affected[0].id();
                    let new = dest.id();
                    for tab in a.tabs.iter_mut().filter(|t| t.id == old) {
                        tab.file = dest.clone();
                        tab.id = new.clone();
                        tab.stamp = dest.stamp();
                        tab.refresh_epoch += 1;
                    }
                    if a.cfg.active == old {
                        a.cfg.active = new.clone();
                    }
                    if let Some(p) = a.cfg.positions.remove(&old) {
                        a.cfg.positions.insert(new.clone(), p);
                    }
                    if let Some(line) = a.cfg.source_lines.remove(&old) {
                        a.cfg.source_lines.insert(new.clone(), line);
                    }
                    for collection in [&mut a.cfg.session, &mut a.cfg.recent] {
                        collection.retain(|f| f.id() != new);
                        for f in collection.iter_mut().filter(|f| f.id() == old) {
                            *f = dest.clone();
                        }
                    }
                    if a.tabs.get(a.active).is_some_and(|t| t.id == new) {
                        a.reveal(&dest);
                    }
                }
                for file in &affected {
                    a.panels.invalidate_tree(file);
                }
                if a.cfg.roots.iter().any(|r| within(&parent, r)) {
                    a.list(parent, true);
                }
                if op == Action::File && navigation == (a.panels.ws.intent, a.navigation_epoch) {
                    a.open_pinned(dest)
                }
            },
        );
    }

    fn loose_files(&mut self, ui: &mut Ui) {
        let p = colors(ui);
        let cw = ui.available_width();
        ui.add_space(6.);
        ui.horizontal(|ui| {
            ui.add_space(3.);
            ui.label(
                RichText::new("已打开")
                    .font(strong(ui, 12.5))
                    .color(p.muted),
            );
            ui.label(
                RichText::new(self.tabs.len().to_string())
                    .size(12.)
                    .color(p.muted),
            );
        });
        ui.add_space(5.);
        let mut focus = None;
        ScrollArea::vertical()
            .id_salt("open-files")
            .max_height((ui.available_height() * 0.4).max(62.))
            .show(ui, |ui| {
                for (i, t) in self.tabs.iter().enumerate() {
                    if file_row(
                        ui,
                        t.file.name(),
                        file_icon(t.file.name()),
                        i == self.active,
                        -7.,
                        cw,
                        None,
                    )
                    .on_hover_text(&t.id)
                    .clicked()
                    {
                        focus = Some(i)
                    }
                }
            });
        if let Some(i) = focus {
            self.activate(i)
        }
        ui.add_space(16.);
        if let Some(t) = self
            .tabs
            .get(self.active)
            .filter(|t| !t.readonly || t.image)
        {
            let f = t.file.parent();
            ui.horizontal(|ui| {
                ui.add_space(3.);
                ui.label(
                    RichText::new("当前文件所在目录")
                        .font(strong(ui, 12.5))
                        .color(p.muted),
                );
            });
            ui.add_space(6.);
            let (r, resp) = ui.allocate_exact_size(vec2(cw, 76.), Sense::click());
            ui.painter().rect(
                r,
                9.,
                p.paper,
                Stroke::new(1.0f32, if resp.hovered() { p.accent } else { p.border }),
                StrokeKind::Inside,
            );
            glyph(
                ui.painter(),
                r.min + vec2(19., 21.),
                17.,
                if f.server.is_some() { p.green } else { p.gold },
                if f.server.is_some() {
                    Icon::Server
                } else {
                    Icon::Folder
                },
            );
            fit(
                ui,
                r.shrink2(vec2(9., 0.))
                    .with_min_x(r.left() + 34.)
                    .with_max_y(r.top() + 42.),
                f.name(),
                strong(ui, 13.5),
                p.ink,
            );
            fit(
                ui,
                r.with_min_y(r.top() + 33.)
                    .with_max_y(r.bottom() - 6.)
                    .with_min_x(r.left() + 13.),
                "在工作区中打开",
                FontId::proportional(13.),
                p.accent,
            );
            glyph(
                ui.painter(),
                r.right_bottom() - vec2(18., 24.),
                15.,
                p.accent,
                Icon::Arrow,
            );
            if resp
                .on_hover_cursor(CursorIcon::PointingHand)
                .on_hover_text(f.id())
                .clicked()
            {
                self.root(f)
            }
        }
        let list = self
            .cfg
            .recent
            .iter()
            .filter(|f| !self.tabs.iter().any(|t| t.id == f.id()))
            .take(10)
            .cloned()
            .collect::<Vec<_>>();
        if !list.is_empty() {
            ui.add_space(17.);
            ui.horizontal(|ui| {
                ui.add_space(3.);
                ui.label(
                    RichText::new("最近打开")
                        .font(strong(ui, 12.5))
                        .color(p.muted),
                );
            });
            ui.add_space(5.);
            ScrollArea::vertical().id_salt("quick").show(ui, |ui| {
                for f in list {
                    if file_row(ui, f.name(), file_icon(f.name()), false, -7., cw, None)
                        .on_hover_text(f.id())
                        .clicked()
                    {
                        self.open(f)
                    }
                }
            });
        }
    }
    pub fn sidebar(&mut self, ui: &mut Ui) {
        let r = Rect::from_min_size(ui.next_widget_position(), vec2(ui.available_width(), 44.));
        ui.spacing_mut().item_spacing.y = 0.;
        bar(ui, 44., 12., |ui| {
            section(ui, Icon::Files, "工作区", 0);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if tool(ui, Icon::Plus, "", false, "添加目录   Ctrl + O").clicked() {
                    self.pick(true)
                }
                if tool(ui, Icon::Server, "", false, "连接远程工作区").clicked() {
                    self.ssh_dialog(None)
                }
            });
        });
        rule(ui, r);
        Frame::NONE
            .inner_margin(Margin::symmetric(9, 9))
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 2.;
                if !self.cfg.roots.is_empty() {
                    self.roots_ui(ui);
                }
                if let Some(root) = self.selected_root() {
                    if let Some(e) = self.panels.ws.failures.get(&root.id()) {
                        let e = e.clone();
                        ui.add(
                            Label::new(RichText::new("目录读取失败").color(colors(ui).red))
                                .truncate(),
                        )
                        .on_hover_text(e);
                        if tool(ui, Icon::Refresh, "重试", false, "").clicked() {
                            self.list(root.clone(), true);
                        }
                        if root.server.is_some()
                            && tool(ui, Icon::Server, "重新认证", false, "").clicked()
                        {
                            self.ssh_dialog(Some(root.clone()));
                        }
                    }
                    if !self.cfg.collapsed_roots.contains(&root.id()) {
                        self.tree(ui, root)
                    }
                } else {
                    if tool(
                        ui,
                        Icon::Folder,
                        if self.is_remote() {
                            "打开远程目录"
                        } else {
                            "打开本地目录"
                        },
                        true,
                        "",
                    )
                    .clicked()
                    {
                        self.pick(true)
                    }
                    if !self.tabs.is_empty() {
                        self.loose_files(ui)
                    }
                }
            });
    }
    fn tree(&mut self, ui: &mut Ui, root: File) {
        let rebuilt = self.panels.flat.is_none();
        let rows = match self.panels.flat.clone() {
            Some(rows) => rows,
            None => {
                let mut rows = vec![];
                self.panels.rows(&root, true, 0, &mut rows);
                let rows = std::sync::Arc::new(rows);
                self.panels.flat = Some(rows.clone());
                rows
            }
        };
        let height = if self.panels.repo.is_some() {
            let available = ui.available_height();
            let git = if self.cfg.git_height > 0. {
                self.cfg.git_height
            } else {
                available * 0.45
            };
            (available - git.clamp(120., 480.) - 9.).max(42.)
        } else {
            (ui.available_height() - 36.).max(32.)
        };
        let tree = ("tree", root.id());
        let mut area = ScrollArea::vertical()
            .id_salt(&tree)
            .max_height(height)
            .auto_shrink([false, false]);
        if let Some(idx) = self
            .panels
            .reveal
            .as_ref()
            .filter(|_| rebuilt)
            .and_then(|id| rows.iter().position(|(f, _, _)| f.id() == *id))
        {
            let stride = 32. + ui.spacing().item_spacing.y;
            // Keep the row under the pointer between the two clicks of a
            // double-click. Only scroll for a document outside this viewport.
            let area_id = ui.make_persistent_id(Id::new(&tree));
            let y = scroll_area::State::load(ui.ctx(), area_id)
                .unwrap_or_default()
                .offset
                .y;
            let top = idx as f32 * stride;
            if top + 32. <= y || top >= y + height {
                let first_row = idx.saturating_sub((height / (2. * stride)).round() as usize);
                area = area.vertical_scroll_offset(first_row as f32 * stride);
            }
            self.panels.reveal = None;
        }
        area.show_rows(ui, 32., rows.len(), |ui, range| {
            for (f, dir, depth) in &rows[range] {
                let id = f.id();
                let expanded = self.panels.expanded.contains(&id);
                let root = *depth == 0;
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 2.;
                    let active = self.tabs.get(self.active).is_some_and(|t| t.id == id);
                    let icon = if root && f.server.is_some() {
                        Icon::Server
                    } else if *dir {
                        Icon::Folder
                    } else {
                        file_icon(f.name())
                    };
                    let w = ui.available_width() - if root { 34. } else { 0. };
                    let inset = (depth.saturating_sub(1) as f32 * 13.).min((w - 95.).max(0.));
                    let r = file_row(
                        ui,
                        if root { "文件浏览" } else { f.name() },
                        icon,
                        active,
                        inset,
                        w,
                        dir.then_some(expanded),
                    )
                    .on_hover_text(&id);
                    if self.panels.ws.tickets.contains_key(&id) {
                        ui.put(
                            Rect::from_center_size(
                                r.rect.right_center() - vec2(10., 0.),
                                vec2(12., 12.),
                            ),
                            Spinner::new().size(12.),
                        );
                    }
                    if r.clicked() {
                        if !dir {
                            if file_double_click(&r, &id) {
                                self.open_pinned(f.clone())
                            } else {
                                self.open(f.clone())
                            }
                        } else if expanded {
                            self.panels.flat = None;
                            self.panels.expanded.remove(&id);
                        } else {
                            self.list(f.clone(), false)
                        }
                    }
                    r.context_menu(|ui| {
                        if *dir {
                            if ui.button("刷新已展开目录").clicked() {
                                self.refresh_expanded(f);
                                ui.close_menu()
                            }
                            for (op, title) in
                                [(Action::File, "新建文件"), (Action::Dir, "新建目录")]
                            {
                                if ui.button(title).clicked() {
                                    self.panels.prompt = Some(Prompt {
                                        op,
                                        file: f.clone(),
                                        dir: *dir,
                                        name: String::new(),
                                    });
                                    ui.close_menu()
                                }
                            }
                            if ui.button("Git").clicked() {
                                self.git_status(f.clone());
                                ui.close_menu()
                            }
                        }
                        if root {
                            if f.server.is_some() && ui.button("重新连接 SSH").clicked() {
                                self.ssh_dialog(Some(f.clone()));
                                ui.close_menu()
                            }
                            if ui.button("移出工作区").clicked() {
                                self.remove_root(f);
                                ui.close_menu()
                            }
                        } else {
                            for (op, title) in
                                [(Action::Rename, "重命名"), (Action::Remove, "删除")]
                            {
                                if ui.button(title).clicked() {
                                    self.panels.prompt = Some(Prompt {
                                        op,
                                        file: f.clone(),
                                        dir: *dir,
                                        name: f.name().to_owned(),
                                    });
                                    ui.close_menu()
                                }
                            }
                        }
                    });
                    if root
                        && tool(
                            ui,
                            Icon::Branch,
                            "",
                            self.panels.repo.as_ref().is_some_and(|r| r.id() == id),
                            "Git 仓库",
                        )
                        .clicked()
                    {
                        self.git_status(f.clone())
                    }
                });
            }
        });
        if self.panels.repo.is_some() {
            let (r, drag) = ui.allocate_exact_size(vec2(ui.available_width(), 8.), Sense::drag());
            let drag = drag
                .on_hover_cursor(CursorIcon::ResizeVertical)
                .on_hover_text("拖动调整 Git 面板高度");
            ui.painter().rect_filled(
                Rect::from_center_size(r.center(), vec2(40., 3.)),
                2.,
                if drag.hovered() {
                    colors(ui).accent
                } else {
                    colors(ui).border
                },
            );
            if drag.dragged() {
                if let Some(pos) = drag.interact_pointer_pos() {
                    self.cfg.git_height = (ui.max_rect().bottom() - pos.y).clamp(120., 480.);
                }
            }
        }
        self.git_bar(ui, &root);
    }

    fn git_op(&mut self, root: File, cmd: Vec<String>) {
        let id = root.id();
        let epoch = self.panels.git_epoch;
        if !self.panels.selected(&id, epoch) || self.panels.git_busy.contains(&id) {
            return;
        }
        let owner = root.server.as_ref().map(Server::id).unwrap_or_default();
        let version = self.auth_version(&owner);
        let switch = cmd[0] == "switch";
        let commit = cmd[0] == "commit";
        if switch {
            if self
                .tabs
                .iter()
                .any(|t| within(&t.file, &root) && (t.dirty() || t.saving))
                || self.loading.keys().any(|x| root.contains_id(x))
                || self
                    .panels
                    .mutations
                    .iter()
                    .any(|x| within(x, &root) || within(&root, x))
            {
                self.status = "请先保存修改并等待文件操作完成".into();
                return;
            }
            for t in self.tabs.iter_mut().filter(|t| within(&t.file, &root)) {
                // Invalidate reads started before the checkout, including slow remote F5s.
                t.refresh_epoch += 1;
            }
            self.panels.mutations.push(root.clone());
        }
        self.panels.git_busy.insert(id.clone());
        self.job(
            move || {
                let result = root.git(&cmd.iter().map(String::as_str).collect::<Vec<_>>());
                Ok((root, result))
            },
            move |a, (root, result)| {
                a.panels.git_busy.remove(&id);
                if a.auth_version(&owner) != version {
                    a.panels.mutations.retain(|f| f.id() != id);
                    if let Err(e) = result {
                        a.status = e
                    }
                    return;
                }
                if switch {
                    a.panels.mutations.retain(|m| m.id() != id);
                    if result.is_ok() {
                        a.refresh_branch(&root);
                        let dirs: Vec<_> = a
                            .cfg
                            .roots
                            .iter()
                            .filter(|d| within(d, &root) || within(&root, d))
                            .cloned()
                            .collect();
                        a.panels.invalidate_tree(&root);
                        for d in dirs {
                            a.list(d, true)
                        }
                        if let Some(t) = a.tabs.get(a.active).filter(|t| within(&t.file, &root)) {
                            a.reveal(&t.file.clone());
                        }
                    }
                }
                if commit && result.is_ok() {
                    a.panels
                        .drafts
                        .entry(id.clone())
                        .or_default()
                        .message
                        .clear();
                }
                if a.panels.selected(&id, epoch) {
                    a.status = result.unwrap_or_else(|e| e);
                    a.refresh_repo(root)
                } else if a.panels.repo.as_ref().is_some_and(|r| r.id() == id) {
                    a.refresh_repo(root)
                } else if let Err(e) = result {
                    a.status = format!("{id}  {e}")
                }
            },
        );
    }
    pub fn dialogs(&mut self, ctx: &Context) {
        self.remote_dialogs(ctx);
        if self.panels.ssh {
            modal(ctx, "ssh").show(ctx, |ui| {
                ui.set_width(470.);
                let c = colors(ui);
                ui.spacing_mut().item_spacing.y = 6.;
                dialog_heading(
                    ui,
                    Icon::Server,
                    "连接 SSH 工作区",
                    "通过系统 OpenSSH 浏览和编辑远程文件",
                );
                if !self.cfg.connections.is_empty() {
                    ui.menu_button("最近连接", |ui| {
                        for c in &self.cfg.connections {
                            if ui.button(c.id()).clicked() {
                                self.panels.cancel_secret();
                                self.panels.server = c.without_secret();
                                self.panels.path =
                                    self.cfg.last_dirs.get(&c.id()).cloned().unwrap_or_default();
                                ui.close_menu()
                            }
                        }
                    });
                    ui.add_space(3.);
                }
                let p = &mut self.panels;
                if matches!(p.server.auth.as_str(), "agent" | "password") {
                    p.server.key.clear();
                }
                let identity = (
                    p.server.id(),
                    p.server.key.clone(),
                    p.server.auth.clone(),
                    p.server.sftp_only,
                );
                ui.horizontal(|ui| {
                    label(ui, "认证");
                    for (v, name) in [
                        ("", "自动"),
                        ("password", "密码"),
                        ("key", "私钥"),
                        ("agent", "代理"),
                    ] {
                        if ui.selectable_label(p.server.auth == v, name).clicked() {
                            p.server.auth = v.into();
                            if matches!(v, "agent" | "password") {
                                p.server.key.clear();
                            }
                        }
                    }
                    ui.separator();
                    ui.checkbox(&mut p.server.sftp_only, "仅 SFTP")
                        .on_hover_text("无需远端 Shell，无法执行 Git 命令");
                });
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 14.;
                    ui.vertical(|ui| {
                        ui.set_width(346.);
                        label(ui, "主机 / IP");
                        ui.add(
                            field(&mut p.server.host, "主机名或 IP 地址", 346.).text_color(c.ink),
                        );
                    });
                    ui.vertical(|ui| {
                        ui.set_width(110.);
                        label(ui, "端口");
                        ui.add_sized(
                            [110., 35.],
                            DragValue::new(&mut p.server.port).range(1..=65535),
                        );
                    });
                });
                ui.add_space(3.);
                ui.add_enabled_ui(
                    !matches!(p.server.auth.as_str(), "password" | "agent"),
                    |ui| {
                        label(
                            ui,
                            if p.server.auth == "key" {
                                "私钥文件"
                            } else {
                                "私钥文件（可选）"
                            },
                        );
                        ui.horizontal(|ui| {
                            ui.add(field(
                                &mut p.server.key,
                                if p.server.auth == "key" {
                                    "选择私钥文件"
                                } else {
                                    "留空使用默认密钥或 SSH 代理"
                                },
                                376.,
                            ));
                            if button(ui, "浏览", false) {
                                if let Some(path) = rfd::FileDialog::new().pick_file() {
                                    p.server.key = path.to_string_lossy().into_owned()
                                }
                            }
                        });
                    },
                );
                ui.add_space(3.);
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 14.;
                    ui.vertical(|ui| {
                        ui.set_width(228.);
                        label(ui, "用户名");
                        ui.add(field(&mut p.server.user, "远程用户名", 228.));
                    });
                    if identity
                        != (
                            p.server.id(),
                            p.server.key.clone(),
                            p.server.auth.clone(),
                            p.server.sftp_only,
                        )
                    {
                        p.cancel_secret()
                    }
                    ui.vertical(|ui| {
                        ui.set_width(228.);
                        label(
                            ui,
                            if p.server.key.is_empty() {
                                if p.server.auth == "password" {
                                    "登录密码（必填）"
                                } else {
                                    "登录密码（可选）"
                                }
                            } else {
                                "私钥口令（可选）"
                            },
                        );
                        ui.add(
                            field(
                                &mut p.server.secret,
                                if p.server.auth == "agent" {
                                    "通过 SSH 代理认证"
                                } else {
                                    "仅用于本次会话"
                                },
                                228.,
                            )
                            .interactive(p.server.auth != "agent")
                            .id(Id::new(("ssh-secret", p.secret_session)))
                            .password(true),
                        );
                    });
                });
                ui.add_space(3.);
                label(ui, "起始目录");
                ui.add(field(&mut p.path, "留空打开用户主目录", 470.));
                let valid = !p.server.host.trim().is_empty()
                    && !p.server.user.trim().is_empty()
                    && (p.server.auth != "key" || !p.server.key.trim().is_empty())
                    && (p.server.auth != "password" || !p.server.secret.is_empty());
                let writing = self.server_writing(&self.panels.server);
                if writing {
                    ui.label(RichText::new("正在写入这台主机，完成后可重新认证").color(c.gold));
                }
                ui.add_space(11.);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let connect = ui
                        .add_enabled_ui(valid && !writing, |ui| button(ui, "连接", true))
                        .inner;
                    if connect
                        || (valid
                            && !writing
                            && ui.input(|i| i.key_pressed(Key::Enter))
                            && !ui.memory(|m| m.any_popup_open()))
                    {
                        self.connect()
                    }
                    if button(ui, "取消", false) || ui.input(|i| i.key_pressed(Key::Escape)) {
                        self.panels.ssh = false;
                        self.panels.cancel_secret()
                    }
                });
            });
        }
        if self.panels.settings {
            modal(ctx, "settings").show(ctx, |ui| {
                let p = colors(ui);
                ui.set_width(468.);
                dialog_heading(
                    ui,
                    Icon::Settings,
                    "设置",
                    "调整阅读外观，管理最近打开的文件",
                );
                ui.horizontal(|ui| {
                    label(ui, "外观主题");
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        for (mode, name, icon) in [
                            (Some(true), "深色", Icon::Moon),
                            (Some(false), "浅色", Icon::Sun),
                            (None, "跟随系统", Icon::Monitor),
                        ] {
                            let selected = self.cfg.manual_theme.then_some(self.cfg.dark) == mode;
                            if tool(ui, icon, name, selected, "").clicked() && !selected {
                                self.cfg.manual_theme = mode.is_some();
                                if let Some(dark) = mode {
                                    self.cfg.dark = dark;
                                }
                                apply_theme(ctx, &self.cfg);
                                ctx.request_discard("refresh the settings palette");
                            }
                        }
                    });
                });
                palette_picker(ui, &mut self.cfg);
                ui.add_space(6.);
                ui.horizontal(|ui| {
                    label(ui, "正文字号");
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.spacing_mut().slider_width = 175.;
                        ui.add(
                            Slider::new(&mut self.cfg.font, 12.0..=26.)
                                .integer()
                                .suffix(" px"),
                        );
                    });
                });
                ui.add_space(6.);
                ui.horizontal(|ui| {
                    label(ui, "滚轮速度");
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.spacing_mut().slider_width = 175.;
                        ui.add(
                            Slider::new(&mut self.cfg.wheel_speed, 1.0..=6.)
                                .step_by(0.5)
                                .fixed_decimals(1)
                                .suffix(" ×"),
                        );
                    });
                });
                ui.add_space(7.);
                ui.separator();
                ui.checkbox(
                    &mut self.cfg.independent_modes,
                    "分别记忆预览、编辑和源码的阅读位置",
                );
                ui.horizontal(|ui| {
                    for (i, name, count) in [
                        (0, "最近文件", self.cfg.recent.len()),
                        (1, "本机目录", self.cfg.recent_dirs.len()),
                        (2, "SSH 连接", self.cfg.connections.len()),
                    ] {
                        ui.selectable_value(
                            &mut self.panels.history_tab,
                            i,
                            format!("{name}  {count}"),
                        );
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui
                            .button("清空记录")
                            .on_hover_text("只从历史中移除，保留已打开的文件和工作区")
                            .clicked()
                        {
                            match self.panels.history_tab {
                                0 => self.cfg.recent.clear(),
                                1 => self.cfg.recent_dirs.clear(),
                                _ => {
                                    self.cfg.connections.clear();
                                    self.cfg.last_dirs.clear();
                                }
                            }
                        }
                    });
                });
                let kind = self.panels.history_tab;
                let items: Vec<File> = match kind {
                    0 => self.cfg.recent.clone(),
                    1 => self.cfg.recent_dirs.iter().map(File::local).collect(),
                    _ => self
                        .cfg
                        .connections
                        .iter()
                        .map(|s| File {
                            path: self.cfg.last_dirs.get(&s.id()).cloned().unwrap_or_default(),
                            server: Some(s.without_secret()),
                        })
                        .collect(),
                };
                let mut remove = None;
                if items.is_empty() {
                    ui.weak("暂无记录");
                }
                ScrollArea::vertical()
                    .id_salt(("history", kind))
                    .max_height(
                        (ctx.screen_rect().height() - 436. - PALETTE_HEIGHT).clamp(48., 220.),
                    )
                    .show(ui, |ui| {
                        for (i, f) in items.iter().enumerate() {
                            ui.push_id((kind, i), |ui| {
                                ui.horizontal(|ui| {
                                    let (r, resp) = ui.allocate_exact_size(
                                        vec2(ui.available_width() - 45., 45.),
                                        Sense::click(),
                                    );
                                    if resp.hovered() {
                                        ui.painter().rect_filled(r, 6., p.hover);
                                    }
                                    let (icon, title) = match kind {
                                        1 => (Icon::Folder, f.name().to_owned()),
                                        2 => (Icon::Server, f.server.as_ref().unwrap().id()),
                                        _ => (file_icon(f.name()), f.name().to_owned()),
                                    };
                                    glyph(
                                        ui.painter(),
                                        r.left_center() + vec2(12., 0.),
                                        17.,
                                        p.accent,
                                        icon,
                                    );
                                    let rr = r.with_min_x(r.left() + 33.);
                                    fit(
                                        ui,
                                        rr.with_max_y(rr.center().y),
                                        &title,
                                        strong(ui, 14.),
                                        p.ink,
                                    );
                                    fit(
                                        ui,
                                        rr.with_min_y(rr.center().y),
                                        &f.id(),
                                        FontId::proportional(12.),
                                        p.muted,
                                    );
                                    if resp
                                        .on_hover_cursor(CursorIcon::PointingHand)
                                        .on_hover_text(f.id())
                                        .clicked()
                                    {
                                        self.panels.settings = false;
                                        match kind {
                                            0 => self.open(f.clone()),
                                            1 => self.root(f.clone()),
                                            _ => self.ssh_dialog(Some(f.clone())),
                                        }
                                    }
                                    if tool(ui, Icon::Close, "", false, "仅移除此记录").clicked()
                                    {
                                        remove = Some(i);
                                    }
                                })
                            });
                        }
                    });
                if let Some(i) = remove {
                    match kind {
                        0 => {
                            self.cfg.recent.remove(i);
                        }
                        1 => {
                            self.cfg.recent_dirs.remove(i);
                        }
                        _ => self
                            .cfg
                            .forget_connection(&items[i].server.as_ref().unwrap().id()),
                    }
                }
                ui.add_space(10.);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if button(ui, "完成", true) || ui.input(|i| i.key_pressed(Key::Escape)) {
                        self.panels.settings = false
                    }
                });
            });
        }
        if let Some(p) = &mut self.panels.prompt {
            let mut ok = false;
            let mut cancel = false;
            modal(ctx, "file").show(ctx, |ui| {
                ui.heading(match p.op {
                    Action::File => "新建文件",
                    Action::Dir => "新建目录",
                    Action::Rename => "重命名",
                    Action::Remove => "永久删除？",
                });
                ui.label(p.file.id());
                if p.op != Action::Remove {
                    ui.text_edit_singleline(&mut p.name);
                }
                ui.horizontal(|ui| {
                    ok = button(ui, "确定", p.op != Action::Remove);
                    cancel = button(ui, "取消", false);
                });
            });
            if ok {
                let p = self.panels.prompt.take().unwrap();
                self.edit_file(p)
            } else if cancel {
                self.panels.prompt = None
            }
        }
    }
}

#[cfg(test)]
#[path = "../tests/unit/panels.rs"]
mod tests;
