import Foundation
import CoreGraphics
#if canImport(NativeApp)
// Full-app checks (zsh, from the repository root):
// out=$(mktemp -d)
// swiftc -swift-version 6 -target arm64-apple-macos26.0 -parse-as-library -enable-testing -emit-library -emit-module -module-name NativeApp -emit-module-path "$out/NativeApp.swiftmodule" macos/AICross/**/*.swift -o "$out/libNativeApp.dylib"
// swiftc -swift-version 6 -target arm64-apple-macos26.0 -parse-as-library -I "$out" -L "$out" -lNativeApp macos/Tests/NativeIntegrationChecks.swift -o "$out/checks"
// DYLD_LIBRARY_PATH="$out" "$out/checks"
import SwiftUI
@testable import NativeApp
#endif

@main struct Verify {
    #if canImport(NativeApp)
    @MainActor
    static func checkRemovedPickerBindings() {
        var draft = PresetEditorDraft.empty()
        guard let stage = draft.stages.first, let node = stage.nodes.first else {
            preconditionFailure("Expected a stage with an initial node")
        }
        let survivor = PresetEditorDraft.NodeItem(role: "验证", visibility: "盲", write: "只读", thinking: "")
        let stages = Binding(get: { draft.stages }, set: { draft.stages = $0 })
        let liveStage = stages.element(stage)
        liveStage.wrappedValue.nodes.append(survivor)
        let oldRow = liveStage.nodes.element(node)
        let movedRow = liveStage.nodes.element(survivor)

        liveStage.wrappedValue.nodes.removeAll { $0.id == node.id }
        precondition(oldRow.wrappedValue.id == node.id)
        oldRow.role.wrappedValue = "拆分"
        precondition(liveStage.wrappedValue.nodes.first?.role == survivor.role)
        movedRow.role.wrappedValue = "顾问"
        precondition(liveStage.wrappedValue.nodes.first?.role == "顾问")

        draft.stages.removeAll()
        _ = oldRow.role.wrappedValue
        oldRow.role.wrappedValue = "执行"
        precondition(draft.stages.isEmpty)
        print("Preset editor: delayed picker reads and writes after node and stage removal passed")
    }
    #endif

    @MainActor
    static func checkReviewSelection() {
        let missing = ReviewModeSelection(snapshot: nil)
        precondition(missing.choices.isEmpty && missing.current == nil && missing.title == "盲审模式")
        let blind = ModeEntry(id: "builtin-blind", name: "盲审模式", builtin: true, default: false, stages: [])
        let jury = ModeEntry(id: "builtin-jury", name: "评审模式", builtin: true, default: false, stages: [])
        let work = ModeEntry(id: "builtin-economy", name: "经济模式", builtin: true, default: true, stages: [])
        let custom = ModeEntry(id: "custom-b", name: "自定义审查", builtin: false, default: false, stages: [])
        let dispatch = DispatchSettings(timeoutSecs: 1, execTimeoutSecs: 1, idleTimeoutSecs: 1,
            concurrency: 1, maxRequests: 1, swarmLimit: 1, consoleRunLimit: 1, fixRoundLimit: 1,
            redact: false, writeProjectDispatch: false, ccSwitchPath: "", validationCommand: "",
            acpEnabled: false, classificationModel: "", classifyProposals: false, syncAllHosts: false)
        var snapshot = ConfigSnapshot(resources: ResourcesOutput(agents: [], detected_at: nil),
            config: ConfigShow(dispatch: dispatch, defaultMode: work.id, reviewMode: jury.id, modes: [work, blind, jury]))
        let oldMenu = ReviewModeSelection(snapshot: snapshot)
        precondition(oldMenu.choices == [blind, jury] && oldMenu.current == jury)

        #if canImport(NativeApp)
        // Keep this synchronous: inspect the real switch before its queued reload can run.
        let store = AppStore.shared
        store.snapshot = snapshot
        store.selectedHostId = "fixture-A"
        store.selectHost("fixture-B")
        precondition(store.selectedHostId == "fixture-B" && store.snapshot == snapshot && store.showsPreviousHostSnapshot)
        print("Host switch: retained snapshot is read-only until replacement")
        #endif

        snapshot.config.modes = []
        let empty = ReviewModeSelection(snapshot: snapshot)
        precondition(empty.choices.isEmpty && empty.current == nil && empty.title == "盲审模式")
        precondition(oldMenu.title == jury.name && oldMenu.choices == [blind, jury])
        snapshot.config.modes = [work, custom]
        precondition(ReviewModeSelection(snapshot: snapshot).title == custom.name)
        snapshot.config.reviewMode = custom.id
        precondition(ReviewModeSelection(snapshot: snapshot).current == custom)
        print("Review menu: nil, populated, empty and replacement snapshots passed")
    }

    static func checkClaudeModelStates() throws {
        let native = ResourceModelEntry(id: "opus", agent: "claude", provider: " ", resolved_id: "", state: "可用", note: "")
        var agent = ResourceAgentEntry(id: "claude", name: "", version: "", state: "可用", note: "", models: [])
        precondition(!agent.isNativeAgent)
        agent.models = [native]
        precondition(agent.isNativeAgent)
        var other = native
        for state in ["未验证", "已验证", "验证失败", "冒烟超时", "连接超时"] {
            other.state = state
            agent.models = [native, other]
            precondition(!agent.isNativeAgent)
        }
        other.state = "可用"
        other.provider = "gateway"
        agent.models = [other]
        precondition(!agent.isNativeAgent)
        #if canImport(NativeApp)
        let env = ["ANTHROPIC_FUTURE": "fixture", "ANTHROPIC_MODEL": "declared", "CLAUDE_CODE_OTHER": "keep",
                   "CLAUDE_CODE_USE_BEDROCK": "1", "CLAUDE_CODE_USE_VERTEX": "1",
                   "CLAUDE_CODE_USE_FOUNDRY": "1", "CLAUDE_CODE_SUBAGENT_MODEL": "fixture"]
        let filtered = EngineClient.filteredEnvironment(env, persistentNames: ["ANTHROPIC_MODEL"])
        precondition(filtered == ["ANTHROPIC_MODEL": "declared", "CLAUDE_CODE_OTHER": "keep"])
        let trust = env.merging(["AICROSS_TRUST_PROCESS_ANTHROPIC_ENV": "1"]) { _, new in new }
        precondition(EngineClient.filteredEnvironment(trust, persistentNames: []) == trust)
        let home = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
        try FileManager.default.createDirectory(at: home, withIntermediateDirectories: true)
        defer { try? FileManager.default.removeItem(at: home) }
        try Data("export ANTHROPIC_MODEL=declared\nexport PATH=/fixture/bin:$PATH\n".utf8)
            .write(to: home.appendingPathComponent(".zprofile"))
        let probeURL = URL(fileURLWithPath: #filePath).deletingLastPathComponent()
            .deletingLastPathComponent().appendingPathComponent("AICross/Resources/login-environment.txt")
        let base = env.merging(["HOME": home.path, "SHELL": "/bin/zsh"]) { _, new in new }
        let login = EngineClient.readLoginEnvironment(shell: "/bin/zsh", base: base, probeURL: probeURL)
        precondition(login?.path.hasPrefix("/fixture/bin:") == true)
        precondition(login?.names == ["ANTHROPIC_MODEL"])
        #endif
        print("Claude: native and gateway card states passed")
    }

    static func checkWorkChoicesAndCommands() {
        let ids = ["economy", "shared", "arena", "swarm", "blind", "jury"].map { "builtin-" + $0 }
        let names = ["经济模式", "共享模式", "擂台模式", "蜂群模式", "盲审模式", "评审模式"]
        let builtins = zip(ids, names).map { ModeEntry(id: $0, name: $1, builtin: true, default: false, stages: []) }
        let custom = ModeEntry(id: "solo", name: "单路执行模式", builtin: false, default: false, stages: [])
        let other = ModeEntry(id: "pair", name: "双人复核", builtin: false, default: false, stages: [])
        let modes = [custom] + builtins.reversed() + [other]
        let choices = WorkModes.choices(in: modes)
        precondition(choices.map(\.id) == ids + [custom.id, other.id])
        precondition(choices.map(\.title) == ["经济模式 · 省流分工（推荐）", "共享模式 · 单人直出",
            "擂台模式 · 多路比稿", "蜂群模式 · 拆包并行", "盲审模式 · 多家挑错", "评审模式 · 多维评审", custom.name, other.name])
        for mode in modes { precondition(WorkModes.current(in: modes, defaultModeId: mode.id) == mode) }
        precondition(WorkModes.current(in: modes, defaultModeId: "missing") == builtins[0])
        precondition(WorkModes.current(in: [other], defaultModeId: "missing") == other)
        precondition(WorkModes.current(in: [], defaultModeId: "") == nil)
        print("Work menu: six built-ins, all custom modes, selection and fallbacks passed")

        let mode = builtins[0]
        var cmd = SlashCommand(name: "ax-economy", mode: mode.id, modeName: mode.name, note: "", path: "",
                               state: "已写入", trigger: "/prompts:ax-economy")
        var row = SlashModeEntry(mode: mode.id, modeName: mode.name, argForm: "$ai-cross 经济", suggestedName: cmd.name)
        var list = SlashList(host: "codex", invoke: "$ai-cross", commands: [cmd])
        func command() -> String { DisplayHelpers.modeCommand(for: mode, hostId: "codex", slashList: list) }
        precondition(command() == "/prompts:ax-economy") // 旧版只有 commands
        var nested = cmd
        nested.trigger = "/prompts:economy"
        row.command = nested
        list.modes = [row]
        precondition(command() == cmd.trigger)
        cmd.stale = true
        list.commands = [cmd]
        precondition(command() == nested.trigger)
        for invalid in ["未写入", "被占用", "已写入"] {
            nested.state = invalid
            if invalid == "已写入" { nested.trigger = " " }
            list.modes?[0].command = nested
            precondition(command() == "$ai-cross 经济")
        }
        cmd.stale = false
        list.commands = [cmd]
        list.supported = false
        precondition(command() == "$ai-cross 经济")
        list.modes?[0].argForm = " "
        list.invoke = "引擎入口"
        precondition(command() == "引擎入口 按经济模式")
        precondition(DisplayHelpers.modeCommand(for: custom, hostId: "claude", slashList: list) == "/ai-cross 按单路执行模式")
        precondition(DisplayHelpers.modeCommand(for: custom, hostId: "other", slashList: nil) == "用 ai-cross 按单路执行模式")
        print("Mode commands: host isolation, active triggers, nested commands, argument and prefix fallbacks passed")

        var counted = mode
        let empty = ModeSeatNode(role: "验证", visibility: "盲", write: "只读", source: "角色")
        var assigned = empty
        assigned.seat = Seat(agent: "pi", model: "example", tier: "", thinking: "")
        counted.stages = [[assigned], [empty, assigned]]
        precondition(counted.seatsLost(onDecreaseTo: 2, role: "验证") == 1)
        counted.stages = [[assigned], [assigned, empty]]
        precondition(counted.seatsLost(onDecreaseTo: 2, role: "验证") == 0)
        print("Seat reduction: only configured seats in the removed tail require confirmation")
    }

    @MainActor
    static func main() throws {
        try checkClaudeModelStates()
        let fm = FileManager.default, home = fm.temporaryDirectory.appendingPathComponent(UUID().uuidString)
        try fm.createDirectory(at: home, withIntermediateDirectories: true)
        defer { try? fm.removeItem(at: home) }
        let engine = home.appendingPathComponent("test engine")
        try Data("#!/bin/sh\nprintf 'aicross 0.0.0\\n'\n".utf8).write(to: engine)
        try fm.setAttributes([.posixPermissions: 0o700], ofItemAtPath: engine.path)
        let bin = home.appendingPathComponent(".local/bin", isDirectory: true)
        let link = bin.appendingPathComponent("aicross")
        try fm.createDirectory(at: bin, withIntermediateDirectories: true)
        try fm.createSymbolicLink(atPath: link.path, withDestinationPath: home.appendingPathComponent("missing").path)
        let zsh = home.appendingPathComponent(".zshrc")
        try Data("# existing settings".utf8).write(to: zsh)
        for _ in 0..<2 { try LocalCLI.install(home: home, engine: engine) }
        let contents = try String(contentsOf: zsh, encoding: .utf8)
        precondition(contents == "# existing settings\n# aicross CLI\nexport PATH=\"$HOME/.local/bin:$PATH\"\n")
        let dest = try fm.destinationOfSymbolicLink(atPath: link.path)
        precondition(dest == engine.path)
        precondition(LocalCLI.installedPath(home: home, bundled: engine) == link.path)
        precondition(LocalCLI.installedPath(home: home, bundled: nil) == link.path)
        print("CLI: repaired dangling link; verified target and --version; PATH appended once")

        // Startup migration is deliberately narrower than explicit install:
        // only the old app bundle target is repaired, and the test home keeps
        // all writes away from the real user account.
        try fm.removeItem(at: link)
        try fm.createSymbolicLink(atPath: link.path, withDestinationPath: LocalCLI.legacyInstalledEngine.path)
        let migrated = try LocalCLI.repairLegacyLinkIfNeeded(home: home, bundled: engine, installed: home.appendingPathComponent("not-installed"))
        precondition(migrated)
        let migratedDestination = try fm.destinationOfSymbolicLink(atPath: link.path)
        precondition(migratedDestination == engine.path)
        try fm.removeItem(at: link)
        try fm.createSymbolicLink(atPath: link.path, withDestinationPath: "/tmp/user-managed-aicross")
        let skipped = try LocalCLI.repairLegacyLinkIfNeeded(home: home, bundled: engine, installed: home.appendingPathComponent("not-installed"))
        precondition(!skipped)
        let userDestination = try fm.destinationOfSymbolicLink(atPath: link.path)
        precondition(userDestination == "/tmp/user-managed-aicross")
        print("CLI: startup migration repairs legacy app links only; user-managed links remain unchanged")
        try fm.removeItem(at: link)
        try fm.createDirectory(at: link, withIntermediateDirectories: false)
        do { try LocalCLI.install(home: home, engine: engine); fatalError("replaced directory") } catch {}
        precondition(fm.fileExists(atPath: link.path))
        for raw in ["aicross://open/../id", "aicross://open/a%2Fb", "aicross://other/abc", "aicross://open/", "aicross://open/id?x=1"] {
            precondition(RunLink.runID(from: URL(string: raw)!) == nil)
        }
        precondition(RunLink.runID(from: URL(string:"aicross://open/abc-123_X")!) == "abc-123_X")
        var tracker = RunTransitions()
        var run = RunListItem(runId:"id", presetName:"模式", status:"done", startedAt:"", taskTitle:"测试")
        precondition(tracker.update([run]).isEmpty)
        run.status = "running"
        precondition(tracker.update([run]).isEmpty && tracker.runningCount == 1)
        run.status = "failed"
        precondition(tracker.update([run]) == [run] && tracker.runningCount == 0)
        precondition(tracker.update([run]).isEmpty)
        let opt = SeatOption(key: "key", agent: "agy", agentName: "Antigravity", provider: "ExampleProvider",
                             model: "Gpt-Test", state: "未验证", disabled: true, untested: false)
        for q in ["", "AGY", "gravity", "PROVIDER", "gpt-"] { precondition(opt.matches(q)) }
        precondition(!opt.matches("absent"))
        var node = ModeSeatNode(role: "验证", visibility: "盲", write: "只读", source: "角色")
        precondition(node.baseSeat == nil && node.thinkingLabel == "中")
        node.presetThinking = "高"
        node.effective = EffectiveSeat(agent: "pi", model: "example", thinking: "已调整为：中")
        precondition(node.thinkingLabel == "中" && node.baseSeat?.thinking == "" && !node.modelDecidesThinking)
        node.effective?.thinking = ""
        precondition(node.thinkingLabel == "高")
        node.effective?.thinking = "由模型决定：medium"
        precondition(node.modelDecidesThinking && node.baseSeat?.thinking == "")
        node.effective = EffectiveSeat(agent: "kimi", model: "example")
        precondition(node.modelDecidesThinking)
        node.effective = EffectiveSeat(agent: "agy", model: "example-high", thinking: "由模型决定：high")
        precondition(node.modelDecidesThinking)
        node.effective = EffectiveSeat(agent: "agy", model: "example", thinking: "中")
        precondition(!node.modelDecidesThinking && node.thinkingLabel == "中")
        node.effective = EffectiveSeat(agent: "codex", model: "example", thinking: "高")
        node.seat = node.baseSeat
        node.seat?.thinking = "超高"
        precondition(!node.modelDecidesThinking && node.thinkingLabel == "超高")
        node.source = "预设"
        precondition(node.thinkingLabel == "超高")
        node.effective?.model = "replacement"
        precondition(node.baseSeat?.model == "replacement" && node.baseSeat?.thinking == "" && node.thinkingLabel == "高")
        print("Thinking: inherited values, explicit overrides, fixed engines and preset model changes passed")
        print("Picker: model, agent and provider match without case sensitivity")
        print("Runs: URL validation passed; initial load silent; one notification candidate on transition")

        let reviewJSON = Data("{\"defaultMode\":\"builtin-economy\",\"reviewMode\":\"builtin-jury\",\"modes\":[]}".utf8)
        let reviewResult = try JSONDecoder().decode(DefaultModeResult.self, from: reviewJSON)
        precondition(reviewResult.reviewMode == "builtin-jury")
        print("Review mode: persisted reviewMode decodes independently from defaultMode")
        checkReviewSelection()
        checkWorkChoicesAndCommands()
        #if canImport(NativeApp)
        checkRemovedPickerBindings()
        #endif

        // Use the same layout calculation as MainShellView, with the actual card
        // frames expected for the two scroller styles and the wide-window cap.
        for (shell, left, right) in [(920.0, 28.0, 892.0), (920, 28, 876), (1200, 100, 1084)] {
            let measured = CardColumn(CGRect(x: left, y: -50, width: right - left, height: 1200))
            let insets = CardColumn.insets(shellWidth: shell, measured: measured)
            precondition(insets.leading == left && shell - insets.trailing == right)
            precondition((shell + insets.leading - insets.trailing) / 2 == (left + right) / 2)
        }
        let fallback = CardColumn.insets(shellWidth: 920, measured: nil)
        precondition(fallback.leading == 28 && fallback.trailing == 28)
        print("Toolbar: overlay, 16pt legacy gutter, wide window and first-frame fallback passed")
    }
}
