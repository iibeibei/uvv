//! 界面渲染。

use ratatui::layout::{Alignment, Constraint, Layout, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Clear, List, ListItem, ListState, Paragraph};
use ratatui::Frame;

use crate::app::{App, Pane, ACTIONS};

pub fn draw(f: &mut Frame, app: &mut App) {
    if app.uv_missing {
        draw_setup(f, app);
        return;
    }
    let area = f.area();
    let rows = Layout::vertical([
        Constraint::Length(3),
        Constraint::Min(9),
        Constraint::Length(9),
        Constraint::Length(1),
    ])
    .split(area);

    draw_header(f, app, rows[0]);
    draw_body(f, app, rows[1]);
    draw_logs(f, app, rows[2]);
    draw_footer(f, app, rows[3]);

    if app.picker.is_some() {
        draw_picker(f, app, area);
    }
    if app.confirm.is_some() {
        draw_confirm(f, app, area);
    }
    if app.help {
        draw_help(f, area);
    }
    if app.prompt.is_some() {
        draw_prompt(f, app, area);
    }
}

/// uv 未安装时的全屏安装引导
fn draw_setup(f: &mut Frame, app: &mut App) {
    let area = f.area();
    let rows = Layout::vertical([
        Constraint::Length(3),
        Constraint::Min(10),
        Constraint::Length(9),
        Constraint::Length(1),
    ])
    .split(area);

    let block = Block::bordered().border_style(Style::new().fg(Color::Yellow));
    let inner = block.inner(rows[0]);
    f.render_widget(block, rows[0]);
    f.render_widget(
        Paragraph::new(Line::from(vec![
            Span::styled(
                " uvv ",
                Style::new()
                    .fg(Color::Black)
                    .bg(Color::Yellow)
                    .add_modifier(Modifier::BOLD),
            ),
            Span::raw(" "),
            Span::styled(
                "未检测到 uv",
                Style::new().fg(Color::Yellow).add_modifier(Modifier::BOLD),
            ),
            Span::styled(
                format!("  {}", app.project.root.display()),
                Style::new().fg(Color::DarkGray),
            ),
        ])),
        inner,
    );

    draw_setup_options(f, app, rows[1]);
    draw_logs(f, app, rows[2]);

    f.render_widget(
        Paragraph::new(Span::styled(
            " ↑↓ 选择 · Enter 安装 · r 重新检测 · q 退出",
            Style::new().fg(Color::DarkGray),
        )),
        rows[3],
    );
}

fn draw_setup_options(f: &mut Frame, app: &App, area: Rect) {
    let block = Block::bordered()
        .title(Line::from(Span::styled(
            " 安装方式 ",
            Style::new().fg(Color::Yellow),
        )))
        .border_style(Style::new().fg(Color::Yellow));
    let inner = block.inner(area);
    f.render_widget(block, area);
    if inner.height < 2 {
        return;
    }

    let parts = Layout::vertical([Constraint::Length(1), Constraint::Min(2)]).split(inner);
    f.render_widget(
        Paragraph::new(Span::styled(
            " 未在 PATH 中找到 uv 命令，任选一种方式安装（pip 优先）：",
            Style::new().fg(Color::DarkGray),
        )),
        parts[0],
    );

    let Some(setup) = app.setup.as_ref() else {
        return;
    };

    let items: Vec<ListItem> = setup
        .options
        .iter()
        .map(|o| {
            let label_style = if o.enabled {
                Style::new().fg(Color::Cyan).add_modifier(Modifier::BOLD)
            } else {
                Style::new().fg(Color::DarkGray)
            };
            let note_style = if o.enabled {
                Style::new().fg(Color::DarkGray)
            } else {
                Style::new().fg(Color::Red)
            };
            ListItem::new(Line::from(vec![
                Span::styled(pad_right(o.label, 9), label_style),
                Span::styled(o.note.clone(), note_style),
            ]))
        })
        .collect();

    let list = List::new(items)
        .highlight_style(Style::new().add_modifier(Modifier::REVERSED))
        .highlight_symbol("> ");
    let mut state = ListState::default();
    state.select(Some(setup.selected));
    f.render_stateful_widget(list, parts[1], &mut state);
}

fn border_style(focused: bool) -> Style {    if focused {
        Style::new().fg(Color::Cyan)
    } else {
        Style::new().fg(Color::DarkGray)
    }
}

/// 东亚宽字符判定（制表符 / 框线 / 拉丁字母均为 1）
pub fn char_w(c: char) -> usize {
    let u = c as u32;
    let wide = matches!(
        u,
        0x1100..=0x115F
            | 0x2E80..=0x303E
            | 0x3041..=0x33FF
            | 0x3400..=0x4DBF
            | 0x4E00..=0x9FFF
            | 0xA000..=0xA4CF
            | 0xA960..=0xA97F
            | 0xAC00..=0xD7A3
            | 0xF900..=0xFAFF
            | 0xFE10..=0xFE19
            | 0xFE30..=0xFE6F
            | 0xFF00..=0xFF60
            | 0xFFE0..=0xFFE6
            | 0x1F300..=0x1F64F
            | 0x1F900..=0x1F9FF
            | 0x20000..=0x3FFFD
    );
    if wide {
        2
    } else {
        1
    }
}

fn pad_right(s: &str, w: usize) -> String {
    let dw: usize = s.chars().map(char_w).sum();
    if dw >= w {
        return s.to_string();
    }
    let mut out = String::with_capacity(s.len() + (w - dw));
    out.push_str(s);
    for _ in dw..w {
        out.push(' ');
    }
    out
}

// ---------------- 顶部 ----------------

fn draw_header(f: &mut Frame, app: &App, area: Rect) {
    let block = Block::bordered().border_style(Style::new().fg(Color::Cyan));
    let inner = block.inner(area);
    f.render_widget(block, area);
    if inner.height == 0 {
        return;
    }

    let cols = Layout::horizontal([Constraint::Min(24), Constraint::Length(26)]).split(inner);

    let name = if app.project.has_pyproject {
        app.project.name.clone()
    } else {
        "无 pyproject.toml".to_string()
    };

    let left = Line::from(vec![
        Span::styled(
            " uvv ",
            Style::new()
                .fg(Color::Black)
                .bg(Color::Cyan)
                .add_modifier(Modifier::BOLD),
        ),
        Span::raw(" "),
        Span::styled(name, Style::new().add_modifier(Modifier::BOLD)),
    ]);
    let mut left_spans = left.spans;
    if app.project.has_pyproject && app.project.version != "-" {
        left_spans.push(Span::styled(
            format!(" {}", app.project.version),
            Style::new().fg(Color::Green),
        ));
    }
    if let Some(u) = app.update.as_ref() {
        left_spans.push(Span::styled(
            format!("  \u{2191} {}", u.tag),
            Style::new().fg(Color::Yellow).add_modifier(Modifier::BOLD),
        ));
    }
    left_spans.push(Span::styled(
        format!("  {}", app.project.root.display()),
        Style::new().fg(Color::DarkGray),
    ));
    let left = Line::from(left_spans);
    f.render_widget(Paragraph::new(left), cols[0]);

    let ver = app
        .uv_version
        .clone()
        .unwrap_or_else(|| "uv 未找到".to_string());
    f.render_widget(
        Paragraph::new(Span::styled(ver, Style::new().fg(Color::DarkGray)))
            .alignment(Alignment::Right),
        cols[1],
    );
}

// ---------------- 主体 ----------------

fn draw_body(f: &mut Frame, app: &mut App, area: Rect) {
    let left_w = if area.width >= 110 {
        44u16
    } else {
        ((area.width as u32 * 45 / 100) as u16).max(32)
    };
    let cols = Layout::horizontal([Constraint::Length(left_w), Constraint::Min(24)]).split(area);
    let left = Layout::vertical([Constraint::Length(6), Constraint::Min(5)]).split(cols[0]);

    draw_info(f, app, left[0]);
    draw_actions(f, app, left[1]);
    draw_deps(f, app, cols[1]);
}

fn kv(label: &str, value: Span<'static>, label_w: usize) -> Line<'static> {
    Line::from(vec![
        Span::styled(
            format!(" {}", pad_right(label, label_w)),
            Style::new().fg(Color::DarkGray),
        ),
        value,
    ])
}

fn draw_info(f: &mut Frame, app: &App, area: Rect) {
    let block = Block::bordered()
        .title(Line::from(Span::styled(
            " 环境 ",
            Style::new().fg(Color::Cyan),
        )))
        .border_style(Style::new().fg(Color::DarkGray));
    let inner = block.inner(area);
    f.render_widget(block, area);

    let p = &app.project;
    let ok = Style::new().fg(Color::Green);
    let warn = Style::new().fg(Color::Yellow);
    let dim = Style::new().fg(Color::DarkGray);

    let venv = if p.has_venv {
        Span::styled("已创建 .venv".to_string(), ok)
    } else {
        Span::styled("未创建".to_string(), warn)
    };
    let lock = if p.has_lock {
        Span::styled("uv.lock 已生成".to_string(), ok)
    } else {
        Span::styled("uv.lock 缺失".to_string(), warn)
    };
    let (main, other) = p.dep_count();
    let deps = Span::styled(
        format!("{} 个（main {} / 其他 {}）", p.deps.len(), main, other),
        if p.deps.is_empty() { dim } else { Style::new() },
    );
    let py = {
        let base = if p.python_req == "-" {
            "未声明".to_string()
        } else {
            p.python_req.clone()
        };
        let detail = match (&p.python_pin, p.has_venv) {
            (Some(pin), _) => format!("pin {pin}"),
            (None, true) => crate::proc::venv_python_version(&p.root).unwrap_or_default(),
            (None, false) => String::new(),
        };
        if detail.is_empty() {
            Span::styled(base, Style::new().fg(Color::Magenta))
        } else {
            Span::styled(
                format!("{base}  ({detail})"),
                Style::new().fg(Color::Magenta),
            )
        }
    };

    let lines = vec![
        kv("Python", py, 9),
        kv("虚拟环境", venv, 9),
        kv("锁文件", lock, 9),
        kv("依赖", deps, 9),
    ];
    f.render_widget(Paragraph::new(lines), inner);
}

fn draw_actions(f: &mut Frame, app: &App, area: Rect) {
    let focused = app.pane == Pane::Actions;
    let block = Block::bordered()
        .title(Line::from(Span::styled(
            " 操作 ",
            Style::new().fg(Color::Cyan),
        )))
        .border_style(border_style(focused));

    let items: Vec<ListItem> = ACTIONS
        .iter()
        .map(|a| {
            let line = Line::from(vec![
                Span::styled(
                    format!("{} ", a.key),
                    Style::new().fg(Color::Yellow).add_modifier(Modifier::BOLD),
                ),
                Span::styled(format!("{:<9}", a.label), Style::new().add_modifier(Modifier::BOLD)),
                Span::styled(a.desc.to_string(), Style::new().fg(Color::DarkGray)),
            ]);
            ListItem::new(line)
        })
        .collect();

    let list = List::new(items)
        .block(block)
        .highlight_style(Style::new().add_modifier(Modifier::REVERSED))
        .highlight_symbol("> ");
    let mut state = ListState::default();
    state.select(Some(app.action_idx));
    f.render_stateful_widget(list, area, &mut state);
}

fn draw_deps(f: &mut Frame, app: &App, area: Rect) {
    let focused = app.pane == Pane::Deps;
    let (main, other) = app.project.dep_count();
    let title = Line::from(vec![
        Span::styled(" 依赖 ", Style::new().fg(Color::Cyan)),
        Span::styled(
            format!(
                "共 {} · main {} / 其他 {}  ",
                app.project.deps.len(),
                main,
                other
            ),
            Style::new().fg(Color::DarkGray),
        ),
    ]);
    let block = Block::bordered()
        .title(title)
        .border_style(border_style(focused));
    let inner = block.inner(area);
    f.render_widget(block, area);

    if app.project.deps.is_empty() {
        let msg = if app.project.has_pipfile && !app.project.has_pyproject {
            "检测到 Pipfile（Pipenv 项目）· 按 m 一键迁移到 uv"
        } else if app.project.has_requirements && !app.project.has_pyproject {
            "检测到 requirements.txt · 按 m 一键迁移到 uv"
        } else if app.project.has_pyproject {
            "暂无依赖 · 按 a 添加"
        } else {
            "当前目录不是 uv 项目 · 按 i 执行 uv init"
        };
        f.render_widget(
            Paragraph::new(msg)
                .style(Style::new().fg(Color::DarkGray))
                .alignment(Alignment::Center),
            inner,
        );
        return;
    }

    let name_w = 26usize;
    let ver_w = 11usize;
    let items: Vec<ListItem> = app
        .project
        .deps
        .iter()
        .map(|d| {
            let (mark, mark_style) = if d.installed.is_some() {
                ("* ", Style::new().fg(Color::Green))
            } else {
                ("- ", Style::new().fg(Color::DarkGray))
            };
            let ver = match &d.installed {
                Some(v) => Span::styled(pad_right(v, ver_w), Style::new().fg(Color::Green)),
                None => Span::styled(pad_right("未安装", ver_w), Style::new().fg(Color::DarkGray)),
            };
            let group_style = if d.group == "main" {
                Style::new().fg(Color::DarkGray)
            } else {
                Style::new().fg(Color::Magenta)
            };
            ListItem::new(Line::from(vec![
                Span::styled(mark, mark_style),
                Span::styled(pad_right(&d.name, name_w), Style::new()),
                ver,
                Span::styled(d.group.clone(), group_style),
            ]))
        })
        .collect();

    let list = List::new(items)
        .highlight_style(Style::new().add_modifier(Modifier::REVERSED))
        .highlight_symbol("> ");
    let mut state = ListState::default();
    state.select(Some(app.dep_idx));
    f.render_stateful_widget(list, inner, &mut state);
}

// ---------------- 日志 ----------------

fn draw_logs(f: &mut Frame, app: &mut App, area: Rect) {
    let focused = app.pane == Pane::Logs;
    let mut title = vec![Span::styled(" 输出 ", Style::new().fg(Color::Cyan))];
    if app.busy {
        let elapsed = fmt_elapsed(app.elapsed_secs().unwrap_or(0));
        let label: String = app.busy_label.chars().take(44).collect();
        title.push(Span::styled(
            format!("{} {} · {} ", app.spinner(), label, elapsed),
            Style::new().fg(Color::Yellow),
        ));
        title.push(Span::styled(
            "Esc 取消 ",
            Style::new().fg(Color::DarkGray).add_modifier(Modifier::DIM),
        ));
    } else if !app.auto_scroll {
        title.push(Span::styled("(已暂停跟随) ", Style::new().fg(Color::DarkGray)));
    }

    let block = Block::bordered()
        .title(Line::from(title))
        .border_style(border_style(focused));
    let inner = block.inner(area);
    f.render_widget(block, area);
    if inner.height == 0 {
        return;
    }

    let h = inner.height as usize;
    let total = app.logs.len();
    let max_start = total.saturating_sub(h);
    if app.auto_scroll {
        app.log_scroll = max_start;
    }
    let start = app.log_scroll.min(max_start);

    let lines: Vec<Line> = app
        .logs
        .iter()
        .skip(start)
        .take(h)
        .map(|(kind, text)| {
            let style = match kind {
                1 => Style::new().fg(Color::Red),
                2 => Style::new().fg(Color::Cyan).add_modifier(Modifier::BOLD),
                3 => Style::new().fg(Color::Green),
                _ => Style::new(),
            };
            Line::from(Span::styled(text.clone(), style))
        })
        .collect();

    f.render_widget(Paragraph::new(lines), inner);
}

// ---------------- 底部 ----------------

fn draw_footer(f: &mut Frame, app: &App, area: Rect) {
    let cols = Layout::horizontal([Constraint::Min(20), Constraint::Length(34)]).split(area);
    f.render_widget(
        Paragraph::new(Span::styled(
            " j/k 移动 · Tab 切换面板 · Enter 执行 · ? 帮助 · q 退出",
            Style::new().fg(Color::DarkGray),
        )),
        cols[0],
    );
    f.render_widget(
        Paragraph::new(Span::styled(
            app.status.clone(),
            Style::new().fg(Color::Cyan),
        ))
        .alignment(Alignment::Right),
        cols[1],
    );
}

// ---------------- 弹窗 ----------------

const HELP_LINES: &[(&str, &str)] = &[
    ("", "导航"),
    ("j / k  ↑ ↓", "上下移动"),
    ("Tab / Shift+Tab", "切换 操作 / 依赖 / 输出 面板"),
    ("Enter", "执行当前操作，或在依赖面板移除选中包"),
    ("PgUp / PgDn", "滚动输出日志（g / G 跳到首尾）"),
    ("Esc / x", "中止正在运行的 uv 命令"),
    ("Ctrl+U", "检查并安装新版本"),
    ("R", "重新扫描当前目录的项目状态"),
    ("q / Ctrl+C", "退出"),
    ("", "操作快捷键（左侧面板可直接按字母）"),
    ("s", "uv sync — 同步环境"),
    ("l", "uv lock — 更新锁文件"),
    ("a", "uv add <pkg> — 添加依赖"),
    ("d", "uv remove <pkg> — 移除依赖"),
    ("r", "uv run <cmd> — 执行命令"),
    ("t", "uv run pytest — 运行测试"),
    ("T", "uv tree — 依赖树"),
    ("v", "uv venv --clear — 重建虚拟环境"),
    ("V", "强制删除 .venv（递归，清只读属性，不可撤销）"),
    ("U", "uv lock --upgrade — 升级全部"),
    ("p", "选择 Python 版本（不兼容项确认后可强制写入）"),
    ("P", "管理已安装的 Python：Enter 卸载 · i 安装新版本"),
    ("o", "uv pip list --outdated — 检查可升级"),
    ("c", "uv cache clean — 清理缓存"),
    ("i", "uv init — 初始化项目"),
    ("m", "从 Pipenv / requirements.txt 迁移到 uv"),
    ("", ""),
    ("仓库", "github.com/iibeibei/uvv"),
    ("作者", "iibeibei"),
];

fn draw_help(f: &mut Frame, area: Rect) {
    let h = (HELP_LINES.len() as u16 + 4).min(area.height.saturating_sub(2));
    let w = 62.min(area.width.saturating_sub(4));
    let rect = centered(area, w, h);
    wipe(f, rect, area);

    let block = Block::bordered()
        .title(Line::from(Span::styled(
            " 帮助 · 任意键关闭 ",
            Style::new().fg(Color::Cyan),
        )))
        .border_style(Style::new().fg(Color::Cyan));
    let inner = block.inner(rect);
    f.render_widget(block, rect);

    let lines: Vec<Line> = HELP_LINES
        .iter()
        .map(|(k, v)| {
            if k.is_empty() {
                Line::from(Span::styled(
                    format!("  {v}"),
                    Style::new().fg(Color::Yellow).add_modifier(Modifier::BOLD),
                ))
            } else {
                Line::from(vec![
                    Span::styled(
                        format!("  {}", pad_right(k, 18)),
                        Style::new().fg(Color::Cyan),
                    ),
                    Span::styled(*v, Style::new().fg(Color::DarkGray)),
                ])
            }
        })
        .collect();

    f.render_widget(Paragraph::new(lines), inner);
}

fn draw_picker(f: &mut Frame, app: &App, area: Rect) {
    let Some(p) = app.picker.as_ref() else {
        return;
    };
    let filtered = p.filtered();
    let rows = filtered.len().max(1) as u16;

    let w = 64.min(area.width.saturating_sub(4)).max(36);
    let h = (rows + 4)
        .min(area.height.saturating_sub(2))
        .min(20)
        .max(7);
    let rect = centered(area, w, h);
    wipe(f, rect, area);

    let block = Block::bordered()
        .title(Line::from(Span::styled(
            format!(" {} ", p.title),
            Style::new().fg(Color::Cyan).add_modifier(Modifier::BOLD),
        )))
        .title_bottom(
            Line::from(Span::styled(
                p.footer.clone(),
                Style::new().fg(Color::DarkGray),
            ))
            .alignment(Alignment::Center),
        )
        .border_style(Style::new().fg(Color::Cyan));
    let inner = block.inner(rect);
    f.render_widget(block, rect);

    let list_h = inner.height.saturating_sub(2);
    let chunks = Layout::vertical([
        Constraint::Length(1),
        Constraint::Length(1),
        Constraint::Length(list_h),
    ])
    .split(inner);

    // ---- 输入行 ----
    let cursor = Span::styled(
        "\u{2588}",
        Style::new().fg(Color::Cyan).add_modifier(Modifier::SLOW_BLINK),
    );
    let input_line = if p.query.is_empty() {
        Line::from(vec![
            Span::styled(" > ", Style::new().fg(Color::Cyan).add_modifier(Modifier::BOLD)),
            Span::styled(
                "输入版本号可直接安装，或从列表选择…",
                Style::new().fg(Color::DarkGray),
            ),
        ])
    } else {
        Line::from(vec![
            Span::styled(" > ", Style::new().fg(Color::Cyan).add_modifier(Modifier::BOLD)),
            Span::styled(p.query.clone(), Style::new().add_modifier(Modifier::BOLD)),
            cursor,
        ])
    };
    f.render_widget(Paragraph::new(input_line), chunks[0]);

    // ---- 分隔线 ----
    let sep = "\u{2500}".repeat(chunks[1].width as usize);
    f.render_widget(
        Paragraph::new(Span::styled(sep, Style::new().fg(Color::DarkGray))),
        chunks[1],
    );

    // ---- 列表 ----
    if filtered.is_empty() {
        let msg = if p.query.trim().is_empty() {
            "没有已安装的 Python".to_string()
        } else {
            format!("未安装「{}」 · 按 Enter 安装", p.query.trim())
        };
        f.render_widget(
            Paragraph::new(Span::styled(
                format!("  {msg}"),
                Style::new().fg(Color::Yellow),
            )),
            chunks[2],
        );
        return;
    }

    let items: Vec<ListItem> = filtered
        .iter()
        .filter_map(|&i| p.items.get(i))
        .map(|it| {
            let tag_style = if it.tag == "uv" {
                Style::new().fg(Color::Green)
            } else {
                Style::new().fg(Color::DarkGray)
            };
            let blocked = it.note.is_some();
            let label_style = if blocked {
                Style::new().fg(Color::DarkGray)
            } else {
                Style::new().add_modifier(Modifier::BOLD)
            };
            let mut spans = vec![
                Span::styled(pad_right(&it.label, 10), label_style),
                Span::styled(pad_right(&it.meta, 14), Style::new().fg(Color::DarkGray)),
                Span::styled(pad_right(&it.tag, 6), tag_style),
            ];
            if let Some(note) = &it.note {
                spans.push(Span::styled(
                    format!("! {note}"),
                    Style::new().fg(Color::Red),
                ));
            }
            ListItem::new(Line::from(spans))
        })
        .collect();

    let list = List::new(items)
        .highlight_style(Style::new().add_modifier(Modifier::REVERSED))
        .highlight_symbol("> ");
    let mut state = ListState::default();
    state.select(Some(p.selected));
    f.render_stateful_widget(list, chunks[2], &mut state);
}

fn draw_confirm(f: &mut Frame, app: &App, area: Rect) {
    let Some(c) = app.confirm.as_ref() else {
        return;
    };
    let msg: Vec<&str> = c.message.lines().collect();
    let w = 72.min(area.width.saturating_sub(4)).max(34);
    let h = (msg.len() as u16 + 5).min(area.height.saturating_sub(2));
    let rect = centered(area, w, h);
    wipe(f, rect, area);

    let block = Block::bordered()
        .title(Line::from(Span::styled(
            format!(" {} ", c.title),
            Style::new()
                .fg(Color::Black)
                .bg(Color::Red)
                .add_modifier(Modifier::BOLD),
        )))
        .border_style(Style::new().fg(Color::Red));
    let inner = block.inner(rect);
    f.render_widget(block, rect);

    let mut lines: Vec<Line> = vec![Line::from("")];
    for m in msg {
        lines.push(Line::from(Span::styled(
            format!(" {m}"),
            Style::new().fg(Color::Yellow),
        )));
    }
    let ok_label = match &c.action {
        crate::app::ConfirmAction::RemoveVenv => "确认删除",
        crate::app::ConfirmAction::UninstallPython { .. } => "确认卸载",
        crate::app::ConfirmAction::ForcePin { .. } => "确认强制写入",
        crate::app::ConfirmAction::MigratePipenv
        | crate::app::ConfirmAction::MigrateRequirements => "确认迁移",
        crate::app::ConfirmAction::Update { .. } => "确认更新",
    };
    lines.push(Line::from(""));
    lines.push(Line::from(vec![
        Span::styled(
            " Enter / y ",
            Style::new()
                .fg(Color::Black)
                .bg(Color::Red)
                .add_modifier(Modifier::BOLD),
        ),
        Span::styled(format!(" {ok_label}    "), Style::new()),
        Span::styled(" Esc / n ", Style::new().fg(Color::Black).bg(Color::DarkGray)),
        Span::styled(" 取消", Style::new()),
    ]));

    f.render_widget(Paragraph::new(lines), inner);
}

fn draw_prompt(f: &mut Frame, app: &App, area: Rect) {
    let Some(p) = app.prompt.as_ref() else {
        return;
    };
    let w = 66.min(area.width.saturating_sub(4)).max(30);
    let h = 8u16.min(area.height.saturating_sub(2));
    let rect = centered(area, w, h);
    wipe(f, rect, area);

    let block = Block::bordered()
        .title(Line::from(Span::styled(
            format!(" {} ", p.title),
            Style::new().fg(Color::Cyan),
        )))
        .border_style(Style::new().fg(Color::Cyan));
    let inner = block.inner(rect);
    f.render_widget(block, rect);

    let lines = vec![
        Line::from(""),
        Line::from(vec![
            Span::styled(" > ", Style::new().fg(Color::Cyan)),
            Span::styled(p.value.clone(), Style::new().add_modifier(Modifier::BOLD)),
            Span::styled(
                "_",
                Style::new()
                    .fg(Color::Cyan)
                    .add_modifier(Modifier::SLOW_BLINK),
            ),
        ]),
        Line::from(""),
        Line::from(Span::styled(
            format!(" {}", p.hint),
            Style::new().fg(Color::DarkGray),
        )),
        Line::from(""),
        Line::from(Span::styled(
            " Enter 执行 · Esc 取消",
            Style::new().fg(Color::DarkGray),
        )),
    ];
    f.render_widget(Paragraph::new(lines), inner);
}

fn fmt_elapsed(secs: u64) -> String {
    if secs < 60 {
        format!("{secs}s")
    } else {
        format!("{}:{:02}", secs / 60, secs % 60)
    }
}

/// 清屏区域左右各扩一列：背景里的中文宽字符可能跨越弹窗边框，
/// 不清掉它前半格的话会把边框挤走。
fn wipe(f: &mut Frame, rect: Rect, area: Rect) {
    let left = rect.x.saturating_sub(1);
    let right = (rect.x + rect.width + 1).min(area.x + area.width);
    let r = Rect {
        x: left,
        y: rect.y,
        width: right.saturating_sub(left),
        height: rect.height,
    };
    f.render_widget(Clear, r);
}

fn centered(area: Rect, w: u16, h: u16) -> Rect {
    let x = area.x + area.width.saturating_sub(w) / 2;
    let y = area.y + area.height.saturating_sub(h) / 2;
    Rect::new(x, y, w, h)
}
