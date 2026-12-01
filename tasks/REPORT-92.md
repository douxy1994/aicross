# REPORT-92 Claude 宿主环境隔离

基线：`d753f35`。本次源码提交不包含安装镜像和分析器输出。

## 行为

- 命令行在启动线程前清理继承变量；SwiftUI 在创建引擎子进程前过滤相同的命名空间。Unix 两端共享登录探针：最小环境、非交互、4 秒上限，输出仅含 PATH 和变量名；Windows 对 HKCU 和 HKLM 的环境值做大小查询，不取凭据内容。信任开关仅接受字面值 `1`。
- 回到原生端点时移除旧验证的状态、原因、模型和日期；没有目录缓存时抛弃非 Claude 的网关身份，保留仍有效的 Claude 实测身份。再次切换到网关时从未验证开始，避免把原生的“已接入”算作网关验证成功。
- SwiftUI 与 React 在空 provider 的模型中发现任一第三方验证态时，卡片显示验证计数。连接测试超时仍沿用已有的可派发语义，不计入失败数。

## 验证（Apple Silicon）

| 命令 | 结果 |
|---|---|
| `PATH="/opt/homebrew/opt/python/libexec/bin:$PATH" cargo test --no-default-features` | `833 passed; 0 failed; 9 ignored`，另有 1 项集成测试通过。PATH 补入 Homebrew 的 python 命令供既有夹具使用。 |
| `cd src-ui && npm test && npm run build` | `Test Files  27 passed (27)`；`Tests  307 passed (307)`；Vite 构建成功。 |
| `cargo check --target x86_64-pc-windows-gnu --no-default-features --tests` | 跨目标类型检查成功，含 Windows 注册表回归测试；未执行 Windows Actions。 |
| `macos/Tests/NativeIntegrationChecks.swift` 文件头所列的三条 swiftc / 运行命令 | 退出 0；含真实非交互登录 shell 的临时 HOME、显式信任、空 provider 网关等断言。 |
| `./scripts/build-macos-native.sh` | Rust Release、Xcode Release、签名、DMG 均完成。 |
| `codesign --verify --deep --strict "/Applications/AI Cross.app"`、`hdiutil verify releases/AI-Cross_2.0.1_aarch64.dmg` | 退出 0；只读挂载镜像与安装副本的 Swift 程序、引擎及探针逐字节相同。 |

独立临时 HOME 的同一份旧失败记录，无模型目录，仅设置非凭据的端点、opus 别名。以安装前后的 `Contents/Resources/aicross-engine resources` 对照，退出码均为 0：

| 输入 | 基线 | 修复后 |
|---|---|---|
| 宿主临时覆盖 | `glm-5.1 / 验证失败` | `claude-opus-5-5 / 可用` |
| 修复版显式信任当前进程 | — | `glm-5.1 / 验证失败` |
| 修复版真实配置源（临时 HOME 的 settings.json） | — | `glm-5.1 / 验证失败` |

在本机原有宿主环境中执行以下两条命令，核对投影字段，不转储环境：

```sh
"/Applications/AI Cross.app/Contents/Resources/aicross-engine" resources detect
"/Applications/AI Cross.app/Contents/Resources/aicross-engine" resources
```

两次退出 0，输出中 Claude 的 `id / resolved_id / state` 均为：

```text
fable claude-fable-5-2 可用
opus claude-opus-5-5 可用
sonnet claude-sonnet-5-5 可用
haiku claude-haiku-5-5 可用
```

落盘的四条记录均为 native / 已接入，三个冒烟字段均为空。已验证正常退出并从安装路径重新启动 GUI。没有向真实模型发送付费验证请求。仓库原标忽略的 9 项测试未执行。
