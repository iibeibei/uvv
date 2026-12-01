//! 解析当前目录的 uv 项目状态（pyproject.toml / uv.lock / .venv / .python-version）。

use std::path::{Path, PathBuf};

#[derive(Debug, Clone)]
pub struct Dependency {
    /// 规范化的包名（用于匹配 `uv pip list`）
    pub key: String,
    /// 展示用原始名
    pub name: String,
    /// 原始声明串，如 `requests>=2.0`
    pub spec: String,
    /// 所属组：main / dev / docs ...
    pub group: String,
    /// 已安装版本，未安装为 None
    pub installed: Option<String>,
}

#[derive(Debug, Clone, Default)]
pub struct Project {
    pub root: PathBuf,
    pub name: String,
    pub version: String,
    pub description: String,
    pub python_req: String,
    pub python_pin: Option<String>,
    pub has_pyproject: bool,
    pub has_pipfile: bool,
    pub has_requirements: bool,
    pub has_lock: bool,
    pub has_venv: bool,
    pub deps: Vec<Dependency>,
}

/// PEP 503 名称规范化
pub fn normalize(name: &str) -> String {
    name.trim().to_lowercase().replace(['_', '.'], "-")
}

fn parse_dep(spec: &str, group: &str) -> Option<Dependency> {
    let s = spec.trim();
    if s.is_empty() {
        return None;
    }
    let end = s
        .find(|c: char| !(c.is_ascii_alphanumeric() || c == '-' || c == '_' || c == '.'))
        .unwrap_or(s.len());
    if end == 0 {
        return None;
    }
    let name = s[..end].to_string();
    Some(Dependency {
        key: normalize(&name),
        name,
        spec: s.to_string(),
        group: group.to_string(),
        installed: None,
    })
}

/// PEP 508 包名合法性判断（首尾必须是字母或数字）
pub fn is_valid_package_name(name: &str) -> bool {
    let b = name.as_bytes();
    if b.is_empty() {
        return false;
    }
    let ok = |c: u8| c.is_ascii_alphanumeric() || c == b'-' || c == b'_' || c == b'.';
    if !b.iter().all(|&c| ok(c)) {
        return false;
    }
    b[0].is_ascii_alphanumeric() && b[b.len() - 1].is_ascii_alphanumeric()
}

/// 把任意目录名压成合法包名；非 ASCII（中文等）折叠为分隔符，全空时回退 my-project
pub fn slugify(name: &str) -> String {
    if is_valid_package_name(name) {
        return name.to_ascii_lowercase();
    }
    let mut out = String::new();
    let mut pending_sep = false;
    for ch in name.chars() {
        if ch.is_ascii_alphanumeric() {
            if pending_sep && !out.is_empty() {
                out.push('-');
            }
            pending_sep = false;
            out.push(ch.to_ascii_lowercase());
        } else if ch == '-' || ch == '_' || ch == '.' {
            if !out.is_empty() {
                pending_sep = true;
            }
        } else if ch.is_whitespace() || !ch.is_ascii() {
            if !out.is_empty() {
                pending_sep = true;
            }
        } else if !out.is_empty() {
            pending_sep = true;
        }
    }
    while out.ends_with(['-', '.', '_']) {
        out.pop();
    }
    if out.is_empty() {
        "my-project".to_string()
    } else {
        out
    }
}

fn parse_ver(s: &str) -> (u64, u64, u64) {
    let mut it = s
        .split(|c: char| !c.is_ascii_digit())
        .filter(|x| !x.is_empty());
    let a = it.next().and_then(|x| x.parse().ok()).unwrap_or(0);
    let b = it.next().and_then(|x| x.parse().ok()).unwrap_or(0);
    let c = it.next().and_then(|x| x.parse().ok()).unwrap_or(0);
    (a, b, c)
}

/// 判断某个 Python 版本是否满足 `requires-python` 约束（支持 >=、>、<=、<、==、!=、~= 与 `.*`）
pub fn version_satisfies(requires: &str, version: &str) -> bool {
    let req = requires.trim();
    if req.is_empty() || req == "-" {
        return true;
    }
    let v = parse_ver(version);

    for part in req.split(',') {
        let p = part.trim();
        if p.is_empty() {
            continue;
        }
        let (op, rest) = if let Some(r) = p.strip_prefix(">=") {
            (">=", r)
        } else if let Some(r) = p.strip_prefix("<=") {
            ("<=", r)
        } else if let Some(r) = p.strip_prefix("==") {
            ("==", r)
        } else if let Some(r) = p.strip_prefix("!=") {
            ("!=", r)
        } else if let Some(r) = p.strip_prefix("~=") {
            ("~=", r)
        } else if let Some(r) = p.strip_prefix('>') {
            (">", r)
        } else if let Some(r) = p.strip_prefix('<') {
            ("<", r)
        } else if let Some(r) = p.strip_prefix('=') {
            ("==", r)
        } else {
            ("", p)
        };
        let rest = rest.trim();
        if rest == "*" || rest.is_empty() {
            continue;
        }
        let (target, wildcard) = match rest.strip_suffix(".*") {
            Some(x) => (parse_ver(x), true),
            None => (parse_ver(rest), false),
        };
        let ok = match op {
            ">=" => v >= target,
            ">" => v > target,
            "<=" => v <= target,
            "<" => v < target,
            "==" | "" => {
                if wildcard {
                    v.0 == target.0 && v.1 == target.1
                } else {
                    v == target
                }
            }
            "!=" => v != target,
            "~=" => v >= target && v.0 == target.0 && v.1 == target.1,
            _ => true,
        };
        if !ok {
            return false;
        }
    }
    true
}

/// 把具体版本降维成 requires-python 下界，如 `3.13.14` -> `>=3.13`
pub fn requires_lower_bound(version: &str) -> String {
    let mut it = version
        .split(|c: char| !c.is_ascii_digit())
        .filter(|s| !s.is_empty());
    let major = it.next().unwrap_or("3");
    let minor = it.next().unwrap_or("0");
    format!(">={major}.{minor}")
}

/// 原地改写 pyproject.toml 的 `requires-python`，保留其余内容与换行风格
pub fn set_requires_python(path: &Path, new_value: &str) -> Result<(), String> {
    let text = std::fs::read_to_string(path)
        .map_err(|e| format!("读取 pyproject.toml 失败：{e}"))?;

    let mut out = String::with_capacity(text.len() + 16);
    let mut replaced = false;

    for line in text.split_inclusive('\n') {
        let stripped = line.trim_start();
        if !replaced && stripped.starts_with("requires-python") {
            let indent = &line[..line.len() - stripped.len()];
            let nl = if line.ends_with("\r\n") {
                "\r\n"
            } else if line.ends_with('\n') {
                "\n"
            } else {
                ""
            };
            out.push_str(&format!("{indent}requires-python = \"{new_value}\"{nl}"));
            replaced = true;
        } else {
            out.push_str(line);
        }
    }

    if !replaced {
        return Err("pyproject.toml 中没有 requires-python 字段".to_string());
    }

    std::fs::write(path, out).map_err(|e| format!("写入 pyproject.toml 失败：{e}"))
}

/// 从当前目录向上最多 5 层查找最近的 pyproject.toml，返回项目根目录。
pub fn find_project_root(start: &Path) -> PathBuf {
    let mut cur = start.to_path_buf();
    for _ in 0..5 {
        if cur.join("pyproject.toml").is_file() {
            return cur;
        }
        match cur.parent() {
            Some(p) => cur = p.to_path_buf(),
            None => break,
        }
    }
    start.to_path_buf()
}

impl Project {
    pub fn load(root: &Path) -> Project {
        let mut p = Project {
            root: root.to_path_buf(),
            name: root
                .file_name()
                .map(|s| s.to_string_lossy().to_string())
                .unwrap_or_else(|| ".".to_string()),
            version: "-".to_string(),
            description: String::new(),
            python_req: "-".to_string(),
            python_pin: None,
            has_pyproject: root.join("pyproject.toml").is_file(),
            has_pipfile: root.join("Pipfile").is_file(),
            has_requirements: root.join("requirements.txt").is_file()
                || root.join("requirements-dev.txt").is_file()
                || root.join("dev-requirements.txt").is_file()
                || root.join("requirements_dev.txt").is_file(),
            has_lock: root.join("uv.lock").is_file(),
            has_venv: root.join(".venv").is_dir(),
            deps: Vec::new(),
        };

        if let Ok(txt) = std::fs::read_to_string(root.join(".python-version")) {
            let t = txt.trim().to_string();
            if !t.is_empty() {
                p.python_pin = Some(t);
            }
        }

        if !p.has_pyproject {
            return p;
        }

        let Ok(txt) = std::fs::read_to_string(root.join("pyproject.toml")) else {
            return p;
        };
        let Ok(val) = txt.parse::<toml::Value>() else {
            return p;
        };

        if let Some(proj) = val.get("project").and_then(|v| v.as_table()) {
            if let Some(n) = proj.get("name").and_then(|v| v.as_str()) {
                p.name = n.to_string();
            }
            if let Some(v) = proj.get("version").and_then(|v| v.as_str()) {
                p.version = v.to_string();
            }
            if let Some(d) = proj.get("description").and_then(|v| v.as_str()) {
                p.description = d.to_string();
            }
            if let Some(r) = proj.get("requires-python").and_then(|v| v.as_str()) {
                p.python_req = r.to_string();
            }
            if let Some(arr) = proj.get("dependencies").and_then(|v| v.as_array()) {
                for it in arr {
                    if let Some(s) = it.as_str() {
                        if let Some(d) = parse_dep(s, "main") {
                            p.push_dep(d);
                        }
                    }
                }
            }
        }

        // PEP 735 [dependency-groups]
        if let Some(groups) = val.get("dependency-groups").and_then(|v| v.as_table()) {
            for (gname, gval) in groups {
                let Some(arr) = gval.as_array() else { continue };
                for it in arr {
                    if let Some(s) = it.as_str() {
                        if let Some(d) = parse_dep(s, gname) {
                            p.push_dep(d);
                        }
                    }
                }
            }
        }

        // 旧式 [tool.uv] dev-dependencies
        if let Some(arr) = val
            .get("tool")
            .and_then(|v| v.get("uv"))
            .and_then(|v| v.get("dev-dependencies"))
            .and_then(|v| v.as_array())
        {
            for it in arr {
                if let Some(s) = it.as_str() {
                    if let Some(d) = parse_dep(s, "dev") {
                        p.push_dep(d);
                    }
                }
            }
        }

        p
    }

    fn push_dep(&mut self, d: Dependency) {
        if let Some(existing) = self
            .deps
            .iter_mut()
            .find(|x| x.key == d.key && x.group == d.group)
        {
            existing.spec = d.spec;
            return;
        }
        self.deps.push(d);
    }

    /// 把 `uv pip list` 结果合进依赖表
    pub fn apply_installed(&mut self, list: &[(String, String)]) {
        for d in self.deps.iter_mut() {
            d.installed = list
                .iter()
                .find(|(n, _)| *n == d.key)
                .map(|(_, v)| v.clone());
        }
    }

    pub fn dep_count(&self) -> (usize, usize) {
        let main = self.deps.iter().filter(|d| d.group == "main").count();
        (main, self.deps.len() - main)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn valid_names() {
        assert!(is_valid_package_name("requests"));
        assert!(is_valid_package_name("my-project"));
        assert!(is_valid_package_name("my_project"));
        assert!(is_valid_package_name("Hello.World"));
        assert!(!is_valid_package_name(""));
        assert!(!is_valid_package_name("测试中文项目"));
        assert!(!is_valid_package_name("-abc"));
        assert!(!is_valid_package_name("abc-"));
        assert!(!is_valid_package_name("my project"));
        assert!(!is_valid_package_name("app@1"));
    }

    #[test]
    fn slug_rules() {
        // 纯中文无法转写，回退默认名
        assert_eq!(slugify("测试中文项目"), "my-project");
        // 保留其中可用的 ASCII 片段
        assert_eq!(slugify("我的App"), "app");
        assert_eq!(slugify("app-测试"), "app");
        // 合法名只做小写化，不改写分隔符
        assert_eq!(slugify("my_project"), "my_project");
        assert_eq!(slugify("Hello.World"), "hello.world");
        // 空格与非法符号折叠为 -
        assert_eq!(slugify("My Project"), "my-project");
        assert_eq!(slugify("app@2.0"), "app-2-0");
    }
}

#[cfg(test)]
mod version_tests {
    use super::version_satisfies;

    #[test]
    fn requires_python_matching() {
        assert!(version_satisfies(">=3.11", "3.12.11"));
        assert!(version_satisfies(">=3.11", "3.11.0"));
        assert!(!version_satisfies(">=3.11", "3.10.18"));
        assert!(version_satisfies(">=3.11,<3.13", "3.12.4"));
        assert!(!version_satisfies(">=3.11,<3.13", "3.13.0"));
        assert!(version_satisfies("==3.12.*", "3.12.11"));
        assert!(!version_satisfies("==3.12.*", "3.13.0"));
        assert!(version_satisfies("~=3.12", "3.12.4"));
        assert!(!version_satisfies("~=3.12", "3.13.0"));
        assert!(version_satisfies("*", "3.9.1"));
        assert!(version_satisfies("", "3.9.1"));
        assert!(!version_satisfies(">=3.14", "3.13.14"));
    }
}

#[cfg(test)]
mod pyproject_tests {
    use super::{requires_lower_bound, set_requires_python};

    #[test]
    fn lower_bound_from_version() {
        assert_eq!(requires_lower_bound("3.13.14"), ">=3.13");
        assert_eq!(requires_lower_bound("3.9.23"), ">=3.9");
        assert_eq!(requires_lower_bound("3.14.3"), ">=3.14");
    }

    #[test]
    fn rewrite_keeps_other_fields_and_crlf() {
        let dir = std::env::temp_dir().join("uvv_pyproject_test");
        let _ = std::fs::create_dir_all(&dir);
        let p = dir.join("pyproject.toml");
        let src = "[project]\r\nname = \"x\"\r\nrequires-python = \">=3.14\"\r\ndependencies = [\"a\"]\r\n";
        std::fs::write(&p, src).unwrap();

        set_requires_python(&p, ">=3.13").unwrap();
        let out = std::fs::read_to_string(&p).unwrap();

        assert!(out.contains("requires-python = \">=3.13\""));
        assert!(out.contains("name = \"x\""));
        assert!(out.contains("dependencies = [\"a\"]"));
        assert!(out.contains("\r\n"), "应保留 CRLF 换行");
        assert!(!out.contains(">=3.14"));
        let _ = std::fs::remove_file(&p);
    }

    #[test]
    fn missing_field_errors() {
        let dir = std::env::temp_dir().join("uvv_pyproject_test2");
        let _ = std::fs::create_dir_all(&dir);
        let p = dir.join("pyproject.toml");
        std::fs::write(&p, "[project]\nname = \"x\"\n").unwrap();
        assert!(set_requires_python(&p, ">=3.13").is_err());
        let _ = std::fs::remove_file(&p);
    }
}
