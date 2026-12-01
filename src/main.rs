//! uvv — uv 项目终端可视化管理器。
//! 在当前目录直接运行 `uvv` 即进入 TUI，所有 uv 操作都在当前目录执行。

mod app;
mod meta;
mod pipenv;
mod proc;
mod project;
mod reqs;
mod ui;
mod update;

use std::io;
use std::sync::mpsc;
use std::thread;
use std::time::Duration;

use crossterm::event::{self, DisableMouseCapture, EnableMouseCapture, Event};
use crossterm::execute;
use crossterm::terminal::{
    disable_raw_mode, enable_raw_mode, EnterAlternateScreen, LeaveAlternateScreen,
};
use ratatui::backend::CrosstermBackend;
use ratatui::Terminal;

use app::{App, AppEvent};

fn main() -> io::Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.iter().any(|a| a == "--version" || a == "-V") {
        println!("{} {}", meta::NAME, meta::VERSION);
        println!("{}", meta::REPO_URL);
        println!("by {}", meta::AUTHOR);
        return Ok(());
    }

    update::cleanup_old_binary();

    let cwd = std::env::current_dir()?;
    let uv_version = proc::uv_version();
    let mut app = App::new(cwd, uv_version);

    if args.iter().any(|a| a == "--dump") {
        return dump_frame(&mut app);
    }
    if args.iter().any(|a| a == "--selftest") {
        return selftest(&mut app);
    }
    if args.iter().any(|a| a == "--dump-help") {
        use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
        app.handle_key(KeyEvent::new(KeyCode::Char('?'), KeyModifiers::NONE));
        print!("{}", render_snapshot(&mut app));
        return Ok(());
    }
    if args.iter().any(|a| a == "--dump-python") {
        use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
        let key = if args.iter().any(|a| a == "--manage") { 'P' } else { 'p' };
        app.handle_key(KeyEvent::new(KeyCode::Char(key), KeyModifiers::NONE));
        if app.picker.is_none() {
            println!("未打开选择器");
            return Ok(());
        }
        if let Some(pos) = args.iter().position(|a| a == "--query") {
            if let Some(q) = args.get(pos + 1) {
                for ch in q.chars() {
                    app.handle_key(KeyEvent::new(KeyCode::Char(ch), KeyModifiers::NONE));
                }
            }
        }
        if let Some(pos) = args.iter().position(|a| a == "--select") {
            let n = args
                .get(pos + 1)
                .and_then(|s| s.parse::<usize>().ok())
                .unwrap_or(0);
            for _ in 0..n {
                app.handle_key(KeyEvent::new(KeyCode::Down, KeyModifiers::NONE));
            }
            app.handle_key(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE));
        }
        print!("{}", render_snapshot(&mut app));
        eprintln!("[status] {}", app.status);
        return Ok(());
    }
    if let Some(pos) = args.iter().position(|a| a == "--self-update-url") {
        // 调试用：用任意 URL（含 file://）走一遍下载-解压-替换
        let Some(url) = args.get(pos + 1).cloned() else {
            eprintln!("用法: uvv --self-update-url <url>");
            return Ok(());
        };
        let asset = update::asset_name().unwrap_or("uvv-package").to_string();
        let info = update::ReleaseInfo {
            tag: "local".to_string(),
            version: "local".to_string(),
            asset,
            url,
        };
        match update::download_and_replace(&info, |m| println!("  {m}")) {
            Ok(()) => println!("[ok] 替换完成"),
            Err(e) => {
                eprintln!("[err] {e}");
                std::process::exit(1);
            }
        }
        return Ok(());
    }
    if args.iter().any(|a| a == "--self-update") {
        let info = match update::check() {
            Ok(Some(i)) => i,
            Ok(None) => {
                println!("已是最新版本 v{}", update::current_version());
                return Ok(());
            }
            Err(e) => {
                eprintln!("检查更新失败：{e}");
                std::process::exit(1);
            }
        };
        println!("v{} → {}", update::current_version(), info.tag);
        match update::download_and_replace(&info, |m| println!("  {m}")) {
            Ok(()) => println!("[ok] 已更新，重启后生效"),
            Err(e) => {
                eprintln!("[err] {e}");
                std::process::exit(1);
            }
        }
        return Ok(());
    }
    if args.iter().any(|a| a == "--check-update") {
        match update::check() {
            Ok(Some(i)) => {
                println!("发现新版本 {}（当前 v{}）", i.tag, update::current_version());
                println!("产物 {} · {}", i.asset, i.url);
            }
            Ok(None) => println!("已是最新版本 v{}", update::current_version()),
            Err(e) => {
                eprintln!("检查失败：{e}");
                std::process::exit(1);
            }
        }
        return Ok(());
    }
    if args.iter().any(|a| a == "--dump-migrate") {
        use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
        app.handle_key(KeyEvent::new(KeyCode::Char('m'), KeyModifiers::NONE));
        print!("{}", render_snapshot(&mut app));
        return Ok(());
    }
    if args.iter().any(|a| a == "--migrate") {
        return migrate_cli(&mut app);
    }
    if let Some(pos) = args.iter().position(|a| a == "--install-pin") {
        if let Some(v) = args.get(pos + 1) {
            return install_pin_cli(&mut app, v.clone());
        }
    }
    if let Some(pos) = args.iter().position(|a| a == "--force-pin") {
        if let Some(v) = args.get(pos + 1) {
            return force_pin_cli(&app, v.clone());
        }
    }
    if args.iter().any(|a| a == "--purge-venv") {
        return purge_venv_cli(&mut app);
    }
    if let Some(pos) = args.iter().position(|a| a == "--exec") {
        return exec_once(&mut app, args[pos + 1..].to_vec());
    }

    if args.iter().any(|a| a == "--no-update-check")
        || std::env::var("UVV_NO_UPDATE_CHECK").is_ok()
    {
        app.update_enabled = false;
    }

    // 未安装 uv 时不退出，进入 TUI 内的安装引导页

    enable_raw_mode()?;
    let mut stdout = io::stdout();
    execute!(stdout, EnterAlternateScreen, EnableMouseCapture)?;
    let backend = CrosstermBackend::new(stdout);
    let mut terminal = Terminal::new(backend)?;

    install_panic_hook();

    let result = run(&mut terminal, &mut app);

    // 退出前清理本进程拉起的所有 uv 子进程，避免残留进程占住 cache 锁
    proc::kill_all(&app.pids);

    disable_raw_mode()?;
    execute!(
        terminal.backend_mut(),
        LeaveAlternateScreen,
        DisableMouseCapture
    )?;
    terminal.show_cursor()?;

    if let Err(e) = result {
        eprintln!("[uvv] 运行出错：{e}");
    }
    Ok(())
}

/// 自检模式：把界面渲染到离屏缓冲区并打印为纯文本（不进入 TUI）。
/// 把当前界面渲染到离屏缓冲区，返回纯文本（宽字符占位已跳过）
fn render_snapshot(app: &mut App) -> String {
    use ratatui::backend::TestBackend;

    let w = 118u16;
    let h = 34u16;
    let backend = TestBackend::new(w, h);
    let mut terminal = match Terminal::new(backend) {
        Ok(t) => t,
        Err(_) => return String::new(),
    };
    if terminal.draw(|f| ui::draw(f, &mut *app)).is_err() {
        return String::new();
    }
    let buffer = terminal.backend().buffer().clone();
    let mut out = String::new();
    for y in 0..h {
        let mut row = String::new();
        let mut skip = 0u16;
        for x in 0..w {
            if skip > 0 {
                skip -= 1;
                continue;
            }
            let sym = buffer[(x, y)].symbol();
            row.push_str(sym);
            let cw: usize = sym.chars().map(ui::char_w).max().unwrap_or(1);
            skip = (cw as u16).saturating_sub(1);
        }
        out.push_str(row.trim_end());
        out.push('\n');
    }
    out
}

fn dump_frame(app: &mut App) -> io::Result<()> {
    if !app.uv_missing {
        app.set_installed(proc::installed_packages(&app.project.root));
    }
    print!("{}", render_snapshot(app));
    Ok(())
}

/// 非交互：从 Pipfile / requirements.txt 迁移到 pyproject.toml
fn migrate_cli(app: &mut App) -> io::Result<()> {
    let root = app.project.root.clone();
    let name = project::slugify(
        &root
            .file_name()
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_else(|| "project".to_string()),
    );

    let (text, summary) = if pipenv::has_pipfile(&root) {
        let info = match pipenv::parse(&root) {
            Ok(i) => i,
            Err(e) => {
                eprintln!("[err] {e}");
                std::process::exit(1);
            }
        };
        let src = if info.used_lock {
            "Pipfile.lock 精确版本"
        } else {
            "Pipfile 版本约束"
        };
        (
            pipenv::build_pyproject(&name, "0.1.0", &info),
            format!(
                "来源 Pipfile（{src}）· {} 个依赖 / {} 个开发依赖",
                info.packages.len(),
                info.dev_packages.len()
            ),
        )
    } else if reqs::has_requirements(&root) {
        let info = match reqs::parse(&root) {
            Ok(i) => i,
            Err(e) => {
                eprintln!("[err] {e}");
                std::process::exit(1);
            }
        };
        (
            reqs::build_pyproject(&name, "0.1.0", app.python_hint().as_deref(), &info),
            format!(
                "来源 {} · {} 个依赖 / {} 个开发依赖（跳过 {} 行）",
                info.sources.join(" + "),
                info.packages.len(),
                info.dev_packages.len(),
                info.skipped
            ),
        )
    } else {
        println!("未检测到 Pipfile 或 requirements.txt：{}", root.display());
        return Ok(());
    };

    let path = root.join("pyproject.toml");
    if path.is_file() {
        let bak = pipenv::backup_path(&path);
        std::fs::copy(&path, &bak)?;
        println!("已备份 -> {}", bak.display());
    }
    std::fs::write(&path, &text)?;
    println!("已生成 {}", path.display());
    println!("{summary}");
    println!("--- pyproject.toml ---");
    print!("{text}");
    Ok(())
}

/// 非交互：安装指定版本后自动 pin（走完整命令队列）
fn install_pin_cli(app: &mut App, version: String) -> io::Result<()> {
    let before = app.logs.len();
    let (tx, rx) = mpsc::channel::<AppEvent>();
    app.tx = Some(tx);
    app.run_uv(vec!["python".into(), "install".into(), version.clone()]);
    app.queue.push_back(vec!["python".into(), "pin".into(), version]);
    drain_until_idle(app, &rx, 600);

    for (_, text) in app.logs.iter().skip(before) {
        println!("{text}");
    }
    println!("[status] {}", app.status);
    if app.status.contains("失败") {
        std::process::exit(1);
    }
    Ok(())
}

/// 非交互：放宽 requires-python 并强制 pin 指定版本
fn force_pin_cli(app: &App, version: String) -> io::Result<()> {
    use std::process::Command;

    let bound = project::requires_lower_bound(&version);
    let pyproject = app.project.root.join("pyproject.toml");
    println!(
        "目标版本 {version} / 原 requires-python {} -> {bound}",
        app.project.python_req
    );
    if let Err(e) = project::set_requires_python(&pyproject, &bound) {
        eprintln!("[err] {e}");
        std::process::exit(1);
    }
    println!("已更新 {}", pyproject.display());

    let status = Command::new("uv")
        .args(["python", "pin", &version])
        .current_dir(&app.project.root)
        .status()?;
    if !status.success() {
        eprintln!("[err] uv python pin 失败");
        std::process::exit(1);
    }
    Ok(())
}

/// 非交互强制删除 .venv（等同 TUI 里按 V 并确认）
fn purge_venv_cli(app: &App) -> io::Result<()> {
    let venv = app.project.root.join(".venv");
    if !venv.is_dir() {
        println!("没有 .venv：{}", venv.display());
        return Ok(());
    }
    println!("正在强制删除：{}", venv.display());
    match proc::force_remove_dir(&venv) {
        Ok(()) => {
            println!("[ok] 已删除");
            Ok(())
        }
        Err(e) => {
            println!("[err] {e}");
            std::process::exit(1);
        }
    }
}

/// 非交互执行一条 uv 命令并把输出打印到 stdout（便于脚本化与验证）。
fn exec_once(app: &mut App, cmd_args: Vec<String>) -> io::Result<()> {
    if cmd_args.is_empty() {
        eprintln!("用法: uvv --exec <uv 参数...>   例: uvv --exec cache clean --force");
        return Ok(());
    }
    let before = app.logs.len();
    let (tx, rx) = mpsc::channel::<AppEvent>();
    app.tx = Some(tx);
    app.run_uv(cmd_args);
    drain_until_idle(app, &rx, 900);

    for (_, text) in app.logs.iter().skip(before) {
        println!("{text}");
    }
    println!("[status] {}", app.status);
    if app.status.contains("失败") {
        std::process::exit(1);
    }
    Ok(())
}

/// 阻塞排空事件通道，直到当前命令结束。
fn drain_until_idle(app: &mut App, rx: &mpsc::Receiver<AppEvent>, secs: u64) {
    use std::time::{Duration, Instant};
    let deadline = Instant::now() + Duration::from_secs(secs);
    while Instant::now() < deadline && (app.busy || !app.queue.is_empty()) {
        match rx.recv_timeout(Duration::from_millis(200)) {
            Ok(AppEvent::Cmd(msg)) => app.handle_cmd(msg),
            Ok(AppEvent::Installed(list)) => app.set_installed(list),
            Ok(AppEvent::Removed(r)) => app.handle_removed(r),
            Ok(AppEvent::UpdateAvailable(info)) => app.handle_update_available(info),
            Ok(AppEvent::UpdateDone(r)) => app.handle_update_done(r),
            Ok(_) => {}
            Err(mpsc::RecvTimeoutError::Timeout) => {}
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
        }
    }
}

/// 键盘状态机 + 命令链路自检：不依赖真实终端。
fn selftest(app: &mut App) -> io::Result<()> {
    use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

    app.set_installed(proc::installed_packages(&app.project.root));

    let keys = [
        KeyCode::Char('j'),
        KeyCode::Char('j'),
        KeyCode::Tab,
        KeyCode::Char('j'),
        KeyCode::Tab,
        KeyCode::PageUp,
        KeyCode::PageDown,
        KeyCode::Char('?'),
        KeyCode::Char('x'),
        KeyCode::Char('a'),
        KeyCode::Char('r'),
        KeyCode::Char('e'),
        KeyCode::Char('q'),
        KeyCode::Backspace,
        KeyCode::Esc,
        KeyCode::Char('g'),
        KeyCode::Char('G'),
        KeyCode::Tab,
        KeyCode::BackTab,
    ];
    for code in keys {
        app.handle_key(KeyEvent::new(code, KeyModifiers::NONE));
    }
    app.quit = false;

    // 真实执行一条 uv 命令，验证 spawn -> 流式回传 -> 日志落地
    let (tx, rx) = mpsc::channel::<AppEvent>();
    app.tx = Some(tx);

    if app.project.has_pyproject {
        app.run_uv(vec!["tree".into(), "--depth".into(), "1".into()]);
        drain_until_idle(app, &rx, 30);
    } else {
        // 空目录：验证 init 弹窗预填 + 真实执行 uv init --name
        app.handle_key(KeyEvent::new(KeyCode::Char('i'), KeyModifiers::NONE));
        if let Some(p) = app.prompt.as_ref() {
            println!("[init] 弹窗标题 = {}", p.title);
            println!("[init] 预填包名 = {}", p.value);
        } else {
            println!("[init] 未弹出命名框（异常）");
        }
        app.handle_key(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE));
        drain_until_idle(app, &rx, 60);
        println!("[init] 是否已创建 pyproject.toml = {}", app.project.has_pyproject);
    }

    // 展示强删 .venv 的确认弹窗（不执行删除）
    if app.project.has_venv {
        app.handle_key(KeyEvent::new(KeyCode::Char('V'), KeyModifiers::NONE));
        println!("[venv] 确认弹窗已打开 = {}", app.confirm.is_some());
    }

    print!("{}", render_snapshot(app));

    println!(
        "\nselftest ok · action={} dep={} pane={:?} logs={} busy={}",
        app.action_idx,
        app.dep_idx,
        app.pane,
        app.logs.len(),
        app.busy
    );
    Ok(())
}

fn install_panic_hook() {
    let default_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let _ = disable_raw_mode();
        let _ = execute!(io::stdout(), LeaveAlternateScreen, DisableMouseCapture);
        default_hook(info);
    }));
}

fn run(terminal: &mut Terminal<CrosstermBackend<io::Stdout>>, app: &mut App) -> io::Result<()> {
    let (tx, rx) = mpsc::channel::<AppEvent>();
    app.tx = Some(tx.clone());

    // 启动即加载当前虚拟环境已安装版本（uv 缺失时跳过）
    if !app.uv_missing {
        app.bootstrap();
        app.start_update_check();
    }

    // 独立输入线程：键盘事件 + 定时 tick（驱动 spinner）
    {
        let tx = tx.clone();
        thread::spawn(move || loop {
            match event::poll(Duration::from_millis(120)) {
                Ok(true) => match event::read() {
                    Ok(ev) => {
                        if tx.send(AppEvent::Input(ev)).is_err() {
                            break;
                        }
                    }
                    Err(_) => break,
                },
                Ok(false) => {
                    if tx.send(AppEvent::Tick).is_err() {
                        break;
                    }
                }
                Err(_) => break,
            }
        });
    }

    loop {
        terminal.draw(|f| ui::draw(f, &mut *app))?;

        match rx.recv() {
            Ok(AppEvent::Input(Event::Key(k))) => app.handle_key(k),
            Ok(AppEvent::Input(_)) => {}
            Ok(AppEvent::Tick) => app.tick(),
            Ok(AppEvent::Cmd(msg)) => app.handle_cmd(msg),
            Ok(AppEvent::Installed(list)) => app.set_installed(list),
            Ok(AppEvent::Removed(r)) => app.handle_removed(r),
            Ok(AppEvent::UpdateAvailable(info)) => app.handle_update_available(info),
            Ok(AppEvent::UpdateDone(r)) => app.handle_update_done(r),
            Err(_) => break,
        }

        if app.quit {
            break;
        }
    }
    Ok(())
}
