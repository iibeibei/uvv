# 开发记录

按时间顺序整理的设计决策与踩坑记录，供后续维护参考。

## 为什么是 TUI 而不是 GUI

第一版尝试用 `eframe`/`egui` 做窗口程序，但目标场景是「在项目目录敲一条命令就用」，窗口应用需要额外启动、切窗口、还要处理窗口句柄，反而比终端多一步。终端里占满一屏、全部快捷键可达，更贴合「边写代码边管理依赖」的节奏。残留的 GUI 原型代码保存在 `legacy-egui/`，不参与构建。

## 输出卡死：`BufReader::lines()` 的陷阱

`uv cache clean` 在缓存目录很大时会跑几分钟，但界面上一个字都不显示，看起来像卡死。

实测发现：`uv` 在非 TTY 环境下整段过程没有任何输出，最后一次性吐完。而 `BufReader::lines()` 必须等到 `\n` 才返回，所以整个过程界面零反馈。

更麻烦的是进度条类输出：它们用 `\r` 反复覆盖同一行，永远不产生 `\n`，按行读取会一直阻塞到进程结束。

改法是把读取改成字节级扫描：

- `\n` → 完整行
- `\r\n` → 也视为普通换行（去掉 `\r`）
- 行内的 `\r` → 拆段，除最后一段外都作为 `Partial` 增量行
- 分隔符都是 ASCII，因此不会切断 UTF-8 多字节序列

`Partial` 到 UI 层后覆盖最后一行，进度条就能真正动起来。

同时补了三个可用性措施：日志面板显示 `spinner + 命令 + 已运行时长`、`Esc` 可中止命令（`taskkill /T /F` 杀进程树）、退出时清理所有子进程。最后一条很关键——之前 `uvv` 退出后残留的 uv 进程会继续占着缓存锁，导致下次 `uv cache clean` 无限等待。

## `uv cache clean` 要加 `--force`

默认的 `uv cache clean` 会等待缓存文件锁，只要有任何 uv 进程存活就打印 `Cache is currently in-use, waiting for other uv processes finish` 并**无限期阻塞**。

`--force` 是官方选项（跳过 in-use 检查），实测从 235 秒降到 2 秒，失败也会立刻报出具体文件名。

## 中文目录无法 `uv init`

`uv init` 默认用目录名作为 `project.name`，而中文不满足 PEP 508 包名规范，会直接报错并且什么都不创建。

处理方式是：目录名非法时弹出命名框，预填一个从目录名压出来的合法 slug（`我的App` → `app`，纯中文回退 `my-project`），提交时统一走 `uv init --name <slug>`。

## 强制指定不兼容的 Python 版本

`uv python pin` 会校验 `requires-python`，不兼容直接拒绝。但用户往往就是想降级试一下。

最终流程：选择器里不兼容的版本标红，选中后二次确认，确认后做两件事——先把 `pyproject.toml` 的 `requires-python` 放宽到目标的 `>=X.Y`，再执行普通的 `uv python pin`。这样后续 `uv sync` 不会因为约束失败。

改写 `pyproject.toml` 采用**文本级逐行替换**而不是 toml 序列化，保证注释、字段顺序、缩进和 CRLF 换行全部原样保留。

## 弹窗边框被中文吃掉

加选择器时发现弹窗左边框在某些行消失。原因是弹窗左边界正好落在背景中文宽字符的中间（一个汉字占两列），终端渲染宽字符时把边框那一格吞了。

解决办法是清屏时左右各多清一列，把所有弹窗的 `Clear` 区域统一扩大——看起来多清了一格，但边框稳定了。

## 迁移不要照搬 lock 文件

`Pipfile.lock` 的 `default` 里包含全部传递依赖。第一版直接搬过去，结果 pyproject 的 `dependencies` 从 2 个变成 18 个，传递依赖全被提升成了直接依赖。

正确做法是「以 Pipfile 的 `[packages]` 为清单，从 lock 里取精确版本」——决定哪些是直接依赖的是 Pipfile，lock 只负责提供版本号。

## requirements.txt 里的引号

环境标记形如 `django ; python_version >= "3.8"`，直接拼进 TOML 双引号字符串会提前闭合，生成非法文件：

```toml
"django ; python_version >= "3.8"",   # 语法错误
```

两处 `build_pyproject` 都加了转义（`\` 与 `"`）。这种问题只有在真正跑 `uv lock` 时才会暴露，单看代码不容易发现。

## Windows 构建的一个坑

Git Bash 里的 `/usr/bin/link`（coreutils）会抢占 MSVC 的 `link.exe`，报 `link: extra operand`。用 `rust-lld` 又因为缺少 MSVC 的 CRT 库失败。

最终方案是装一套完整 MinGW，用 `gcc` 链接并静态链接 CRT：

```toml
[target.x86_64-pc-windows-gnu]
linker = "gcc"
rustflags = ["-C", "target-feature=+crt-static", "-C", "link-self-contained=no"]
```

产物只依赖 Windows 自带系统 DLL，是真正的单文件。这个配置放在本地的 `build.sh` 里，仓库中的 CI 直接用各平台原生工具链。

## 测试策略

`pump()` 的 CR/LF 切分、包名 slug 规则、`requires-python` 约束匹配、`pyproject` 改写（含 CRLF 保留）、Pipenv / requirements 解析，这些纯逻辑部分都有单元测试。

终端交互部分提供两个自检入口：`--dump` 把界面离屏渲染成文本（宽字符按两列跳过），`--selftest` 模拟一串按键跑完状态机并验证命令链路。
