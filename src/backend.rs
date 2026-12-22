use serde::{Deserialize, Serialize};
use std::{
    fs,
    io::Write,
    path::Path,
    process::{Command, Stdio},
    time::SystemTime,
};
#[path = "sftp.rs"]
mod sftp;
pub type Res<T> = Result<T, String>;

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Server {
    pub host: String,
    pub user: String,
    pub port: u16,
    pub key: String,
    pub auth: String,
    pub sftp_only: bool,
    #[serde(skip)]
    pub secret: String,
}
#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct File {
    pub server: Option<Server>,
    pub path: String,
}
pub struct Entry {
    pub file: File,
    pub dir: bool,
}
pub fn command(name: &str) -> Command {
    #[allow(unused_mut)]
    let mut c = Command::new(name);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x08000000);
    }
    c
}
fn run(c: &mut Command, input: Option<&[u8]>) -> Res<Vec<u8>> {
    let mut child = c
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .stdin(if input.is_some() {
            Stdio::piped()
        } else {
            Stdio::null()
        })
        .spawn()
        .map_err(|e| e.to_string())?;
    let write = input.map(|b| child.stdin.take().unwrap().write_all(b));
    let o = child.wait_with_output().map_err(|e| e.to_string())?;
    if !o.status.success() {
        let err = String::from_utf8_lossy(&o.stderr);
        return Err(if err.trim().is_empty() {
            format!("操作失败 ({})", o.status)
        } else {
            err.trim().to_owned()
        });
    }
    if let Some(Err(e)) = write {
        return Err(e.to_string());
    }
    Ok(o.stdout)
}
fn quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', "'\\''"))
}
fn text(b: Vec<u8>) -> Res<String> {
    String::from_utf8(b).map_err(|_| "仅支持 UTF-8 文本".into())
}
/// Credential errors are terminal for automatic reconnects. Never prompt for
/// secrets when the problem is a host key or ordinary file permissions.
pub fn needs_auth(error: &str) -> bool {
    let lower = error.to_ascii_lowercase();
    [
        "permission denied (",
        "authentication failed",
        "too many authentication failures",
        "no supported authentication methods",
        "incorrect passphrase",
        "请输入 ssh 密码",
        "私钥文件不存在",
    ]
    .iter()
    .any(|s| lower.contains(s))
}

fn retry_read<T>(mut op: impl FnMut() -> Res<T>) -> Res<T> {
    let e = match op() {
        Ok(value) => return Ok(value),
        Err(e) => e,
    };
    let lower = e.to_ascii_lowercase();
    if !needs_auth(&lower)
        && [
            "connection reset",
            "connection closed",
            "connection timed out",
            "operation timed out",
            "timeout, server",
            "broken pipe",
            "network is unreachable",
            "software caused connection abort",
            "connection aborted",
            "connection refused",
            "server not responding",
            "sftp 连接中断",
        ]
        .iter()
        .any(|s| lower.contains(s))
    {
        std::thread::sleep(std::time::Duration::from_millis(220));
        return op();
    }
    Err(e)
}

impl Server {
    pub fn id(&self) -> String {
        let endpoint = self.endpoint();
        if self.sftp_only {
            format!("{endpoint} · SFTP")
        } else {
            endpoint
        }
    }
    fn endpoint(&self) -> String {
        format!("{}@{}:{}", self.user, self.host, self.port.max(1))
    }
    pub fn uri(&self) -> String {
        let scheme = if self.sftp_only { "sftp" } else { "ssh" };
        format!("{scheme}://{}", self.endpoint())
    }
    pub fn home(&self) -> Res<String> {
        if self.sftp_only {
            return retry_read(|| sftp::Client::connect(self)?.home());
        }
        let path = text(retry_read(|| self.ssh(r#"printf %s "$HOME""#, None))?)?;
        if !path.starts_with('/') {
            return Err("无法确定远端主目录".into());
        }
        Ok(path)
    }
    pub fn without_secret(&self) -> Self {
        Self {
            secret: String::new(),
            ..self.clone()
        }
    }
    fn ssh(&self, script: &str, input: Option<&[u8]>) -> Res<Vec<u8>> {
        if self.sftp_only {
            return Err("仅 SFTP 连接不支持 Git 或远程命令".into());
        }
        run(self.ssh_command()?.arg(&self.host).arg(script), input)
    }
    fn ssh_command(&self) -> Res<Command> {
        if self.host.is_empty()
            || self.user.is_empty()
            || self.port == 0
            || self.host.starts_with('-')
            || self.user.starts_with('-')
            || !self
                .host
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || ".-_:".contains(c))
            || !self
                .user
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || "._-".contains(c))
        {
            return Err("请检查 SSH 用户名、主机和端口".into());
        }
        let mut c = command("ssh");
        c.args([
            "-T",
            "-o",
            "ConnectTimeout=8",
            "-o",
            "ServerAliveInterval=10",
            "-o",
            "ServerAliveCountMax=3",
            "-o",
            "StrictHostKeyChecking=accept-new",
            "-o",
            "NumberOfPasswordPrompts=1",
            "-p",
            &self.port.to_string(),
            "-l",
            &self.user,
        ]);
        let (key, password, agent) = match self.auth.as_str() {
            "" | "auto" => (
                !self.key.is_empty(),
                self.key.is_empty() && !self.secret.is_empty(),
                false,
            ),
            "agent" => (false, false, true),
            "key" => (true, false, false),
            "password" => (false, true, false),
            _ => return Err("未知的 SSH 认证方式".into()),
        };
        if agent {
            c.args([
                "-o",
                "PreferredAuthentications=publickey",
                "-o",
                "IdentityFile=none",
                "-o",
                "IdentitiesOnly=no",
            ]);
        }
        if password && self.secret.is_empty() {
            return Err("请输入 SSH 密码".into());
        }
        if key {
            if !Path::new(&self.key).is_file() {
                return Err("指定的 SSH 私钥文件不存在".into());
            }
            c.args([
                "-o",
                "IdentitiesOnly=yes",
                "-o",
                "PreferredAuthentications=publickey",
                "-i",
            ])
            .arg(&self.key);
            if !self.secret.is_empty() {
                c.env("LAST_MD_PASSPHRASE", "1");
            }
        }
        if agent || self.secret.is_empty() {
            c.args(["-o", "BatchMode=yes"]);
        } else {
            if password {
                c.args(["-o", "PreferredAuthentications=password"]);
            }
            c.env(
                "SSH_ASKPASS",
                std::env::current_exe().map_err(|e| e.to_string())?,
            )
            .env("SSH_ASKPASS_REQUIRE", "force")
            .env("DISPLAY", ":0")
            .env("LAST_MD_ASK", &self.secret);
        }
        Ok(c)
    }
}
impl File {
    pub fn local(path: impl Into<String>) -> Self {
        Self {
            path: path.into(),
            server: None,
        }
    }
    /// Pure path cleanup, without filesystem access during frame layout. SSH paths
    /// always use POSIX separators, even when the UI is running on Windows.
    fn clean_path(&self) -> String {
        if self.server.is_some() {
            let mut parts = Vec::new();
            for part in self.path.split('/') {
                match part {
                    "" | "." => {}
                    ".." => {
                        parts.pop();
                    }
                    _ => parts.push(part),
                }
            }
            return format!("/{}", parts.join("/"));
        }
        let path =
            std::path::absolute(&self.path).unwrap_or_else(|_| Path::new(&self.path).to_path_buf());
        let mut out = std::path::PathBuf::new();
        use std::path::Component::*;
        for c in path.components() {
            match c {
                CurDir => {}
                ParentDir => {
                    out.pop();
                }
                _ => out.push(c),
            }
        }
        out.to_string_lossy().into_owned()
    }
    pub fn normalized(mut self) -> Self {
        self.path = self.clean_path();
        self
    }
    pub fn id(&self) -> String {
        let path = self.clean_path();
        match &self.server {
            Some(s) => format!("{}{}", s.uri(), path),
            None if cfg!(windows) => path
                .replace('\\', "/")
                .trim_start_matches("//?/")
                .to_lowercase(),
            None => path,
        }
    }
    pub fn contains_id(&self, id: &str) -> bool {
        let key = self.id();
        id == key
            || id
                .strip_prefix(key.trim_end_matches('/'))
                .is_some_and(|tail| tail.starts_with('/'))
    }
    pub fn name(&self) -> &str {
        self.path
            .rsplit(['\\', '/'])
            .next()
            .filter(|s| !s.is_empty())
            .unwrap_or(&self.path)
    }
    pub fn child(&self, name: &str) -> File {
        let mut f = self.clone();
        f.path = if self.server.is_some() {
            if name.starts_with('/') {
                name.to_owned()
            } else {
                format!("{}/{}", self.path.trim_end_matches('/'), name)
            }
        } else {
            Path::new(&self.path)
                .join(name)
                .to_string_lossy()
                .into_owned()
        };
        f
    }
    pub fn parent(&self) -> File {
        let mut f = self.clone();
        if self.server.is_some() {
            f.path = self
                .path
                .rsplit_once('/')
                .map(|(p, _)| p)
                .filter(|p| !p.is_empty())
                .unwrap_or("/")
                .to_owned();
            return f;
        }
        f.path = Path::new(&self.path)
            .parent()
            .unwrap_or(Path::new("."))
            .to_string_lossy()
            .to_string();
        if f.path.is_empty() {
            f.path = ".".into()
        }
        f
    }
    pub fn read(&self) -> Res<Vec<u8>> {
        if let Some(s) = &self.server {
            if s.sftp_only {
                return retry_read(|| sftp::Client::connect(s)?.read(&self.path));
            }
            retry_read(|| {
                s.ssh(
                    &format!(
                        "test -f {0} || {{ echo 'Not a regular file' >&2; exit 1; }}; cat -- {0}",
                        quote(&self.path)
                    ),
                    None,
                )
            })
        } else {
            fs::read(&self.path).map_err(|e| e.to_string())
        }
    }
    pub fn read_text(&self) -> Res<String> {
        text(self.read()?)
    }
    pub fn stamp(&self) -> Option<SystemTime> {
        if self.server.is_some() {
            None
        } else {
            fs::metadata(&self.path).and_then(|m| m.modified()).ok()
        }
    }
    pub fn list(&self) -> Res<Vec<Entry>> {
        let mut entries = Vec::new();
        if let Some(s) = &self.server {
            if s.sftp_only {
                entries = retry_read(|| sftp::Client::connect(s)?.list(self))?;
            } else {
                let r = retry_read(|| {
                    s.ssh(
                        &format!(
                            "cd {} && find . -mindepth 1 -maxdepth 1 -printf '%y%f\\0'",
                            quote(&self.path)
                        ),
                        None,
                    )
                })?;
                for item in r
                    .split(|b| *b == 0)
                    .filter(|x| x.len() > 1 && matches!(x[0], b'd' | b'f' | b'l'))
                {
                    if let Ok(n) = std::str::from_utf8(&item[1..]) {
                        entries.push(Entry {
                            file: self.child(n),
                            dir: item[0] == b'd',
                        })
                    }
                }
            }
        } else {
            for e in fs::read_dir(&self.path)
                .map_err(|e| e.to_string())?
                .flatten()
            {
                entries.push(Entry {
                    file: self.child(&e.file_name().to_string_lossy()),
                    dir: e.file_type().is_ok_and(|t| t.is_dir()),
                });
            }
        }
        entries.retain(|e| e.file.name() != ".git");
        entries.sort_by_cached_key(|e| (!e.dir, e.file.name().to_lowercase()));
        Ok(entries)
    }
    pub fn save(&self, old: &str, new: &str) -> Res<()> {
        let conflict = "文件已在外部更改，已阻止覆盖。请先另存或刷新。";
        if let Some(s) = &self.server {
            if s.sftp_only {
                return sftp::Client::connect(s)?.save(&self.path, old.as_bytes(), new.as_bytes());
            }
            // Send the replacement then the expected original on a single channel.
            // GNU dd stops at the exact byte boundary. Compare immediately before rename.
            let script = format!(
                r#"
              set -eu
              p={}
              check_target() {{
                  test -f "$p" && test ! -L "$p" && test -w "$p" &&
                  test "$(stat -c %u -- "$p")" = "$(id -u)" &&
                  test -n "$(find "$p" -maxdepth 0 -perm /222 -print)" ||
                  {{ echo "只读文件、链接或非本人所有，已阻止覆盖" >&2; exit 1; }}
              }}
              check_target
              original=$(stat -c %d:%i:%z -- "$p")
              t=$(mktemp -- "$p.tmp.XXXXXXXX")
              trap 'rm -f -- "$t"' EXIT
              dd of="$t" bs=65536 iflag=fullblock,count_bytes count={} status=none
              test "$(wc -c < "$t")" = {}
              chgrp --reference="$p" "$t"
              chmod --reference="$p" "$t"
              test "$(wc -c < "$p")" = {} && cmp -s -- "$p" - || {{ echo '{}' >&2; exit 1; }}
              check_target
              test "$original" = "$(stat -c %d:%i:%z -- "$p")" || {{ echo "目标已被替换或更改" >&2; exit 1; }}
              mv -fT -- "$t" "$p"
              "#,
                quote(&self.path),
                new.len(),
                new.len(),
                old.len(),
                conflict
            );
            s.ssh(&script, Some(&[new.as_bytes(), old.as_bytes()].concat()))?;
        } else {
            let target = fs::canonicalize(&self.path).map_err(|e| e.to_string())?;
            let meta = fs::metadata(&target).map_err(|e| e.to_string())?;
            if meta.permissions().readonly() {
                return Err("只读文件".into());
            }
            static NEXT_SAVE: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
            let nonce = NEXT_SAVE.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            let tmp = target.with_file_name(format!(".last-md-{}-{nonce}.tmp", std::process::id()));
            let mut out = fs::OpenOptions::new()
                .create_new(true)
                .write(true)
                .open(&tmp)
                .map_err(|e| e.to_string())?;
            let r = out
                .set_permissions(meta.permissions())
                .and_then(|_| out.write_all(new.as_bytes()))
                .and_then(|_| out.sync_all());
            drop(out);
            if let Err(e) = r.and_then(|_| {
                if fs::read(&target)? != old.as_bytes() {
                    return Err(std::io::Error::other(conflict));
                }
                fs::rename(&tmp, &target)
            }) {
                let _ = fs::remove_file(&tmp);
                return Err(e.to_string());
            }
        }
        Ok(())
    }
    pub fn save_copy(path: &Path, data: &str) -> Res<()> {
        let mut out = fs::OpenOptions::new()
            .create_new(true)
            .write(true)
            .open(path)
            .map_err(|e| format!("请使用新文件名   {e}"))?;
        let r = out.write_all(data.as_bytes()).and_then(|_| out.sync_all());
        drop(out);
        if let Err(e) = r {
            let _ = fs::remove_file(path);
            return Err(e.to_string());
        }
        Ok(())
    }
    pub fn create(&self, dir: bool) -> Res<()> {
        if let Some(s) = &self.server {
            if s.sftp_only {
                return sftp::Client::connect(s)?.create(&self.path, dir);
            }
            let cmd = if dir { "mkdir --" } else { "set -C; : >" };
            s.ssh(&format!("{} {}", cmd, quote(&self.path)), None)?;
        } else if dir {
            fs::create_dir(&self.path).map_err(|e| e.to_string())?
        } else {
            fs::OpenOptions::new()
                .create_new(true)
                .write(true)
                .open(&self.path)
                .map_err(|e| e.to_string())?;
        }
        Ok(())
    }
    pub fn rename(&self, dest: &File) -> Res<()> {
        if self.server.as_ref().map(Server::id) != dest.server.as_ref().map(Server::id) {
            return Err("不能跨连接重命名".into());
        }
        if let Some(s) = &self.server {
            if s.sftp_only {
                return sftp::Client::connect(s)?.rename(&self.path, &dest.path);
            }
            s.ssh(
                &format!(
                    "test ! -e {0} && test ! -L {0} && mv -T -- {1} {0}",
                    quote(&dest.path),
                    quote(&self.path)
                ),
                None,
            )?;
        } else {
            if Path::new(&dest.path).exists() {
                return Err("目标已存在".into());
            }
            fs::rename(&self.path, &dest.path).map_err(|e| e.to_string())?;
        }
        Ok(())
    }
    pub fn remove(&self, dir: bool) -> Res<()> {
        if let Some(s) = &self.server {
            if s.sftp_only {
                return sftp::Client::connect(s)?.remove(&self.path, dir);
            }
            s.ssh(
                &format!(
                    "{} -- {}",
                    if dir { "rmdir" } else { "rm" },
                    quote(&self.path)
                ),
                None,
            )?;
        } else {
            (if dir {
                fs::remove_dir(&self.path)
            } else {
                fs::remove_file(&self.path)
            })
            .map_err(|e| e.to_string())?
        }
        Ok(())
    }
    /// Discover nested worktrees without following links, executing a shell
    /// supplied by the caller, or issuing one remote command per directory.
    pub fn discover_git(&self) -> Res<Vec<File>> {
        let mut roots = Vec::new();
        if let Some(s) = &self.server {
            if s.sftp_only {
                return Err("仅 SFTP 连接不支持 Git".into());
            }
            let cmd = format!(
                r#"cd {} && find . -maxdepth 4 \( -name .git -o -name target -o -name node_modules \) -prune -name .git \( -type d -o -type f \) -print0"#,
                quote(&self.path)
            );
            for raw in retry_read(|| s.ssh(&cmd, None))?.split(|b| *b == 0) {
                let Some(relative) = std::str::from_utf8(raw)
                    .ok()
                    .and_then(|p| p.strip_prefix("./"))
                    .and_then(|p| p.strip_suffix(".git"))
                else {
                    continue;
                };
                let relative = relative.trim_end_matches('/');
                if relative.is_empty() {
                    roots.push(self.clone())
                } else if relative.split('/').all(|n| !matches!(n, "" | "." | "..")) {
                    roots.push(self.child(relative))
                }
                if roots.len() >= 128 {
                    break;
                }
            }
        } else {
            let mut stack = vec![(self.clone(), 0)];
            while let Some((dir, depth)) = stack.pop() {
                let items = match fs::read_dir(&dir.path) {
                    Ok(items) => items,
                    Err(e) if depth == 0 => return Err(e.to_string()),
                    Err(_) => continue,
                };
                for item in items.flatten() {
                    let Ok(ty) = item.file_type() else { continue };
                    let Some(name) = item.file_name().to_str().map(str::to_owned) else {
                        continue;
                    };
                    match name.as_str() {
                        ".git" if ty.is_dir() || ty.is_file() => roots.push(dir.clone()),
                        ".git" | "node_modules" | "target" => {}
                        _ if depth < 3 && ty.is_dir() => stack.push((dir.child(&name), depth + 1)),
                        _ => {}
                    }
                    if roots.len() >= 128 {
                        break;
                    }
                }
                if roots.len() >= 128 {
                    break;
                }
            }
        }
        roots.sort_by_cached_key(File::id);
        Ok(roots)
    }
    pub fn git(&self, args: &[&str]) -> Res<String> {
        let b = if let Some(s) = &self.server {
            let words = args.iter().map(|x| quote(x)).collect::<Vec<_>>().join(" ");
            s.ssh(
                &format!(
                    "GIT_TERMINAL_PROMPT=0 git -C {} --no-pager --literal-pathspecs {}",
                    quote(&self.path),
                    words
                ),
                None,
            )?
        } else {
            run(
                command("git")
                    .arg("-C")
                    .arg(&self.path)
                    .arg("--no-pager")
                    .arg("--literal-pathspecs")
                    .args(args)
                    .env("GIT_TERMINAL_PROMPT", "0"),
                None,
            )?
        };
        Ok(String::from_utf8_lossy(&b).into_owned())
    }
}

#[cfg(test)]
#[path = "../tests/unit/backend.rs"]
mod tests;
