//! 自更新：从 GitHub Releases 检查并安装新版本。
//!
//! 不引入 HTTP 依赖，直接复用系统自带的 `curl` 与 `tar`：
//! Windows 10+ 自带 curl.exe 与 bsdtar（支持 zip），macOS / Linux 亦有。

use std::path::Path;
use std::process::Stdio;

use crate::proc::base_command;

const REPO: &str = "iibeibei/uvv";

/// GitHub 加速镜像，用法：`{MIRROR}{原始 URL}`
const MIRROR: &str = "https://gh-proxy.com/";

#[derive(Debug, Clone)]
pub struct ReleaseInfo {
    pub tag: String,
    pub version: String,
    pub asset: String,
    pub url: String,
}

pub fn current_version() -> &'static str {
    env!("CARGO_PKG_VERSION")
}

/// 当前平台对应的产物文件名
pub fn asset_name() -> Option<&'static str> {
    let name = if cfg!(all(target_os = "windows", target_arch = "x86_64")) {
        "uvv-windows-x86_64.zip"
    } else if cfg!(all(target_os = "linux", target_arch = "x86_64")) {
        "uvv-linux-x86_64.tar.gz"
    } else if cfg!(all(target_os = "macos", target_arch = "aarch64")) {
        "uvv-macos-aarch64.tar.gz"
    } else if cfg!(all(target_os = "macos", target_arch = "x86_64")) {
        "uvv-macos-x86_64.tar.gz"
    } else {
        return None;
    };
    Some(name)
}

fn run(mut cmd: std::process::Command) -> Option<std::process::Output> {
    cmd.stdin(Stdio::null());
    cmd.output().ok()
}

fn curl_get(url: &str) -> Option<String> {
    // 先直连 API，失败再走镜像
    for u in [url.to_string(), format!("{MIRROR}{url}")] {
        let mut cmd = base_command("curl");
        cmd.args([
            "-sSfL",
            "--max-time",
            "15",
            "-H",
            "Accept: application/vnd.github+json",
        ]);
        cmd.arg(&u);
        let Some(out) = run(cmd) else { continue };
        if !out.status.success() {
            continue;
        }
        let body = String::from_utf8_lossy(&out.stdout).to_string();
        // 镜像可能返回 HTML 错误页，只接受 JSON
        if body.trim_start().starts_with('{') {
            return Some(body);
        }
    }
    None
}

fn parse_version(v: &str) -> Vec<u32> {
    v.trim()
        .trim_start_matches('v')
        .split(|c: char| !c.is_ascii_digit())
        .filter(|s| !s.is_empty())
        .filter_map(|s| s.parse().ok())
        .collect()
}

pub fn is_newer(candidate: &str, current: &str) -> bool {
    let a = parse_version(candidate);
    let b = parse_version(current);
    a > b
}

/// 检查最新版本；已是最新或无法确定时返回 Ok(None)
pub fn check() -> Result<Option<ReleaseInfo>, String> {
    let Some(asset) = asset_name() else {
        return Ok(None);
    };
    let url = format!("https://api.github.com/repos/{REPO}/releases/latest");
    let body = curl_get(&url).ok_or_else(|| "无法访问 GitHub（curl 不可用或网络不通）".to_string())?;
    let v: serde_json::Value =
        serde_json::from_str(&body).map_err(|e| format!("解析 Release 信息失败：{e}"))?;

    let tag = v
        .get("tag_name")
        .and_then(|t| t.as_str())
        .ok_or_else(|| "Release 缺少 tag_name".to_string())?;
    let version = tag.trim_start_matches('v').to_string();

    if !is_newer(&version, current_version()) {
        return Ok(None);
    }

    let url = v
        .get("assets")
        .and_then(|a| a.as_array())
        .and_then(|arr| {
            arr.iter()
                .find(|a| a.get("name").and_then(|n| n.as_str()) == Some(asset))
        })
        .and_then(|a| a.get("browser_download_url"))
        .and_then(|u| u.as_str())
        .ok_or_else(|| format!("Release 中没有当前平台的产物 {asset}"))?;

    Ok(Some(ReleaseInfo {
        tag: tag.to_string(),
        version,
        asset: asset.to_string(),
        url: url.to_string(),
    }))
}

fn download(url: &str, dest: &Path, log: &dyn Fn(&str)) -> Result<(), String> {
    let mirror = format!("{MIRROR}{url}");
    let attempts: [(String, bool, &str); 3] = [
        (mirror, false, "镜像 gh-proxy"),
        (url.to_string(), false, "源站"),
        (url.to_string(), true, "源站直连"),
    ];

    let mut last = String::new();
    for (target, noproxy, label) in attempts.iter() {
        let _ = std::fs::remove_file(dest);
        log(&format!("下载（{label}）…"));
        let mut cmd = base_command("curl");
        cmd.args([
            "-sSfL",
            "--retry",
            "1",
            "--retry-delay",
            "1",
            "--max-time",
            "180",
            "-o",
        ]);
        cmd.arg(dest);
        cmd.arg(target);
        if *noproxy {
            cmd.args(["--noproxy", "*"]);
        }
        let out = run(cmd).ok_or_else(|| "无法启动 curl".to_string())?;
        if out.status.success() && dest.is_file() {
            return Ok(());
        }
        last = String::from_utf8_lossy(&out.stderr).trim().to_string();
    }

    Err(format!(
        "下载失败：{last}\n提示：已依次尝试 gh-proxy 镜像、源站与直连；仍失败可从 Releases 页面手动下载替换"
    ))
}

fn extract(archive: &Path, dir: &Path) -> Result<(), String> {
    let mut cmd = base_command("tar");
    if cfg!(windows) {
        cmd.arg("-xf").arg(archive);
    } else {
        cmd.arg("-xzf").arg(archive);
    }
    cmd.arg("-C").arg(dir);
    let out = run(cmd).ok_or_else(|| "无法启动 tar".to_string())?;
    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr);
        return Err(format!("解压失败：{}", err.trim()));
    }
    Ok(())
}

/// 用下载到的新文件替换当前可执行文件
fn replace_exe(new_bin: &Path) -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|e| format!("定位当前程序失败：{e}"))?;

    #[cfg(windows)]
    {
        // Windows 允许重命名正在运行的可执行文件，但不能直接覆盖
        let old = exe.with_extension("old.exe");
        let _ = std::fs::remove_file(&old);
        std::fs::rename(&exe, &old)
            .map_err(|e| format!("重命名当前程序失败（可能需要管理员权限）：{e}"))?;
        if let Err(e) = std::fs::copy(new_bin, &exe) {
            let _ = std::fs::rename(&old, &exe);
            return Err(format!("写入新版本失败：{e}"));
        }
        return Ok(());
    }

    #[cfg(not(windows))]
    {
        let tmp = exe.with_extension("new");
        std::fs::copy(new_bin, &tmp).map_err(|e| format!("写入临时文件失败：{e}"))?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(0o755));
        }
        std::fs::rename(&tmp, &exe).map_err(|e| format!("替换失败（可能需要 sudo）：{e}"))?;
        Ok(())
    }
}

/// 清理上次自更新留下的旧文件（Windows 重命名策略产生）
pub fn cleanup_old_binary() {
    #[cfg(windows)]
    {
        if let Ok(exe) = std::env::current_exe() {
            let old = exe.with_extension("old.exe");
            if old.is_file() {
                let _ = std::fs::remove_file(&old);
            }
        }
    }
}

/// 下载 → 解压 → 替换，`log` 用于回传阶段进度
pub fn download_and_replace<F: Fn(&str)>(info: &ReleaseInfo, log: F) -> Result<(), String> {
    let dir = std::env::temp_dir().join("uvv-update");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).map_err(|e| format!("创建临时目录失败：{e}"))?;

    let archive = dir.join(&info.asset);
    log(&format!("获取 {} …", info.asset));
    download(&info.url, &archive, &log)?;

    log("解压安装包…");
    extract(&archive, &dir)?;

    let bin = if cfg!(windows) {
        dir.join("uvv.exe")
    } else {
        dir.join("uvv")
    };
    if !bin.is_file() {
        return Err(format!("压缩包内未找到 {}", info.asset));
    }

    log("替换可执行文件…");
    replace_exe(&bin)?;
    log(&format!("已更新到 {}，重启后生效", info.tag));
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn version_compare() {
        assert!(is_newer("1.0.1", "1.0.0"));
        assert!(is_newer("1.1.0", "1.0.9"));
        assert!(is_newer("2.0.0", "1.9.9"));
        assert!(!is_newer("1.0.0", "1.0.0"));
        assert!(!is_newer("1.0.0", "1.0.1"));
        assert!(is_newer("v1.2.3", "1.2.2"));
        assert!(!is_newer("1.2", "1.2.0"));
    }

    #[test]
    fn asset_matches_platform() {
        let name = asset_name();
        assert!(name.is_some(), "当前平台应有对应产物");
        let n = name.unwrap();
        if cfg!(windows) {
            assert!(n.ends_with(".zip"));
        } else {
            assert!(n.ends_with(".tar.gz"));
        }
    }
}
