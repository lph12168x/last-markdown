//! SFTP v3 over a dedicated OpenSSH subsystem. No remote shell and no
//! interpretation of filenames as batch commands, glob patterns or ls output.
use super::{Entry, File, Res, Server};
use std::{
    io::{Read, Write},
    process::{Child, ChildStdin, ChildStdout, Command, Stdio},
    thread,
};
const INIT: u8 = 1;
const VERSION: u8 = 2;
const OPEN: u8 = 3;
const CLOSE: u8 = 4;
const READ: u8 = 5;
const WRITE: u8 = 6;
const LSTAT: u8 = 7;
const FSTAT: u8 = 8;
const FSETSTAT: u8 = 10;
const OPENDIR: u8 = 11;
const READDIR: u8 = 12;
const REMOVE: u8 = 13;
const MKDIR: u8 = 14;
const RMDIR: u8 = 15;
const REALPATH: u8 = 16;
const RENAME: u8 = 18;
const STATUS: u8 = 101;
const HANDLE: u8 = 102;
const DATA: u8 = 103;
const NAME: u8 = 104;
const ATTRS: u8 = 105;
const EXTENDED: u8 = 200;
const CHUNK: usize = 64 * 1024;
const BAD: &str = "SFTP 响应格式异常";
const CONFLICT: &str = "文件已在外部更改，已阻止覆盖。请先另存或刷新。";
const READONLY: &str = "只读、链接或非本人所有的文件，已阻止覆盖";

fn valid(path: &str, root: bool) -> Res<()> {
    if root && path == "/" {
        return Ok(());
    }
    if !path.starts_with('/')
        || path[1..].split('/').any(|p| matches!(p, "" | "." | ".."))
        || path.contains('\\')
        || path.chars().any(char::is_control)
    {
        return Err("不安全的 SFTP 路径".into());
    }
    Ok(())
}
fn string(v: impl AsRef<[u8]>) -> Vec<u8> {
    let v = v.as_ref();
    let mut b = Vec::with_capacity(4 + v.len());
    b.extend((v.len() as u32).to_be_bytes());
    b.extend(v);
    b
}
fn ints(b: &mut Vec<u8>, values: &[u32]) {
    for value in values {
        b.extend(value.to_be_bytes())
    }
}
struct Packet {
    kind: u8,
    buf: Vec<u8>,
    pos: usize,
}
impl Packet {
    fn take(&mut self, n: usize) -> Res<&[u8]> {
        let start = self.pos;
        self.pos = start.checked_add(n).ok_or(BAD)?;
        self.buf.get(start..self.pos).ok_or_else(|| BAD.into())
    }
    fn number(&mut self) -> Res<u32> {
        Ok(u32::from_be_bytes(self.take(4)?.try_into().unwrap()))
    }
    fn bytes(&mut self) -> Res<&[u8]> {
        let n = self.number()?;
        self.take(n as usize)
    }
    fn attrs(&mut self) -> Res<Attrs> {
        let flags = self.number()?;
        if flags & !0x8000000f != 0 {
            return Err(BAD.into());
        }
        let mut attrs = Attrs::default();
        if flags & 1 != 0 {
            attrs.size = Some(u64::from_be_bytes(self.take(8)?.try_into().unwrap()))
        }
        if flags & 2 != 0 {
            attrs.owner = Some((self.number()?, self.number()?))
        }
        if flags & 4 != 0 {
            attrs.mode = self.number()?
        }
        if flags & 8 != 0 {
            self.number()?;
            attrs.modified = Some(self.number()?)
        }
        if flags & 0x80000000 != 0 {
            for _ in 0..self.number()? {
                self.bytes()?;
                self.bytes()?;
            }
        }
        Ok(attrs)
    }
    fn expect(&mut self, kind: u8) -> Res<()> {
        if self.kind == STATUS {
            let status = self.number()?;
            if status == 0 && kind == STATUS {
                return Ok(());
            }
            let msg = String::from_utf8_lossy(self.bytes()?);
            let label = match status {
                2 => "文件不存在",
                3 => "权限不足",
                8 => "服务器不支持该操作",
                _ => "操作失败",
            };
            return Err(format!("SFTP {label} ({status}) {msg}"));
        }
        if self.kind != kind {
            return Err(BAD.into());
        }
        Ok(())
    }
}
#[derive(Default, PartialEq, Eq)]
struct Attrs {
    mode: u32,
    size: Option<u64>,
    owner: Option<(u32, u32)>,
    modified: Option<u32>,
}
impl Attrs {
    fn regular(&self) -> bool {
        self.mode & 0o170000 == 0o100000
    }
}
pub(super) struct Client {
    child: Child,
    output: ChildStdout,
    input: ChildStdin,
    errors: Option<thread::JoinHandle<String>>,
    id: u32,
    replace: bool,
    sync: bool,
}
impl Drop for Client {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}
impl Client {
    pub(super) fn connect(server: &Server) -> Res<Self> {
        Self::spawn(server.ssh_command()?.args(["-s", &server.host, "sftp"]))
    }
    fn spawn(cmd: &mut Command) -> Res<Self> {
        let mut child = cmd
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| e.to_string())?;
        let mut stderr = child.stderr.take().unwrap();
        let errors = Some(thread::spawn(move || {
            let mut buf = [0; 4096];
            let mut msg = vec![];
            while let Ok(n) = stderr.read(&mut buf) {
                if n == 0 {
                    break;
                }
                if msg.len() < 65536 {
                    msg.extend_from_slice(&buf[..n]);
                }
            }
            String::from_utf8_lossy(&msg).trim().to_string()
        }));
        let mut client = Self {
            input: child.stdin.take().unwrap(),
            output: child.stdout.take().unwrap(),
            child,
            errors,
            id: 0,
            replace: false,
            sync: false,
        };
        client.id = 3;
        let mut result = client.send(INIT, &[])?;
        if result.kind != VERSION {
            return Err("服务器未提供 SFTP v3".into());
        }
        while result.pos < result.buf.len() {
            let name = result.bytes()?.to_vec();
            let value = result.bytes()?;
            if value == b"1" {
                match name.as_slice() {
                    b"posix-rename@openssh.com" => client.replace = true,
                    b"fsync@openssh.com" => client.sync = true,
                    _ => {}
                }
            }
        }
        Ok(client)
    }
    fn disconnected(&mut self, error: std::io::Error) -> String {
        let _ = self.child.kill();
        let _ = self.child.wait();
        let msg = self
            .errors
            .take()
            .and_then(|j| j.join().ok())
            .unwrap_or_default();
        if msg.is_empty() {
            format!("SFTP 连接中断 {error}")
        } else {
            msg
        }
    }
    fn send(&mut self, kind: u8, body: &[u8]) -> Res<Packet> {
        // INIT's version uses the same slot as a request id.
        let id = self.id;
        self.id = self.id.wrapping_add(1);
        let mut header = Vec::with_capacity(9);
        header.extend(((5 + body.len()) as u32).to_be_bytes());
        header.push(kind);
        header.extend(id.to_be_bytes());
        let mut len = [0; 4];
        self.input
            .write_all(&header)
            .and_then(|_| self.input.write_all(body))
            .and_then(|_| self.output.read_exact(&mut len))
            .map_err(|e| self.disconnected(e))?;
        let n = u32::from_be_bytes(len) as usize;
        if !(5..=4 * 1024 * 1024).contains(&n) {
            return Err(BAD.into());
        }
        let mut buf = vec![0; n];
        self.output
            .read_exact(&mut buf)
            .map_err(|e| self.disconnected(e))?;
        if buf[1..5] != id.to_be_bytes() {
            return Err(BAD.into());
        }
        Ok(Packet {
            kind: buf[0],
            buf,
            pos: 5,
        })
    }
    fn status(&mut self, kind: u8, b: &[u8]) -> Res<()> {
        self.send(kind, b)?.expect(STATUS)
    }
    fn handle(&mut self, kind: u8, body: &[u8]) -> Res<Vec<u8>> {
        let mut p = self.send(kind, body)?;
        p.expect(HANDLE)?;
        Ok(string(p.bytes()?))
    }
    fn open(&mut self, path: &str, flags: u32, mode: u32) -> Res<Vec<u8>> {
        let mut body = string(path);
        ints(&mut body, &[flags, 4, mode]);
        self.handle(OPEN, &body)
    }
    fn stat(&mut self, kind: u8, body: &[u8]) -> Res<Attrs> {
        let mut p = self.send(kind, body)?;
        p.expect(ATTRS)?;
        p.attrs()
    }
    pub(super) fn home(&mut self) -> Res<String> {
        let mut p = self.send(REALPATH, &string("."))?;
        p.expect(NAME)?;
        if p.number()? != 1 {
            return Err(BAD.into());
        }
        let home = std::str::from_utf8(p.bytes()?).map_err(|_| BAD)?.to_owned();
        valid(&home, true)?;
        Ok(home)
    }
    pub(super) fn list(&mut self, dir: &File) -> Res<Vec<Entry>> {
        valid(&dir.path, true)?;
        let handle = self.handle(OPENDIR, &string(&dir.path))?;
        let mut entries = vec![];
        loop {
            let mut p = self.send(READDIR, &handle)?;
            if p.kind == STATUS && p.buf.get(5..9) == Some(&1u32.to_be_bytes()) {
                break;
            }
            p.expect(NAME)?;
            let n = p.number()?;
            if n == 0 {
                return Err(BAD.into());
            }
            for _ in 0..n {
                let name = std::str::from_utf8(p.bytes()?).ok().map(str::to_owned);
                p.bytes()?;
                let attrs = p.attrs()?;
                let Some(name) = name else { continue };
                if name.contains('/') || matches!(name.as_str(), "" | "." | "..") {
                    continue;
                }
                let file = dir.child(&name);
                if valid(&file.path, false).is_err() {
                    continue;
                }
                if matches!(attrs.mode & 0o170000, 0o040000 | 0o100000 | 0o120000) {
                    entries.push(Entry {
                        file,
                        dir: attrs.mode & 0o170000 == 0o040000,
                    });
                }
            }
        }
        self.status(CLOSE, &handle)?;
        Ok(entries)
    }
    pub(super) fn read(&mut self, path: &str) -> Res<Vec<u8>> {
        valid(path, false)?;
        if !self.stat(LSTAT, &string(path))?.regular() {
            return Err("SFTP 仅支持普通文件".into());
        }
        let h = self.open(path, 1, 0)?;
        let attrs = self.stat(FSTAT, &h)?;
        if !attrs.regular() {
            return Err(BAD.into());
        }
        let len = attrs.size.ok_or(BAD)?;
        let mut data = vec![];
        while (data.len() as u64) < len {
            let want = (len - data.len() as u64).min(CHUNK as u64);
            let mut body = h.clone();
            body.extend((data.len() as u64).to_be_bytes());
            body.extend((want as u32).to_be_bytes());
            let mut p = self.send(READ, &body)?;
            p.expect(DATA)?;
            let bytes = p.bytes()?;
            if bytes.is_empty() || bytes.len() > want as usize {
                return Err(BAD.into());
            }
            data.extend_from_slice(bytes);
        }
        if attrs != self.stat(FSTAT, &h)? {
            return Err(CONFLICT.into());
        }
        self.status(CLOSE, &h)?;
        Ok(data)
    }
    pub(super) fn create(&mut self, path: &str, dir: bool) -> Res<()> {
        valid(path, false)?;
        if dir {
            let mut body = string(path);
            ints(&mut body, &[4, 0o755]);
            self.status(MKDIR, &body)
        } else {
            let h = self.open(path, 2 | 8 | 32, 0o644)?; // WRITE | CREAT | EXCL
            self.status(CLOSE, &h)
        }
    }
    pub(super) fn remove(&mut self, path: &str, dir: bool) -> Res<()> {
        valid(path, false)?;
        self.status(if dir { RMDIR } else { REMOVE }, &string(path))
    }
    pub(super) fn rename(&mut self, path: &str, dest: &str) -> Res<()> {
        valid(path, false)?;
        valid(dest, false)?;
        let mut exists = self.send(LSTAT, &string(dest))?;
        if exists.kind == ATTRS {
            return Err("目标已存在".into());
        }
        if exists.kind != STATUS || exists.number()? != 2 {
            return Err("无法确认目标不存在".into());
        }
        let mut b = string(path);
        b.extend(string(dest));
        // v3 RENAME must not overwrite an existing file.
        self.status(RENAME, &b)
    }
    pub(super) fn save(&mut self, path: &str, old: &[u8], new: &[u8]) -> Res<()> {
        valid(path, false)?;
        if !self.replace {
            return Err("此 SFTP 服务器不支持安全原子替换，请另存副本".into());
        }
        let attrs = self.stat(LSTAT, &string(path))?;
        if !attrs.regular()
            || attrs.mode & 0o200 == 0
            || attrs.mode & 0o7000 != 0
            || attrs.owner.is_none()
        {
            return Err(READONLY.into());
        }
        if attrs.size != Some(old.len() as u64) {
            return Err(CONFLICT.into());
        }
        // Verify effective access without CREATE or TRUNCATE. The server
        // assigns its authenticated uid to the exclusively created sibling.
        let check = self.open(path, 2, 0)?;
        self.status(CLOSE, &check)?;
        let parent = path.rsplit_once('/').ok_or(BAD)?.0;
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_err(|e| e.to_string())?
            .as_nanos();
        let tmp = format!("{parent}/.last-md-{}-{stamp}.tmp", std::process::id());
        let h = self.open(&tmp, 2 | 8 | 32, 0o600)?;
        let upload: Res<Attrs> = (|| {
            let created = self.stat(FSTAT, &h)?;
            if !created.regular() || created.owner != attrs.owner {
                return Err("SFTP 暂存文件与原文件的属主或组不一致，已阻止覆盖".into());
            }
            for (i, chunk) in new.chunks(CHUNK).enumerate() {
                let mut b = h.clone();
                b.extend(((i * CHUNK) as u64).to_be_bytes());
                b.extend(string(chunk));
                self.status(WRITE, &b)?;
            }
            let mut mode = h.clone();
            ints(&mut mode, &[4, attrs.mode & 0o777]);
            self.status(FSETSTAT, &mode)?;
            if self.sync {
                let mut b = string("fsync@openssh.com");
                b.extend(&h);
                self.status(EXTENDED, &b)?;
            }
            let uploaded = self.stat(FSTAT, &h)?;
            if uploaded.size != Some(new.len() as u64)
                || uploaded.mode != attrs.mode
                || uploaded.owner != attrs.owner
            {
                return Err("无法保留 SFTP 文件权限或内容长度".into());
            }
            Ok(uploaded)
        })();
        let closed = self.status(CLOSE, &h);
        let result = (|| {
            let uploaded = upload?;
            closed?;
            // Compare the complete source, not just SFTP v3's second-precision mtime.
            if self.read(path)? != old
                || self.stat(LSTAT, &string(&tmp))? != uploaded
                || self.stat(LSTAT, &string(path))? != attrs
            {
                return Err(CONFLICT.into());
            }
            let mut body = string("posix-rename@openssh.com");
            body.extend(string(&tmp));
            body.extend(string(path));
            self.status(EXTENDED, &body)
        })();
        if result.is_err() {
            let _ = self.remove(&tmp, false);
        }
        result
    }
}
#[cfg(test)]
#[path = "../tests/unit/sftp.rs"]
mod tests;
