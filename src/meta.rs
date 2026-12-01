//! 项目元信息（仓库、作者），界面与 CLI 输出统一从这里取。

pub const NAME: &str = "uvv";
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// `owner/repo`，用于 GitHub API 与下载地址
pub const REPO: &str = "iibeibei/uvv";
pub const REPO_URL: &str = "https://github.com/iibeibei/uvv";
pub const AUTHOR: &str = "iibeibei";

/// GitHub 加速镜像，用法：`{MIRROR}{原始 URL}`
pub const MIRROR: &str = "https://gh-proxy.com/";
