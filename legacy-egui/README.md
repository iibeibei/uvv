# legacy-egui

早期 GUI 原型（`eframe` / `egui` 实现）遗留下来的两个源文件：

- `theme.rs` — egui 主题与字体定义
- `uv.rs` — 原型期的 uv 命令封装

它们**不参与当前 TUI 版本的构建**（不在 `src/` 下，`Cargo.toml` 也不引用 egui），仅作存档保留。

当前实现见 `src/`，构建说明见仓库根目录 `README.md`。
