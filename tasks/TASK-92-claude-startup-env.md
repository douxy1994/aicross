# TASK-92 隔离 Claude 启动环境

按本次任务书的持久变量名规则，在引擎启动与 macOS GUI 启动子进程时清理宿主临时注入的 Claude 环境。仅显式信任开关保留继承环境；探测失败按未声明处理。探针只需 PATH 和变量名，不导出凭据。

修复原生模型旧的第三方验证状态、失败详情与非 Claude 实测身份；React 与 SwiftUI 卡片以 provider 和模型状态共同判断。验证 Rust、Vitest、前端构建、Swift 集成检查、Xcode 和签名后的安装副本。在宿主污染环境验证四个模型，再仅向 fork 提交源码和更新同版本 DMG，不运行 Windows Actions。
