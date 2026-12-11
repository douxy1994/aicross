//! skill 更新通道（TASK-98）：把 fork 每天同步、发布的 ai-cross skill
//! （GitHub Release，tag 前缀 `skill-v`，附 `ai-cross-skill-<版本>.zip`）
//! 装进 skills-manager 的中央仓库 `~/.skills-manager/skills/ai-cross`。
//!
//! - 时机：窗口启动时查一次，之后每小时看一眼，距上次检查满 24 小时再查。
//!   Windows 窗口进程里由后台线程跑（`spawn_background`）；macOS 原生面板经
//!   `aicross __ui skill_channel_update {"force":bool}` 调同一个入口。
//! - 选版本：这些 Release 不标 Latest（免得顶掉桌面版），所以列出 Releases
//!   按 tag 前缀挑版本号最大的，不用 latest 接口。草稿与预发布不算。
//! - 只升不降：本地版本取中央仓库里 `SKILL.md` 的 metadata.version，读不出时
//!   用上次记录的版本；Release 版本更高才更新。
//! - 中央仓库目录不存在就不写，只记日志，不新建、不猜别的路径。
//! - 校验：下载大小与 GitHub 给出的 size 一致，有 sha256 digest 时核对；zip
//!   每一项都在 `ai-cross/` 之下、没有越界路径与链接，`SKILL.md` 的版本与
//!   tag 一致。全部通过才替换。
//! - 替换：在中央仓库旁（`~/.skills-manager/`）先放好新目录，旧目录改名
//!   让位、新目录改名就位，失败时把旧目录改回原名；任何一步失败都保留旧
//!   版本，不留半截文件。旧目录里顶层的隐藏文件（名字以 `.` 开头，可能是
//!   管理软件的标记）新包里没有的，原样带到新目录。
//! - 记录：`<aicross 数据目录>/skill-channel.json` 记版本、检查时间与结果；
//!   `skill-channel.log` 逐次追加一行，超过 256 KiB 时只留后一半。
//! - 下载用系统自带的 curl（Windows 10 起自带 curl.exe，macOS 自带），代理
//!   跟随本进程的代理变量（启动时已按派发代理设置调整过）。

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::time::Duration;

/// 列出 fork 的 Releases（一页 100 个，skill-v 与桌面版混在一起也够用）。
pub(crate) const RELEASES_URL: &str = "https://api.github.com/repos/douxy1994/aicross/releases?per_page=100";
/// skill Release 的 tag 前缀。
pub(crate) const TAG_PREFIX: &str = "skill-v";
/// 定期检查的间隔。
const CHECK_INTERVAL: chrono::TimeDelta = chrono::TimeDelta::hours(24);
/// 后台线程看一眼是否到期的间隔。
#[cfg(feature = "tauri-ui")]
const POLL_INTERVAL: Duration = Duration::from_secs(60 * 60);
/// 日志上限；超过时只留后一半。
const LOG_LIMIT: u64 = 256 * 1024;
/// Release 里 skill 包的顶层目录名。
const SKILL_DIR: &str = "ai-cross";

/// skills-manager 中央仓库里 ai-cross 的位置（两台机器都是家目录下这一处；
/// Windows 上 home 即 `%USERPROFILE%`）。
pub(crate) fn manager_skill_dir(home: &Path) -> PathBuf {
    home.join(".skills-manager").join("skills").join(SKILL_DIR)
}

/// 网络访问；测试里换成本地实现。
pub(crate) trait Fetch {
    /// 取 URL 的文本内容。
    fn text(&self, url: &str) -> Result<String, String>;
    /// 把 URL 下载到 `dest`。
    fn download(&self, url: &str, dest: &Path) -> Result<(), String>;
}

/// 用系统自带的 curl 下载。
pub(crate) struct Curl;

impl Curl {
    fn command() -> std::process::Command {
        let mut command = std::process::Command::new("curl");
        command.args([
            "--fail",
            "--silent",
            "--show-error",
            "--location",
            "--proto",
            "=https",
            "--connect-timeout",
            "20",
            "--max-time",
            "300",
            "--retry",
            "2",
            "-H",
            "Accept: application/vnd.github+json",
            "-H",
            "User-Agent: aicross-skill-channel",
        ]);
        command.stdin(std::process::Stdio::null());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            command.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
        }
        command
    }

    fn run(mut command: std::process::Command) -> Result<Vec<u8>, String> {
        let output = command.output().map_err(|error| format!("启动 curl 失败：{error}"))?;
        if output.status.success() {
            Ok(output.stdout)
        } else {
            let stderr = String::from_utf8_lossy(&output.stderr);
            Err(format!("curl 失败（{}）：{}", output.status, stderr.trim()))
        }
    }
}

impl Fetch for Curl {
    fn text(&self, url: &str) -> Result<String, String> {
        let mut command = Self::command();
        command.arg(url);
        let bytes = Self::run(command)?;
        String::from_utf8(bytes).map_err(|_| "Releases 列表不是 UTF-8 文本".to_string())
    }

    fn download(&self, url: &str, dest: &Path) -> Result<(), String> {
        let mut command = Self::command();
        command.arg("--output").arg(dest).arg(url);
        Self::run(command).map(|_| ())
    }
}

/// 一个可用的 skill Release。
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Candidate {
    pub version: String,
    pub tag: String,
    pub asset_name: String,
    pub asset_url: String,
    pub size: Option<u64>,
    pub sha256: Option<String>,
}

/// 点分版本号逐段转数字；有空段或非数字段时视为解析不了。
fn parse_version(version: &str) -> Option<Vec<u64>> {
    let version = version.trim();
    if version.is_empty() {
        return None;
    }
    version.split('.').map(|segment| segment.parse::<u64>().ok()).collect()
}

/// 从 Releases 列表里挑出 tag 前缀为 `skill-v`、版本号最大、带 zip 的那个。
/// 草稿、预发布、版本号解析不了的、没有 zip 附件的都跳过。附件优先取
/// `ai-cross-skill-<版本>.zip`，没有时取第一个 `.zip`。
pub(crate) fn pick_latest(releases: &Value) -> Option<Candidate> {
    let mut best: Option<(Vec<u64>, Candidate)> = None;
    for release in releases.as_array()?.iter() {
        let tag = release.get("tag_name").and_then(Value::as_str).unwrap_or_default();
        let Some(version) = tag.strip_prefix(TAG_PREFIX) else { continue };
        if release.get("draft").and_then(Value::as_bool).unwrap_or(false)
            || release.get("prerelease").and_then(Value::as_bool).unwrap_or(false)
        {
            continue;
        }
        let Some(parts) = parse_version(version) else { continue };
        let assets = release.get("assets").and_then(Value::as_array).cloned().unwrap_or_default();
        let preferred = format!("ai-cross-skill-{version}.zip");
        let asset = assets
            .iter()
            .find(|asset| asset.get("name").and_then(Value::as_str) == Some(preferred.as_str()))
            .or_else(|| {
                assets.iter().find(|asset| {
                    asset.get("name").and_then(Value::as_str).is_some_and(|name| name.to_ascii_lowercase().ends_with(".zip"))
                })
            });
        let Some(asset) = asset else { continue };
        let Some(url) = asset.get("browser_download_url").and_then(Value::as_str) else { continue };
        let sha256 = asset
            .get("digest")
            .and_then(Value::as_str)
            .and_then(|digest| digest.strip_prefix("sha256:"))
            .map(|hex| hex.to_ascii_lowercase());
        let candidate = Candidate {
            version: version.to_string(),
            tag: tag.to_string(),
            asset_name: asset.get("name").and_then(Value::as_str).unwrap_or_default().to_string(),
            asset_url: url.to_string(),
            size: asset.get("size").and_then(Value::as_u64),
            sha256,
        };
        if best.as_ref().is_none_or(|(current, _)| parts > *current) {
            best = Some((parts, candidate));
        }
    }
    best.map(|(_, candidate)| candidate)
}

/// 记录文件 `skill-channel.json`。
#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub(crate) struct ChannelState {
    /// 最近一次由这里装进中央仓库的版本。
    pub version: String,
    pub tag: String,
    pub updated_at: String,
    pub last_check_at: String,
    pub last_result: String,
    pub last_message: String,
}

fn state_path(root: &Path) -> PathBuf {
    root.join("skill-channel.json")
}

fn load_state(root: &Path) -> ChannelState {
    std::fs::read_to_string(state_path(root))
        .ok()
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or_default()
}

fn save_state(root: &Path, state: &ChannelState) -> Result<(), String> {
    std::fs::create_dir_all(root).map_err(|error| format!("创建 {} 失败：{error}", root.display()))?;
    let text = serde_json::to_string_pretty(state).map_err(|error| error.to_string())?;
    let tmp = root.join(format!(".skill-channel-{}.tmp", uuid::Uuid::new_v4()));
    let result = std::fs::write(&tmp, text).and_then(|_| crate::paths::replace_file_with_retry(&tmp, &state_path(root)));
    if result.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    result.map_err(|error| format!("写入 {} 失败：{error}", state_path(root).display()))
}

/// 追加一行日志；超过上限时只留后一半。日志写不了不影响更新本身。
fn log_line(root: &Path, line: &str) {
    use std::io::Write;
    let path = root.join("skill-channel.log");
    if std::fs::metadata(&path).is_ok_and(|meta| meta.len() > LOG_LIMIT) {
        if let Ok(text) = std::fs::read_to_string(&path) {
            let keep = text.len() / 2;
            let start = text[text.len() - keep..].find('\n').map_or(text.len(), |offset| text.len() - keep + offset + 1);
            let _ = std::fs::write(&path, &text[start..]);
        }
    }
    let stamp = chrono::Local::now().format("%Y-%m-%d %H:%M:%S");
    if let Ok(mut file) = std::fs::OpenOptions::new().create(true).append(true).open(&path) {
        let _ = writeln!(file, "{stamp} {line}");
    }
    eprintln!("skill 更新通道：{line}");
}

/// 一次检查的结果；窗口与 macOS 面板同此结构。
#[derive(Clone, Debug, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Outcome {
    /// updated 已更新 / current 已是最新 / skipped 未检查（未到时间、
    /// 中央仓库不存在、另一个进程正在检查）/ failed 失败（旧版本保留）。
    pub result: String,
    pub message: String,
    pub local_version: String,
    pub latest_version: String,
}

impl Outcome {
    fn new(result: &str, message: impl Into<String>) -> Self {
        Self { result: result.into(), message: message.into(), local_version: String::new(), latest_version: String::new() }
    }
}

/// 窗口启动时调用：先查一次，之后每小时看一眼是否满 24 小时。
#[cfg(feature = "tauri-ui")]
pub(crate) fn spawn_background() {
    let spawned = std::thread::Builder::new().name("skill-channel".into()).spawn(|| {
        let mut force = true;
        loop {
            if let (Ok(home), Ok(root)) = (crate::paths::home(), crate::paths::aicross_root()) {
                let _ = check_and_update(&home, &root, force, &Curl);
            }
            force = false;
            std::thread::sleep(POLL_INTERVAL);
        }
    });
    if let Err(error) = spawned {
        eprintln!("skill 更新通道：后台线程起不来：{error}");
    }
}

/// `__ui skill_channel_update` 的实现体。
pub(crate) fn ui_update(force: bool) -> Result<Value, String> {
    let outcome = check_and_update(&crate::paths::home()?, &crate::paths::aicross_root()?, force, &Curl);
    serde_json::to_value(outcome).map_err(|error| format!("序列化结果失败：{error}"))
}

/// 检查并在有新版本时更新中央仓库里的 ai-cross。`force` 为假时距上次检查
/// 不满 24 小时就跳过。同一时间只有一个进程在做（文件锁）。
pub(crate) fn check_and_update(home: &Path, root: &Path, force: bool, fetch: &dyn Fetch) -> Outcome {
    let lock = match crate::file_lock::FileLock::try_acquire(&root.join("skill-channel.lock")) {
        Ok(Some(lock)) => lock,
        Ok(None) => return Outcome::new("skipped", "另一个进程正在检查"),
        Err(message) => return Outcome::new("failed", message),
    };
    let mut state = load_state(root);
    let now = chrono::Local::now();
    if !force {
        let due = chrono::DateTime::parse_from_rfc3339(&state.last_check_at)
            .map(|last| now.signed_duration_since(last) >= CHECK_INTERVAL)
            .unwrap_or(true);
        if !due {
            return Outcome::new("skipped", "距上次检查不满 24 小时");
        }
    }

    let outcome = run_once(home, root, &state, fetch);
    state.last_check_at = now.to_rfc3339();
    state.last_result = outcome.result.clone();
    state.last_message = outcome.message.clone();
    if outcome.result == "updated" {
        state.version = outcome.latest_version.clone();
        state.tag = format!("{TAG_PREFIX}{}", outcome.latest_version);
        state.updated_at = now.to_rfc3339();
    }
    if let Err(message) = save_state(root, &state) {
        log_line(root, &format!("记录写不了：{message}"));
    }
    log_line(root, &format!("{}：{}", outcome.result, outcome.message));
    drop(lock);
    outcome
}

fn run_once(home: &Path, root: &Path, state: &ChannelState, fetch: &dyn Fetch) -> Outcome {
    let target = manager_skill_dir(home);
    if !target.is_dir() {
        return Outcome::new("skipped", format!("没有找到 skills-manager 中央仓库里的 ai-cross（{}），不写入", target.display()));
    }
    let installed = std::fs::read_to_string(target.join("SKILL.md"))
        .map(|text| crate::skill_install::skill_version_from_text(&text))
        .unwrap_or_default();
    let local_version = if parse_version(&installed).is_some() { installed } else { state.version.clone() };

    let releases = match fetch.text(RELEASES_URL).and_then(|text| {
        serde_json::from_str::<Value>(&text).map_err(|error| format!("Releases 列表解析失败：{error}"))
    }) {
        Ok(value) => value,
        Err(message) => return with_versions(Outcome::new("failed", message), &local_version, ""),
    };
    let Some(candidate) = pick_latest(&releases) else {
        return with_versions(Outcome::new("current", "还没有 skill-v 开头的 Release"), &local_version, "");
    };
    let newer = match (parse_version(&candidate.version), parse_version(&local_version)) {
        (Some(latest), Some(local)) => latest > local,
        (Some(_), None) => true,
        _ => false,
    };
    if !newer {
        return with_versions(
            Outcome::new("current", format!("已是最新版本 {local_version}")),
            &local_version,
            &candidate.version,
        );
    }

    let work = root.join("skill-channel-tmp").join(uuid::Uuid::new_v4().to_string());
    let result = fetch_and_install(fetch, &candidate, &work, &target);
    let _ = std::fs::remove_dir_all(&work);
    let outcome = match result {
        Ok(()) => Outcome::new("updated", format!("已更新到 {}（原 {}）", candidate.version, display_version(&local_version))),
        Err(message) => Outcome::new("failed", format!("更新到 {} 失败，保留原版本：{message}", candidate.version)),
    };
    with_versions(outcome, &local_version, &candidate.version)
}

fn display_version(version: &str) -> &str {
    if version.is_empty() { "版本未知" } else { version }
}

fn with_versions(mut outcome: Outcome, local: &str, latest: &str) -> Outcome {
    outcome.local_version = local.to_string();
    outcome.latest_version = latest.to_string();
    outcome
}

/// 下载、校验、解压到临时目录，再整体替换 `target`。
fn fetch_and_install(fetch: &dyn Fetch, candidate: &Candidate, work: &Path, target: &Path) -> Result<(), String> {
    std::fs::create_dir_all(work).map_err(|error| format!("创建临时目录失败：{error}"))?;
    let archive = work.join("package.zip");
    fetch.download(&candidate.asset_url, &archive)?;
    verify_download(&archive, candidate)?;
    let extracted = work.join("extracted");
    extract_package(&archive, &extracted)?;
    let package = extracted.join(SKILL_DIR);
    let version = std::fs::read_to_string(package.join("SKILL.md"))
        .map(|text| crate::skill_install::skill_version_from_text(&text))
        .map_err(|_| "包里没有 ai-cross/SKILL.md".to_string())?;
    if version != candidate.version {
        return Err(format!("包里 SKILL.md 的版本是 {}，与 {} 不一致", display_version(&version), candidate.tag));
    }
    replace_dir(&package, target)
}

/// 大小与 sha256（GitHub 给了 digest 时）都要对得上。
fn verify_download(archive: &Path, candidate: &Candidate) -> Result<(), String> {
    use sha2::{Digest, Sha256};
    let bytes = std::fs::read(archive).map_err(|error| format!("读取下载内容失败：{error}"))?;
    if bytes.is_empty() {
        return Err("下载内容为空".into());
    }
    if let Some(size) = candidate.size {
        if bytes.len() as u64 != size {
            return Err(format!("下载大小 {} 字节，与 Release 标注的 {size} 字节不一致", bytes.len()));
        }
    }
    if let Some(expected) = &candidate.sha256 {
        let actual = format!("{:x}", Sha256::digest(&bytes));
        if &actual != expected {
            return Err(format!("sha256 不一致：应为 {expected}，实为 {actual}"));
        }
    }
    Ok(())
}

/// 解压到 `dest`。每一项都必须在 `ai-cross/` 之下，不能有越界路径与链接；
/// 每一项都完整读出（zip 库按 CRC 核对，损坏会报错）。
pub(crate) fn extract_package(archive: &Path, dest: &Path) -> Result<(), String> {
    let file = std::fs::File::open(archive).map_err(|error| format!("打开 zip 失败：{error}"))?;
    let mut zip = zip::ZipArchive::new(file).map_err(|error| format!("不是有效的 zip：{error}"))?;
    if zip.is_empty() {
        return Err("zip 是空的".into());
    }
    let mut files = 0usize;
    for index in 0..zip.len() {
        let mut entry = zip.by_index(index).map_err(|error| format!("读取 zip 第 {index} 项失败：{error}"))?;
        let name = entry.name().to_string();
        let relative = entry.enclosed_name().ok_or_else(|| format!("zip 里有越界路径：{name}"))?;
        if relative.components().next().map(|first| first.as_os_str() != SKILL_DIR).unwrap_or(true) {
            return Err(format!("zip 里有不在 {SKILL_DIR}/ 之下的项：{name}"));
        }
        if entry.is_symlink() {
            return Err(format!("zip 里有链接：{name}"));
        }
        let path = dest.join(&relative);
        if entry.is_dir() {
            std::fs::create_dir_all(&path).map_err(|error| format!("创建 {} 失败：{error}", path.display()))?;
            continue;
        }
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|error| format!("创建 {} 失败：{error}", parent.display()))?;
        }
        let mut out = std::fs::File::create(&path).map_err(|error| format!("写入 {} 失败：{error}", path.display()))?;
        std::io::copy(&mut entry, &mut out).map_err(|error| format!("解压 {name} 失败：{error}"))?;
        files += 1;
    }
    if files == 0 {
        return Err("zip 里没有文件".into());
    }
    Ok(())
}

fn copy_tree(source: &Path, dest: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(dest)?;
    for entry in std::fs::read_dir(source)? {
        let entry = entry?;
        let kind = entry.file_type()?;
        let to = dest.join(entry.file_name());
        if kind.is_dir() {
            copy_tree(&entry.path(), &to)?;
        } else if kind.is_file() {
            std::fs::copy(entry.path(), &to)?;
        }
    }
    Ok(())
}

/// 改名；Windows 上文件被占用（错误 5 / 32）时稍等重试几次。
fn rename_with_retry(from: &Path, to: &Path) -> std::io::Result<()> {
    let mut result = std::fs::rename(from, to);
    for delay in [50u64, 100, 200, 400, 800] {
        match &result {
            Err(error) if cfg!(windows) && matches!(error.raw_os_error(), Some(5 | 32)) => {
                std::thread::sleep(Duration::from_millis(delay));
                result = std::fs::rename(from, to);
            }
            _ => break,
        }
    }
    result
}

/// 用 `package` 整体替换 `target`。`target` 是链接时替换它指向的真实目录
/// （链接本身不动）。新目录先在中央仓库旁备好（同一磁盘，改名是原子的），
/// 旧目录改名让位、新目录改名就位；第二步失败时把旧目录改回原名。
pub(crate) fn replace_dir(package: &Path, target: &Path) -> Result<(), String> {
    let real = std::fs::canonicalize(target).map_err(|error| format!("解析 {} 失败：{error}", target.display()))?;
    let parent = real.parent().ok_or_else(|| format!("{} 没有上级目录", real.display()))?;
    // 放在 skills 目录之外，免得管理软件扫描时把临时目录当成另一个 skill。
    let staging_root = parent.parent().unwrap_or(parent);
    let id = uuid::Uuid::new_v4();
    let staged = staging_root.join(format!(".aicross-skill-new-{id}"));
    let retired = staging_root.join(format!(".aicross-skill-old-{id}"));

    let prepared = copy_tree(package, &staged).and_then(|_| carry_hidden_files(&real, &staged));
    if let Err(error) = prepared {
        let _ = std::fs::remove_dir_all(&staged);
        return Err(format!("准备新目录失败：{error}"));
    }
    if let Err(error) = rename_with_retry(&real, &retired) {
        let _ = std::fs::remove_dir_all(&staged);
        return Err(format!("旧目录让不出位置（可能有程序正在使用）：{error}"));
    }
    if let Err(error) = rename_with_retry(&staged, &real) {
        let restored = rename_with_retry(&retired, &real);
        let _ = std::fs::remove_dir_all(&staged);
        return Err(match restored {
            Ok(()) => format!("新目录放不进去，已改回旧目录：{error}"),
            Err(again) => format!("新目录放不进去：{error}；改回旧目录也失败：{again}，旧版本在 {}", retired.display()),
        });
    }
    if let Err(error) = std::fs::remove_dir_all(&retired) {
        eprintln!("skill 更新通道：旧目录 {} 没删掉：{error}", retired.display());
    }
    Ok(())
}

/// 旧目录顶层的隐藏文件（名字以 `.` 开头）新目录里没有的，复制过去。
fn carry_hidden_files(old: &Path, new: &Path) -> std::io::Result<()> {
    for entry in std::fs::read_dir(old)? {
        let entry = entry?;
        let name = entry.file_name();
        if !name.to_string_lossy().starts_with('.') || new.join(&name).exists() {
            continue;
        }
        let kind = entry.file_type()?;
        if kind.is_dir() {
            copy_tree(&entry.path(), &new.join(&name))?;
        } else if kind.is_file() {
            std::fs::copy(entry.path(), new.join(&name))?;
        }
    }
    Ok(())
}

/// 给 `__ui` 用的读状态入口（只读，不联网）。
pub(crate) fn ui_state() -> Result<Value, String> {
    let root = crate::paths::aicross_root()?;
    let home = crate::paths::home()?;
    let state = load_state(&root);
    Ok(json!({
        "target": manager_skill_dir(&home).display().to_string(),
        "targetExists": manager_skill_dir(&home).is_dir(),
        "state": state,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::io::Write;

    fn temp(name: &str) -> PathBuf {
        let dir = crate::paths::test_temp_dir().join(format!("skill-channel-{name}-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn skill_md(version: &str) -> String {
        format!("---\nname: ai-cross\nmetadata:\n  version: \"{version}\"\n---\n\n正文\n")
    }

    fn write_skill(dir: &Path, version: &str, extra: &str) {
        std::fs::create_dir_all(dir.join("references")).unwrap();
        std::fs::write(dir.join("SKILL.md"), skill_md(version)).unwrap();
        std::fs::write(dir.join("references").join("rules.md"), extra).unwrap();
    }

    fn make_zip(path: &Path, entries: &[(&str, &str)]) {
        let file = std::fs::File::create(path).unwrap();
        let mut zip = zip::ZipWriter::new(file);
        let options = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
        for (name, body) in entries {
            if name.ends_with('/') {
                zip.add_directory(*name, options).unwrap();
            } else {
                zip.start_file(*name, options).unwrap();
                zip.write_all(body.as_bytes()).unwrap();
            }
        }
        zip.finish().unwrap();
    }

    fn package_zip(path: &Path, version: &str, rules: &str) {
        let md = skill_md(version);
        make_zip(path, &[("ai-cross/", ""), ("ai-cross/SKILL.md", &md), ("ai-cross/references/rules.md", rules)]);
    }

    fn sha256_hex(path: &Path) -> String {
        use sha2::{Digest, Sha256};
        format!("{:x}", Sha256::digest(std::fs::read(path).unwrap()))
    }

    fn release(tag: &str, asset: &str, url: &str, size: u64, digest: Option<&str>) -> Value {
        let mut item = json!({ "name": asset, "browser_download_url": url, "size": size });
        if let Some(digest) = digest {
            item["digest"] = json!(digest);
        }
        json!({ "tag_name": tag, "draft": false, "prerelease": false, "assets": [item] })
    }

    /// 本地假网络：Releases 列表固定，下载从本地文件复制。
    struct FakeFetch {
        releases: String,
        files: Vec<(String, PathBuf)>,
        downloads: RefCell<u32>,
    }

    impl Fetch for FakeFetch {
        fn text(&self, url: &str) -> Result<String, String> {
            assert_eq!(url, RELEASES_URL);
            Ok(self.releases.clone())
        }
        fn download(&self, url: &str, dest: &Path) -> Result<(), String> {
            *self.downloads.borrow_mut() += 1;
            let (_, source) = self.files.iter().find(|(u, _)| u == url).ok_or("no such url")?;
            std::fs::copy(source, dest).map(|_| ()).map_err(|error| error.to_string())
        }
    }

    struct Setup {
        home: PathBuf,
        root: PathBuf,
        target: PathBuf,
    }

    fn setup(name: &str, installed: Option<&str>) -> Setup {
        let base = temp(name);
        let home = base.join("home");
        let root = base.join("aicross");
        let target = manager_skill_dir(&home);
        if let Some(version) = installed {
            write_skill(&target, version, "旧规则");
        }
        Setup { home, root, target }
    }

    fn fake_with_package(dir: &Path, version: &str, rules: &str, digest: bool) -> FakeFetch {
        let zip_path = dir.join(format!("pkg-{version}.zip"));
        package_zip(&zip_path, version, rules);
        let size = std::fs::metadata(&zip_path).unwrap().len();
        let url = format!("https://example.invalid/{version}.zip");
        let hex = format!("sha256:{}", sha256_hex(&zip_path));
        let list = json!([
            release(&format!("skill-v{version}"), &format!("ai-cross-skill-{version}.zip"), &url, size, digest.then_some(hex.as_str())),
            release("v2.1.2", "AI.Cross_2.1.2_x64-setup.exe", "https://example.invalid/app.exe", 1, None),
        ]);
        FakeFetch { releases: list.to_string(), files: vec![(url, zip_path)], downloads: RefCell::new(0) }
    }

    #[test]
    fn task98_pick_latest_uses_skill_prefix_and_version_order() {
        let mut draft = release("skill-v3.0.0", "ai-cross-skill-3.0.0.zip", "https://x/3.zip", 1, None);
        draft["draft"] = json!(true);
        let mut pre = release("skill-v2.2.0", "ai-cross-skill-2.2.0.zip", "https://x/22.zip", 1, None);
        pre["prerelease"] = json!(true);
        let list = Value::Array(vec![
            release("v9.9.9", "app.zip", "https://x/app.zip", 1, None),
            release("skill-v2.1.10", "ai-cross-skill-2.1.10.zip", "https://x/10.zip", 1, Some("sha256:ABC")),
            release("skill-v2.1.9", "ai-cross-skill-2.1.9.zip", "https://x/9.zip", 1, None),
            draft,
            pre,
            release("skill-v2.5.0", "notes.txt", "https://x/notes.txt", 1, None),
            release("skill-vbad", "ai-cross-skill-bad.zip", "https://x/bad.zip", 1, None),
        ]);
        let picked = pick_latest(&list).unwrap();
        assert_eq!(picked.version, "2.1.10");
        assert_eq!(picked.tag, "skill-v2.1.10");
        assert_eq!(picked.asset_url, "https://x/10.zip");
        assert_eq!(picked.sha256.as_deref(), Some("abc"));
        assert_eq!(pick_latest(&json!([release("v1.0.0", "a.zip", "https://x/a.zip", 1, None)])), None);
    }

    #[test]
    fn task98_updates_when_release_is_newer_and_records_version() {
        let s = setup("update", Some("2.1.7"));
        std::fs::write(s.target.join(".skills-manager.json"), "{}").unwrap();
        std::fs::write(s.target.join("stale.md"), "旧文件").unwrap();
        let fetch = fake_with_package(&s.root.parent().unwrap().to_path_buf(), "2.1.8", "新规则", true);
        let outcome = check_and_update(&s.home, &s.root, true, &fetch);
        assert_eq!(outcome.result, "updated", "{}", outcome.message);
        assert_eq!(outcome.local_version, "2.1.7");
        assert_eq!(outcome.latest_version, "2.1.8");
        let md = std::fs::read_to_string(s.target.join("SKILL.md")).unwrap();
        assert_eq!(crate::skill_install::skill_version_from_text(&md), "2.1.8");
        assert_eq!(std::fs::read_to_string(s.target.join("references/rules.md")).unwrap(), "新规则");
        assert!(!s.target.join("stale.md").exists(), "整体替换，旧包里多出来的文件不留");
        assert!(s.target.join(".skills-manager.json").exists(), "顶层隐藏文件带过去");
        let state = load_state(&s.root);
        assert_eq!(state.version, "2.1.8");
        assert_eq!(state.tag, "skill-v2.1.8");
        assert_eq!(state.last_result, "updated");
        let leftovers: Vec<_> = std::fs::read_dir(s.home.join(".skills-manager")).unwrap().flatten()
            .map(|e| e.file_name().to_string_lossy().into_owned()).filter(|n| n.starts_with(".aicross-skill")).collect();
        assert!(leftovers.is_empty(), "临时目录都清掉：{leftovers:?}");
        assert!(std::fs::read_dir(s.root.join("skill-channel-tmp")).map(|d| d.count() == 0).unwrap_or(true));
        assert!(std::fs::read_to_string(s.root.join("skill-channel.log")).unwrap().contains("updated"));
    }

    #[test]
    fn task98_same_or_older_release_does_not_download() {
        let s = setup("current", Some("2.1.8"));
        let fetch = fake_with_package(&s.root.parent().unwrap().to_path_buf(), "2.1.8", "x", true);
        let outcome = check_and_update(&s.home, &s.root, true, &fetch);
        assert_eq!(outcome.result, "current");
        assert_eq!(*fetch.downloads.borrow(), 0);
        let older = fake_with_package(&s.root.parent().unwrap().to_path_buf(), "2.1.7", "x", true);
        assert_eq!(check_and_update(&s.home, &s.root, true, &older).result, "current");
        assert_eq!(*older.downloads.borrow(), 0);
        assert_eq!(std::fs::read_to_string(s.target.join("references/rules.md")).unwrap(), "旧规则");
    }

    #[test]
    fn task98_missing_central_repo_is_not_created() {
        let s = setup("missing", None);
        let fetch = fake_with_package(&s.root.parent().unwrap().to_path_buf(), "2.1.8", "x", true);
        let outcome = check_and_update(&s.home, &s.root, true, &fetch);
        assert_eq!(outcome.result, "skipped");
        assert!(outcome.message.contains("没有找到"));
        assert!(!s.home.join(".skills-manager").exists(), "不新建中央仓库");
        assert_eq!(*fetch.downloads.borrow(), 0);
        assert!(std::fs::read_to_string(s.root.join("skill-channel.log")).unwrap().contains("没有找到"));
    }

    #[test]
    fn task98_bad_digest_or_size_keeps_old_version() {
        let s = setup("digest", Some("2.1.7"));
        let mut fetch = fake_with_package(&s.root.parent().unwrap().to_path_buf(), "2.1.8", "新规则", true);
        let mut list: Value = serde_json::from_str(&fetch.releases).unwrap();
        list[0]["assets"][0]["digest"] = json!(format!("sha256:{}", "0".repeat(64)));
        fetch.releases = list.to_string();
        let outcome = check_and_update(&s.home, &s.root, true, &fetch);
        assert_eq!(outcome.result, "failed");
        assert!(outcome.message.contains("sha256"), "{}", outcome.message);
        assert_eq!(std::fs::read_to_string(s.target.join("references/rules.md")).unwrap(), "旧规则");

        list[0]["assets"][0]["digest"] = Value::Null;
        list[0]["assets"][0]["size"] = json!(3);
        fetch.releases = list.to_string();
        let outcome = check_and_update(&s.home, &s.root, true, &fetch);
        assert_eq!(outcome.result, "failed");
        assert!(outcome.message.contains("大小"), "{}", outcome.message);
        assert_eq!(load_state(&s.root).version, "");
    }

    #[test]
    fn task98_version_mismatch_inside_package_keeps_old_version() {
        let s = setup("mismatch", Some("2.1.7"));
        let dir = s.root.parent().unwrap().to_path_buf();
        let zip_path = dir.join("wrong.zip");
        package_zip(&zip_path, "2.1.6", "错版本");
        let url = "https://example.invalid/wrong.zip".to_string();
        let size = std::fs::metadata(&zip_path).unwrap().len();
        let fetch = FakeFetch {
            releases: json!([release("skill-v2.1.8", "ai-cross-skill-2.1.8.zip", &url, size, None)]).to_string(),
            files: vec![(url, zip_path)],
            downloads: RefCell::new(0),
        };
        let outcome = check_and_update(&s.home, &s.root, true, &fetch);
        assert_eq!(outcome.result, "failed");
        assert!(outcome.message.contains("不一致"), "{}", outcome.message);
        assert_eq!(std::fs::read_to_string(s.target.join("references/rules.md")).unwrap(), "旧规则");
    }

    #[test]
    fn task98_extract_rejects_escaping_and_foreign_entries() {
        let dir = temp("extract");
        let escaping = dir.join("escape.zip");
        make_zip(&escaping, &[("ai-cross/SKILL.md", "x"), ("../evil.txt", "x")]);
        let error = extract_package(&escaping, &dir.join("out1")).unwrap_err();
        assert!(error.contains("越界"), "{error}");
        assert!(!dir.join("evil.txt").exists());

        let foreign = dir.join("foreign.zip");
        make_zip(&foreign, &[("ai-cross/SKILL.md", "x"), ("other/readme.md", "x")]);
        assert!(extract_package(&foreign, &dir.join("out2")).unwrap_err().contains("不在"));

        let broken = dir.join("broken.zip");
        std::fs::write(&broken, b"not a zip").unwrap();
        assert!(extract_package(&broken, &dir.join("out3")).unwrap_err().contains("zip"));
    }

    #[test]
    fn task98_not_due_within_24_hours_unless_forced() {
        let s = setup("due", Some("2.1.8"));
        let fetch = fake_with_package(&s.root.parent().unwrap().to_path_buf(), "2.1.8", "x", true);
        assert_eq!(check_and_update(&s.home, &s.root, true, &fetch).result, "current");
        let skipped = check_and_update(&s.home, &s.root, false, &fetch);
        assert_eq!(skipped.result, "skipped");
        assert!(skipped.message.contains("24"));
        assert_eq!(check_and_update(&s.home, &s.root, true, &fetch).result, "current");

        let mut state = load_state(&s.root);
        state.last_check_at = (chrono::Local::now() - chrono::TimeDelta::hours(25)).to_rfc3339();
        save_state(&s.root, &state).unwrap();
        assert_eq!(check_and_update(&s.home, &s.root, false, &fetch).result, "current");
    }

    #[test]
    fn task98_unreadable_installed_version_falls_back_to_record() {
        let s = setup("record", Some("2.1.7"));
        std::fs::write(s.target.join("SKILL.md"), "no frontmatter").unwrap();
        save_state(&s.root, &ChannelState { version: "2.1.8".into(), ..Default::default() }).unwrap();
        let fetch = fake_with_package(&s.root.parent().unwrap().to_path_buf(), "2.1.8", "x", true);
        let outcome = check_and_update(&s.home, &s.root, true, &fetch);
        assert_eq!(outcome.result, "current", "{}", outcome.message);
        assert_eq!(*fetch.downloads.borrow(), 0);
    }

    #[cfg(unix)]
    #[test]
    fn task98_linked_target_replaces_real_directory_and_keeps_link() {
        let s = setup("link", None);
        let real = s.home.join("elsewhere").join("skills").join("ai-cross");
        write_skill(&real, "2.1.7", "旧规则");
        std::fs::create_dir_all(s.target.parent().unwrap()).unwrap();
        std::os::unix::fs::symlink(&real, &s.target).unwrap();
        let fetch = fake_with_package(&s.root.parent().unwrap().to_path_buf(), "2.1.8", "新规则", false);
        let outcome = check_and_update(&s.home, &s.root, true, &fetch);
        assert_eq!(outcome.result, "updated", "{}", outcome.message);
        assert!(std::fs::symlink_metadata(&s.target).unwrap().file_type().is_symlink(), "链接本身不动");
        assert_eq!(std::fs::read_to_string(real.join("references/rules.md")).unwrap(), "新规则");
    }

    #[test]
    fn task98_lock_held_elsewhere_skips() {
        let s = setup("lock", Some("2.1.7"));
        let _held = crate::file_lock::FileLock::try_acquire(&s.root.join("skill-channel.lock")).unwrap().unwrap();
        let fetch = fake_with_package(&s.root.parent().unwrap().to_path_buf(), "2.1.8", "x", true);
        assert_eq!(check_and_update(&s.home, &s.root, true, &fetch).result, "skipped");
        assert_eq!(*fetch.downloads.borrow(), 0);
    }
}
