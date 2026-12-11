# TASK-98 skill 更新通道：客户端自动装 fork 发布的 skill

## 背景

fork 的 `sync-skill-bundle.yml` 每天把上游 skill 合进 main，测试通过后发 tag 前缀 `skill-v` 的 Release（不标 Latest），附 `ai-cross-skill-<版本>.zip`。客户端还不会去取这些 Release，skills-manager 中央仓库里的 ai-cross 不会自己更新。

## 用户定的事（2026-12-11）

- 更新写进 skills-manager 中央仓库：`~/.skills-manager/skills/ai-cross`（Windows 为 `%USERPROFILE%\.skills-manager\skills\ai-cross`），相应修改「不碰 skills-manager 管理的 skill」这条规则与 `docs/PRODUCT.md`。
- 两台机器上的路径尚未逐一确认：运行时先查目录是否存在，不存在就不写、记日志，不新建、不猜别的路径。

## 要做的事

1. 客户端启动时和每天一次，查 fork 的 Releases，按 tag 前缀 `skill-v` 找版本号最大的（不能用 latest 接口），比本地新就下载附带的 zip。
2. 解压到临时目录，校验完整后整体替换中央仓库里的 ai-cross，再记下版本号；失败保留旧版本，不留半截文件。
3. Windows（Tauri 窗口）与 macOS（SwiftUI 面板经 `aicross __ui`）都接上。
4. 跑现有测试并补这部分测试。

## 不做的事

- 不动 `skill-bundle/ai-cross`、`skills/ai-cross` 与同步工作流；`engine-path.txt` 等现有逻辑不变。
- 不做界面上的更新提示与按钮。
- 推 main 前先把改动摘要与测试结果交用户确认。
