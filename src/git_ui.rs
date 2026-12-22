//! Git sidebar. Discovery stores paths only so disconnecting never retains credentials.
use super::*;
use crate::backend::Res;
use eframe::egui::text::LayoutJob;
use std::sync::Arc;

#[derive(Default)]
pub(super) struct Browser {
    scope: String,
    workspace: String,
    auth_version: u64,
    ahead: String,
    metadata_ready: bool,
    paths: Vec<String>,
    scanning: bool,
    error: Option<String>,
    loading: bool,
    confirm_init: bool,
    branches: Vec<String>,
    history: Vec<Commit>,
    renamed: HashMap<String, String>,
    unborn: bool,
}
#[derive(Default)]
pub(super) struct Snapshot {
    branch: String,
    ahead: String,
    unborn: bool,
    pub(super) changes: Vec<(String, String, bool)>,
    renamed: HashMap<String, String>,
}

struct Commit {
    summary: String,
    detail: String,
}

// The extra NUL-separated path in a rename is its source, even if it looks like a status.
pub(super) fn parse_status(raw: &str) -> Snapshot {
    let mut out = Snapshot::default();
    let mut records = raw.split('\0');
    while let Some(record) = records.next() {
        if let Some(head) = record.strip_prefix("# branch.head ") {
            out.branch = head.into();
        } else if let Some(name) = record.strip_prefix("# branch.ab ") {
            out.ahead = name.into();
        } else if record == "# branch.oid (initial)" {
            out.unborn = true;
        } else if let Some(path) = record.strip_prefix("? ") {
            out.changes.push(("??".into(), path.into(), false));
        } else if let Some(kind) = record.as_bytes().first() {
            let fields = match kind {
                b'1' => 9,
                b'2' => 10,
                b'u' => 11,
                _ => continue,
            };
            let mut parts = record.splitn(fields, ' ');
            let Some(xy) = parts.nth(1) else { continue };
            let Some(path) = parts.nth(fields - 3) else {
                continue;
            };
            if *kind == b'2' {
                if let Some(old) = records.next() {
                    out.renamed.insert(path.to_string(), old.to_string());
                }
            }
            if *kind == b'u' {
                out.changes.push((format!("冲突 {xy}"), path.into(), false));
                continue;
            }
            for (i, c) in xy.chars().take(2).enumerate() {
                if c != '.' {
                    out.changes.push((
                        format!("{} {c}", if i == 0 { "暂存" } else { "修改" }),
                        path.into(),
                        i == 0,
                    ));
                }
            }
        }
    }
    out
}

fn status(root: &File) -> Res<Snapshot> {
    let raw = root.git(&[
        "status",
        "--porcelain=v2",
        "--branch",
        "--renames",
        "--untracked-files=all",
        "-z",
    ])?;
    Ok(parse_status(&raw))
}
fn branches(root: &File) -> Res<Vec<String>> {
    Ok(root
        .git(&[
            "for-each-ref",
            "--sort=refname",
            "--format=%(refname:strip=2)",
            "refs/heads/",
        ])?
        .lines()
        .map(str::to_owned)
        .collect())
}
fn recent(root: &File) -> Res<Vec<Commit>> {
    let log = root.git(&[
        "log",
        "-5",
        "--no-color",
        "--no-show-signature",
        "--format=%h%x00%an%x00%ai%x00%s",
        "-z",
    ])?;
    Ok(log
        .split('\0')
        .collect::<Vec<_>>()
        .as_chunks::<4>()
        .0
        .iter()
        .map(|r| Commit {
            summary: format!("{}  {}", r[0], r[3]),
            detail: format!("{} · {}", r[1], r[2]),
        })
        .collect())
}

fn discover(dir: &File) -> Res<Vec<String>> {
    let mut roots = dir.discover_git()?;
    roots.sort_by_cached_key(File::id);
    if !roots.iter().any(|f| f.id() == dir.id()) {
        // The workspace can itself be a subdirectory of a higher-level worktree.
        if let Ok(path) = dir.git(&["rev-parse", "--show-toplevel"]) {
            let parent = path.trim_end_matches(['\r', '\n']);
            if !parent.is_empty() {
                roots.insert(
                    0,
                    File {
                        path: parent.into(),
                        server: dir.server.clone(),
                    },
                );
            }
        }
    }
    Ok(roots.into_iter().map(|f| f.path).collect())
}

#[derive(Clone, Copy, PartialEq)]
enum Compare {
    Index,
    Worktree,
    Head,
    Added,
}
impl Compare {
    fn title(self) -> &'static str {
        match self {
            Self::Index => "暂存区",
            Self::Worktree => "工作区",
            Self::Head => "对比 HEAD",
            Self::Added => "未跟踪",
        }
    }
}
fn added(path: &str, data: Vec<u8>) -> String {
    let mut diff = format!("--- /dev/null\n+++ b/{path}\n");
    let Ok(s) = std::str::from_utf8(&data) else {
        return format!("{diff}新增二进制文件\n");
    };
    if s.contains('\0') {
        return format!("{diff}新增二进制文件\n");
    }
    if s.is_empty() {
        return format!("{diff}新增空文件\n");
    }
    diff.push_str(&format!("@@ -0,0 +1,{} @@\n", s.lines().count()));
    for line in s.lines() {
        diff.push('+');
        diff.push_str(line);
        diff.push('\n');
    }
    if !s.ends_with('\n') {
        diff.push_str("\\ No newline at end of file\n")
    }
    diff
}

fn diff_text(repo: &File, path: &str, from: Option<&str>, how: Compare) -> Res<String> {
    if how == Compare::Added {
        return Ok(added(path, repo.child(path).read()?));
    }
    let mut args = vec![
        "diff",
        "--no-ext-diff",
        "--no-textconv",
        "--no-color",
        "--find-renames",
    ];
    match how {
        Compare::Index => args.push("--cached"),
        Compare::Head => args.push("HEAD"),
        _ => {}
    }
    args.extend(["--", path]);
    if let Some(original) = from.filter(|_| how != Compare::Worktree) {
        args.push(original)
    }
    let text = repo.git(&args)?;
    if text.is_empty() {
        Ok("没有差异\n".into())
    } else {
        Ok(text)
    }
}

fn stage_args(staged: bool, path: &str, from: Option<&str>) -> Vec<String> {
    let mut cmd = if staged {
        // Path-limited reset also handles the index before the first commit.
        vec!["reset".to_string(), "-q".into()]
    } else {
        vec!["add".to_string()]
    };
    cmd.extend(["--".into(), path.into()]);
    if let Some(old) = from.filter(|_| staged) {
        cmd.push(old.into())
    }
    cmd
}

pub(crate) fn diff_layout(ui: &Ui, s: &str, width: f32) -> Arc<Galley> {
    let p = colors(ui);
    let mut job = LayoutJob::default();
    job.wrap.max_width = width;
    for line in s.split_inclusive('\n') {
        let (color, background) = if line.starts_with("@@") {
            (p.accent, p.selected)
        } else if line.starts_with("+++ b/")
            || line.starts_with("--- a/")
            || line.starts_with("diff --git ")
            || line.starts_with("--- /dev/null")
            || line.starts_with("+++ /dev/null")
        {
            (p.purple, p.lilac)
        } else if line.starts_with('+') {
            (p.green, p.mint)
        } else if line.starts_with('-') {
            (p.red, p.red.linear_multiply(0.10))
        } else {
            (p.text, Color32::TRANSPARENT)
        };
        job.append(
            line,
            0.,
            TextFormat {
                font_id: FontId::monospace(15.),
                color,
                background,
                ..Default::default()
            },
        );
    }
    ui.fonts(|f| f.layout_job(job))
}

impl App {
    pub(super) fn git_status(&mut self, dir: File) {
        self.scan_git(dir, true)
    }

    fn scan_git(&mut self, dir: File, expand: bool) {
        let preferred = self.panels.repo.as_ref().map(File::id);
        self.panels.git_epoch += 1;
        let epoch = self.panels.git_epoch;
        self.panels.repo = expand.then(|| dir.clone());
        let workspace = self.selected_root().unwrap_or_else(|| dir.clone()).id();
        let owner = dir.server.as_ref().map(Server::id).unwrap_or_default();
        let auth_version = self.auth_version(&owner);
        self.panels.git = Browser {
            scope: dir.id(),
            workspace,
            auth_version,
            scanning: true,
            ..Default::default()
        };
        self.panels.branch.clear();
        self.panels.changes.clear();
        self.job(
            move || Ok((discover(&dir), dir)),
            move |a, (result, dir)| {
                if a.panels.git_epoch != epoch
                    || a.panels.git.scope != dir.id()
                    || a.auth_version(&owner) != auth_version
                {
                    return;
                }
                a.panels.git.scanning = false;
                match result {
                    Ok(paths) => {
                        a.panels.git.paths = paths;
                        if expand {
                            let mut selected = dir;
                            if let Some(path) = a.panels.git.paths.iter().find(|p| {
                                Some(
                                    File {
                                        path: (*p).clone(),
                                        server: selected.server.clone(),
                                    }
                                    .id(),
                                ) == preferred
                            }) {
                                selected.path = path.clone();
                                a.select_repo(selected)
                            } else {
                                a.expand_git(selected)
                            }
                        }
                    }
                    Err(e) => a.panels.git.error = Some(e),
                }
            },
        );
    }

    fn expand_git(&mut self, mut dir: File) {
        self.panels.git.confirm_init = false;
        if let Some(path) = self.panels.git.paths.first() {
            dir.path = path.clone();
            self.select_repo(dir)
        } else {
            self.panels.repo = Some(dir);
        }
    }

    fn select_repo(&mut self, root: File) {
        self.panels.git_epoch += 1;
        let epoch = self.panels.git_epoch;
        self.panels.repo = Some(root.clone());
        self.panels.changes.clear();
        self.panels.branch.clear();
        let g = &mut self.panels.git;
        g.branches.clear();
        g.history.clear();
        g.renamed.clear();
        g.error = None;
        g.loading = true;
        g.metadata_ready = false;
        let id = root.id();
        self.panels
            .drafts
            .entry(id.clone())
            .or_default()
            .to_branch
            .clear();
        self.job(
            move || Ok((status(&root), root)),
            move |a, (result, root)| {
                if !a.panels.selected(&id, epoch) {
                    return;
                }
                a.panels.git.loading = false;
                let snapshot = match result {
                    Ok(v) => v,
                    Err(e) => {
                        a.panels.git.error = Some(e);
                        return;
                    }
                };
                a.panels.branch = snapshot.branch;
                a.panels.changes = snapshot.changes;
                a.panels.git.renamed = snapshot.renamed;
                a.panels.git.unborn = snapshot.unborn;
                a.panels.git.ahead = snapshot.ahead;
                // Do not delay file operations while loading optional metadata over SSH.
                a.job(
                    move || {
                        Ok((
                            branches(&root),
                            if snapshot.unborn {
                                Ok(vec![])
                            } else {
                                recent(&root)
                            },
                        ))
                    },
                    move |a, (heads, log)| {
                        if !a.panels.selected(&id, epoch) {
                            return;
                        }
                        match heads {
                            Ok(b) => a.panels.git.branches = b,
                            Err(e) => a.panels.git.error = Some(e),
                        }
                        match log {
                            Ok(h) => a.panels.git.history = h,
                            Err(e) => a.panels.git.error = Some(e),
                        }
                        a.panels.git.metadata_ready = true;
                    },
                );
            },
        );
    }

    pub(super) fn refresh_repo(&mut self, root: File) {
        if self.panels.git.paths.is_empty() {
            self.git_status(root)
        } else {
            self.select_repo(root)
        }
    }

    fn show_diff(&mut self, root: File, path: String, how: Compare) {
        let epoch = self.panels.git_epoch;
        let original = self.panels.git.renamed.get(&path).cloned();
        let file = root.child(&path);
        let id = format!("diff:{}:{}", how.title(), file.id());
        self.request_document(&id);
        self.job(
            move || {
                let src = diff_text(&root, &path, original.as_deref(), how)?;
                let mut tab = Tab::new(file, src);
                tab.id = id;
                tab.readonly = true;
                tab.switch(Mode::Source);
                Ok(tab)
            },
            move |a, tab| {
                if a.panels.git_epoch == epoch && a.panels.repo.is_some() {
                    a.receive_diff(tab)
                }
            },
        );
    }

    pub(super) fn git_bar(&mut self, ui: &mut Ui, dir: &File) {
        let p = colors(ui);
        ui.separator();
        let owner = dir.server.as_ref().map(Server::id).unwrap_or_default();
        let g = &self.panels.git;
        // A nested selection may also be inside the new workspace, even though
        // its sibling paths or delayed discovery results no longer belong there.
        if g.workspace != dir.id()
            || self.auth_version(&owner) != g.auth_version
            || (self.panels.repo.is_none() && g.scope != dir.id())
        {
            if self.panels.ws.failures.contains_key(&dir.id()) {
                return;
            }
            self.scan_git(dir.clone(), false);
        }
        let selected = self.panels.repo.clone();
        let mut toggled = false;
        let mut refresh = false;
        let g = &self.panels.git;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 3.;
            let label = if g.scanning {
                "Git  ·  扫描中".to_owned()
            } else if g.error.is_some() && g.paths.is_empty() {
                "Git  ·  未就绪".into()
            } else {
                format!("Git  ·  {} 仓库", g.paths.len())
            };
            toggled = ui
                .add_enabled_ui(!g.scanning, |ui| {
                    tool(
                        ui,
                        if selected.is_some() {
                            Icon::Down
                        } else {
                            Icon::Chevron
                        },
                        &label,
                        false,
                        "展开或收起仓库面板",
                    )
                    .clicked()
                })
                .inner;
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                refresh = ui
                    .add_enabled(!g.scanning, Button::new("刷新").small())
                    .on_hover_text("重新扫描当前工作区")
                    .clicked();
            });
        });
        if refresh {
            self.scan_git(dir.clone(), selected.is_some());
            return;
        }
        if toggled {
            if selected.is_some() {
                self.panels.git_epoch += 1;
                self.panels.repo = None;
            } else {
                self.expand_git(dir.clone())
            }
            return;
        }
        let Some(root) = selected else { return };
        if g.scanning {
            return;
        }
        ui.spacing_mut().item_spacing.y = 4.;
        ScrollArea::vertical()
            .id_salt(("git-sidebar", root.id()))
            .auto_shrink([false, false])
            .show(ui, |ui| {
                let g = &self.panels.git;
                if let Some(e) = &g.error {
                    ui.add(Label::new(RichText::new(e).small().color(p.red)).truncate())
                        .on_hover_text(e);
                }
                if g.paths.is_empty() {
                    if g.error.is_some() {
                        return;
                    }
                    ui.add(Label::new(root.path.as_str()).truncate())
                        .on_hover_text(root.id());
                    if self.panels.git_busy.contains(&root.id()) {
                        ui.spinner();
                        return;
                    }
                    if self.panels.git.confirm_init {
                        ui.label("在此目录创建 .git ？");
                        ui.horizontal(|ui| {
                            if ui.button("确认创建").clicked() {
                                self.panels.git.confirm_init = false;
                                self.git_op(root.clone(), vec!["init".to_owned()])
                            }
                            if ui.button("取消").clicked() {
                                self.panels.git.confirm_init = false
                            }
                        });
                    } else if ui.button("初始化 Git 仓库").clicked() {
                        self.panels.git.confirm_init = true
                    }
                    return;
                }
                if g.paths.len() > 1 {
                    let mut pick = None;
                    let base = dir.path.replace('\\', "/");
                    let prefix = format!("{}/", base.trim_end_matches('/'));
                    ScrollArea::vertical()
                        .id_salt("repos")
                        .max_height(90.)
                        .show_rows(ui, 22., g.paths.len(), |ui, range| {
                            for i in range {
                                let path = &g.paths[i];
                                let display = path.replace('\\', "/");
                                let label = if display == base {
                                    dir.name()
                                } else {
                                    display.strip_prefix(&prefix).unwrap_or(&display)
                                };
                                if ui
                                    .add(Button::new(label).truncate().selected(path == &root.path))
                                    .on_hover_text(path)
                                    .clicked()
                                {
                                    pick = Some(path.clone());
                                }
                            }
                        });
                    if let Some(path) = pick {
                        self.select_repo(File {
                            path,
                            server: root.server.clone(),
                        });
                        return;
                    }
                }
                if g.loading || self.panels.git_busy.contains(&root.id()) {
                    ui.spinner();
                    return;
                }
                if self.panels.branch.is_empty() {
                    return;
                }
                self.repository_ui(ui, root)
            });
    }

    fn repository_ui(&mut self, ui: &mut Ui, root: File) {
        let id = root.id();
        let p = colors(ui);
        let g = &self.panels.git;
        let mut cmd = None;
        let draft = self.panels.drafts.entry(id.clone()).or_default();
        let staged = self.panels.changes.iter().filter(|r| r.2).count();
        let branch = &self.panels.branch;
        ui.push_id(&id, |ui| {
            let line = format!("{} · {}  {}", root.name(), branch, g.ahead);
            ui.add(Label::new(RichText::new(line).small().color(p.muted)).truncate())
                .on_hover_text(&id);
            ui.horizontal(|ui| {
                let selected = if draft.to_branch.is_empty() {
                    branch.clone()
                } else {
                    draft.to_branch.clone()
                };
                let width = (ui.available_width() - 56.).max(50.);
                ui.allocate_ui_with_layout(
                    vec2(width, 24.),
                    Layout::left_to_right(Align::Center),
                    |ui| {
                        ComboBox::from_id_salt("branches")
                            .width(width)
                            .truncate()
                            .selected_text(RichText::new(selected).color(p.green))
                            .show_ui(ui, |ui| {
                                ui.add(
                                    TextEdit::singleline(&mut draft.to_branch)
                                        .desired_width(150.)
                                        .hint_text("已有分支名称"),
                                );
                                if g.branches.is_empty() {
                                    ui.weak(if g.metadata_ready {
                                        "暂无本地分支"
                                    } else {
                                        "正在加载分支…"
                                    });
                                }
                                for name in &g.branches {
                                    if ui.selectable_label(name == branch, name).clicked() {
                                        draft.to_branch = name.clone();
                                    }
                                }
                            })
                            .response
                            .on_hover_text(format!("当前分支 {branch}"));
                    },
                );
                if ui
                    .add_enabled(
                        !draft.to_branch.trim().is_empty() && draft.to_branch.trim() != branch,
                        Button::new("切换"),
                    )
                    .clicked()
                {
                    cmd = Some(vec![
                        "switch".into(),
                        "--".into(),
                        draft.to_branch.trim().to_string(),
                    ]);
                }
            });
            ui.collapsing("提交历史", |ui| {
                if g.history.is_empty() {
                    ui.weak(if g.metadata_ready {
                        "暂无提交"
                    } else {
                        "正在加载…"
                    });
                }
                for entry in &g.history {
                    ui.add(
                        Label::new(RichText::new(&entry.summary).small().color(p.ink)).truncate(),
                    )
                    .on_hover_text(&entry.summary);
                    ui.add(
                        Label::new(RichText::new(&entry.detail).small().color(p.muted)).truncate(),
                    )
                    .on_hover_text(&entry.detail);
                }
            });
            if self.panels.changes.is_empty() {
                ui.weak("工作区干净");
                return;
            }
            if staged > 0 {
                ui.add(
                    TextEdit::multiline(&mut draft.message)
                        .desired_width(f32::INFINITY)
                        .desired_rows(2)
                        .hint_text("提交摘要\n详细说明（可选）"),
                );
                if ui
                    .add_enabled(
                        !draft.message.trim().is_empty(),
                        Button::new(format!("提交暂存区 · {staged}")),
                    )
                    .clicked()
                {
                    cmd = Some(vec!["commit".into(), "-m".into(), draft.message.clone()]);
                }
            }
        });
        if let Some(action) = cmd {
            self.git_op(root, action);
            return;
        }
        let mut diff = None;
        let mut open = None;
        let mut action = None;
        let changes = &self.panels.changes;
        let height = ui.available_height().max(104.);
        ScrollArea::vertical()
            .id_salt(("changes", &id))
            .max_height(height)
            .auto_shrink([false, true])
            .show_rows(ui, 24., changes.len(), |ui, range| {
                for i in range {
                    let (state, path, staged) = &changes[i];
                    let old = g.renamed.get(path);
                    if path.ends_with('/') && state == "??" {
                        ui.add(
                            Label::new(
                                RichText::new(format!("子仓库  {path}"))
                                    .small()
                                    .color(p.muted),
                            )
                            .truncate(),
                        )
                        .on_hover_text("请在仓库列表里选择子仓库");
                        continue;
                    }
                    let compare = if state == "??" {
                        Compare::Added
                    } else if *staged {
                        Compare::Index
                    } else {
                        Compare::Worktree
                    };
                    let label = if let Some(from) = old.filter(|_| *staged) {
                        format!("{from} → {path}")
                    } else {
                        path.clone()
                    };
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 3.;
                        if ui
                            .small_button(if *staged { "−" } else { "+" })
                            .on_hover_text(if *staged { "取消暂存" } else { "暂存" })
                            .clicked()
                        {
                            action = Some(stage_args(*staged, path, old.map(String::as_str)));
                        }
                        let mark = state.split_whitespace().last().unwrap_or(state);
                        let color = if *staged {
                            p.green
                        } else if mark == "D" || state.starts_with("冲突") {
                            p.red
                        } else {
                            p.accent
                        };
                        let head = compare != Compare::Added && !g.unborn;
                        let width = (ui.available_width() - if head { 54. } else { 0. }).max(40.);
                        let response = ui
                            .add_sized(
                                [width, 24.],
                                Label::new(RichText::new(format!("{mark}  {label}")).color(color))
                                    .truncate()
                                    .sense(Sense::click()),
                            )
                            .on_hover_text(format!(
                                "{} · {label}\n单击查看差异，右键显示更多操作",
                                compare.title()
                            ));
                        if response.clicked() {
                            diff = Some((path.clone(), compare));
                        }
                        response.context_menu(|ui| {
                            if ui.button("查看差异").clicked() {
                                diff = Some((path.clone(), compare));
                                ui.close_menu();
                            }
                            if head && ui.button("与 HEAD 比较").clicked() {
                                diff = Some((path.clone(), Compare::Head));
                                ui.close_menu();
                            }
                            if ui.button("打开文件").clicked() {
                                open = Some(root.child(path));
                                ui.close_menu();
                            }
                        });
                        if head
                            && ui
                                .add_sized([48., 24.], Button::new("HEAD").small().truncate())
                                .on_hover_text("全部差异（含已暂存）")
                                .clicked()
                        {
                            diff = Some((path.clone(), Compare::Head));
                        }
                    });
                }
            });
        if let Some(cmd) = action {
            self.git_op(root, cmd)
        } else if let Some((path, how)) = diff {
            self.show_diff(root, path, how)
        } else if let Some(f) = open {
            self.open(f)
        }
    }
}

#[cfg(test)]
#[path = "../tests/unit/git_ui.rs"]
mod tests;
