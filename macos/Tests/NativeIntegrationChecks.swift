import Foundation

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
        print("Picker: model, agent and provider match without case sensitivity")
        print("Runs: URL validation passed; initial load silent; one notification candidate on transition")
    }
}
