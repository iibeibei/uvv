# uvv

> 在终端里管理 uv 项目的可视化工具。敲 `uvv` 就进入界面，不用记命令、不用开网页。

[![build](https://github.com/iibeibei/uvv/actions/workflows/release.yml/badge.svg)](https://github.com/iibeibei/uvv/actions/workflows/release.yml)

`uvv` 是一个基于 [ratatui](https://github.com/ratatui/ratatui) 的 TUI，把 [uv](https://github.com/astral-sh/uv) 的常用操作收进一个界面：依赖列表、同步、锁定、版本切换、环境重建、缓存清理，全部在项目目录里直接完成。

- 零依赖：单个可执行文件，自带静态链接，不依赖 Rust 运行时
- 就地使用：在项目目录输入 `uvv` 即可，子目录会自动向上定位项目根
- 实时反馈：uv 的输出流式进日志面板，长任务显示运行时长，随时可中断

## 界面

```
┌────────────────────────────────────────────────────────────────────────────────────────────────────┐
│ uvv  my-project 0.1.0  /home/me/my-project                                                    uv 0.10.4│
└────────────────────────────────────────────────────────────────────────────────────────────────────┘
┌ 环境 ────────────────────────────────────┐┌ 依赖 共 6 · main 4 / 其他 2 ─────────────────────────────┐
│ Python   >=3.11  (pin 3.12)              ││> * requests                  2.34.2     main           │
│ 虚拟环境 已创建 .venv                    ││  * rich                      15.0.0     main           │
│ 锁文件   uv.lock 已生成                  ││  * httpx                     0.29.0     main           │
│ 依赖     6 个（main 4 / 其他 2）         ││  * pytest                    9.2.0      dev            │
└──────────────────────────────────────────┘│  * ruff                      0.17.6     dev            │
┌ 操作 ────────────────────────────────────┐│                                                    │
│> s Sync     同步环境                     ││                                                    │
│  l Lock     更新锁文件                   ││                                                    │
│  a Add      添加依赖                     ││                                                    │
│  d Remove   移除选中                     ││                                                    │
└──────────────────────────────────────────┘└────────────────────────────────────────────────────┘
┌ 输出 ──────────────────────────────────────────────────────────────────────────────────────────────┐
│ $ uv sync                                                                                          │
│ Resolved 28 packages in 2.54s                                                                       │
│ Audited 6 packages in 0.12ms                                                                        │
│[ok] 命令完成                                                                                        │
└────────────────────────────────────────────────────────────────────────────────────────────────────┘
```

## 安装

### 一行命令（推荐）

**Windows**（PowerShell）：

```powershell
irm https://raw.githubusercontent.com/iibeibei/uvv/main/install.ps1 | iex
```

**Linux / macOS**：

```bash
curl -fsSL https://raw.githubusercontent.com/iibeibei/uvv/main/install.sh | sh
```

国内网络建议走镜像：

```powershell
# Windows
irm https://gh-proxy.com/https://raw.githubusercontent.com/iibeibei/uvv/main/install.ps1 | iex
```

```bash
# Linux / macOS
curl -fsSL https://gh-proxy.com/https://raw.githubusercontent.com/iibeibei/uvv/main/install.sh | sh
```

脚本会：检测平台架构 → 从 Release 下载对应产物（镜像优先）→ 解压 → 写入 PATH → 打印版本验证。

| 环境变量 | 作用 |
|---|---|
| `UVV_INSTALL_DIR` | 自定义安装目录（Windows 默认 `%LOCALAPPDATA%\uvv`，Unix 默认 `~/.local/bin`） |
| `UVV_NO_MIRROR=1` | 跳过镜像直连 GitHub（install.sh） |
| `UVV_NO_PATH=1` | 不修改 PATH，仅落盘（install.ps1） |

### 下载预编译二进制

前往 [Releases](https://github.com/iibeibei/uvv/releases) 下载对应平台的文件，重命名为 `uvv`（Windows 为 `uvv.exe`），放进 PATH 中的任意目录：

| 平台 | 文件 |
|---|---|
| Windows x86_64 | `uvv-windows-x86_64.exe` |
| Linux x86_64 | `uvv-linux-x86_64` |
| macOS Apple Silicon | `uvv-macos-aarch64` |
| macOS Intel | `uvv-macos-x86_64` |

```bash
# macOS / Linux
chmod +x uvv-linux-x86_64
sudo mv uvv-linux-x86_64 /usr/local/bin/uvv
```

### 从源码构建

```bash
git clone https://github.com/iibeibei/uvv.git
cd uvv
cargo build --release
# 产物：target/release/uvv（Windows 为 uvv.exe）
```

要求 Rust 1.74+。项目只依赖 `ratatui` / `crossterm` / `serde` / `toml` / `serde_json`。

## 使用

```bash
cd /path/to/your-uv-project
uvv
```

如果当前目录没有 `uv`，启动时会进入安装引导页，提供 pip / winget / 官方脚本三种方式（pip 优先）。

### 快捷键

| 键 | 作用 |
|---|---|
| `j` `k` / `↑` `↓` | 上下移动 |
| `Tab` / `Shift+Tab` | 切换 操作 / 依赖 / 输出 三个面板 |
| `Enter` | 执行选中项；在依赖面板按则移除该包 |
| `s` | `uv sync` 同步环境 |
| `l` | `uv lock` 更新锁文件 |
| `a` | `uv add <pkg>` 添加依赖 |
| `d` | `uv remove <pkg>` 移除依赖 |
| `r` | `uv run <cmd>` 执行命令 |
| `t` | `uv run pytest` 运行测试 |
| `T` | `uv tree` 依赖树 |
| `v` | `uv venv --clear` 重建虚拟环境 |
| `U` | `uv lock --upgrade` 升级全部 |
| `V` | 强制删除 `.venv`（清只读属性，递归，不可撤销，需确认） |
| `p` | 选择 Python 版本（可输入未安装版本号直接安装） |
| `P` | 管理已安装的 Python（卸载 / 安装） |
| `m` | 从 Pipenv / requirements.txt 一键迁移 |
| `o` | `uv pip list --outdated` 检查可升级 |
| `c` | `uv cache clean --force` 清理缓存 |
| `i` | `uv init` 初始化项目 |
| `Esc` / `x` | 中止正在运行的命令 |
| `PgUp` / `PgDn` / `g` / `G` | 滚动日志 / 跳到首尾 |
| `R` | 重新扫描项目状态 |
| `?` | 帮助 |
| `q` / `Ctrl+C` | 退出 |

### Python 版本选择

按 `p` 打开可输入的下拉列表：

- 直接敲字实时过滤已安装版本
- 不满足项目 `requires-python` 的版本会标红
- 选中标红项按 `Enter` 会二次确认，确认后**同时**把 `pyproject.toml` 的 `requires-python` 放宽到该版本，再写入 `.python-version`
- 输入未安装的版本号按 `Enter` 会先安装再 pin

## 项目迁移

### Pipenv

检测到 `Pipfile` 时按 `m`：以 `Pipfile` 的 `[packages]` / `[dev-packages]` 作为依赖清单，从 `Pipfile.lock` 取精确版本，生成 `pyproject.toml` 的 `[project]` 与 `[dependency-groups]`。传递依赖不会被误提升为直接依赖，原 `Pipfile` 保留。

### requirements.txt

检测到 `requirements.txt` / `requirements-dev.txt` 时按 `m`：保留 `name[extras]spec` 与环境标记，跳过 `-r`、`-c`、`--index-url`、`-e` 以及 VCS / URL 直链（会在确认框里报告跳过条数）。

两种迁移都会：已有 `pyproject.toml` 先备份为 `.bak`；迁移后自动执行 `uv lock`。

## 命令行参数

除交互模式外还提供几个非交互入口，便于脚本化：

```bash
uvv --version                  # 版本号
uvv --exec <uv 参数...>        # 直接执行一条 uv 命令并打印输出
uvv --purge-venv               # 强制删除 .venv
uvv --migrate                  # 从 Pipfile / requirements.txt 迁移
uvv --force-pin 3.13.14        # 放宽 requires-python 并 pin
uvv --install-pin 3.12.9       # 安装指定版本后自动 pin
```

调试与自检（对贡献者有用）：

```bash
uvv --dump                     # 离屏渲染一帧并打印为文本
uvv --dump-python [--query 3.1] [--select 1]
uvv --dump-migrate
uvv --selftest                 # 键盘状态机 + 命令链路自检
```

## 自动更新

启动后会在后台检查 GitHub Releases（不阻塞界面）：

- 有新版本时标题栏显示 `↑ v1.0.1`，日志同时给出提示
- 按 `Ctrl+U` 弹出确认框，确认后自动下载对应平台产物、解压并替换当前可执行文件
- 替换完成后重启 `uvv` 生效；Windows 会留下 `uvv.old.exe`，下次启动自动清理

也可以非交互执行：

```bash
uvv --check-update     # 只检查，对比当前版本
uvv --self-update      # 直接下载并替换
```

跳过检查：`uvv --no-update-check`，或设置环境变量 `UVV_NO_UPDATE_CHECK=1`。

> 更新包默认走 [`gh-proxy.com`](https://gh-proxy.com/) 镜像加速下载；镜像失败时依次回退到源站（沿用系统代理）与源站直连。三者都失败才提示手动下载。

国内网络下 `api.github.com` 通常可达而 `objects.githubusercontent.com` 不稳定，镜像能显著提高成功率。

## 平台说明

| 平台 | 状态 | 备注 |
|---|---|---|
| Windows x86_64 | 已支持 | 需要 Windows Terminal 或 conhost；中文宽字符已做对齐处理 |
| Linux x86_64 | 已支持 | 任意 UTF-8 终端 |
| macOS arm64 / x86_64 | 已支持 | 建议 iTerm2 或 Terminal.app |

Windows 上若使用 MinGW 工具链构建，需要系统里有 `gcc`/`dlltool`；用 MSVC 工具链则无需额外配置。

### 国内构建加速（可选）

```bash
mkdir -p .cargo
cat > .cargo/config.toml <<'EOF'
[source.crates-io]
replace-with = "rsproxy-sparse"

[source.rsproxy-sparse]
registry = "sparse+https://rsproxy.cn/index/"

[net]
retry = 5
EOF
```

## 开发

```bash
cargo test          # 单元测试（解析、迁移、输出流切分）
cargo build         # 调试构建
cargo build --release
```

代码结构：

| 文件 | 职责 |
|---|---|
| `src/main.rs` | 终端生命周期、启动参数、自检入口 |
| `src/app.rs` | 状态机、键位、命令队列、迁移与版本选择流程 |
| `src/ui.rs` | 四区布局与全部弹窗渲染 |
| `src/project.rs` | `pyproject.toml` 解析、项目根定位、版本约束判断 |
| `src/proc.rs` | 子进程管理、流式输出（含 `\r` 进度处理）、进程树清理 |
| `src/pipenv.rs` | Pipenv → uv 迁移 |
| `src/reqs.rs` | requirements.txt → uv 迁移 |

## License

MIT
