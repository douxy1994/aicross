# REPORT-98 skill 更新通道

## 改了什么

- 新增 `src/skill_channel.rs`：
  - 列出 `https://api.github.com/repos/douxy1994/aicross/releases?per_page=100`，取 tag 前缀 `skill-v`、非草稿、非预发布、带 zip 附件、版本号最大的一个；附件优先 `ai-cross-skill-<版本>.zip`。
  - 本地版本取 `~/.skills-manager/skills/ai-cross/SKILL.md` 的 metadata.version，读不出时用上次记录；只升不降。
  - 中央仓库目录不存在：结果 skipped，记日志，不新建。
  - 下载到 `~/.aicross/skill-channel-tmp/<uuid>/`；核对大小与 GitHub 给出的 sha256 digest（有时）；解压时每项须在 `ai-cross/` 下，拒绝越界路径与链接，zip 库按 CRC 核对每项；包内 `SKILL.md` 版本须与 tag 一致。
  - 替换：新目录先复制到 `~/.skills-manager/.aicross-skill-new-<uuid>`（与中央仓库同盘、在 skills 目录之外），旧目录改名为 `.aicross-skill-old-<uuid>` 让位，新目录改名就位；第二步失败时改回旧目录。目标是链接时替换它指向的真实目录，链接不动。旧目录顶层的隐藏文件新包里没有的带过去。Windows 上改名遇到占用（错误 5/32）稍等重试。
  - 记录 `~/.aicross/skill-channel.json`（版本、tag、更新时间、上次检查时间与结果），日志 `~/.aicross/skill-channel.log`（超过 256 KiB 留后一半）。同一时间一个进程（文件锁 `skill-channel.lock`）。
  - 下载用系统 curl（`--proto =https`，Windows 加 CREATE_NO_WINDOW），代理跟随进程的代理变量。没有引入新的 crate：`zip`、`flate2`、`sha2` 原本就在依赖树里（tauri 插件带来），这次改为直接依赖。
- `src/server.rs`：窗口 `setup` 里起后台线程，启动时查一次，之后每小时看一眼，满 24 小时再查。
- `src/ui_rpc.rs`：`skill_channel_update {"force":bool}`、`skill_channel_state`。
- `macos/AICross/Services/AppStore.swift`：`bootstrapIfNeeded` 后启动后台任务，启动时 `force:true`，之后每小时 `force:false`。
- 规则：`skill_install.rs` 手动升级对 skills-manager 位置仍拒绝，提示改为「由 skills-manager 管理：aicross 每天从更新通道更新它中央仓库里的这份，这里不替换」；`docs/PRODUCT.md`、`docs/MANUAL.md`（新增「skill 更新通道」一节与术语）、`skill-view.ts` 注释同步。

## 怎么验证的

- `cargo test --no-default-features task98`：11 个新测试全过（挑版本、更新与记录、同版本或旧版本不下载、目录不存在不新建、sha256 与大小不符保留旧版本、包内版本不符保留旧版本、越界/外来/损坏 zip、24 小时节奏、版本读不出时用记录、链接目标、锁被占用）。
- `cargo test --no-fail-fast`（默认特性，Linux 装了 webkit2gtk 开发包）：870 passed, 1 failed, 10 ignored；`--no-default-features`：869 passed, 1 failed。失败的是 `dispatch::tests::reset_acp_fallback_builds_full_context_invocation_without_resume_flags`，报「未找到 kimi 可执行文件」，在未改动的 main 上同样失败，与本期无关。集成测试 `tests/native_run_controls.rs` 通过。
- `cargo check`（默认特性）通过。
- `src-ui`：`npm test` 27 个文件 310 个测试通过；`npm run build` 通过。
- `skills/ai-cross`：`python3 -m unittest discover -s tests` OK（skipped=1）。
- 实网冒烟（Linux，临时 HOME 与 AICROSS_HOME）：`aicross __ui skill_channel_update '{"force":true}'` 实际请求 GitHub，返回 `current：还没有 skill-v 开头的 Release`，记录与日志写入；删掉中央仓库后返回 skipped，没有新建目录。

## 没做的事

- 界面上不显示更新通道的状态，也没有按钮。
- 没有在 Windows、macOS 实机上跑过；Swift 改动没有编译（本环境是 Linux）。
- fork 还没有任何 `skill-v` Release，真实的下载、替换路径只有单元测试覆盖（用真 zip 与真目录）。

## 不确定处

- 两台机器上中央仓库是否就在 `~/.skills-manager/skills/ai-cross`：代码只在目录存在时写入，用户可看 `skill-channel.log` 或运行 `aicross __ui skill_channel_state`（返回 `targetExists`）确认。
- skills-manager 自己同步时会不会把这份改回去或标成已改动，未知。
- 替换时若有 agent 正打开中央仓库里的文件，Windows 上旧目录可能改不了名，这次更新失败、旧版本保留，下次再试。
