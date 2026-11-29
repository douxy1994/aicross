//! Transaction boundary between independent Git worktrees and the user's checkout.
//! Publish a complete undo journal before the first write. Never reset the index,
//! clean the checkout, or remove a worker's worktree.
use crate::{dispatch, file_lock::FileLock, project_dir};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeSet, HashSet},
    fs, io,
    path::{Component, Path, PathBuf},
    process::{Command, Output, Stdio},
    time::Duration,
};

type R<T> = Result<T, String>;
fn msg(e: impl std::fmt::Display) -> String {
    e.to_string()
}

fn git(cwd: &Path, args: &[&str]) -> R<Vec<u8>> {
    checked(
        Command::new("git")
            .args(args)
            .current_dir(cwd)
            .output()
            .map_err(msg)?,
    )
}
fn checked(out: Output) -> R<Vec<u8>> {
    if out.status.success() {
        Ok(out.stdout)
    } else {
        Err(format!(
            "git {}：{}",
            out.status,
            String::from_utf8_lossy(&out.stderr).trim()
        ))
    }
}

#[derive(Serialize, Deserialize)]
struct Journal {
    run: String,
    files: Vec<Entry>,
    new_dirs: Vec<String>,
}
#[derive(Serialize, Deserialize)]
struct Entry {
    path: String,
    existed: bool,
}

/// Reject links (including Windows reparse points) throughout both source and
/// destination paths. Only regular files and directories have rollback semantics.
fn linked(meta: &fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        if meta.file_attributes() & 0x400 != 0 {
            return true;
        }
    }
    meta.file_type().is_symlink()
}
fn safe_path(root: &Path, relative: &str, internal: bool) -> R<PathBuf> {
    if relative.is_empty()
        || relative.contains(['\\', ':', '\0', '\n', '\r'])
        || relative.split('/').any(|p| {
            p.is_empty()
                || p == "."
                || p == ".."
                || p.eq_ignore_ascii_case(".git")
                || (!internal && p.eq_ignore_ascii_case(".aicross"))
        })
    {
        return Err(format!("不安全的相对路径：{relative}"));
    }
    let mut dest = root.to_path_buf();
    for part in Path::new(relative).components() {
        let Component::Normal(name) = part else {
            return Err(format!("路径无效：{relative}"));
        };
        dest.push(name);
        match fs::symlink_metadata(&dest) {
            Ok(meta) if linked(&meta) || !(meta.is_dir() || meta.is_file()) => {
                return Err(format!("路径含链接或特殊文件：{relative}"))
            }
            Ok(_) => {}
            Err(e) if e.kind() == io::ErrorKind::NotFound => {}
            Err(e) => return Err(msg(e)),
        }
    }
    Ok(dest)
}

fn paths(data: Vec<u8>) -> R<Vec<String>> {
    data.split(|b| *b == 0)
        .filter(|s| !s.is_empty())
        .map(|s| std::str::from_utf8(s).map(str::to_owned).map_err(msg))
        .collect()
}
const EXCLUDE: &str = ":(exclude,top).aicross";
struct Changes {
    title: String,
    tree: PathBuf,
    patch: Vec<u8>,
    tracked: Vec<String>,
    added: Vec<String>,
}
fn collect(title: &str, tree: &Path, declared: &[String]) -> R<Changes> {
    let diffopts = [
        "diff",
        "--no-ext-diff",
        "--no-textconv",
        "--no-renames",
        "--ignore-submodules=none",
    ];
    let list = |filters: &[&str]| -> R<(Vec<String>, Vec<String>)> {
        let mut tracked = diffopts.to_vec();
        tracked.extend(["--name-only", "-z", "HEAD", "--"]);
        tracked.extend(filters);
        let mut added = vec!["ls-files", "--others", "--exclude-standard", "-z", "--"];
        added.extend(filters);
        Ok((paths(git(tree, &tracked)?)?, paths(git(tree, &added)?)?))
    };
    let (tracked, added) = list(&[".", EXCLUDE])?;
    if !declared.is_empty() {
        let specs: Vec<_> = declared
            .iter()
            .map(|p| format!(":(top,glob){}", p.trim_start_matches("./")))
            .collect();
        let mut filters: Vec<_> = specs.iter().map(String::as_str).collect();
        filters.push(EXCLUDE);
        let allowed = list(&filters)?;
        if (tracked.as_slice(), added.as_slice()) != (allowed.0.as_slice(), allowed.1.as_slice()) {
            return Err("实际改动超出了拆分清单声明的文件范围".into());
        }
    }
    let mut args = diffopts.to_vec();
    args.extend([
        "--binary",
        "--full-index",
        "--src-prefix=a/",
        "--dst-prefix=b/",
        "HEAD",
        "--",
        ".",
        EXCLUDE,
    ]);
    Ok(Changes {
        title: title.into(),
        tree: tree.into(),
        patch: git(tree, &args)?,
        tracked,
        added,
    })
}

fn apply(project: &Path, patch: &Path, check: bool) -> R<()> {
    let mut cmd = Command::new("git");
    cmd.current_dir(project)
        .args(["apply", "--binary", "--whitespace=nowarn"]);
    if check {
        cmd.arg("--check");
    }
    checked(
        cmd.arg("--")
            .arg(patch)
            .stdin(Stdio::null())
            .output()
            .map_err(msg)?,
    )
    .map(drop)
}

fn journal_path(project: &Path, run_dir: &Path) -> R<PathBuf> {
    let snap = project_dir::snapshot_dir(run_dir, "swarm-merge", "before");
    let relative = snap
        .strip_prefix(project)
        .map_err(msg)?
        .to_str()
        .ok_or("快照路径编码无效")?
        .replace('\\', "/");
    safe_path(project, &relative, true)
}
fn lock(project: &Path) -> R<FileLock> {
    let file = safe_path(project, ".aicross/runs/.swarm-merge.lock", true)?;
    FileLock::acquire(&file, Duration::from_secs(30))
}

fn restore(project: &Path, saved: &Path, journal: &Journal) -> R<()> {
    // Check every path and backup before changing one file, including on recovery.
    for (i, entry) in journal.files.iter().enumerate() {
        let dest = safe_path(project, &entry.path, false)?;
        if dest.is_dir() {
            return Err(format!("文件已变成目录：{}", entry.path));
        }
        if entry.existed && !safe_path(saved, &format!("original/{i}"), true)?.is_file() {
            return Err(format!("缺少原文件快照：{}", entry.path));
        }
    }
    for dir in &journal.new_dirs {
        safe_path(project, dir, false)?;
    }
    for (i, entry) in journal.files.iter().enumerate().rev() {
        let dest = project.join(&entry.path);
        if entry.existed {
            fs::create_dir_all(dest.parent().unwrap()).map_err(msg)?;
            // Replacing instead of truncating also preserves unrelated hard links.
            let tmp = dest.with_file_name(format!(".restore-{}", uuid::Uuid::new_v4()));
            let result = fs::copy(saved.join("original").join(i.to_string()), &tmp)
                .and_then(|_| crate::paths::replace_file_with_retry(&tmp, &dest));
            if result.is_err() {
                let _ = fs::remove_file(tmp);
            }
            result.map_err(msg)?;
        } else if dest.exists() {
            fs::remove_file(dest).map_err(msg)?;
        }
    }
    for dir in journal.new_dirs.iter().rev() {
        match fs::remove_dir(project.join(dir)) {
            Err(e)
                if !matches!(
                    e.kind(),
                    io::ErrorKind::NotFound | io::ErrorKind::DirectoryNotEmpty
                ) =>
            {
                return Err(msg(e))
            }
            _ => {}
        }
    }
    fs::write(saved.join("rolled-back"), b"").map_err(msg)
}

pub(crate) fn rollback(project: &Path, run_id: &str) -> R<Option<String>> {
    let Some(dir) = project_dir::find_run_dir(project, run_id) else {
        return Ok(None);
    };
    let saved = journal_path(project, &dir)?;
    if !saved.exists() {
        return Ok(None);
    }
    let _guard = lock(project)?;
    if saved.join("rolled-back").is_file() {
        return Ok(Some("蜂群合并已回滚".into()));
    }
    let journal: Journal =
        serde_json::from_slice(&fs::read(safe_path(&saved, "journal.json", true)?).map_err(msg)?)
            .map_err(msg)?;
    if journal.run != run_id {
        return Err("快照与派发 ID 不一致".into());
    }
    restore(project, &saved, &journal)?;
    Ok(Some(format!(
        "已回滚蜂群合并的 {} 个文件",
        journal.files.len()
    )))
}

fn conflict(title: &str, why: &str) -> String {
    format!("蜂群合并冲突（子任务「{title}」与前序改动重叠），项目目录已保持原状，各独立工作区已保留供人工核对：{why}")
}

#[cfg(test)]
std::thread_local! {static FAIL_WORKER: std::cell::Cell<Option<usize>> = const {std::cell::Cell::new(None)};}

pub(crate) fn merge_workers(
    project: &Path,
    run_id: &str,
    workers: &[(String, PathBuf, Vec<String>)],
    verify_command: &str,
) -> R<String> {
    let project = project.canonicalize().map_err(msg)?;
    let project = project.as_path();
    if workers.is_empty() {
        return Err("没有可合并的子任务".into());
    }
    let _guard = lock(project)?;
    let head = git(project, &["rev-parse", "HEAD"])?;
    if !git(project, &["rev-parse", "--show-prefix"])?
        .trim_ascii()
        .is_empty()
    {
        return Err("蜂群合并需要以 Git 仓库根目录作为项目目录".into());
    }
    let common = |p: &Path| -> R<PathBuf> {
        let out = String::from_utf8(git(p, &["rev-parse", "--git-common-dir"])?).map_err(msg)?;
        p.join(out.trim_end_matches(['\r', '\n']))
            .canonicalize()
            .map_err(msg)
    };
    let repo = common(project)?;
    let (dir, _) = project_dir::run_dir(project, run_id)?;
    let saved = journal_path(project, &dir)?;
    if saved.exists() {
        return Err("本次派发已有合并快照，请先核对派发记录".into());
    }
    fs::create_dir_all(saved.parent().unwrap()).map_err(msg)?;
    let stage = saved.with_file_name(format!(".prepare-{}", uuid::Uuid::new_v4()));
    fs::create_dir(&stage).map_err(msg)?;
    // Until the atomic rename, any error leaves only disposable preparation files.
    struct Cleanup(PathBuf);
    impl Drop for Cleanup {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }
    let _cleanup = Cleanup(stage.clone());
    fs::create_dir(stage.join("original")).map_err(msg)?;
    let mut changes = Vec::new();
    let mut seen = HashSet::new();
    let mut ancestors = HashSet::new();
    let mut dirs = BTreeSet::new();
    let mut entries = Vec::new();
    for (i, (title, tree, declared)) in workers.iter().enumerate() {
        let result = (|| -> R<Changes> {
            if tree.canonicalize().map_err(msg)? == project
                || common(tree)? != repo
                || git(tree, &["rev-parse", "HEAD"])? != head
                || !git(tree, &["rev-parse", "--show-prefix"])?
                    .trim_ascii()
                    .is_empty()
            {
                return Err("工作区与项目不共享同一基线".into());
            }
            let c = collect(title, tree, declared)?;
            if c.tracked.is_empty() && c.added.is_empty() {
                return Err("工作区没有可合并的文件".into());
            }
            for path in c.tracked.iter().chain(&c.added) {
                let from = safe_path(tree, path, false)?;
                let to = safe_path(project, path, false)?;
                if from.is_dir() || to.is_dir() {
                    return Err(format!("目录或子模块不支持自动合并：{path}"));
                }
                let key = if cfg!(any(windows, target_os = "macos")) {
                    path.to_lowercase()
                } else {
                    path.clone()
                };
                if !seen.insert(key.clone()) || ancestors.contains(&key) {
                    return Err(path.clone());
                }
                for a in Path::new(&key)
                    .ancestors()
                    .skip(1)
                    .filter(|a| !a.as_os_str().is_empty())
                {
                    let k = a.to_string_lossy().replace('\\', "/");
                    if seen.contains(&k) {
                        return Err(path.clone());
                    }
                    ancestors.insert(k);
                }
                // Reject staged, unstaged and untracked edits (including ignored
                // pre-existing files that an untracked/staged addition would replace).
                let dirty = git(
                    project,
                    &[
                        "--literal-pathspecs",
                        "status",
                        "--porcelain",
                        "--ignored",
                        "--",
                        path,
                    ],
                )?;
                if !dirty.is_empty() {
                    return Err(format!("项目有本地改动：{path}"));
                }
                if c.added.contains(path) && (to.exists() || !from.is_file()) {
                    return Err(path.clone());
                }
                if to.is_file() {
                    fs::copy(&to, stage.join("original").join(entries.len().to_string()))
                        .map_err(msg)?;
                }
                for a in Path::new(path)
                    .ancestors()
                    .skip(1)
                    .filter(|a| !a.as_os_str().is_empty())
                {
                    if !project.join(a).exists() {
                        dirs.insert(a.to_string_lossy().replace('\\', "/"));
                    }
                }
                entries.push(Entry {
                    path: path.clone(),
                    existed: to.is_file(),
                });
            }
            if !c.patch.is_empty() {
                let patch = stage.join(format!("{i}.patch"));
                fs::write(&patch, &c.patch).map_err(msg)?;
                apply(project, &patch, true)?;
            }
            Ok(c)
        })();
        changes.push(result.map_err(|why| conflict(title, &why))?);
    }
    let journal = Journal {
        run: run_id.into(),
        files: entries,
        new_dirs: dirs.into_iter().collect(),
    };
    fs::write(
        stage.join("journal.json"),
        serde_json::to_vec(&journal).map_err(msg)?,
    )
    .map_err(msg)?;
    fs::rename(&stage, &saved).map_err(msg)?;
    for (i, c) in changes.iter().enumerate() {
        let written = (|| -> R<()> {
            #[cfg(test)]
            if FAIL_WORKER.with(|f| {
                if f.get() == Some(i) {
                    f.set(None);
                    true
                } else {
                    false
                }
            }) {
                return Err("模拟合并中断".into());
            }
            if !c.patch.is_empty() {
                apply(project, &saved.join(format!("{i}.patch")), false)?;
            }
            for path in &c.added {
                let dest = safe_path(project, path, false)?;
                let source = safe_path(&c.tree, path, false)?;
                fs::create_dir_all(dest.parent().unwrap()).map_err(msg)?;
                let mut out = fs::File::create_new(&dest).map_err(msg)?;
                let mut input = fs::File::open(&source).map_err(msg)?;
                io::copy(&mut input, &mut out).map_err(msg)?;
                fs::set_permissions(&dest, input.metadata().map_err(msg)?.permissions())
                    .map_err(msg)?;
            }
            Ok(())
        })();
        if let Err(why) = written {
            restore(project, &saved, &journal)
                .map_err(|e| format!("蜂群合并失败：{why}；回滚失败：{e}。已保留快照和各工作区"))?;
            return Err(conflict(&c.title, &why));
        }
    }
    let mut note = format!(
        "蜂群已合并 {} 件子任务改动（{} 个文件）",
        changes.len(),
        journal.files.len()
    );
    if !verify_command.trim().is_empty() {
        note.push('\n');
        note.push_str(&dispatch::swarm_validation(verify_command, project));
    }
    Ok(note)
}

#[cfg(test)]
mod tests {
    use super::*;
    struct Repo {
        root: PathBuf,
        p: PathBuf,
        a: PathBuf,
        b: PathBuf,
    }
    impl Drop for Repo {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.root);
        }
    }
    impl Repo {
        fn new() -> Self {
            let root = crate::paths::test_temp_dir().join(uuid::Uuid::new_v4().to_string());
            let p = root.join("main");
            fs::create_dir_all(&p).unwrap();
            git(&p, &["init", "-q"]).unwrap();
            fs::write(p.join("a.bin"), [0, 1, 2, 3]).unwrap();
            fs::write(p.join("b.txt"), "old").unwrap();
            git(&p, &["add", "."]).unwrap();
            git(
                &p,
                &[
                    "-c",
                    "user.name=test",
                    "-c",
                    "user.email=test@localhost",
                    "-c",
                    "commit.gpgsign=false",
                    "commit",
                    "-qm",
                    "base",
                ],
            )
            .unwrap();
            let a = root.join("work a");
            let b = root.join("work b");
            for wt in [&a, &b] {
                git(
                    &p,
                    &["worktree", "add", "--detach", wt.to_str().unwrap(), "HEAD"],
                )
                .unwrap();
            }
            Self { root, p, a, b }
        }
        fn tasks(&self) -> Vec<(String, PathBuf, Vec<String>)> {
            vec![
                ("图像".into(), self.a.clone(), vec!["a.bin".into()]),
                (
                    "说明".into(),
                    self.b.clone(),
                    vec!["b.txt".into(), "docs/**".into()],
                ),
            ]
        }
        fn edit(&self) {
            fs::write(self.a.join("a.bin"), [0, 42, 255]).unwrap();
            fs::remove_file(self.b.join("b.txt")).unwrap();
            fs::create_dir_all(self.b.join("docs/sub")).unwrap();
            fs::write(self.b.join("docs/sub/new"), "new").unwrap();
            fs::create_dir_all(self.b.join(".aicross")).unwrap();
            fs::write(self.b.join(".aicross/internal"), "not merged").unwrap();
        }
        fn original(&self) {
            assert_eq!(fs::read(self.p.join("a.bin")).unwrap(), [0, 1, 2, 3]);
            assert_eq!(fs::read(self.p.join("b.txt")).unwrap(), b"old");
            assert!(!self.p.join("docs").exists());
        }
    }

    #[test]
    fn binary_delete_add_verify_once_and_recover() {
        let r = Repo::new();
        r.edit();
        fs::write(r.p.join("my unsaved notes"), "untouched").unwrap();
        let validate = if cfg!(windows) {
            "if (!(Test-Path docs/sub/new)) {exit 1}; echo passed >> count; echo verified"
        } else {
            "test -f docs/sub/new && echo passed >> count && echo verified"
        };
        let note = merge_workers(&r.p, "wave-test", &r.tasks(), validate).unwrap();
        assert!(
            note.contains("蜂群已合并 2 件")
                && note.contains("exit 0")
                && note.contains("verified"),
            "{note}"
        );
        assert!(!r.p.join("b.txt").exists());
        assert!(!r.p.join(".aicross/internal").exists());
        assert_eq!(fs::read(r.p.join("a.bin")).unwrap(), [0, 42, 255]);
        assert_eq!(fs::read(r.p.join("docs/sub/new")).unwrap(), b"new");
        assert!(git(&r.p, &["diff", "--cached", "--name-only"])
            .unwrap()
            .is_empty());
        assert!(rollback(&r.p, "wave-test")
            .unwrap()
            .unwrap()
            .contains("3 个文件"));
        assert!(rollback(&r.p, "wave-test").unwrap().is_some());
        r.original();
        assert!(r.p.join("count").exists());
        assert_eq!(
            fs::read(r.p.join("my unsaved notes")).unwrap(),
            b"untouched"
        );
        assert!(r.b.join("docs/sub/new").is_file());
    }
    #[test]
    fn overlap_dirty_project_and_out_of_scope_are_rejected_before_write() {
        let r = Repo::new();
        r.edit();
        let mut tasks = r.tasks();
        fs::write(r.b.join("a.bin"), [0, 5]).unwrap();
        let err = merge_workers(&r.p, "scope", &tasks, "").unwrap_err();
        assert!(err.contains("范围") && err.contains("说明"), "{err}");
        r.original();
        tasks[1].2.push("a.bin".into());
        let err = merge_workers(&r.p, "overlap", &tasks, "").unwrap_err();
        assert!(
            err.contains("蜂群合并冲突") && err.contains("a.bin"),
            "{err}"
        );
        r.original();
        git(&r.b, &["restore", "a.bin"]).unwrap();
        fs::write(r.p.join("b.txt"), "user edit").unwrap();
        assert!(merge_workers(&r.p, "dirty", &tasks, "")
            .unwrap_err()
            .contains("本地改动"));
        assert_eq!(fs::read(r.p.join("b.txt")).unwrap(), b"user edit");
        assert_eq!(fs::read(r.p.join("a.bin")).unwrap(), [0, 1, 2, 3]);
    }
    #[test]
    fn apply_failure_after_first_patch_restores_project_and_keeps_workers() {
        let r = Repo::new();
        r.edit();
        FAIL_WORKER.with(|f| f.set(Some(1)));
        assert!(merge_workers(&r.p, "apply-failure", &r.tasks(), "")
            .unwrap_err()
            .contains("项目目录已保持原状"));
        r.original();
        assert!(r.b.join("docs/sub/new").is_file());
    }
    #[cfg(unix)]
    #[test]
    fn untracked_symlink_to_external_file_is_not_copied() {
        let r = Repo::new();
        r.edit();
        let outside = r.root.join("outside");
        fs::write(&outside, b"untouched").unwrap();
        std::os::unix::fs::symlink(&outside, r.b.join("docs/link")).unwrap();
        assert!(merge_workers(&r.p, "linked", &r.tasks(), "")
            .unwrap_err()
            .contains("链接"));
        r.original();
        assert_eq!(fs::read(outside).unwrap(), b"untouched");
    }
}
