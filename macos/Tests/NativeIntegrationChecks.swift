import Foundation
import CoreGraphics

@main struct Verify {
    static func main() throws {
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
        for agent in ["kimi", "agy"] {
            node.effective = EffectiveSeat(agent: agent, model: "example")
            precondition(node.modelDecidesThinking)
        }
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
