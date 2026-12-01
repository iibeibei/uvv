use std::io::{BufRead, BufReader, Read};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver};
use std::sync::Arc;
use std::thread;
use std::time::Duration;

#[cfg(windows)]
use std::os::windows::process::CommandExt;

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

#[derive(Debug, Clone)]
pub struct UvCommand {
    pub label: String,
    pub args: Vec<String>,
}

impl UvCommand {
    pub fn new(label: impl Into<String>, args: impl IntoIterator<Item = impl Into<String>>) -> Self {
        Self {
            label: label.into(),
            args: args.into_iter().map(Into::into).collect(),
        }
    }

    pub fn preview(&self) -> String {
        let mut command = String::from("uv");
        for argument in &self.args {
            command.push(' ');
            command.push_str(&quote_argument(argument));
        }
        command
    }
}

#[derive(Debug, Clone)]
pub struct UvEnvironment {
    pub found: bool,
    pub version: String,
    pub executable: Option<PathBuf>,
}

impl UvEnvironment {
    pub fn detect() -> Self {
        let mut command = Command::new("uv");
        command.arg("--version").stdout(Stdio::piped()).stderr(Stdio::piped());
        hide_console(&mut command);

        match command.output() {
            Ok(output) if output.status.success() => {
                let version = String::from_utf8_lossy(&output.stdout).trim().to_owned();
                Self {
                    found: true,
                    version: if version.is_empty() {
                        "uv".to_owned()
                    } else {
                        version
                    },
                    executable: locate_uv(),
                }
            }
            Ok(output) => {
                let stderr = String::from_utf8_lossy(&output.stderr).trim().to_owned();
                Self {
                    found: false,
                    version: if stderr.is_empty() {
                        "uv 无法启动".to_owned()
                    } else {
                        stderr
                    },
                    executable: None,
                }
            }
            Err(_) => Self {
                found: false,
                version: "未在 PATH 中找到 uv".to_owned(),
                executable: None,
            },
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OutputKind {
    Stdout,
    Stderr,
    System,
    Success,
    Error,
}

#[derive(Debug, Clone)]
pub struct OutputLine {
    pub kind: OutputKind,
    pub text: String,
}

#[derive(Debug)]
pub enum JobEvent {
    Output(OutputLine),
    Finished {
        success: bool,
        code: Option<i32>,
        cancelled: bool,
    },
}

pub struct RunningJob {
    pub label: String,
    pub preview: String,
    pub receiver: Receiver<JobEvent>,
    pub cancel: Arc<AtomicBool>,
}

impl RunningJob {
    pub fn request_cancel(&self) {
        self.cancel.store(true, Ordering::Relaxed);
    }

    pub fn is_cancelled(&self) -> bool {
        self.cancel.load(Ordering::Relaxed)
    }
}

pub fn start_job(root: PathBuf, command: UvCommand, context: egui::Context) -> RunningJob {
    let (sender, receiver) = mpsc::channel();
    let cancel = Arc::new(AtomicBool::new(false));
    let worker_cancel = Arc::clone(&cancel);
    let preview = command.preview();
    let label = command.label.clone();

    thread::spawn(move || {
        run_worker(root, command, sender, worker_cancel, context);
    });

    RunningJob {
        label,
        preview,
        receiver,
        cancel,
    }
}

fn run_worker(
    root: PathBuf,
    command: UvCommand,
    sender: mpsc::Sender<JobEvent>,
    cancel: Arc<AtomicBool>,
    context: egui::Context,
) {
    let mut process = Command::new("uv");
    process
        .args(&command.args)
        .current_dir(&root)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .env("NO_COLOR", "1")
        .env("CLICOLOR", "0")
        .env("UV_NO_PROGRESS", "1")
        .env("PYTHONUTF8", "1")
        .env("PYTHONIOENCODING", "utf-8")
        .env("TERM", "dumb");
    hide_console(&mut process);

    let mut child = match process.spawn() {
        Ok(child) => child,
        Err(error) => {
            let _ = sender.send(JobEvent::Output(OutputLine {
                kind: OutputKind::Error,
                text: format!("无法启动 uv：{error}"),
            }));
            let _ = sender.send(JobEvent::Finished {
                success: false,
                code: None,
                cancelled: false,
            });
            context.request_repaint();
            return;
        }
    };

    let stdout_reader = child.stdout.take().map(|stdout| {
        spawn_reader(stdout, sender.clone(), OutputKind::Stdout, context.clone())
    });
    let stderr_reader = child.stderr.take().map(|stderr| {
        spawn_reader(stderr, sender.clone(), OutputKind::Stderr, context.clone())
    });

    let mut cancelled = false;
    let status = loop {
        if cancel.load(Ordering::Relaxed) {
            cancelled = true;
            kill_process_tree(child.id());
            let _ = child.kill();
            break child.wait().ok();
        }

        match child.try_wait() {
            Ok(Some(status)) => break Some(status),
            Ok(None) => thread::sleep(Duration::from_millis(60)),
            Err(error) => {
                let _ = sender.send(JobEvent::Output(OutputLine {
                    kind: OutputKind::Error,
                    text: format!("读取 uv 进程状态失败：{error}"),
                }));
                let _ = child.kill();
                break child.wait().ok();
            }
        }
    };

    if let Some(reader) = stdout_reader {
        let _ = reader.join();
    }
    if let Some(reader) = stderr_reader {
        let _ = reader.join();
    }

    let success = status.as_ref().is_some_and(|status| status.success()) && !cancelled;
    let _ = sender.send(JobEvent::Finished {
        success,
        code: status.and_then(|status| status.code()),
        cancelled,
    });
    context.request_repaint();
}

fn spawn_reader<R: Read + Send + 'static>(
    reader: R,
    sender: mpsc::Sender<JobEvent>,
    kind: OutputKind,
    context: egui::Context,
) -> thread::JoinHandle<()> {
    thread::spawn(move || {
        let mut reader = BufReader::new(reader);
        let mut buffer = Vec::with_capacity(512);
        loop {
            buffer.clear();
            match reader.read_until(b'\n', &mut buffer) {
                Ok(0) => break,
                Ok(_) => {
                    let raw = String::from_utf8_lossy(&buffer);
                    let line = strip_ansi(&raw)
                        .trim_end_matches(|character| character == '\r' || character == '\n')
                        .to_owned();
                    let _ = sender.send(JobEvent::Output(OutputLine { kind, text: line }));
                    context.request_repaint();
                }
                Err(error) => {
                    let _ = sender.send(JobEvent::Output(OutputLine {
                        kind: OutputKind::Error,
                        text: format!("读取 uv 输出失败：{error}"),
                    }));
                    context.request_repaint();
                    break;
                }
            }
        }
    })
}

pub fn split_command_line(input: &str) -> Result<Vec<String>, String> {
    let mut arguments = Vec::new();
    let mut current = String::new();
    let mut quote: Option<char> = None;
    let mut token_started = false;
    let mut characters = input.chars().peekable();

    while let Some(character) = characters.next() {
        match quote {
            Some(active_quote) => {
                if character == active_quote {
                    quote = None;
                } else if character == '\\' && active_quote == '"' {
                    match characters.peek().copied() {
                        Some('"') | Some('\\') => {
                            current.push(characters.next().unwrap());
                        }
                        _ => current.push('\\'),
                    }
                } else {
                    current.push(character);
                }
            }
            None => match character {
                '"' | '\'' => {
                    quote = Some(character);
                    token_started = true;
                }
                '\\' => match characters.peek().copied() {
                    Some('"') | Some('\\') => {
                        current.push(characters.next().unwrap());
                        token_started = true;
                    }
                    _ => {
                        current.push('\\');
                        token_started = true;
                    }
                },
                character if character.is_whitespace() => {
                    if token_started {
                        arguments.push(std::mem::take(&mut current));
                        token_started = false;
                    }
                }
                _ => {
                    current.push(character);
                    token_started = true;
                }
            },
        }
    }

    if quote.is_some() {
        return Err("命令中存在未闭合的引号".to_owned());
    }
    if token_started {
        arguments.push(current);
    }
    Ok(arguments)
}

pub fn open_directory(path: &Path) -> Result<(), String> {
    #[cfg(windows)]
    let mut command = {
        let mut command = Command::new("explorer.exe");
        command.arg(path);
        command
    };

    #[cfg(target_os = "macos")]
    let mut command = {
        let mut command = Command::new("open");
        command.arg(path);
        command
    };

    #[cfg(all(unix, not(target_os = "macos")))]
    let mut command = {
        let mut command = Command::new("xdg-open");
        command.arg(path);
        command
    };

    hide_console(&mut command);
    command
        .spawn()
        .map(|_| ())
        .map_err(|error| format!("无法打开目录：{error}"))
}

pub fn uv_install_command() -> &'static str {
    "powershell -ExecutionPolicy ByPass -c \"irm https://astral.sh/uv/install.ps1 | iex\""
}

fn locate_uv() -> Option<PathBuf> {
    let mut command = Command::new("where.exe");
    command.arg("uv.exe").stdout(Stdio::piped()).stderr(Stdio::null());
    hide_console(&mut command);
    let output = command.output().ok()?;
    if !output.status.success() {
        return None;
    }
    String::from_utf8_lossy(&output.stdout)
        .lines()
        .map(str::trim)
        .find(|line| !line.is_empty())
        .map(PathBuf::from)
}

fn quote_argument(argument: &str) -> String {
    if argument.is_empty()
        || argument
            .chars()
            .any(|character| character.is_whitespace() || matches!(character, '"' | '\''))
    {
        format!("\"{}\"", argument.replace('"', "\\\""))
    } else {
        argument.to_owned()
    }
}

fn strip_ansi(input: &str) -> String {
    let mut output = String::with_capacity(input.len());
    let mut characters = input.chars().peekable();

    while let Some(character) = characters.next() {
        if character != '\u{1b}' {
            output.push(character);
            continue;
        }

        match characters.peek().copied() {
            Some('[') => {
                characters.next();
                while let Some(next) = characters.next() {
                    if ('@'..='~').contains(&next) {
                        break;
                    }
                }
            }
            Some(']') => {
                characters.next();
                let mut escaped = false;
                while let Some(next) = characters.next() {
                    if next == '\u{7}' {
                        break;
                    }
                    if escaped && next == '\\' {
                        break;
                    }
                    escaped = next == '\u{1b}';
                }
            }
            Some(_) => {
                characters.next();
            }
            None => {}
        }
    }

    output
}

fn hide_console(_command: &mut Command) {
    #[cfg(windows)]
    _command.creation_flags(CREATE_NO_WINDOW);
}

fn kill_process_tree(pid: u32) {
    #[cfg(windows)]
    {
        let mut command = Command::new("taskkill.exe");
        command
            .args(["/PID", &pid.to_string(), "/T", "/F"])
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        hide_console(&mut command);
        let _ = command.status();
    }

    #[cfg(not(windows))]
    {
        let _ = Command::new("kill")
            .args(["-TERM", &pid.to_string()])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splits_quoted_commands() {
        assert_eq!(
            split_command_line("python -c \"print('hello world')\"").unwrap(),
            vec!["python", "-c", "print('hello world')"]
        );
        assert_eq!(
            split_command_line("tool --path C:\\work\\demo").unwrap(),
            vec!["tool", "--path", "C:\\work\\demo"]
        );
        assert!(split_command_line("python \"unfinished").is_err());
    }

    #[test]
    fn removes_terminal_sequences() {
        assert_eq!(strip_ansi("\u{1b}[31mred\u{1b}[0m"), "red");
    }
}
