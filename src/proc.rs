//! 子进程封装：字节级流式读取 uv 的 stdout/stderr，通过事件通道回传。
//!
//! 关键点：uv 的部分输出（进度条、等待锁提示）只用 `\r` 刷新且不换行，
//! 按行读取会一直阻塞到进程结束，界面表现为假死。因此这里按字节扫描
//! `\r` / `\n` 两种分隔符，`\r` 结尾的内容作为 Partial 增量行回传。

use std::io::{BufReader, Read};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex};
use std::thread;

use crate::app::AppEvent;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stream {
    Out,
    Err,
}

#[derive(Debug, Clone)]
pub enum CmdMsg {
    /// 完整一行（以 \n 结尾，或进程结束时残留的尾部内容）
    Line(Stream, String),
    /// 以 \r 结尾的临时行，应覆盖上一次 Partial
    Partial(Stream, String),
    Done(i32),
}

/// 正在运行的 uv 子进程 PID 集合，用于退出/取消时清理
pub type Registry = Arc<Mutex<Vec<u32>>>;

pub fn new_registry() -> Registry {
    Arc::new(Mutex::new(Vec::new()))
}

pub fn base_command(program: &str) -> Command {
    let mut c = Command::new(program);
    c.stdin(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // CREATE_NO_WINDOW：不弹出控制台黑框
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        c.creation_flags(CREATE_NO_WINDOW);
    }
    c
}

/// 强制结束进程及其子进程树
pub fn kill_tree(pid: u32) {
    #[cfg(windows)]
    {
        let mut cmd = Command::new("taskkill");
        cmd.args(["/PID", &pid.to_string(), "/T", "/F"])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
        let _ = cmd.status();
    }
    #[cfg(unix)]
    {
        let _ = Command::new("kill")
            .args(["-9", &pid.to_string()])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
    }
}

/// 清理所有登记在册的子进程
pub fn kill_all(reg: &Registry) {
    let pids: Vec<u32> = reg.lock().map(|g| g.clone()).unwrap_or_default();
    for p in pids {
        kill_tree(p);
    }
    if let Ok(mut g) = reg.lock() {
        g.clear();
    }
}

/// 字节流泵。
/// - `\n` 结束一个完整行；`\r\n` 视为普通换行（去掉 `\r`）
/// - 行内的 `\r` 是进度条覆盖，按 `\r` 切段，前面的段以 Partial 发出
/// - 未以 `\n` 结束的尾部若含 `\r`，立即把 `\r` 前的内容作为 Partial 发出
fn pump<R: Read>(mut reader: R, stream: Stream, tx: Sender<AppEvent>) {
    let mut buf = [0u8; 8192];
    let mut pending: Vec<u8> = Vec::new();

    fn emit(stream: Stream, tx: &Sender<AppEvent>, bytes: &[u8], complete: bool) {
        if bytes.is_empty() {
            return;
        }
        let text = String::from_utf8_lossy(bytes).to_string();
        let msg = if complete {
            CmdMsg::Line(stream, text)
        } else {
            CmdMsg::Partial(stream, text)
        };
        let _ = tx.send(AppEvent::Cmd(msg));
    }

    loop {
        let n = match reader.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => n,
            Err(_) => break,
        };
        pending.extend_from_slice(&buf[..n]);

        // 1) 先消化所有完整行
        loop {
            let Some(pos) = pending.iter().position(|&b| b == b'\n') else {
                break;
            };
            let mut line: Vec<u8> = pending.drain(..=pos).collect();
            line.pop(); // 去掉 \n
            if line.last() == Some(&b'\r') {
                line.pop(); // 去掉 \r\n 里的 \r
            }
            let parts: Vec<&[u8]> = line.split(|&b| b == b'\r').collect();
            let last = parts.len().saturating_sub(1);
            for (i, part) in parts.iter().enumerate() {
                if part.is_empty() {
                    continue;
                }
                emit(stream, &tx, part, i == last);
            }
        }

        // 2) 残留的 \r 段即时刷新，保留最后一段等待后续字节
        if let Some(pos) = pending.iter().rposition(|&b| b == b'\r') {
            let seg: Vec<u8> = pending.drain(..=pos).collect();
            if seg.len() > 1 {
                emit(stream, &tx, &seg[..seg.len() - 1], false);
            }
        }
    }

    // 3) 进程结束时冲掉尾部残留
    if !pending.is_empty() {
        let parts: Vec<&[u8]> = pending.split(|&b| b == b'\r').collect();
        let last = parts.len().saturating_sub(1);
        for (i, part) in parts.iter().enumerate() {
            emit(stream, &tx, part, i == last);
        }
    }
}

/// 异步执行任意程序（用于安装 uv 等外部命令）
pub fn spawn_cmd(
    program: String,
    args: Vec<String>,
    cwd: PathBuf,
    tx: Sender<AppEvent>,
    reg: Registry,
) {
    thread::spawn(move || {
        let mut cmd = base_command(&program);
        cmd.args(&args)
            .current_dir(&cwd)
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());

        let mut child = match cmd.spawn() {
            Ok(c) => c,
            Err(e) => {
                let _ = tx.send(AppEvent::Cmd(CmdMsg::Line(
                    Stream::Err,
                    format!("无法启动 {program}：{e}"),
                )));
                let _ = tx.send(AppEvent::Cmd(CmdMsg::Done(-1)));
                return;
            }
        };

        let pid = child.id();
        if let Ok(mut g) = reg.lock() {
            g.push(pid);
        }

        let stdout = child.stdout.take();
        let stderr = child.stderr.take();

        let h_out = stdout.map(|o| {
            let tx = tx.clone();
            thread::spawn(move || pump(BufReader::new(o), Stream::Out, tx))
        });

        let h_err = stderr.map(|e| {
            let tx = tx.clone();
            thread::spawn(move || pump(BufReader::new(e), Stream::Err, tx))
        });

        if let Some(h) = h_out {
            let _ = h.join();
        }
        if let Some(h) = h_err {
            let _ = h.join();
        }

        let code = child.wait().map(|s| s.code().unwrap_or(-1)).unwrap_or(-1);
        if let Ok(mut g) = reg.lock() {
            g.retain(|&p| p != pid);
        }
        let _ = tx.send(AppEvent::Cmd(CmdMsg::Done(code)));
    });
}

/// 强制递归删除目录：先常规删除，失败则清只读属性 + 长路径前缀重试。
pub fn force_remove_dir(path: &Path) -> Result<(), String> {
    if !path.exists() {
        return Ok(());
    }

    // 第一轮：常规删除
    if std::fs::remove_dir_all(path).is_ok() {
        return Ok(());
    }

    // 第二轮：逐项清属性后删除
    let target = long_path(path);
    if let Err(e) = clear_and_remove(&target) {
        return Err(format!("删除失败：{e}"));
    }
    match std::fs::remove_dir(&target) {
        Ok(()) => Ok(()),
        Err(_) if !path.exists() => Ok(()),
        Err(e) => Err(format!("删除目录失败：{e}")),
    }
}

fn clear_and_remove(dir: &Path) -> std::io::Result<()> {
    for entry in std::fs::read_dir(dir)? {
        let Ok(entry) = entry else { continue };
        let path = entry.path();
        let Ok(ft) = entry.file_type() else { continue };
        if ft.is_dir() {
            clear_and_remove(&path)?;
            with_path(std::fs::remove_dir(&path), &path)?;
        } else {
            clear_readonly(&path);
            with_path(std::fs::remove_file(&path), &path)?;
        }
    }
    Ok(())
}

/// 给 IO 错误补上具体路径，方便定位是哪个文件被占用
fn with_path<T>(r: std::io::Result<T>, p: &Path) -> std::io::Result<T> {
    r.map_err(|e| {
        std::io::Error::new(e.kind(), format!("{e}\n  文件：{}", friendly_path(p)))
    })
}

/// 去掉 `\\?\` 长路径前缀，避免展示时刺眼
fn friendly_path(p: &Path) -> String {
    let s = p.to_string_lossy().to_string();
    if let Some(rest) = s.strip_prefix("\\\\?\\UNC\\") {
        format!("\\\\{rest}")
    } else if let Some(rest) = s.strip_prefix("\\\\?\\") {
        rest.to_string()
    } else {
        s
    }
}

fn clear_readonly(path: &Path) {
    if let Ok(md) = std::fs::metadata(path) {
        let mut perm = md.permissions();
        if perm.readonly() {
            #[allow(clippy::permissions_set_readonly_false)]
            perm.set_readonly(false);
            let _ = std::fs::set_permissions(path, perm);
        }
    }
}

/// Windows 下给绝对路径加 `\\?\` 前缀，绕过 260 字符限制
fn long_path(p: &Path) -> PathBuf {
    #[cfg(windows)]
    {
        let s = p.to_string_lossy();
        if s.starts_with("\\\\?\\") {
            return p.to_path_buf();
        }
        let abs = std::path::absolute(p).unwrap_or_else(|_| p.to_path_buf());
        let s = abs.to_string_lossy();
        if let Some(rest) = s.strip_prefix("\\\\") {
            return PathBuf::from(format!("\\\\?\\UNC\\{rest}"));
        }
        return PathBuf::from(format!("\\\\?\\{s}"));
    }
    #[cfg(not(windows))]
    {
        p.to_path_buf()
    }
}

#[derive(serde::Deserialize)]
struct RawPy {
    key: String,
    version: String,
    #[serde(default)]
    path: Option<String>,
    #[serde(default)]
    variant: Option<String>,
}

/// 一个已安装的 Python 解释器（按版本去重后）
#[derive(Debug, Clone)]
pub struct PyEntry {
    pub key: String,
    pub version: String,
    pub impl_name: String,
    pub path: String,
    /// 是否由 uv 自行管理（位于 uv 的 python 目录下）
    pub managed: bool,
    pub free_threaded: bool,
}

impl PyEntry {
    pub fn tag(&self) -> &'static str {
        if self.managed {
            "uv"
        } else {
            "系统"
        }
    }
}

fn version_rank(v: &str) -> Vec<u32> {
    v.split(|c: char| !c.is_ascii_digit())
        .filter(|s| !s.is_empty())
        .filter_map(|s| s.parse::<u32>().ok())
        .collect()
}

/// 列出已安装的 Python（按版本号去重，uv 管理的优先）
pub fn list_pythons() -> Vec<PyEntry> {
    let mut cmd = base_command("uv");
    cmd.args([
        "python",
        "list",
        "--only-installed",
        "--output-format",
        "json",
        "--color",
        "never",
    ])
    .stdout(Stdio::piped())
    .stderr(Stdio::null());

    let Ok(out) = cmd.output() else {
        return Vec::new();
    };
    if !out.status.success() {
        return Vec::new();
    }
    let text = String::from_utf8_lossy(&out.stdout);
    let raw: Vec<RawPy> = serde_json::from_str(&text).unwrap_or_default();

    let mut map: std::collections::BTreeMap<String, PyEntry> = std::collections::BTreeMap::new();
    for r in raw {
        let path = r.path.unwrap_or_default();
        if path.is_empty() {
            continue;
        }
        let managed = path
            .to_ascii_lowercase()
            .replace('/', "\\")
            .contains("\\uv\\python\\");
        let entry = PyEntry {
            impl_name: r
                .key
                .split('-')
                .next()
                .unwrap_or("python")
                .to_string(),
            key: r.key,
            version: r.version,
            path,
            managed,
            free_threaded: r
                .variant
                .as_deref()
                .map(|v| v.contains("freethreaded"))
                .unwrap_or(false),
        };
        let score = (entry.managed as i32) * 1000 - (entry.path.len() as i32 / 8);
        match map.get(&entry.version) {
            Some(prev) => {
                let prev_score = (prev.managed as i32) * 1000 - (prev.path.len() as i32 / 8);
                if score > prev_score {
                    map.insert(entry.version.clone(), entry);
                }
            }
            None => {
                map.insert(entry.version.clone(), entry);
            }
        }
    }

    let mut list: Vec<PyEntry> = map.into_values().collect();
    list.sort_by(|a, b| version_rank(&b.version).cmp(&version_rank(&a.version)));
    list
}

#[derive(serde::Deserialize)]
struct PipItem {
    name: String,
    version: String,
}

/// 读取当前虚拟环境已安装包（同步调用，供后台线程使用）。
pub fn installed_packages(cwd: &Path) -> Vec<(String, String)> {
    let mut cmd = base_command("uv");
    cmd.args(["pip", "list", "--format=json", "--color", "never"])
        .current_dir(cwd)
        .stdout(Stdio::piped())
        .stderr(Stdio::null());

    let Ok(out) = cmd.output() else {
        return Vec::new();
    };
    if !out.status.success() {
        return Vec::new();
    }
    let text = String::from_utf8_lossy(&out.stdout);
    match serde_json::from_str::<Vec<PipItem>>(&text) {
        Ok(list) => list
            .into_iter()
            .map(|p| (crate::project::normalize(&p.name), p.version))
            .collect(),
        Err(_) => Vec::new(),
    }
}

/// `uv --version` 的原始输出。
pub fn uv_version() -> Option<String> {
    let mut cmd = base_command("uv");
    cmd.arg("--version")
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    let out = cmd.output().ok()?;
    if !out.status.success() {
        return None;
    }
    let raw = String::from_utf8_lossy(&out.stdout);
    let short: Vec<&str> = raw.split_whitespace().take(2).collect();
    if short.is_empty() {
        None
    } else {
        Some(short.join(" "))
    }
}

/// 可用于安装 uv 的 Python 解释器
#[derive(Debug, Clone)]
pub struct PythonCmd {
    pub program: String,
    pub prefix: Vec<String>,
}

impl PythonCmd {
    pub fn display(&self) -> String {
        if self.prefix.is_empty() {
            self.program.clone()
        } else {
            format!("{} {}", self.program, self.prefix.join(" "))
        }
    }
}

/// 依次尝试 python / py -3 / python3
pub fn detect_python() -> Option<PythonCmd> {
    let candidates: [(&str, &[&str]); 3] = [
        ("python", &[]),
        ("py", &["-3"]),
        ("python3", &[]),
    ];
    for (prog, prefix) in candidates {
        let mut c = base_command(prog);
        c.args(prefix)
            .arg("--version")
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        if let Ok(o) = c.output() {
            if o.status.success() {
                return Some(PythonCmd {
                    program: prog.to_string(),
                    prefix: prefix.iter().map(|s| s.to_string()).collect(),
                });
            }
        }
    }
    None
}

/// 获取 .venv 里的 Python 版本，用于界面展示。
pub fn venv_python_version(cwd: &Path) -> Option<String> {
    let cfg = cwd.join(".venv").join("pyvenv.cfg");
    let txt = std::fs::read_to_string(cfg).ok()?;
    for line in txt.lines() {
        let line = line.trim();
        if let Some((k, v)) = line.split_once('=') {
            if k.trim() == "version" {
                let v = v.trim().to_string();
                if !v.is_empty() {
                    return Some(v);
                }
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn collect(input: &[u8]) -> Vec<String> {
        let (tx, rx) = std::sync::mpsc::channel();
        pump(std::io::Cursor::new(input.to_vec()), Stream::Out, tx);
        rx.try_iter()
            .filter_map(|e| match e {
                AppEvent::Cmd(CmdMsg::Line(_, t)) => Some(format!("L:{t}")),
                AppEvent::Cmd(CmdMsg::Partial(_, t)) => Some(format!("P:{t}")),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn crlf_is_single_line() {
        assert_eq!(collect(b"a\r\nb\n"), vec!["L:a", "L:b"]);
    }

    #[test]
    fn cr_progress_is_partial() {
        assert_eq!(
            collect(b"10%\r20%\r30%\n"),
            vec!["P:10%", "P:20%", "L:30%"]
        );
    }

    #[test]
    fn utf8_not_split() {
        assert_eq!(collect("中文输出\r\n".as_bytes()), vec!["L:中文输出"]);
    }

    #[test]
    fn trailing_text_flushed() {
        assert_eq!(collect(b"done"), vec!["L:done"]);
    }
}
