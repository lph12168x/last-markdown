use crate::backend::{File, Server};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{
    collections::HashMap,
    fs,
    path::{Path, PathBuf},
};
#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub roots: Vec<File>,
    pub active_root: Option<String>,
    pub last_dirs: HashMap<String, String>,
    pub wheel_speed: f32,
    pub recent: Vec<File>,
    pub recent_dirs: Vec<String>,
    pub collapsed_roots: std::collections::HashSet<String>,
    pub git_height: f32,
    pub maximized: bool,
    pub independent_modes: bool,
    pub migration_revision: u8,
    pub connections: Vec<Server>,
    pub session: Vec<File>,
    pub active: String,
    pub source_lines: HashMap<String, usize>,
    pub positions: HashMap<String, [f32; 3]>,
    // Manual preference also serves as the fallback when a desktop has no theme.
    pub dark: bool,
    pub manual_theme: bool,
    #[serde(deserialize_with = "palette_id")]
    pub light_palette: String,
    #[serde(deserialize_with = "palette_id")]
    pub dark_palette: String,
    pub size: [f32; 2],
    pub left: f32,
    pub right: f32,
    pub font: f32,
    #[serde(skip)]
    pub unresolved_ssh_roots: usize,
}
// An invalid theme preference must not discard the rest of the workspace.
fn palette_id<'de, D: serde::Deserializer<'de>>(d: D) -> Result<String, D::Error> {
    Ok(match Value::deserialize(d)? {
        Value::String(id) => id,
        _ => String::new(),
    })
}
fn dir() -> PathBuf {
    dirs::config_dir()
        .unwrap_or_else(std::env::temp_dir)
        .join("Last Markdown")
}
impl Settings {
    pub fn load() -> Self {
        Self::load_from(&dir())
    }
    pub fn remember_dir(&mut self, file: &File) {
        if file.server.is_some() || file.path.is_empty() {
            return;
        }
        let id = file.id();
        self.recent_dirs.retain(|p| File::local(p).id() != id);
        self.recent_dirs.insert(0, file.path.clone());
        self.recent_dirs.truncate(10);
    }
    pub fn forget_connection(&mut self, id: &str) {
        self.connections.retain(|s| s.id() != id);
        self.last_dirs.remove(id);
    }
    pub fn load_from(root: &Path) -> Self {
        if let Ok(raw) = fs::read(root.join("native.json")) {
            if let Ok(mut s) = serde_json::from_slice::<Self>(&raw) {
                // Migrate positions keyed by the original Windows spelling.
                for file in s
                    .session
                    .iter()
                    .chain(&s.recent)
                    .filter(|f| f.server.is_none())
                {
                    let key = file.id();
                    if file.path == key {
                        continue;
                    }
                    if s.active == file.path {
                        s.active = key.clone()
                    }
                    if let Some(pos) = s.positions.remove(&file.path) {
                        s.positions.entry(key.clone()).or_insert(pos);
                    }
                    if let Some(line) = s.source_lines.remove(&file.path) {
                        s.source_lines.entry(key).or_insert(line);
                    }
                }
                if s.migration_revision == 0 {
                    // Repair only the edit offset lost by the old importer, never a new reading position.
                    let old = Self::legacy(root);
                    for (id, pos) in &mut s.positions {
                        if let Some(saved) = old.positions.get(id) {
                            if pos[2] == 0. && pos[..2] == saved[..2] {
                                pos[2] = saved[2];
                            }
                        }
                    }
                    if s.recent_dirs.is_empty() {
                        s.recent_dirs = old.recent_dirs;
                    }
                    s.migration_revision = 1;
                }
                return s;
            }
        }
        Self {
            migration_revision: 1,
            ..Self::legacy(root)
        }
    }
    fn legacy(root: &Path) -> Self {
        let legacy = "composer-markdown-editor-settings.json";
        let raw = fs::read(root.join(legacy)).or_else(|error| {
            if error.kind() == std::io::ErrorKind::NotFound
                && root.file_name().is_some_and(|n| n == "Last Markdown")
            {
                for old in ["Composer Markdown Editor", "composer-markdown-editor"] {
                    if let Ok(bytes) = fs::read(root.with_file_name(old).join(legacy)) {
                        return Ok(bytes);
                    }
                }
            }
            Err(error)
        });
        let Ok(raw) = raw else {
            return Self::default();
        };
        let Ok(v) = serde_json::from_slice::<Value>(&raw) else {
            return Self::default();
        };
        let field = |v: &Value, name: &str| v[name].as_str().unwrap_or_default().to_string();
        let mut out = Self {
            dark: v["theme"] == "dark",
            maximized: v["windowState"]["maximized"].as_bool().unwrap_or(false),
            recent_dirs: v["recentLocalDirs"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
                .filter(|s| !s.is_empty())
                .take(10)
                .map(str::to_owned)
                .collect(),
            size: ["width", "height"]
                .map(|key| v["windowState"][key].as_u64().unwrap_or_default() as f32),
            ..Self::default()
        };
        let mut by_id = HashMap::new();
        let mut ids = HashMap::new();
        for r in v["workspaceRoots"].as_array().into_iter().flatten() {
            *ids.entry(field(r, "id")).or_insert(0usize) += 1;
        }
        for c in v["recentSshConnections"].as_array().into_iter().flatten() {
            let Some(port) = c["port"].as_u64().and_then(|p| u16::try_from(p).ok()) else {
                continue;
            };
            let server = Server {
                host: field(c, "host"),
                user: field(c, "username"),
                port,
                key: if matches!(c["authType"].as_str(), Some("agent" | "password")) {
                    String::new()
                } else {
                    field(c, "privateKeyPath")
                },
                auth: match c["authType"].as_str() {
                    Some("agent" | "password" | "key") => field(c, "authType"),
                    _ => String::new(),
                },
                ..Default::default()
            };
            if server.host.is_empty() || server.user.is_empty() || port == 0 {
                continue;
            }
            let last = field(c, "lastPath");
            if last.starts_with('/') {
                out.last_dirs.insert(server.id(), last);
            }
            out.connections.push(server);
        }
        for r in v["workspaceRoots"].as_array().into_iter().flatten() {
            let path = field(r, "path");
            if path.is_empty() {
                continue;
            }
            let mut f = File::local(path);
            if r["type"] == "ssh" {
                out.unresolved_ssh_roots += 1;
                let host = field(r, "host");
                let user = field(r, "username");
                if host.is_empty() || user.is_empty() {
                    continue;
                }
                // Electron stores the port on the connection, not on WorkspaceRoot.
                let peers: Vec<_> = out
                    .connections
                    .iter()
                    .filter(|c| c.host == host && c.user == user)
                    .collect();
                let server = if let Some(value) = r.get("port") {
                    let Some(port) = value
                        .as_u64()
                        .and_then(|n| u16::try_from(n).ok())
                        .filter(|p| *p != 0)
                    else {
                        continue;
                    };
                    peers
                        .into_iter()
                        .find(|c| c.port == port)
                        .cloned()
                        .unwrap_or(Server {
                            host,
                            user,
                            port,
                            ..Default::default()
                        })
                } else {
                    match peers.as_slice() {
                        [] => continue,
                        [only] => (*only).clone(),
                        _ => {
                            // Do not send a restored document to an arbitrary host/port.
                            let mut matches = peers
                                .into_iter()
                                .filter(|c| out.last_dirs.get(&c.id()) == Some(&f.path));
                            let Some(one) = matches.next() else {
                                continue;
                            };
                            if matches.next().is_some() {
                                continue;
                            }
                            one.clone()
                        }
                    }
                };
                out.unresolved_ssh_roots -= 1;
                let id = field(r, "id");
                if !id.trim().is_empty() && ids.get(&id) == Some(&1) {
                    by_id.insert(id, server.clone());
                } else {
                    out.unresolved_ssh_roots += 1;
                }
                f.server = Some(server);
            }
            out.roots.push(f);
        }
        let session = &v["readingSession"];
        for (restore, items) in [(false, &v["recentFiles"]), (true, &session["documents"])] {
            for r in items.as_array().into_iter().flatten() {
                let mut f = File::local(field(r, "path"));
                if r["type"] == "ssh" {
                    let Some(server) = by_id.get(&field(r, "rootId")) else {
                        continue;
                    };
                    f.server = Some(server.clone());
                }
                if restore {
                    if r["id"].as_str().is_some_and(|id| !id.is_empty())
                        && r["id"] == session["activeId"]
                    {
                        out.active = f.id()
                    }
                    let old = field(r, "id");
                    out.positions.insert(
                        f.id(),
                        ["preview", "source", "edit"].map(|m| {
                            session["scroll"][format!("{old}:{m}")]
                                .as_f64()
                                .or_else(|| {
                                    if m == "edit" {
                                        session["scroll"][format!("{old}:wysiwyg")].as_f64()
                                    } else {
                                        None
                                    }
                                })
                                .unwrap_or_default()
                                .max(0.) as f32
                        }),
                    );
                    out.session.push(f);
                } else {
                    out.recent.push(f);
                }
            }
        }
        out
    }
    pub fn save(&self) -> Result<(), String> {
        self.save_to(&dir())
    }
    pub fn save_to(&self, dir: &Path) -> Result<(), String> {
        fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        let tmp = dir.join(format!("native-{}.tmp", std::process::id()));
        fs::write(
            &tmp,
            serde_json::to_vec_pretty(self).map_err(|e| e.to_string())?,
        )
        .and_then(|_| fs::rename(tmp, dir.join("native.json")))
        .map_err(|e| e.to_string())
    }
}
#[cfg(test)]
#[path = "../tests/unit/settings.rs"]
mod tests;
