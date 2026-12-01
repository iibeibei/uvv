//! 应用状态、事件模型与键位处理。

use std::path::PathBuf;
use std::sync::mpsc::Sender;

use crossterm::event::{Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers};

use crate::proc::{self, CmdMsg, Stream};
use crate::project::{self, Project};

#[derive(Debug)]
pub enum AppEvent {
    Input(Event),
    Tick,
    Cmd(CmdMsg),
    Installed(Vec<(String, String)>),
    /// .venv 删除结果
    Removed(Result<(), String>),
    /// 版本检查结果
    UpdateAvailable(Option<crate::update::ReleaseInfo>),
    /// 更新执行结果
    UpdateDone(Result<(), String>),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Pane {
    Actions,
    Deps,
    Logs,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum PromptKind {
    AddDep,
    RunCmd,
    InitProject,
}

pub struct Prompt {
    pub kind: PromptKind,
    pub title: String,
    pub hint: String,
    pub value: String,
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub enum ConfirmAction {
    RemoveVenv,
    UninstallPython { key: String, version: String },
    ForcePin { version: String },
    MigratePipenv,
    MigrateRequirements,
    Update { version: String },
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum PickerAction {
    /// 选择版本并写入 .python-version
    Pin,
    /// 管理已安装版本：Enter 卸载，i 安装
    Manage,
}

pub struct PickerItem {
    pub label: String,
    pub meta: String,
    pub tag: String,
    pub value: String,
    /// 非空表示不满足项目约束，需要用户二次确认才能强制选择
    pub note: Option<String>,
}

pub struct Picker {
    pub title: String,
    pub footer: String,
    pub items: Vec<PickerItem>,
    /// 输入框内容，实时过滤下方列表
    pub query: String,
    /// 在过滤结果中的下标
    pub selected: usize,
    pub action: PickerAction,
}

impl Picker {
    /// 按输入过滤，返回 items 中的下标
    pub fn filtered(&self) -> Vec<usize> {
        let q = self.query.trim().to_lowercase();
        if q.is_empty() {
            return (0..self.items.len()).collect();
        }
        self.items
            .iter()
            .enumerate()
            .filter(|(_, it)| {
                it.label.to_lowercase().contains(&q)
                    || it.meta.to_lowercase().contains(&q)
                    || it.tag.to_lowercase().contains(&q)
            })
            .map(|(i, _)| i)
            .collect()
    }

    pub fn current(&self) -> Option<&PickerItem> {
        let f = self.filtered();
        f.get(self.selected).and_then(|&i| self.items.get(i))
    }
}

pub struct SetupOption {
    pub label: &'static str,
    pub program: String,
    pub args: Vec<String>,
    pub note: String,
    pub enabled: bool,
}

pub struct SetupState {
    pub options: Vec<SetupOption>,
    pub selected: usize,
}

pub struct Confirm {
    pub title: String,
    pub message: String,
    pub action: ConfirmAction,
}

pub struct Action {
    pub key: char,
    pub label: &'static str,
    pub desc: &'static str,
    pub needs_input: Option<PromptKind>,
}

pub static ACTIONS: &[Action] = &[
    Action { key: 's', label: "Sync",     desc: "同步环境",              needs_input: None },
    Action { key: 'l', label: "Lock",     desc: "更新锁文件",              needs_input: None },
    Action { key: 'a', label: "Add",      desc: "添加依赖",        needs_input: Some(PromptKind::AddDep) },
    Action { key: 'd', label: "Remove",   desc: "移除选中",     needs_input: None },
    Action { key: 'r', label: "Run",      desc: "执行命令",        needs_input: Some(PromptKind::RunCmd) },
    Action { key: 't', label: "Test",     desc: "运行测试",       needs_input: None },
    Action { key: 'T', label: "Tree",     desc: "依赖树",              needs_input: None },
    Action { key: 'v', label: "Venv",     desc: "重建环境",     needs_input: None },
    Action { key: 'U', label: "Upgrade",  desc: "升级全部",   needs_input: None },
    Action { key: 'V', label: "Purge",    desc: "强制删除 .venv", needs_input: None },
    Action { key: 'p', label: "Python",   desc: "选择 Python 版本", needs_input: None },
    Action { key: 'P', label: "PyMgmt",   desc: "管理 Python 版本", needs_input: None },
    Action { key: 'o', label: "Outdated", desc: "检查可升级", needs_input: None },
    Action { key: 'c', label: "Clean",    desc: "清理缓存",       needs_input: None },
    Action { key: 'i', label: "Init",     desc: "初始化项目",              needs_input: Some(PromptKind::InitProject) },
    Action { key: 'm', label: "Migrate",  desc: "从 Pipenv 迁移", needs_input: None },
];

/// 生成安装方式列表，pip 优先
pub fn build_setup(python: Option<&crate::proc::PythonCmd>) -> SetupState {
    let mut options = Vec::new();

    match python {
        Some(py) => {
            let mut args = py.prefix.clone();
            for a in ["-m", "pip", "install", "-U", "uv"] {
                args.push(a.to_string());
            }
            options.push(SetupOption {
                label: "pip",
                program: py.program.clone(),
                args,
                note: format!("{} -m pip install -U uv", py.display()),
                enabled: true,
            });
        }
        None => options.push(SetupOption {
            label: "pip",
            program: String::new(),
            args: Vec::new(),
            note: "未检测到 Python，无法使用".to_string(),
            enabled: false,
        }),
    }

    options.push(SetupOption {
        label: "winget",
        program: "winget".to_string(),
        args: [
            "install",
            "--id",
            "astral-sh.uv",
            "-e",
            "--accept-source-agreements",
            "--accept-package-agreements",
        ]
        .iter()
        .map(|s| s.to_string())
        .collect(),
        note: "winget install --id=astral-sh.uv -e".to_string(),
        enabled: true,
    });

    options.push(SetupOption {
        label: "script",
        program: "powershell".to_string(),
        args: [
            "-NoProfile",
            "-ExecutionPolicy",
            "Bypass",
            "-Command",
            "irm https://astral.sh/uv/install.ps1 | iex",
        ]
        .iter()
        .map(|s| s.to_string())
        .collect(),
        note: "官方脚本 irm https://astral.sh/uv/install.ps1".to_string(),
        enabled: true,
    });

    let selected = options.iter().position(|o| o.enabled).unwrap_or(0);
    SetupState { options, selected }
}

pub struct App {
    pub project: Project,
    pub uv_version: Option<String>,
    pub pane: Pane,
    pub action_idx: usize,
    pub dep_idx: usize,
    pub logs: Vec<(u8, String)>,
    pub log_scroll: usize,
    pub auto_scroll: bool,
    pub prompt: Option<Prompt>,
    pub confirm: Option<Confirm>,
    pub picker: Option<Picker>,
    /// 待执行命令队列（例如 install 成功后自动 pin）
    pub queue: std::collections::VecDeque<Vec<String>>,
    /// 检测到的新版本
    pub update: Option<crate::update::ReleaseInfo>,
    pub update_checked: bool,
    pub update_enabled: bool,
    /// 未检测到 uv 时进入安装引导
    pub uv_missing: bool,
    pub setup: Option<SetupState>,
    pub busy: bool,
    pub busy_label: String,
    /// 当前命令开始时间，用于显示已运行时长
    pub busy_start: Option<std::time::Instant>,
    /// 上一条日志是否为 \r 增量行（下一行应覆盖它）
    pub tail_partial: bool,
    /// 当前命令是否被用户取消
    pub cancelled: bool,
    /// 正在运行的 uv 子进程 PID 表
    pub pids: crate::proc::Registry,
    pub status: String,
    pub quit: bool,
    pub help: bool,
    pub tick: u64,
    pub tx: Option<Sender<AppEvent>>,
}

const MAX_LOG_LINES: usize = 4000;

impl App {
    pub fn new(cwd: PathBuf, uv_version: Option<String>) -> App {
        let root = project::find_project_root(&cwd);
        let project = Project::load(&root);
        let uv_missing = uv_version.is_none();
        let python = if uv_missing {
            crate::proc::detect_python()
        } else {
            None
        };
        let setup = if uv_missing {
            Some(build_setup(python.as_ref()))
        } else {
            None
        };

        let status = if uv_missing {
            "未检测到 uv，请选择一种方式安装".to_string()
        } else if project.has_pyproject {
            if project.root != cwd {
                format!("已定位到 {}/ · {} 个依赖", project.name, project.deps.len())
            } else {
                format!("已加载 {} · {} 个依赖", project.name, project.deps.len())
            }
        } else {
            "当前目录没有 pyproject.toml，按 i 初始化".to_string()
        };
        App {
            project,
            uv_version,
            pane: Pane::Actions,
            action_idx: 0,
            dep_idx: 0,
            logs: if uv_missing {
                vec![
                    (1, " 未在 PATH 中找到 uv 命令".to_string()),
                    (3, " 选择上面的安装方式后按 Enter 执行".to_string()),
                ]
            } else {
                vec![
                    (3, " uvv · uv 项目终端管理器".to_string()),
                    (
                        3,
                        " 快捷键：j/k 移动 · Tab 切换面板 · Enter 执行 · ? 帮助 · q 退出".to_string(),
                    ),
                ]
            },
            log_scroll: 0,
            auto_scroll: true,
            prompt: None,
            confirm: None,
            picker: None,
            queue: std::collections::VecDeque::new(),
            update: None,
            update_checked: false,
            update_enabled: true,
            uv_missing,
            setup,
            busy: false,
            busy_label: String::new(),
            busy_start: None,
            tail_partial: false,
            cancelled: false,
            pids: crate::proc::new_registry(),
            status,
            quit: false,
            help: false,
            tick: 0,
            tx: None,
        }
    }

    pub fn push_log(&mut self, kind: u8, text: String) {
        let mut first = true;
        for line in text.split('\n') {
            let line = line.trim_end().to_string();
            if first && self.tail_partial {
                if let Some(last) = self.logs.last_mut() {
                    last.0 = kind;
                    last.1 = line;
                    first = false;
                    continue;
                }
            }
            self.logs.push((kind, line));
            first = false;
        }
        self.tail_partial = false;
        self.trim_logs();
    }

    /// 覆盖式写入 \r 增量行（进度条 / 等待锁提示）
    pub fn push_partial(&mut self, kind: u8, text: String) {
        let text = text.trim_end().to_string();
        if self.tail_partial {
            if let Some(last) = self.logs.last_mut() {
                if last.0 == kind {
                    last.1 = text;
                    return;
                }
            }
        }
        self.logs.push((kind, text));
        self.tail_partial = true;
        self.trim_logs();
    }

    fn trim_logs(&mut self) {
        if self.logs.len() > MAX_LOG_LINES {
            let excess = self.logs.len() - MAX_LOG_LINES;
            self.logs.drain(0..excess);
        }
    }

    /// 当前命令已运行秒数
    pub fn elapsed_secs(&self) -> Option<u64> {
        self.busy_start.map(|t| t.elapsed().as_secs())
    }

    pub fn reload(&mut self) {
        let p = Project::load(&self.project.root);
        let old = std::mem::take(&mut self.project);
        self.project = p;
        // 保留已解析到的版本信息，避免刷新时闪回
        for d in self.project.deps.iter_mut() {
            if let Some(prev) = old.deps.iter().find(|x| x.key == d.key) {
                d.installed = prev.installed.clone();
            }
        }
        if self.dep_idx >= self.project.deps.len() {
            self.dep_idx = self.project.deps.len().saturating_sub(1);
        }
    }

    pub fn set_installed(&mut self, list: Vec<(String, String)>) {
        self.project.apply_installed(&list);
    }

    pub fn tick(&mut self) {
        self.tick = self.tick.wrapping_add(1);
    }

    pub fn spinner(&self) -> &'static str {
        const FRAMES: [&str; 4] = ["|", "/", "-", "\\"];
        FRAMES[(self.tick / 2 % 4) as usize]
    }

    // ---------- 键位 ----------

    pub fn handle_key(&mut self, k: KeyEvent) {
        if k.kind != KeyEventKind::Press {
            return;
        }
        if k.modifiers.contains(KeyModifiers::CONTROL) && matches!(k.code, KeyCode::Char('c')) {
            self.quit = true;
            return;
        }
        if k.modifiers.contains(KeyModifiers::CONTROL) && matches!(k.code, KeyCode::Char('u')) {
            self.start_update();
            return;
        }
        // 安装引导页独占键盘
        if self.uv_missing {
            self.handle_setup_key(k);
            return;
        }
        if self.help {
            self.help = false;
            return;
        }
        if self.confirm.is_some() {
            self.handle_confirm_key(k);
            return;
        }
        if self.picker.is_some() {
            self.handle_picker_key(k);
            return;
        }
        if self.prompt.is_some() {
            self.handle_prompt_key(k);
            return;
        }

        match k.code {
            KeyCode::Char('q') => self.quit = true,
            KeyCode::Esc => {
                if self.busy {
                    self.cancel_current();
                }
            }
            KeyCode::Char('x') => {
                if self.busy {
                    self.cancel_current();
                }
            }
            KeyCode::Char('?') => self.help = true,
            KeyCode::Tab => self.cycle_pane(false),
            KeyCode::BackTab => self.cycle_pane(true),
            KeyCode::Char('j') | KeyCode::Down => self.move_by(1),
            KeyCode::Char('k') | KeyCode::Up => self.move_by(-1),
            KeyCode::Char('g') => self.jump(false),
            KeyCode::Char('G') => self.jump(true),
            KeyCode::PageDown => self.scroll_logs(6),
            KeyCode::PageUp => self.scroll_logs(-6),
            KeyCode::Enter => self.enter(),
            KeyCode::Char('R') => {
                self.reload();
                self.request_installed();
                self.status = "已刷新项目信息".to_string();
            }
            KeyCode::Char(c) => {
                if let Some(a) = ACTIONS.iter().find(|a| a.key == c) {
                    self.dispatch(a);
                }
            }
            _ => {}
        }
    }

    fn cycle_pane(&mut self, back: bool) {
        self.pane = match (self.pane, back) {
            (Pane::Actions, false) => Pane::Deps,
            (Pane::Deps, false) => Pane::Logs,
            (Pane::Logs, false) => Pane::Actions,
            (Pane::Actions, true) => Pane::Logs,
            (Pane::Deps, true) => Pane::Actions,
            (Pane::Logs, true) => Pane::Deps,
        };
    }

    fn move_by(&mut self, delta: i32) {
        match self.pane {
            Pane::Actions => {
                let n = ACTIONS.len();
                self.action_idx = step(self.action_idx, delta, n);
            }
            Pane::Deps => {
                let n = self.project.deps.len();
                if n > 0 {
                    self.dep_idx = step(self.dep_idx, delta, n);
                }
            }
            Pane::Logs => self.scroll_logs(delta * 2),
        }
    }

    fn jump(&mut self, to_end: bool) {
        match self.pane {
            Pane::Actions => self.action_idx = if to_end { ACTIONS.len() - 1 } else { 0 },
            Pane::Deps => {
                self.dep_idx = if to_end {
                    self.project.deps.len().saturating_sub(1)
                } else {
                    0
                }
            }
            Pane::Logs => {
                if to_end {
                    self.auto_scroll = true;
                } else {
                    self.auto_scroll = false;
                    self.log_scroll = 0;
                }
            }
        }
    }

    fn scroll_logs(&mut self, delta: i32) {
        self.auto_scroll = false;
        let cur = self.log_scroll as i32 + delta;
        self.log_scroll = cur.max(0) as usize;
        // 拉到底部时恢复自动跟随
        if self.log_scroll + 1 >= self.logs.len() {
            self.auto_scroll = true;
        }
    }

    fn enter(&mut self) {
        match self.pane {
            Pane::Actions => {
                if let Some(a) = ACTIONS.get(self.action_idx) {
                    self.dispatch(a);
                }
            }
            Pane::Deps => self.remove_selected(),
            Pane::Logs => self.auto_scroll = true,
        }
    }

    fn dispatch(&mut self, a: &Action) {
        if a.key == 'i' && self.project.has_pyproject {
            self.push_log(3, "已是 uv 项目，无需执行 uv init".to_string());
            self.status = "已是 uv 项目".to_string();
            return;
        }
        if let Some(kind) = a.needs_input {
            self.open_prompt(kind);
            return;
        }
        match a.key {
            's' => self.run_uv(vec!["sync".into()]),
            'l' => self.run_uv(vec!["lock".into()]),
            'd' => self.remove_selected(),
            't' => self.run_uv(vec!["run".into(), "pytest".into()]),
            'T' => self.run_uv(vec!["tree".into()]),
            'v' => self.run_uv(vec!["venv".into(), "--clear".into()]),
            'U' => self.run_uv(vec!["lock".into(), "--upgrade".into()]),
            'V' => self.confirm_remove_venv(),
            'm' => self.confirm_migrate(),
            'p' => self.open_python_picker(PickerAction::Pin),
            'P' => self.open_python_picker(PickerAction::Manage),
            'o' => self.run_uv(vec!["pip".into(), "list".into(), "--outdated".into()]),
            'c' => {
                self.push_log(
                    3,
                    "提示：清理缓存会删除全部已缓存包；若 uv 托管的 Python 因此失效，可在 P 管理器中重新安装".to_string(),
                );
                self.run_uv(vec!["cache".into(), "clean".into(), "--force".into()])
            }
            _ => {}
        }
    }

    fn open_prompt(&mut self, kind: PromptKind) {
        let (title, hint, prefill) = match kind {
            PromptKind::AddDep => (
                "添加依赖".to_string(),
                "包名或约束，如 requests、rich、httpx>=0.27".to_string(),
                String::new(),
            ),
            PromptKind::RunCmd => (
                "运行命令".to_string(),
                "命令与参数，如 python main.py / pytest -q".to_string(),
                String::new(),
            ),
            PromptKind::InitProject => {
                let dir = self.dir_name();
                let slug = project::slugify(&dir);
                let hint = if project::is_valid_package_name(&dir) {
                    "目录名可直接作为包名，回车确认".to_string()
                } else {
                    format!("目录名「{}」不是合法包名，请填写英文包名", dir)
                };
                (format!("初始化项目 · {}", dir), hint, slug)
            }
        };
        self.prompt = Some(Prompt {
            kind,
            title,
            hint,
            value: prefill,
        });
    }

    fn dir_name(&self) -> String {
        self.project
            .root
            .file_name()
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_else(|| "project".to_string())
    }

    fn handle_confirm_key(&mut self, k: KeyEvent) {
        let action = match k.code {
            KeyCode::Enter | KeyCode::Char('y') | KeyCode::Char('Y') => {
                self.confirm.take().map(|c| c.action)
            }
            KeyCode::Esc | KeyCode::Char('n') | KeyCode::Char('N') | KeyCode::Char('q') => {
                self.confirm = None;
                self.status = "已取消".to_string();
                None
            }
            _ => None,
        };
        if let Some(action) = action {
            match action {
                ConfirmAction::RemoveVenv => self.force_remove_venv(),
                ConfirmAction::UninstallPython { key, version } => {
                    self.push_log(3, format!("卸载 Python {version}"));
                    self.run_uv(vec!["python".into(), "uninstall".into(), key]);
                }
                ConfirmAction::ForcePin { version } => self.force_pin_python(version),
                ConfirmAction::MigratePipenv => self.run_migrate(),
                ConfirmAction::Update { version } => self.run_update(version),
                ConfirmAction::MigrateRequirements => self.run_migrate_reqs(),
            }
        }
    }

    fn open_python_picker(&mut self, action: PickerAction) {
        self.status = "正在读取 Python 版本…".to_string();
        let entries = crate::proc::list_pythons();
        if entries.is_empty() {
            self.push_log(
                1,
                "未找到已安装的 Python（可按 P 打开管理器后输入 i 安装）".to_string(),
            );
            self.status = "没有可用的 Python".to_string();
            return;
        }

        let req = self.project.python_req.clone();
        let items: Vec<PickerItem> = entries
            .into_iter()
            .map(|e| {
                let mut meta = e.impl_name.clone();
                if e.free_threaded {
                    meta.push_str(" · 无 GIL");
                }
                let note = if action == PickerAction::Pin
                    && !project::version_satisfies(&req, &e.version)
                {
                    Some(format!("不满足 {req}"))
                } else {
                    None
                };
                PickerItem {
                    tag: e.tag().to_string(),
                    label: e.version,
                    meta,
                    value: e.key,
                    note,
                }
            })
            .collect();

        let (title, footer) = match action {
            PickerAction::Pin => (
                "选择 Python 版本".to_string(),
                " 输入过滤 · ↑↓ 选择 · Enter 确认 · Esc 取消".to_string(),
            ),
            PickerAction::Manage => (
                "管理已安装的 Python".to_string(),
                " 输入过滤 · ↑↓ 选择 · Enter 卸载 · Esc 取消".to_string(),
            ),
        };

        self.picker = Some(Picker {
            title,
            footer,
            items,
            query: String::new(),
            selected: 0,
            action,
        });
        self.status = "已列出已安装的 Python 版本".to_string();
    }

    fn handle_picker_key(&mut self, k: KeyEvent) {
        if self.picker.is_none() {
            return;
        }

        match k.code {
            KeyCode::Esc => {
                let has_query = self
                    .picker
                    .as_ref()
                    .map(|p| !p.query.is_empty())
                    .unwrap_or(false);
                if has_query {
                    if let Some(p) = self.picker.as_mut() {
                        p.query.clear();
                        p.selected = 0;
                    }
                } else {
                    self.picker = None;
                }
                return;
            }
            KeyCode::Enter => {
                if k.modifiers.contains(KeyModifiers::CONTROL) {
                    let q = self.picker_query();
                    self.picker_install(q);
                } else {
                    self.picker_submit();
                }
                return;
            }
            KeyCode::Backspace => {
                if let Some(p) = self.picker.as_mut() {
                    p.query.pop();
                    p.selected = 0;
                }
                return;
            }
            KeyCode::Up => {
                self.picker_move(-1);
                return;
            }
            KeyCode::Down => {
                self.picker_move(1);
                return;
            }
            KeyCode::PageUp => {
                self.picker_move(-5);
                return;
            }
            KeyCode::PageDown => {
                self.picker_move(5);
                return;
            }
            KeyCode::Tab => {
                // 用选中项补全输入框
                let fill = self
                    .picker
                    .as_ref()
                    .and_then(|p| p.current().map(|it| it.label.clone()));
                if let Some(v) = fill {
                    if let Some(p) = self.picker.as_mut() {
                        p.query = v;
                        p.selected = 0;
                    }
                }
                return;
            }
            KeyCode::Char(c) => {
                if !k.modifiers.contains(KeyModifiers::CONTROL) {
                    if let Some(p) = self.picker.as_mut() {
                        p.query.push(c);
                        p.selected = 0;
                    }
                }
                return;
            }
            _ => {}
        }
    }

    fn picker_query(&self) -> String {
        self.picker
            .as_ref()
            .map(|p| p.query.trim().to_string())
            .unwrap_or_default()
    }

    fn picker_move(&mut self, delta: i32) {
        let n = self
            .picker
            .as_ref()
            .map(|p| p.filtered().len())
            .unwrap_or(0);
        if n == 0 {
            return;
        }
        let cur = self.picker.as_ref().map(|p| p.selected).unwrap_or(0) as i32;
        let next = (cur + delta).rem_euclid(n as i32) as usize;
        if let Some(p) = self.picker.as_mut() {
            p.selected = next;
        }
    }

    /// 没有匹配项时，把输入当成版本号去安装
    fn picker_install(&mut self, version: String) {
        if version.is_empty() {
            return;
        }
        let action = self
            .picker
            .as_ref()
            .map(|p| p.action)
            .unwrap_or(PickerAction::Pin);
        self.picker = None;

        match action {
            PickerAction::Pin => {
                self.push_log(
                    3,
                    format!("{version} 未安装，开始安装（完成后自动 pin）"),
                );
                self.run_uv(vec!["python".into(), "install".into(), version.clone()]);
                self.queue
                    .push_back(vec!["python".into(), "pin".into(), version]);
            }
            PickerAction::Manage => {
                self.run_uv(vec!["python".into(), "install".into(), version]);
            }
        }
    }

    fn picker_submit(&mut self) {
        let Some(p) = self.picker.as_ref() else { return };
        let action = p.action;
        let query = p.query.trim().to_string();
        let picked = p
            .current()
            .map(|it| (it.label.clone(), it.value.clone(), it.note.clone()));
        self.picker = None;

        let Some((version, key, note)) = picked else {
            // 输入框里是未安装的版本
            self.picker_install(query);
            return;
        };

        match action {
            PickerAction::Pin => match note {
                Some(note) => {
                    let bound = project::requires_lower_bound(&version);
                    self.confirm = Some(Confirm {
                        title: "强制指定 Python 版本".to_string(),
                        message: format!(
                            "{version} {note}。\n将把 pyproject.toml 的 requires-python 改为 {bound}，\n同时把 .python-version 写入 {version}。",
                        ),
                        action: ConfirmAction::ForcePin { version },
                    });
                }
                None => self.run_uv(vec!["python".into(), "pin".into(), version]),
            },
            PickerAction::Manage => {
                self.confirm = Some(Confirm {
                    title: "卸载 Python".to_string(),
                    message: format!(
                        "将卸载 {version}（{key}）。\n依赖该版本的项目会无法运行，需重新安装。",
                    ),
                    action: ConfirmAction::UninstallPython { key, version },
                });
            }
        }
    }

    fn confirm_migrate(&mut self) {
        if !crate::pipenv::has_pipfile(&self.project.root) {
            if crate::reqs::has_requirements(&self.project.root) {
                self.confirm_migrate_reqs();
            } else {
                self.push_log(
                    3,
                    "未检测到 Pipfile 或 requirements.txt，无需迁移".to_string(),
                );
                self.status = "没有可迁移的文件".to_string();
            }
            return;
        }
        self.confirm_migrate_pipenv();
    }

    fn confirm_migrate_pipenv(&mut self) {
        let info = match crate::pipenv::parse(&self.project.root) {
            Ok(i) => i,
            Err(e) => {
                self.push_log(1, format!("[err] {e}"));
                self.status = "Pipfile 解析失败".to_string();
                return;
            }
        };

        let py = info.python.clone().unwrap_or_else(|| "未声明".to_string());
        let src = if info.used_lock {
            "Pipfile.lock 的精确版本"
        } else {
            "Pipfile 的版本约束（未找到 Pipfile.lock）"
        };
        let backup = if self.project.has_pyproject {
            "\n已存在 pyproject.toml，将先备份再覆盖。"
        } else {
            ""
        };

        self.confirm = Some(Confirm {
            title: "从 Pipenv 迁移到 uv".to_string(),
            message: format!(
                "检测到 Pipfile（Python {py}）\n\
                 {} 个依赖 / {} 个开发依赖 · 版本来源：{src}\n\
                 将生成 pyproject.toml 并执行 uv lock\n\
                 原 Pipfile / Pipfile.lock 保留不动{backup}",
                info.packages.len(),
                info.dev_packages.len()
            ),
            action: ConfirmAction::MigratePipenv,
        });
    }

    /// .python-version 里的 "3.12.11" -> "3.12"
    pub fn python_hint(&self) -> Option<String> {
        let pin = self.project.python_pin.as_ref()?;
        if pin.trim().is_empty() {
            return None;
        }
        let parts: Vec<&str> = pin.split('.').collect();
        if parts.len() >= 2 {
            Some(format!("{}.{}", parts[0], parts[1]))
        } else {
            Some(pin.clone())
        }
    }

    fn confirm_migrate_reqs(&mut self) {
        let info = match crate::reqs::parse(&self.project.root) {
            Ok(i) => i,
            Err(e) => {
                self.push_log(1, format!("[err] {e}"));
                self.status = "requirements 解析失败".to_string();
                return;
            }
        };
        let src = info.sources.join(" + ");
        let skip_note = if info.skipped > 0 {
            format!("\n跳过 {} 行选项/直链（-r、--index-url、git+ 等）", info.skipped)
        } else {
            String::new()
        };
        let backup = if self.project.has_pyproject {
            "\n已存在 pyproject.toml，将先备份再覆盖。"
        } else {
            ""
        };

        self.confirm = Some(Confirm {
            title: "从 requirements.txt 迁移到 uv".to_string(),
            message: format!(
                "来源：{src}{skip_note}\n\
                 {} 个依赖 / {} 个开发依赖\n\
                 将生成 pyproject.toml 并执行 uv lock\n\
                 原 requirements 文件保留不动{backup}",
                info.packages.len(),
                info.dev_packages.len()
            ),
            action: ConfirmAction::MigrateRequirements,
        });
    }

    fn run_migrate_reqs(&mut self) {
        let info = match crate::reqs::parse(&self.project.root) {
            Ok(i) => i,
            Err(e) => {
                self.push_log(1, format!("[err] {e}"));
                return;
            }
        };

        let name = project::slugify(&self.dir_name());
        let py = self.python_hint();
        let text = crate::reqs::build_pyproject(&name, "0.1.0", py.as_deref(), &info);
        let path = self.project.root.join("pyproject.toml");

        if path.is_file() {
            let bak = crate::pipenv::backup_path(&path);
            match std::fs::copy(&path, &bak) {
                Ok(_) => self.push_log(
                    3,
                    format!("已备份原 pyproject.toml -> {}", bak.display()),
                ),
                Err(e) => {
                    self.push_log(1, format!("[err] 备份失败，已中止：{e}"));
                    self.status = "迁移中止".to_string();
                    return;
                }
            }
        }

        if let Err(e) = std::fs::write(&path, text) {
            self.push_log(1, format!("[err] 写入 pyproject.toml 失败：{e}"));
            self.status = "迁移失败".to_string();
            return;
        }

        self.push_log(
            3,
            format!(
                "已生成 pyproject.toml：{} 个依赖 + {} 个开发依赖（包名 {name}）",
                info.packages.len(),
                info.dev_packages.len()
            ),
        );
        self.reload();
        self.run_uv(vec!["lock".into()]);
    }

    fn run_migrate(&mut self) {
        let info = match crate::pipenv::parse(&self.project.root) {
            Ok(i) => i,
            Err(e) => {
                self.push_log(1, format!("[err] {e}"));
                return;
            }
        };

        let name = project::slugify(&self.dir_name());
        let text = crate::pipenv::build_pyproject(&name, "0.1.0", &info);
        let path = self.project.root.join("pyproject.toml");

        if path.is_file() {
            let bak = crate::pipenv::backup_path(&path);
            match std::fs::copy(&path, &bak) {
                Ok(_) => self.push_log(
                    3,
                    format!("已备份原 pyproject.toml -> {}", bak.display()),
                ),
                Err(e) => {
                    self.push_log(1, format!("[err] 备份失败，已中止：{e}"));
                    self.status = "迁移中止".to_string();
                    return;
                }
            }
        }

        if let Err(e) = std::fs::write(&path, text) {
            self.push_log(1, format!("[err] 写入 pyproject.toml 失败：{e}"));
            self.status = "迁移失败".to_string();
            return;
        }

        self.push_log(
            3,
            format!(
                "已生成 pyproject.toml：{} 个依赖 + {} 个开发依赖（包名 {name}）",
                info.packages.len(),
                info.dev_packages.len()
            ),
        );
        self.reload();
        self.run_uv(vec!["lock".into()]);
    }

    fn confirm_remove_venv(&mut self) {
        let venv = self.project.root.join(".venv");
        if !venv.is_dir() {
            self.push_log(3, "未找到 .venv，无需删除".to_string());
            self.status = "没有 .venv".to_string();
            return;
        }
        self.confirm = Some(Confirm {
            title: "强制删除 .venv".to_string(),
            message: format!(
                "目标：{}\n将递归删除整个虚拟环境目录，不可撤销。\n删除后需重新执行 uv sync 才能恢复。",
                venv.display()
            ),
            action: ConfirmAction::RemoveVenv,
        });
    }

    /// 后台线程执行强制删除，避免大目录阻塞界面
    fn force_remove_venv(&mut self) {
        let venv = self.project.root.join(".venv");
        let Some(tx) = self.tx.clone() else {
            self.push_log(1, "[!] 事件通道未初始化".to_string());
            return;
        };
        self.busy = true;
        self.busy_start = Some(std::time::Instant::now());
        self.busy_label = "删除 .venv".to_string();
        self.status = "正在删除 .venv…".to_string();
        self.auto_scroll = true;
        self.push_log(2, format!("$ rm -rf {}", venv.display()));

        std::thread::spawn(move || {
            let r = crate::proc::force_remove_dir(&venv);
            let _ = tx.send(AppEvent::Removed(r));
        });
    }

    /// 强制指定版本：先放宽 pyproject.toml 的 requires-python，再正常 pin
    fn force_pin_python(&mut self, version: String) {
        let bound = project::requires_lower_bound(&version);
        let pyproject = self.project.root.join("pyproject.toml");

        match project::set_requires_python(&pyproject, &bound) {
            Ok(()) => {
                self.push_log(
                    3,
                    format!("已将 requires-python 调整为 {bound}"),
                );
                self.reload();
                self.run_uv(vec!["python".into(), "pin".into(), version]);
            }
            Err(e) => {
                self.push_log(1, format!("[err] {e}"));
                self.push_log(
                    3,
                    format!("改为仅写入 .python-version（保持 {version}，requires-python 未改动）"),
                );
                self.run_uv(vec![
                    "python".into(),
                    "pin".into(),
                    "--no-project".into(),
                    version,
                ]);
            }
        }
    }

    pub fn handle_removed(&mut self, result: Result<(), String>) {
        self.busy = false;
        self.busy_start = None;
        self.busy_label.clear();
        match result {
            Ok(()) => {
                self.push_log(3, "[ok] .venv 已删除".to_string());
                self.status = "已删除 .venv，按 s 重新同步".to_string();
            }
            Err(e) => {
                self.push_log(1, format!("[err] {e}"));
                self.push_log(
                    3,
                    "提示：Windows 下多为 python.exe 仍被 IDE/终端占用，关闭后重试".to_string(),
                );
                self.status = "删除失败".to_string();
            }
        }
        self.reload();
    }

    fn handle_prompt_key(&mut self, k: KeyEvent) {
        if self.prompt.is_none() {
            return;
        }
        match k.code {
            KeyCode::Esc => self.prompt = None,
            KeyCode::Enter => {
                let (kind, val) = {
                    let p = self.prompt.as_ref().expect("checked above");
                    (p.kind, p.value.trim().to_string())
                };
                self.prompt = None;
                if !val.is_empty() {
                    self.submit_prompt(kind, val);
                }
            }
            KeyCode::Backspace => {
                if let Some(p) = self.prompt.as_mut() {
                    p.value.pop();
                }
            }
            KeyCode::Char(c) => {
                if !k.modifiers.contains(KeyModifiers::CONTROL) {
                    if let Some(p) = self.prompt.as_mut() {
                        p.value.push(c);
                    }
                }
            }
            _ => {}
        }
    }

    fn submit_prompt(&mut self, kind: PromptKind, val: String) {
        let parts: Vec<String> = val.split_whitespace().map(|s| s.to_string()).collect();
        match kind {
            PromptKind::AddDep => {
                let mut args = vec!["add".to_string()];
                args.extend(parts);
                self.run_uv(args);
            }
            PromptKind::RunCmd => {
                let mut args = vec!["run".to_string()];
                args.extend(parts);
                self.run_uv(args);
            }
            PromptKind::InitProject => {
                let name = project::slugify(&val);
                self.push_log(3, format!("使用包名：{name}"));
                self.run_uv(vec!["init".into(), "--name".into(), name]);
            }
        }
    }

    fn remove_selected(&mut self) {
        let Some(d) = self.project.deps.get(self.dep_idx).cloned() else {
            self.status = "没有选中的依赖".to_string();
            return;
        };
        let mut args = vec!["remove".to_string(), d.name.clone()];
        if d.group != "main" {
            args.push("--group".to_string());
            args.push(d.group.clone());
        }
        self.run_uv(args);
    }

    // ---------- 自更新 ----------

    /// 启动后台版本检查（每个进程只查一次）
    pub fn start_update_check(&mut self) {
        if self.update_checked || !self.update_enabled || self.uv_missing {
            return;
        }
        let Some(tx) = self.tx.clone() else { return };
        self.update_checked = true;
        std::thread::spawn(move || {
            let found = crate::update::check().ok().flatten();
            let _ = tx.send(AppEvent::UpdateAvailable(found));
        });
    }

    pub fn handle_update_available(&mut self, info: Option<crate::update::ReleaseInfo>) {
        match info {
            Some(i) => {
                self.push_log(
                    3,
                    format!(
                        "发现新版本 {}（当前 v{}），按 Ctrl+U 更新",
                        i.tag,
                        crate::update::current_version()
                    ),
                );
                self.status = format!("新版本 {} 可用", i.tag);
                self.update = Some(i);
            }
            None => {
                if self.update.is_none() {
                    self.push_log(
                        3,
                        format!("已是最新版本 v{}", crate::update::current_version()),
                    );
                }
            }
        }
    }

    fn start_update(&mut self) {
        if let Some(info) = self.update.clone() {
            self.confirm = Some(Confirm {
                title: "更新 uvv".to_string(),
                message: format!(
                    "当前 v{} → 最新 {}\n将下载 {} 并替换当前可执行文件\n替换后需重启 uvv 生效",
                    crate::update::current_version(),
                    info.tag,
                    info.asset
                ),
                action: ConfirmAction::Update {
                    version: info.version.clone(),
                },
            });
        } else {
            // 没有已知更新：重新检查一次
            self.push_log(3, "正在检查更新…".to_string());
            self.status = "检查更新中…".to_string();
            self.update_checked = false;
            self.start_update_check();
        }
    }

    fn run_update(&mut self, version: String) {
        let Some(info) = self.update.clone() else {
            self.push_log(1, "[!] 没有可用的更新信息".to_string());
            return;
        };
        let Some(tx) = self.tx.clone() else { return };

        self.busy = true;
        self.busy_start = Some(std::time::Instant::now());
        self.busy_label = format!("更新到 v{version}");
        self.auto_scroll = true;
        self.status = format!("正在更新到 v{version}…");
        self.push_log(2, format!("$ self-update → v{version}"));

        std::thread::spawn(move || {
            let tx2 = tx.clone();
            let r = crate::update::download_and_replace(&info, |msg| {
                let _ = tx2.send(AppEvent::Cmd(CmdMsg::Line(Stream::Out, format!("  {msg}"))));
            });
            let _ = tx.send(AppEvent::UpdateDone(r));
        });
    }

    pub fn handle_update_done(&mut self, result: Result<(), String>) {
        self.busy = false;
        self.busy_start = None;
        self.busy_label.clear();
        match result {
            Ok(()) => {
                let v = self
                    .update
                    .as_ref()
                    .map(|i| i.tag.clone())
                    .unwrap_or_default();
                self.push_log(3, format!("[ok] 已更新到 {v}，重启 uvv 生效"));
                self.status = "已更新，重启生效".to_string();
                self.update = None;
            }
            Err(e) => {
                self.push_log(1, format!("[err] 更新失败：{e}"));
                self.push_log(
                    3,
                    "可手动从 Releases 页面下载对应平台产物替换".to_string(),
                );
                self.status = "更新失败".to_string();
            }
        }
    }

    // ---------- 安装引导 ----------

    fn handle_setup_key(&mut self, k: KeyEvent) {
        let Some(setup) = self.setup.as_ref() else {
            return;
        };
        let n = setup.options.len();
        if n == 0 {
            return;
        }

        match k.code {
            KeyCode::Char('q') => {
                self.quit = true;
                return;
            }
            KeyCode::Esc => {
                self.quit = true;
                return;
            }
            KeyCode::Enter => {
                let idx = setup.selected;
                self.run_setup_option(idx);
                return;
            }
            KeyCode::Char('r') => {
                if self.recheck_uv() {
                    self.push_log(3, "[ok] 已检测到 uv".to_string());
                } else {
                    self.push_log(1, "仍未检测到 uv".to_string());
                    self.status = "uv 仍不可用".to_string();
                }
                return;
            }
            _ => {}
        }

        let cur = setup.selected;
        let next = match k.code {
            KeyCode::Char('j') | KeyCode::Down => (cur + 1) % n,
            KeyCode::Char('k') | KeyCode::Up => (cur + n - 1) % n,
            KeyCode::Char('g') => 0,
            KeyCode::Char('G') => n - 1,
            _ => return,
        };
        if let Some(s) = self.setup.as_mut() {
            s.selected = next;
        }
    }

    fn run_setup_option(&mut self, idx: usize) {
        let Some(opt) = self
            .setup
            .as_ref()
            .and_then(|s| s.options.get(idx))
            .map(|o| (o.program.clone(), o.args.clone(), o.enabled, o.label))
        else {
            return;
        };
        let (program, args, enabled, label) = opt;
        if !enabled {
            self.push_log(
                1,
                format!("[!] {label} 方式不可用：未检测到 Python，请改用 winget 或官方脚本"),
            );
            self.status = format!("{label} 不可用");
            return;
        }
        self.push_log(3, format!("使用 {label} 方式安装 uv…"));
        self.run_cmd(program, args);
    }

    /// 重新探测 uv，成功则退出引导页
    pub fn recheck_uv(&mut self) -> bool {
        if let Some(v) = proc::uv_version() {
            self.uv_version = Some(v.clone());
            self.uv_missing = false;
            self.setup = None;
            self.push_log(3, format!("[ok] uv 已就绪：{v}"));
            self.status = format!("uv {v} 已就绪");
            self.reload();
            self.bootstrap();
            true
        } else {
            false
        }
    }

    // ---------- 命令执行 ----------

    pub fn run_uv(&mut self, args: Vec<String>) {
        self.run_cmd("uv".to_string(), args);
    }

    /// 执行任意外部程序（安装 uv 等）
    pub fn run_cmd(&mut self, program: String, args: Vec<String>) {
        if self.busy {
            self.push_log(3, "[!] 已有一条命令在执行，等待完成后再试".to_string());
            return;
        }
        self.start_cmd(program, args);
    }

    /// 真正启动一条命令（调用前需确保 busy == false）
    fn start_cmd(&mut self, program: String, args: Vec<String>) {
        let Some(tx) = self.tx.clone() else {
            self.push_log(1, "[!] 事件通道未初始化".to_string());
            return;
        };
        let display = if args.is_empty() {
            program.clone()
        } else {
            format!("{program} {}", args.join(" "))
        };
        self.busy = true;
        self.cancelled = false;
        self.busy_start = Some(std::time::Instant::now());
        self.busy_label = display.clone();
        self.auto_scroll = true;
        self.push_log(2, format!("$ {display}"));
        self.status = "执行中…".to_string();
        proc::spawn_cmd(program, args, self.project.root.clone(), tx, self.pids.clone());
    }

    /// 队列空闲时取出一条执行
    fn pump_queue(&mut self) {
        if self.busy {
            return;
        }
        if let Some(next) = self.queue.pop_front() {
            self.start_cmd("uv".to_string(), next);
        }
    }

    fn request_installed(&mut self) {
        if self.busy {
            // 正在跑 uv 命令时不并发启动 pip list，避免争抢 cache 锁
            return;
        }
        let Some(tx) = self.tx.clone() else { return };
        let cwd = self.project.root.clone();
        std::thread::spawn(move || {
            let list = proc::installed_packages(&cwd);
            let _ = tx.send(AppEvent::Installed(list));
        });
    }

    pub fn handle_cmd(&mut self, msg: CmdMsg) {
        match msg {
            CmdMsg::Line(stream, text) => {
                let kind = if stream == Stream::Err { 1 } else { 0 };
                self.note_output_hint(&text);
                self.push_log(kind, text);
            }
            CmdMsg::Partial(stream, text) => {
                let kind = if stream == Stream::Err { 1 } else { 0 };
                self.push_partial(kind, text);
            }
            CmdMsg::Done(code) => {
                let was_cancelled = self.cancelled;
                self.busy = false;
                self.busy_start = None;
                self.busy_label.clear();
                self.cancelled = false;
                self.tail_partial = false;
                if was_cancelled {
                    self.push_log(3, "[stop] 已取消当前命令".to_string());
                    self.status = "已取消".to_string();
                } else if code == 0 {
                    self.push_log(3, "[ok] 命令完成".to_string());
                    self.status = "完成".to_string();
                } else {
                    self.push_log(1, format!("[err] 退出码 {code}"));
                    self.status = format!("失败（退出码 {code}）");
                    let blocked = self
                        .logs
                        .iter()
                        .rev()
                        .take(60)
                        .any(|(_, t)| t.contains("os error 32") || t.contains("另一个程序正在使用"));
                    if blocked {
                        self.push_log(
                            3,
                            "提示：有文件正被其他程序占用（常见为 IDE / Python 进程 / MCP 插件），关闭后重试".to_string(),
                        );
                        self.status = "失败：文件被占用".to_string();
                    }
                }
                self.reload();

                // 安装引导阶段：命令成功后重新探测 uv
                if self.uv_missing && !was_cancelled && code == 0 {
                    if !self.recheck_uv() {
                        self.push_log(
                            1,
                            "仍未检测到 uv：若刚装到不在 PATH 的目录，请新开终端或手动把对应 bin/Scripts 目录加入 PATH".to_string(),
                        );
                        self.status = "uv 仍不可用".to_string();
                    }
                }

                if !was_cancelled && code == 0 {
                    if !self.queue.is_empty() {
                        // 队列里还有后续命令（如 install 后的 pin）
                        self.tail_partial = false;
                        self.pump_queue();
                        return;
                    }
                } else {
                    if !self.queue.is_empty() {
                        self.push_log(3, "[!] 前一条命令未成功，已取消后续步骤".to_string());
                        self.queue.clear();
                    }
                }
                if !was_cancelled && !self.uv_missing {
                    self.request_installed();
                }
            }
        }
    }

    /// 识别 uv 输出里的关键状态，给出可操作的中文提示
    fn note_output_hint(&mut self, text: &str) {
        let t = text.to_ascii_lowercase();
        if t.contains("is currently in-use") {
            self.status = "等待其他 uv 进程释放缓存锁（Esc 可取消）".to_string();
        } else if text.contains("os error 32") || text.contains("being used by another process") {
            self.status = "有文件被其他程序占用，请关闭后重试".to_string();
        } else if t.contains("failed to clear cache") {
            self.status = "缓存清理失败（存在被占用的文件）".to_string();
        }
    }

    /// 取消当前命令：终止 uv 进程树
    pub fn cancel_current(&mut self) {
        if !self.busy {
            self.status = "当前没有正在执行的命令".to_string();
            return;
        }
        let pids: Vec<u32> = self
            .pids
            .lock()
            .map(|g| g.clone())
            .unwrap_or_default();
        if pids.is_empty() {
            self.push_log(3, "[stop] 进程已结束，等待回收".to_string());
            return;
        }
        for p in pids {
            proc::kill_tree(p);
        }
        self.cancelled = true;
        if !self.queue.is_empty() {
            self.queue.clear();
            self.push_log(3, "[stop] 已清空后续命令".to_string());
        }
        self.status = "正在取消…".to_string();
        self.push_log(3, "[stop] 已发送终止信号".to_string());
    }

    pub fn bootstrap(&mut self) {
        self.request_installed();
    }
}

fn step(cur: usize, delta: i32, len: usize) -> usize {
    if len == 0 {
        return 0;
    }
    let next = cur as i32 + delta;
    if next < 0 {
        len - 1
    } else if next as usize >= len {
        0
    } else {
        next as usize
    }
}
