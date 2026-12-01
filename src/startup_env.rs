//! 窗口启动前整理进程环境。
//!
//! 从开始菜单、Dock 或桌面图标启动时，进程拿到的 PATH 往往比终端里少，
//! npm、pnpm、scoop、Homebrew 等装的 agent CLI 会被探测成「未安装」。
//! 这里在启动时补齐一次，之后探测与派发拉起的子进程都继承它。

/// 在 main() 一开始、尚未起任何线程时调用。
pub(crate) fn prepare() {
    #[cfg(target_os = "windows")]
    {
        win::extend_path_from_registry();
        remove_transient(win::is_persistent);
    }

    #[cfg(not(target_os = "windows"))]
    unix::adopt_login_environment();

    // 个别 Linux 显卡驱动与合成器组合下 WebKitGTK 在 Wayland 上白屏，
    // 设 AICROSS_FORCE_X11=1 改走 X11。
    #[cfg(target_os = "linux")]
    if std::env::var_os("GDK_BACKEND").is_none() && std::env::var_os("AICROSS_FORCE_X11").is_some()
    {
        // 单线程阶段，没有并发读环境变量的线程。
        std::env::set_var("GDK_BACKEND", "x11");
    }
}

fn managed(key: &std::ffi::OsStr) -> bool {
    let key = key.to_string_lossy();
    #[cfg(windows)]
    let key = key.to_ascii_uppercase();
    key.starts_with("ANTHROPIC_")
        || matches!(
            &*key,
            "CLAUDE_CODE_USE_BEDROCK"
                | "CLAUDE_CODE_USE_VERTEX"
                | "CLAUDE_CODE_USE_FOUNDRY"
                | "CLAUDE_CODE_SUBAGENT_MODEL"
        )
}

fn remove_transient(mut persistent: impl FnMut(&std::ffi::OsStr) -> bool) {
    if std::env::var_os("AICROSS_TRUST_PROCESS_ANTHROPIC_ENV").as_deref() == Some("1".as_ref()) {
        return;
    }
    // Only names are used; never inspect, serialize or log credential values.
    for (key, _) in std::env::vars_os() {
        if managed(&key) && !persistent(&key) {
            std::env::remove_var(key);
        }
    }
}

/// 把 `extra` 里 `current` 还没有的目录按顺序追加到末尾。比较时忽略大小写
/// 和结尾的 `\`；已有的条目原样保留，不删除、不调整顺序。
#[cfg_attr(not(any(target_os = "windows", test)), allow(dead_code))]
fn append_missing(current: &str, extra: &[String]) -> String {
    let key = |entry: &str| entry.trim().trim_end_matches('\\').to_lowercase();
    let mut seen: std::collections::HashSet<String> = current
        .split(';')
        .map(key)
        .filter(|entry| !entry.is_empty())
        .collect();
    let mut result = current.to_string();
    for dir in extra {
        let dir_key = key(dir);
        if dir_key.is_empty() || !seen.insert(dir_key) {
            continue;
        }
        if !result.is_empty() {
            result.push(';');
        }
        result.push_str(dir);
    }
    result
}

#[cfg(target_os = "windows")]
mod win {
    use std::ffi::OsString;
    use std::os::windows::ffi::OsStringExt;
    use std::path::Path;

    use ::windows::core::{w, PCWSTR};
    use ::windows::Win32::System::Registry::{
        RegGetValueW, HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, RRF_RT_REG_EXPAND_SZ,
        RRF_RT_REG_SZ,
    };

    pub(super) fn is_persistent(name: &std::ffi::OsStr) -> bool {
        use ::windows::Win32::System::Registry::RRF_NOEXPAND;
        use std::os::windows::ffi::OsStrExt;
        let name: Vec<u16> = name.encode_wide().chain(Some(0)).collect();
        [
            (HKEY_CURRENT_USER, w!("Environment")),
            (
                HKEY_LOCAL_MACHINE,
                w!("SYSTEM\\CurrentControlSet\\Control\\Session Manager\\Environment"),
            ),
        ]
        .into_iter()
        .any(|(root, subkey)| unsafe {
            // Query metadata only, including unexpanded REG_EXPAND_SZ.
            let mut bytes = 0;
            RegGetValueW(
                root,
                subkey,
                PCWSTR(name.as_ptr()),
                RRF_RT_REG_SZ | RRF_RT_REG_EXPAND_SZ | RRF_NOEXPAND,
                None,
                None,
                Some(&mut bytes),
            )
            .is_ok()
        })
    }

    /// 注册表里系统与用户两级 Path 是新开命令行看到的 PATH。把其中存在、
    /// 而当前进程 PATH 缺的目录追加进来。
    pub(super) fn extend_path_from_registry() {
        let system = read_string(
            HKEY_LOCAL_MACHINE,
            w!("SYSTEM\\CurrentControlSet\\Control\\Session Manager\\Environment"),
        );
        let user = read_string(HKEY_CURRENT_USER, w!("Environment"));
        let dirs: Vec<String> = [system, user]
            .into_iter()
            .flatten()
            .flat_map(|value| {
                value
                    .split(';')
                    .map(str::trim)
                    .map(str::to_string)
                    .collect::<Vec<_>>()
            })
            .filter(|dir| !dir.is_empty() && Path::new(dir).is_dir())
            .collect();
        if dirs.is_empty() {
            return;
        }
        let current = std::env::var("PATH").unwrap_or_default();
        let merged = super::append_missing(&current, &dirs);
        if merged != current {
            // 单线程阶段，没有并发读环境变量的线程。
            std::env::set_var("PATH", merged);
        }
    }

    /// 读 `subkey` 下的 `Path` 值；REG_EXPAND_SZ 里的 %VAR% 由系统展开。
    fn read_string(root: HKEY, subkey: PCWSTR) -> Option<String> {
        let flags = RRF_RT_REG_SZ | RRF_RT_REG_EXPAND_SZ;
        let mut buffer = vec![0u16; 4096];
        // 缓冲不够时系统回填所需字节数，按它扩一次再读；两次都失败就放弃。
        for _ in 0..2 {
            let mut bytes = (buffer.len() * 2) as u32;
            let status = unsafe {
                RegGetValueW(
                    root,
                    subkey,
                    w!("Path"),
                    flags,
                    None,
                    Some(buffer.as_mut_ptr().cast()),
                    Some(&mut bytes),
                )
            };
            let units = bytes as usize / 2;
            if status.is_ok() {
                let text = &buffer[..units.min(buffer.len())];
                let end = text
                    .iter()
                    .position(|&unit| unit == 0)
                    .unwrap_or(text.len());
                return Some(
                    OsString::from_wide(&text[..end])
                        .to_string_lossy()
                        .into_owned(),
                );
            }
            if units <= buffer.len() {
                return None;
            }
            buffer = vec![0u16; units];
        }
        None
    }
}

#[cfg(not(target_os = "windows"))]
mod unix {
    use std::collections::HashSet;
    use std::ffi::{OsStr, OsString};
    use std::io::{ErrorKind, Read};
    use std::os::fd::AsRawFd;
    use std::os::unix::{ffi::OsStrExt, process::CommandExt};
    use std::process::{Command, Stdio};
    use std::time::{Duration, Instant};

    // Used verbatim by EngineClient too. Emit only PATH and exported names, not env(1).
    const PROBE: &str = include_str!("../macos/AICross/Resources/login-environment.txt");

    pub(super) fn probe(shell: &OsStr, timeout: Duration) -> Option<(OsString, HashSet<OsString>)> {
        let mut cmd = Command::new(shell);
        cmd.env_clear()
            .env("PATH", "/usr/bin:/bin:/usr/sbin:/sbin")
            .env("TERM", "dumb");
        for k in ["HOME", "USER", "LOGNAME", "SHELL"] {
            if let Some(v) = std::env::var_os(k) {
                cmd.env(k, v);
            }
        }
        let mut child = cmd
            .args(["-l", "-c", PROBE])
            .process_group(0)
            .stdin(Stdio::null())
            .stderr(Stdio::null())
            .stdout(Stdio::piped())
            .spawn()
            .ok()?;
        let mut pipe = child.stdout.take().unwrap();
        // No worker threads: prepare() still needs to mutate the process environment.
        // Nonblocking even when a profile forks a process that keeps stdout open.
        let fd = pipe.as_raw_fd();
        let result = (|| {
            if unsafe { libc::fcntl(fd, libc::F_SETFL, libc::O_NONBLOCK) } == -1 {
                return None;
            }
            let start = Instant::now();
            let mut bytes = Vec::new();
            let mut chunk = [0; 8192];
            while start.elapsed() < timeout && bytes.len() <= 128 * 1024 {
                match pipe.read(&mut chunk) {
                    Ok(0) => {
                        if let Some(status) = child.try_wait().ok()? {
                            return status.success().then(|| parse(&bytes)).flatten();
                        }
                    }
                    Ok(n) => {
                        bytes.extend_from_slice(&chunk[..n]);
                        continue;
                    }
                    Err(e) if e.kind() == ErrorKind::WouldBlock => (),
                    Err(e) if e.kind() == ErrorKind::Interrupted => continue,
                    Err(_) => return None,
                }
                std::thread::sleep(Duration::from_millis(10));
            }
            None
        })();
        if result.is_none() && !matches!(child.try_wait(), Ok(Some(_))) {
            unsafe {
                libc::kill(-(child.id() as i32), libc::SIGKILL);
            }
            let _ = child.wait();
        }
        result
    }

    fn parse(bytes: &[u8]) -> Option<(OsString, HashSet<OsString>)> {
        let fields: Vec<_> = bytes.strip_suffix(b"\0END\0")?.split(|&b| b == 0).collect();
        let i = fields
            .iter()
            .rposition(|&field| field == b"AICROSS_LOGIN_V1")?;
        let path = OsStr::from_bytes(fields.get(i + 1)?);
        if path.is_empty() {
            return None;
        }
        let names = fields[i + 2..]
            .iter()
            .map(|name| OsStr::from_bytes(name).to_owned())
            .collect();
        Some((path.to_owned(), names))
    }

    pub(super) fn adopt_login_environment() {
        let shell = std::env::var_os("SHELL").unwrap_or_else(|| "/bin/sh".into());
        let (path, names) = probe(&shell, Duration::from_secs(4)).unwrap_or_default();
        super::remove_transient(|key| names.contains(key));
        if !path.is_empty() {
            // Login directories win. Keep CLI locations added by the GUI or by a
            // version manager (.zshrc is intentionally not sourced).
            let old = std::env::var_os("PATH").unwrap_or_default();
            let mut seen = HashSet::new();
            let paths = std::env::split_paths(&path)
                .chain(std::env::split_paths(&old))
                .filter(|p| !p.as_os_str().is_empty() && seen.insert(p.clone()));
            if let Ok(merged) = std::env::join_paths(paths) {
                std::env::set_var("PATH", merged);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::append_missing;

    #[test]
    fn managed_namespace_is_narrow_and_future_proof() {
        for k in [
            "ANTHROPIC_BASE_URL",
            "ANTHROPIC_AUTH_TOKEN",
            "ANTHROPIC_DEFAULT_FABLE_MODEL",
            "ANTHROPIC_FUTURE",
            "CLAUDE_CODE_USE_BEDROCK",
            "CLAUDE_CODE_USE_VERTEX",
            "CLAUDE_CODE_USE_FOUNDRY",
            "CLAUDE_CODE_SUBAGENT_MODEL",
        ] {
            assert!(super::managed(k.as_ref()));
        }
        for k in [
            "OTHER_ANTHROPIC_MODEL",
            "ANTHROPIC",
            "CLAUDE_CODE_OTHER",
            "PATH",
        ] {
            assert!(!super::managed(k.as_ref()));
        }
        assert_eq!(super::managed("anthropic_model".as_ref()), cfg!(windows));
    }

    #[cfg(windows)]
    #[test]
    fn windows_registry_presence_and_inherited_only_cleanup() {
        use std::{env, process::Command};
        const TRANSIENT: &str = "Anthropic_AiCross_Test_937D4198";
        if env::var_os("AICROSS_TEST_REGISTRY_CHILD").is_some() {
            assert!(super::win::is_persistent("pAtH".as_ref()));
            assert!(!super::win::is_persistent(TRANSIENT.as_ref()));
            super::prepare();
            let trusted = env::var("AICROSS_TRUST_PROCESS_ANTHROPIC_ENV").as_deref() == Ok("1");
            assert_eq!(env::var_os(TRANSIENT).is_some(), trusted);
            assert!(env::var_os("CLAUDE_CODE_TEST_UNRELATED").is_some());
            return;
        }
        for trust in ["0", "1"] {
            let status = Command::new(env::current_exe().unwrap())
                .args([
                    "--exact",
                    "startup_env::tests::windows_registry_presence_and_inherited_only_cleanup",
                ])
                .env("AICROSS_TEST_REGISTRY_CHILD", "1")
                .env(TRANSIENT, "fixture")
                .env("AICROSS_TRUST_PROCESS_ANTHROPIC_ENV", trust)
                .env("CLAUDE_CODE_TEST_UNRELATED", "keep")
                .status()
                .unwrap();
            assert!(status.success());
        }
    }

    // Run prepare and a real descendant in a fresh test process, never mutate the test runner's env.
    #[cfg(unix)]
    #[test]
    fn unix_startup_isolates_dispatch_environment() {
        use std::{env, fs, os::unix::fs::PermissionsExt, process::Command};
        if env::var_os("AICROSS_TEST_LOGIN_CHILD").is_some() {
            super::prepare();
            let success = Command::new("/bin/sh")
                .args([
                    "-c",
                    r#"
                test "$CLAUDE_CODE_OTHER" = keep || exit 1
                if [ "$AICROSS_TRUST_PROCESS_ANTHROPIC_ENV" = 1 ]; then
                    test "$ANTHROPIC_DEFAULT_OPUS_MODEL" = transient
                elif [ "$AICROSS_TEST_LOGIN_CHILD" = failure ]; then
                    test -z "${ANTHROPIC_FUTURE+x}${ANTHROPIC_DEFAULT_OPUS_MODEL+x}"
                else
                    test -z "${ANTHROPIC_DEFAULT_OPUS_MODEL+x}${CLAUDE_CODE_USE_VERTEX+x}" &&
                    test "$ANTHROPIC_FUTURE" = declared &&
                    case "$PATH" in /fixture/bin:*) true;; *) false;; esac
                fi
            "#,
                ])
                .status()
                .unwrap()
                .success();
            assert!(success);
            return;
        }
        let dir = env::temp_dir().join(format!("aicross-login-{}", uuid::Uuid::new_v4()));
        fs::create_dir(&dir).unwrap();
        let shell = dir.join("fixture shell");
        fs::write(&shell, r#"#!/bin/sh
test "$#" = 3 && test "$1" = -l && test "$2" = -c || exit 11
test -z "${ANTHROPIC_FUTURE+x}${ANTHROPIC_DEFAULT_OPUS_MODEL+x}${CLAUDE_CODE_USE_VERTEX+x}${AICROSS_TEST_LOGIN_CHILD+x}" || exit 12
test "$TERM" = dumb && test "$PATH" = /usr/bin:/bin:/usr/sbin:/sbin || exit 13
printf 'login banner\n'
export PATH="/fixture/bin:$PATH" ANTHROPIC_FUTURE=declared
exec /bin/sh -c "$3"
"#).unwrap();
        fs::set_permissions(&shell, fs::Permissions::from_mode(0o700)).unwrap();
        for (case, trust) in [
            ("clean", ""),
            ("clean", "0"),
            ("trust", "1"),
            ("failure", ""),
        ] {
            let status = Command::new(env::current_exe().unwrap())
                .args([
                    "--exact",
                    "startup_env::tests::unix_startup_isolates_dispatch_environment",
                ])
                .env_clear()
                .env("HOME", &dir)
                .env(
                    "SHELL",
                    if case == "failure" {
                        std::path::Path::new("/bin/false")
                    } else {
                        &shell
                    },
                )
                .env("PATH", "/bin")
                .env("AICROSS_TEST_LOGIN_CHILD", case)
                .env("AICROSS_TRUST_PROCESS_ANTHROPIC_ENV", trust)
                .env("CLAUDE_CODE_OTHER", "keep")
                .env("ANTHROPIC_DEFAULT_OPUS_MODEL", "transient")
                .env("CLAUDE_CODE_USE_VERTEX", "1")
                .env("ANTHROPIC_FUTURE", "declared")
                .status()
                .unwrap();
            assert!(status.success(), "{case}");
        }
        fs::write(&shell, "#!/bin/sh\nexec /bin/sleep 30\n").unwrap();
        let start = std::time::Instant::now();
        assert!(
            super::unix::probe(shell.as_os_str(), std::time::Duration::from_millis(100)).is_none()
        );
        assert!(start.elapsed().as_secs() < 5);
        fs::remove_dir_all(dir).unwrap();
    }

    fn dirs(items: &[&str]) -> Vec<String> {
        items.iter().map(|item| item.to_string()).collect()
    }

    #[test]
    fn appends_only_missing_dirs_in_order() {
        assert_eq!(
            append_missing(
                r"C:\Windows;C:\Tools\",
                &dirs(&[r"c:\tools", r"D:\npm", r"D:\npm\", r"E:\bin"])
            ),
            r"C:\Windows;C:\Tools\;D:\npm;E:\bin"
        );
    }

    #[test]
    fn empty_inputs() {
        assert_eq!(append_missing("", &dirs(&[r"D:\npm"])), r"D:\npm");
        assert_eq!(append_missing(r"C:\Windows", &[]), r"C:\Windows");
        assert_eq!(
            append_missing(r"C:\Windows;", &dirs(&["", "  "])),
            r"C:\Windows;"
        );
    }
}
