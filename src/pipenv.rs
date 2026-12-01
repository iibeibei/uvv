//! Pipenv 项目检测与向 uv 的迁移。
//!
//! 解析 `Pipfile` / `Pipfile.lock`，生成等价的 pyproject.toml：
//! 优先使用 lock 里的精确版本，保证迁移后依赖版本不变。

use std::path::{Path, PathBuf};

#[derive(Debug, Default)]
pub struct PipenvInfo {
    /// `[requires] python_version`，如 "3.9"
    pub python: Option<String>,
    /// 已格式化的运行时依赖，如 `requests==2.31.0`
    pub packages: Vec<String>,
    /// 已格式化的开发依赖
    pub dev_packages: Vec<String>,
    /// 是否用到了 Pipfile.lock 的精确版本
    pub used_lock: bool,
    /// lock 里存在、但不属于直接依赖而未被迁移的包数量
    pub skipped: usize,
}

#[derive(Debug, Clone)]
struct Directive {
    name: String,
    spec: String,
    extras: Vec<String>,
}

pub fn has_pipfile(root: &Path) -> bool {
    root.join("Pipfile").is_file()
}

fn norm_key(s: &str) -> String {
    s.trim().to_lowercase().replace(['_', '.'], "-")
}

pub fn parse(root: &Path) -> Result<PipenvInfo, String> {
    let text = std::fs::read_to_string(root.join("Pipfile"))
        .map_err(|e| format!("读取 Pipfile 失败：{e}"))?;
    let val: toml::Value = text
        .parse()
        .map_err(|e| format!("解析 Pipfile 失败：{e}"))?;

    let mut info = PipenvInfo::default();

    if let Some(v) = val
        .get("requires")
        .and_then(|r| r.get("python_version"))
        .and_then(|v| v.as_str())
    {
        info.python = Some(v.to_string());
    }

    let directives = collect_directives(val.get("packages"));
    let dev_directives = collect_directives(val.get("dev-packages"));

    if directives.is_empty() && dev_directives.is_empty() {
        return Err("Pipfile 中没有 [packages] 依赖声明".to_string());
    }

    // lock：name -> 精确版本（不含 "==" 前缀）
    let lock = read_lock(root);
    if info.python.is_none() {
        info.python = lock.python.clone();
    }

    if lock.versions.is_empty() {
        // 没有 lock，按 Pipfile 的版本约束迁移
        info.packages = directives.iter().map(format_directive).collect();
        info.dev_packages = dev_directives.iter().map(format_directive).collect();
    } else {
        let (pkgs, used) = resolve(&directives, &lock.versions);
        let (dev, used_dev) = resolve(&dev_directives, &lock.versions);
        info.packages = pkgs;
        info.dev_packages = dev;
        info.used_lock = used || used_dev;
        let declared: std::collections::HashSet<String> = directives
            .iter()
            .chain(dev_directives.iter())
            .map(|d| norm_key(&d.name))
            .collect();
        info.skipped = lock
            .versions
            .keys()
            .filter(|k| !declared.contains(*k))
            .count();
    }

    info.packages.sort();
    info.dev_packages.sort();
    Ok(info)
}

struct LockInfo {
    versions: std::collections::HashMap<String, String>,
    python: Option<String>,
}

fn read_lock(root: &Path) -> LockInfo {
    let mut out = LockInfo {
        versions: std::collections::HashMap::new(),
        python: None,
    };
    let Ok(txt) = std::fs::read_to_string(root.join("Pipfile.lock")) else {
        return out;
    };
    let Ok(json) = serde_json::from_str::<serde_json::Value>(&txt) else {
        return out;
    };
    out.python = json
        .get("_meta")
        .and_then(|m| m.get("requires"))
        .and_then(|r| r.get("python_version"))
        .and_then(|v| v.as_str())
        .map(|s| s.to_string());

    for section in ["default", "develop"] {
        if let Some(obj) = json.get(section).and_then(|v| v.as_object()) {
            for (name, meta) in obj {
                if let Some(ver) = meta.get("version").and_then(|v| v.as_str()) {
                    out.versions
                        .insert(norm_key(name), ver.trim_start_matches('=').to_string());
                }
            }
        }
    }
    out
}

fn format_directive(d: &Directive) -> String {
    let mut s = d.name.clone();
    if !d.extras.is_empty() {
        s.push('[');
        s.push_str(&d.extras.join(","));
        s.push(']');
    }
    if d.spec != "*" && !d.spec.is_empty() {
        s.push_str(&d.spec);
    }
    s
}

/// 直接依赖 × lock 精确版本
fn resolve(
    directives: &[Directive],
    lock: &std::collections::HashMap<String, String>,
) -> (Vec<String>, bool) {
    let mut used = false;
    let mut out = Vec::new();
    for d in directives {
        let mut s = d.name.clone();
        if !d.extras.is_empty() {
            s.push('[');
            s.push_str(&d.extras.join(","));
            s.push(']');
        }
        match lock.get(&norm_key(&d.name)) {
            Some(v) => {
                s.push_str("==");
                s.push_str(v);
                used = true;
            }
            None => {
                if d.spec != "*" && !d.spec.is_empty() {
                    s.push_str(&d.spec);
                }
            }
        }
        out.push(s);
    }
    (out, used)
}

fn collect_directives(v: Option<&toml::Value>) -> Vec<Directive> {
    let Some(tbl) = v.and_then(|v| v.as_table()) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for (name, spec) in tbl {
        match spec {
            toml::Value::String(s) => out.push(Directive {
                name: name.clone(),
                spec: s.clone(),
                extras: Vec::new(),
            }),
            toml::Value::Table(t) => {
                let spec = t
                    .get("version")
                    .and_then(|v| v.as_str())
                    .unwrap_or("*")
                    .to_string();
                let extras = t
                    .get("extras")
                    .and_then(|v| v.as_array())
                    .map(|a| {
                        a.iter()
                            .filter_map(|x| x.as_str().map(|s| s.to_string()))
                            .collect()
                    })
                    .unwrap_or_default();
                out.push(Directive {
                    name: name.clone(),
                    spec,
                    extras,
                });
            }
            _ => {}
        }
    }
    out
}

/// 生成新的 pyproject.toml 文本
fn esc(s: &str) -> String {
    s.replace('\\', "\\\\").replace('"', "\\\"")
}

pub fn build_pyproject(name: &str, version: &str, info: &PipenvInfo) -> String {
    let py = info.python.clone().unwrap_or_else(|| "3".to_string());
    let mut s = String::new();

    s.push_str("[project]\n");
    s.push_str(&format!("name = \"{name}\"\n"));
    s.push_str(&format!("version = \"{version}\"\n"));
    s.push_str("description = \"Migrated from Pipenv\"\n");
    s.push_str(&format!("requires-python = \">={py}\"\n"));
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

/// 生成不冲突的备份路径：`pyproject.toml.bak`、`.bak1`、`.bak2` …
pub fn backup_path(p: &Path) -> PathBuf {
    let first = p.with_extension("toml.bak");
    if !first.exists() {
        return first;
    }
    for n in 1..100 {
        let cand = p.with_extension(format!("toml.bak{n}"));
        if !cand.exists() {
            return cand;
        }
    }
    first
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
    fn parse_pipfile_with_lock() {
        let d = tmp("uvv_pipenv_1");
        std::fs::write(
            d.join("Pipfile"),
            "[[source]]\nname = \"pypi\"\nurl = \"https://pypi.org/simple\"\n\n\
             [packages]\nrequests = \"*\"\nflask = \"==3.0.0\"\n\
             [dev-packages]\npytest = \"*\"\n\n[requires]\npython_version = \"3.12\"\n",
        )
        .unwrap();
        std::fs::write(
            d.join("Pipfile.lock"),
            r#"{"_meta":{"requires":{"python_version":"3.12"}},
                "default":{"requests":{"version":"==2.31.0"},"flask":{"version":"==3.0.0"}},
                "develop":{"pytest":{"version":"==8.0.0"}}}"#,
        )
        .unwrap();

        let info = parse(&d).unwrap();
        assert!(info.used_lock);
        assert_eq!(info.python.as_deref(), Some("3.12"));
        assert_eq!(info.packages, vec!["flask==3.0.0", "requests==2.31.0"]);
        assert_eq!(info.dev_packages, vec!["pytest==8.0.0"]);

        let text = build_pyproject("demo", "0.1.0", &info);
        assert!(text.contains("name = \"demo\""));
        assert!(text.contains("requires-python = \">=3.12\""));
        assert!(text.contains("\"requests==2.31.0\","));
        assert!(text.contains("[dependency-groups]"));
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn parse_pipfile_without_lock() {
        let d = tmp("uvv_pipenv_2");
        std::fs::write(
            d.join("Pipfile"),
            "[packages]\nrequests = \">=2.0\"\ndjango = {version = \">=4.0\", extras = [\"bcrypt\"]}\n\
             [requires]\npython_version = \"3.10\"\n",
        )
        .unwrap();
        let info = parse(&d).unwrap();
        assert!(!info.used_lock);
        assert_eq!(info.packages, vec!["django[bcrypt]>=4.0", "requests>=2.0"]);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn empty_pipfile_errors() {
        let d = tmp("uvv_pipenv_3");
        std::fs::write(d.join("Pipfile"), "[requires]\npython_version = \"3.11\"\n").unwrap();
        assert!(parse(&d).is_err());
        let _ = std::fs::remove_dir_all(&d);
    }
}
