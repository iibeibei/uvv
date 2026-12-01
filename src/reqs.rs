//! requirements.txt 向 uv 项目的迁移。
//!
//! 只做保守转换：保留 `name[extras]spec` 与 PEP 508 环境标记，
//! 跳过 `-r` / `-c` / `--index-url` / `-e` 等选项行与 VCS 直链。

use std::path::{Path, PathBuf};

const DEV_CANDIDATES: [&str; 3] = [
    "requirements-dev.txt",
    "dev-requirements.txt",
    "requirements_dev.txt",
];

#[derive(Debug, Default)]
pub struct ReqInfo {
    pub packages: Vec<String>,
    pub dev_packages: Vec<String>,
    /// 因无法安全转换而跳过的行数（选项、URL、可编辑安装等）
    pub skipped: usize,
    /// 参与迁移的文件名
    pub sources: Vec<String>,
}

pub fn main_file(root: &Path) -> Option<PathBuf> {
    let p = root.join("requirements.txt");
    if p.is_file() {
        Some(p)
    } else {
        None
    }
}

pub fn dev_file(root: &Path) -> Option<PathBuf> {
    for name in DEV_CANDIDATES {
        let p = root.join(name);
        if p.is_file() {
            return Some(p);
        }
    }
    None
}

pub fn has_requirements(root: &Path) -> bool {
    main_file(root).is_some() || dev_file(root).is_some()
}

fn parse_line(line: &str) -> Option<String> {
    let l = line.trim();
    if l.is_empty() || l.starts_with('#') {
        return None;
    }
    // 选项行：-r / -c / --index-url / -e / --extra-index-url …
    if l.starts_with('-') {
        return None;
    }
    // 行内注释：只在 " #" 处截断，避免破坏 URL 里的 #
    let l = match l.find(" #") {
        Some(i) => l[..i].trim(),
        None => l,
    };
    if l.is_empty() {
        return None;
    }
    // VCS / 本地路径 / URL 直链，uv 的 pyproject 里语法不同，先跳过
    if l.contains("://") || l.starts_with("git+") || l.starts_with("file:") || l.starts_with('.') {
        return None;
    }
    Some(l.to_string())
}

fn parse_file(path: &Path) -> Result<(Vec<String>, usize), String> {
    let text = std::fs::read_to_string(path)
        .map_err(|e| format!("读取 {} 失败：{e}", path.display()))?;
    let mut out = Vec::new();
    let mut skipped = 0usize;
    for line in text.lines() {
        if line.trim().is_empty() || line.trim_start().starts_with('#') {
            continue;
        }
        match parse_line(line) {
            Some(spec) => out.push(spec),
            None => skipped += 1,
        }
    }
    Ok((out, skipped))
}

pub fn parse(root: &Path) -> Result<ReqInfo, String> {
    let main = main_file(root);
    let dev = dev_file(root);
    if main.is_none() && dev.is_none() {
        return Err("未找到 requirements.txt".to_string());
    }

    let mut info = ReqInfo::default();

    if let Some(p) = main {
        let (pkgs, skipped) = parse_file(&p)?;
        info.packages = pkgs;
        info.skipped += skipped;
        info.sources.push("requirements.txt".to_string());
    }
    if let Some(p) = dev {
        let (pkgs, skipped) = parse_file(&p)?;
        info.dev_packages = pkgs;
        info.skipped += skipped;
        info.sources.push(
            p.file_name()
                .map(|s| s.to_string_lossy().to_string())
                .unwrap_or_else(|| "dev requirements".to_string()),
        );
    }

    info.packages.sort();
    info.dev_packages.sort();

    if info.packages.is_empty() && info.dev_packages.is_empty() {
        return Err("requirements 文件中没有可迁移的依赖".to_string());
    }
    Ok(info)
}

/// `python` 为已确定的版本下限（如 "3.11"），None 时不写 requires-python
fn esc(s: &str) -> String {
    s.replace('\\', "\\\\").replace('"', "\\\"")
}

pub fn build_pyproject(name: &str, version: &str, python: Option<&str>, info: &ReqInfo) -> String {
    let mut s = String::new();
    s.push_str("[project]\n");
    s.push_str(&format!("name = \"{name}\"\n"));
    s.push_str(&format!("version = \"{version}\"\n"));
    s.push_str("description = \"Migrated from requirements.txt\"\n");
    if let Some(py) = python {
        s.push_str(&format!("requires-python = \">={py}\"\n"));
    }
    s.push_str("dependencies = [\n");
    for d in &info.packages {
        s.push_str(&format!("    \"{}\",\n", esc(d)));
    }
    s.push_str("]\n");

    if !info.dev_packages.is_empty() {
        s.push_str("\n[dependency-groups]\n");
        s.push_str("dev = [\n");
        for d in &info.dev_packages {
            s.push_str(&format!("    \"{}\",\n", esc(d)));
        }
        s.push_str("]\n");
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(name);
        let _ = std::fs::create_dir_all(&d);
        d
    }

    #[test]
    fn parse_requirements_and_dev() {
        let d = tmp("uvv_reqs_1");
        std::fs::write(
            d.join("requirements.txt"),
            "# 注释\nrequests==2.31.0\nflask>=3.0.0\nrich[emoji]\n\n\
             -r base.txt\n--index-url https://example.com/simple\n\
             git+https://github.com/u/r.git#egg=pkg\n\
             django ; python_version >= \"3.8\"\n",
        )
        .unwrap();
        std::fs::write(d.join("requirements-dev.txt"), "pytest==8.0.0\nruff\n").unwrap();

        let info = parse(&d).unwrap();
        assert_eq!(
            info.packages,
            vec![
                "django ; python_version >= \"3.8\"",
                "flask>=3.0.0",
                "requests==2.31.0",
                "rich[emoji]"
            ]
        );
        assert_eq!(info.dev_packages, vec!["pytest==8.0.0", "ruff"]);
        assert_eq!(info.skipped, 3); // -r / --index-url / git+
        assert_eq!(info.sources.len(), 2);

        let text = build_pyproject("demo", "0.1.0", Some("3.11"), &info);
        assert!(text.contains("requires-python = \">=3.11\""));
        assert!(text.contains("\"requests==2.31.0\","));
        assert!(text.contains("[dependency-groups]"));
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn no_python_field_when_unknown() {
        let d = tmp("uvv_reqs_2");
        std::fs::write(d.join("requirements.txt"), "requests\n").unwrap();
        let info = parse(&d).unwrap();
        let text = build_pyproject("demo", "0.1.0", None, &info);
        assert!(!text.contains("requires-python"));
        assert!(text.contains("\"requests\","));
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn empty_errors() {
        let d = tmp("uvv_reqs_3");
        std::fs::write(d.join("requirements.txt"), "# only comments\n-r x.txt\n").unwrap();
        assert!(parse(&d).is_err());
        let _ = std::fs::remove_dir_all(&d);
    }
}
