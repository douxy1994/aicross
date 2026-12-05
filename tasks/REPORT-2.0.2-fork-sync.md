# 个人 fork 同步上游 v2.0.2

基线：个人 fork `e25a547`，上游 `91e09f8`。上游 TASK-92 的报告保留原名，fork 原同名的 Claude 隔离报告逐字保存在 `REPORT-claude-env-isolation.md`。

- 恢复 Python 的 agy runner、Rust 无头与原生 ACP。移除旧的 agy 退役清理，防止一键配置或跨宿主同步时删除手选的主、备模型；替换席位时沿用引擎的角色、版本与 worktree 限制。
- 保留三阶段蜂群、独立 worktree、补丁合并与验收、全宿主同步、引擎登记路径、Claude 环境隔离、品牌、图标及主页控件。原生和 Web 思考选择器认引擎返回的型号档位，无后缀的 agy 可按位置设置；原生设置页区分内置 ACP 与需要安装的适配器。
- 公共版本为 2.0.2；Xcode Debug/Release 共用市场版本 2.0.2 和构建号 18；Info.plist 取构建设置。构建 DMG 与本机覆盖率文件不进合并提交。

## 本机验证

| 命令或检查 | 结果 |
| --- | --- |
| `python3 scripts/sync-skill.py` | 已同步 21 个分发文件；排除 tests 与缓存后目录无差异 |
| `python3 -m unittest discover -s skills/ai-cross/tests`（当前 python3 未装 pytest） | `Ran 126 tests`；`OK (skipped=1)`，跳过 Windows 进程树用例 |
| `cargo test --no-default-features` | 主测试 `845 passed; 0 failed; 10 ignored`；native_run_controls 集成测试 `1 passed; 0 failed` |
| `cargo check --target x86_64-pc-windows-gnu --no-default-features --tests` | 退出 0，4 条未使用项警告 |
| `cd src-ui && npm test && npm run build` | `27 passed (27)` 个测试文件，`308 passed (308)`，TypeScript 与 Vite 构建退出 0 |
| `macos/Tests/NativeIntegrationChecks.swift` 文件头的 Swift 编译与执行命令 | 退出 0，含无后缀与带后缀的 agy 席位 |
| `./scripts/build-macos-native.sh` | 退出 0；Apple Silicon 原生 Release 包，ad-hoc 签名 |
| `hdiutil verify`、只读挂载、`codesign --verify --deep --strict`、`diff -qr` | 校验通过，挂载副本与原包相同；Info.plist 展开为 2.0.2 / 18 |
| 本机 `agy acp --stdio` 发送 JSON-RPC `initialize` | agy 1.5.20 返回 protocolVersion 1；未发送 session/prompt |

本机没有运行 Windows 安装器；未做 Apple 公证，未将 ignored 真机模型付费测试计入通过数。
