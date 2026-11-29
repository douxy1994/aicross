import SwiftUI
import AppKit
import UserNotifications
import Carbon

// MARK: - 主窗口 Liquid Glass 壳层（对齐原版 Windows 顶栏结构 + Apple 原生液态玻璃交互）

struct MainShellView: View {
    @ObservedObject var store: AppStore
    @Namespace private var tabGlassNamespace

    private var runningRunsCount: Int {
        store.runs.filter { $0.status == "running" }.count
    }

    var body: some View {
        ZStack {
            LiquidAmbientBackdrop()

            VStack(spacing: 0) {
                liquidGlassTopBar

                Group {
                    if let runId = store.activeRunId {
                        RunViewerView(store: store, runId: runId).id(runId)
                    } else {
                        switch store.tab {
                        case .home:
                            StartPageView(store: store)
                        case .runs:
                            RunsPageView(store: store)
                        case .toolbox:
                            ToolboxPageView(store: store)
                        }
                    }
                }
                .frame(maxWidth: .infinity, maxHeight: .infinity)
            }
        }
        .sheet(isPresented: $store.showSettingsSheet) {
            SettingsSheetView(store: store) {
                store.showSettingsSheet = false
            }
        }
    }

    // MARK: - 顶栏：左（品牌 + 我在用的编程软件）、中（三页极简 Liquid Glass 导航）、右（刷新 + 设置）

    private var liquidGlassTopBar: some View {
        GeometryReader { geo in
            let cardLeftX = max(28, (geo.size.width - LGTheme.pageMaxWidth) / 2 + 28)
            let trafficLightExtraLeading = max(0, 78 - cardLeftX)

            ZStack {
                // Center navigation stays geometrically centered on the 1040pt axis
                GlassEffectContainer(spacing: 6) {
                    HStack(spacing: 4) {
                        ForEach(PageTab.allCases) { item in
                            let isSelected = (store.activeRunId == nil && store.tab == item)
                                || (store.activeRunId != nil && item == .runs)

                            Button {
                                withAnimation(.smooth(duration: 0.24)) {
                                    store.selectTab(item)
                                }
                            } label: {
                                HStack(spacing: 6) {
                                    Image(systemName: item.symbol)
                                        .font(.system(size: 12, weight: isSelected ? .semibold : .medium))
                                    Text(item.label)
                                        .font(.system(size: 13.5, weight: isSelected ? .semibold : .medium))
                                    if item == .runs && runningRunsCount > 0 {
                                        Text("\(runningRunsCount)")
                                            .font(.system(size: 10.5, weight: .bold, design: .rounded))
                                            .monospacedDigit()
                                            .foregroundStyle(.white)
                                            .padding(.horizontal, 5.5)
                                            .padding(.vertical, 1)
                                            .background(LGTheme.activeBlue, in: Capsule())
                                    }
                                }
                                .foregroundStyle(isSelected ? .primary : .secondary)
                                .padding(.horizontal, 16)
                                .padding(.vertical, 6.5)
                                .contentShape(Capsule())
                                .background {
                                    if isSelected {
                                        Capsule()
                                            .fill(LGTheme.emerald.opacity(0.16))
                                            .glassEffect(.regular, in: .capsule)
                                            .glassEffectID("activePageTab", in: tabGlassNamespace)
                                    }
                                }
                            }
                            .buttonStyle(.plain)
                        }
                    }
                    .padding(4)
                    .glassEffect(.regular, in: .capsule)
                }

                HStack(spacing: 12) {
                    HStack(spacing: 14) {
                        brandBadge
                        if !store.hosts.isEmpty {
                            hostSelectorMenu
                        } else if store.hostsLoaded {
                            GlassPill(text: "未装编程软件", tone: .muted)
                        }
                    }
                    .padding(.leading, trafficLightExtraLeading)

                    Spacer(minLength: 12)

                    HStack(spacing: 8) {
                        if !store.refreshToast.isEmpty {
                            Text(store.refreshToast)
                                .font(.system(size: 12, weight: .medium))
                                .foregroundStyle(.secondary)
                                .transition(.opacity)
                        }
                        Button {
                            Task { await store.reloadAll(showToast: true) }
                        } label: {
                            Image(systemName: "arrow.clockwise")
                                .font(.system(size: 13, weight: .medium))
                                .rotationEffect(.degrees(store.isRefreshing ? 360 : 0))
                                .animation(
                                    store.isRefreshing
                                        ? .linear(duration: 0.8).repeatForever(autoreverses: false)
                                        : .default,
                                    value: store.isRefreshing
                                )
                                .frame(width: 18, height: 18)
                        }
                        .buttonStyle(.glass)
                        .disabled(store.isRefreshing)
                        .help("刷新（⌘R）")
                        Button {
                            store.showSettingsSheet = true
                        } label: {
                            Image(systemName: "gearshape")
                                .font(.system(size: 13, weight: .medium))
                                .frame(width: 18, height: 18)
                        }
                        .buttonStyle(.glass)
                        .help("派发设置（⌘,）")
                    }
                }
            }
            .padding(.horizontal, 28)
            .frame(maxWidth: LGTheme.pageMaxWidth, maxHeight: .infinity)
            .frame(maxWidth: .infinity, maxHeight: .infinity)
        }
        .frame(height: 62)
        .padding(.top, 2)
        .padding(.bottom, 2)
    }

    private var brandBadge: some View {
        HStack(spacing: 9) {
            if NSImage(named: "BrandLogo") != nil {
                Image("BrandLogo")
                    .resizable()
                    .scaledToFit()
                    .frame(width: 32, height: 32)
                    .clipShape(RoundedRectangle(cornerRadius: 7.5, style: .continuous))
                    .shadow(color: .black.opacity(0.18), radius: 3, y: 1)
            } else {
                Image(systemName: "point.3.connected.trianglepath.dotted")
                    .font(.system(size: 20, weight: .bold))
                    .foregroundStyle(LGTheme.emerald)
            }
            Text("AI Cross")
                .font(.system(size: 18.5, weight: .bold, design: .rounded))
        }
    }

    private var hostSelectorMenu: some View {
        Menu {
            Section("选择你平时在里面聊天的编程软件") {
                ForEach(store.hosts) { h in
                    Button {
                        store.selectHost(h.id)
                    } label: {
                        if h.id == store.selectedHostId {
                            Label("\(h.name)（\(h.vendor)）", systemImage: "checkmark")
                        } else {
                            Text("\(h.name)（\(h.vendor)）")
                        }
                    }
                }
            }
        } label: {
            HStack(spacing: 8) {
                Text("我在用：")
                    .font(.system(size: 13.5, weight: .medium))
                    .foregroundStyle(.secondary)
                if let cur = store.currentHost {
                    AgentBrandIcon(agentId: cur.id, size: 22)
                    Text(cur.name)
                        .font(.system(size: 14.5, weight: .semibold))
                        .lineLimit(1)
                } else {
                    Text("选择软件")
                        .font(.system(size: 14.5, weight: .medium))
                }
                Image(systemName: "chevron.up.chevron.down")
                    .font(.system(size: 11, weight: .semibold))
                    .foregroundStyle(.secondary)
            }
            .padding(.horizontal, 12)
            .padding(.vertical, 6)
        }
        .buttonStyle(.glass)
        .menuIndicator(.hidden)
        .help("切换你当前使用的主编程软件，不同软件可独立保存各自的模型搭档")
    }
}

// MARK: - AppKit 窗口与菜单栏控制器（规避 macOS 27 SwiftUI AppGraph 循环 Bug，冷启动 <0.8s）

@MainActor
final class AICrossWindowController {
    static let shared = AICrossWindowController()

    private var mainWindow: NSWindow?
    private var statusItem: NSStatusItem?
    private let popover = NSPopover()

    func showMainWindow() {
        if let win = mainWindow {
            NSApp.activate(ignoringOtherApps: true)
            win.makeKeyAndOrderFront(nil)
            return
        }

        let rootView = MainShellView(store: AppStore.shared)
        let hostingController = NSHostingController(rootView: rootView)

        let window = NSWindow(
            contentRect: NSRect(x: 0, y: 0, width: 1140, height: 760),
            styleMask: [.titled, .closable, .miniaturizable, .resizable, .fullSizeContentView],
            backing: .buffered,
            defer: false
        )
        window.title = "AI Cross"
        window.titleVisibility = .hidden
        window.titlebarAppearsTransparent = true
        window.titlebarSeparatorStyle = .none
        window.isMovableByWindowBackground = true
        window.isReleasedWhenClosed = false
        window.contentMinSize = NSSize(width: 920, height: 620)
        window.toolbarStyle = .unified
        // Keep the native traffic lights visible in the compact titlebar; the
        // centered content begins below them and never overlaps their hit area.
        for kind in [NSWindow.ButtonType.closeButton, .miniaturizeButton, .zoomButton] {
            window.standardWindowButton(kind)?.isHidden = false
        }
        window.contentViewController = hostingController
        window.setContentSize(NSSize(width: 1160, height: 780))
        window.setFrameAutosaveName("AICrossLiquidGlassWindow")
        if !window.setFrameUsingName("AICrossLiquidGlassWindow") {
            window.setContentSize(NSSize(width: 1160, height: 780))
            window.center()
        }

        self.mainWindow = window
        NSApp.activate(ignoringOtherApps: true)
        window.makeKeyAndOrderFront(nil)
    }

    private var runningCount = 0

    func updateRunningCount(_ count: Int) {
        runningCount = count
        guard let button = statusItem?.button else { return }
        button.imagePosition = count > 0 ? .imageLeading : .imageOnly
        button.title = count > 0 ? String(count) : ""
        button.toolTip = count > 0 ? "运行中：\(count)" : "AI Cross"
    }

    func updateStatusItem(visible: Bool) {
        if visible {
            guard statusItem == nil else { return }
            let item = NSStatusBar.system.statusItem(withLength: NSStatusItem.variableLength)
            if let btn = item.button {
                let img = NSImage(
                    systemSymbolName: "point.3.connected.trianglepath.dotted",
                    accessibilityDescription: "AI Cross"
                )
                img?.isTemplate = true
                btn.image = img
                btn.target = self
                btn.action = #selector(toggleStatusPopover(_:))
            }

            popover.behavior = .transient
            popover.animates = true
            popover.contentSize = NSSize(width: 320, height: 280)
            popover.contentViewController = NSHostingController(
                rootView: MenuBarPopoverView(
                    store: AppStore.shared,
                    onOpenMainWindow: { [weak self] in
                        self?.popover.performClose(nil)
                        self?.showMainWindow()
                    },
                    onOpenRunInMain: { [weak self] runId in
                        self?.popover.performClose(nil)
                        self?.showMainWindow()
                        Task { await AppStore.shared.openRun(runId) }
                    }
                )
            )
            self.statusItem = item
            updateRunningCount(runningCount)
        } else {
            popover.performClose(nil)
            if let item = statusItem {
                NSStatusBar.system.removeStatusItem(item)
                statusItem = nil
            }
        }
    }

    @objc private func toggleStatusPopover(_ sender: AnyObject?) {
        guard let btn = statusItem?.button else { return }
        if popover.isShown {
            popover.performClose(sender)
        } else {
            Task { await AppStore.shared.refreshRunsList() }
            popover.show(relativeTo: btn.bounds, of: btn, preferredEdge: .minY)
            popover.contentViewController?.view.window?.makeKey()
        }
    }
}

@MainActor
final class AICrossAppDelegate: NSObject, NSApplicationDelegate, UNUserNotificationCenterDelegate {
    private var monitor: Task<Void, Never>?

    func applicationWillFinishLaunching(_ notification: Notification) {
        NSAppleEventManager.shared().setEventHandler(self, andSelector: #selector(handleURL(_:reply:)),
            forEventClass: AEEventClass(kInternetEventClass), andEventID: AEEventID(kAEGetURL))
        UNUserNotificationCenter.current().delegate = self
    }

    @objc private func handleURL(_ event: NSAppleEventDescriptor, reply: NSAppleEventDescriptor) {
        guard let raw = event.paramDescriptor(forKeyword: keyDirectObject)?.stringValue,
              let url = URL(string: raw) else { return }
        application(NSApp, open: [url])
    }

    func application(_ application: NSApplication, open urls: [URL]) {
        if let id = urls.compactMap(RunLink.runID(from:)).last { showRun(id) }
    }

    private func showRun(_ id: String) {
        AICrossWindowController.shared.showMainWindow()
        AppStore.shared.showSettingsSheet = false
        Task { await AppStore.shared.openRun(id) }
    }

    nonisolated func userNotificationCenter(_ center: UNUserNotificationCenter,
        willPresent notification: UNNotification, withCompletionHandler completion: @escaping (UNNotificationPresentationOptions) -> Void) {
        completion([.banner, .list])
    }

    nonisolated func userNotificationCenter(_ center: UNUserNotificationCenter, didReceive response: UNNotificationResponse,
        withCompletionHandler completion: @escaping () -> Void) {
        if response.actionIdentifier == UNNotificationDefaultActionIdentifier,
           let id = response.notification.request.content.userInfo["runId"] as? String {
            Task { @MainActor in self.showRun(id) }
        }
        completion()
    }

    func applicationWillTerminate(_ notification: Notification) {
        monitor?.cancel()
        NSAppleEventManager.shared().removeEventHandler(forEventClass: AEEventClass(kInternetEventClass),
                                                        andEventID: AEEventID(kAEGetURL))
    }

    func applicationDidFinishLaunching(_ notification: Notification) {
        NSApp.setActivationPolicy(.regular)
        installMainMenu()

        let store = AppStore.shared
        store.onMenuBarVisibilityChanged = { visible in
            AICrossWindowController.shared.updateStatusItem(visible: visible)
        }
        AICrossWindowController.shared.updateStatusItem(visible: store.showMenuBarIcon)
        AICrossWindowController.shared.showMainWindow()

        Task {
            _ = try? await UNUserNotificationCenter.current().requestAuthorization(options: [.alert])
        }
        monitor = Task {
            while !Task.isCancelled {
                await store.refreshRunsList()
                do { try await Task.sleep(for: .seconds(5)) } catch { break }
            }
        }

        let openRunArg = Self.parseOpenRunArgument()
        Task {
            await store.bootstrapIfNeeded(initialOpenRunId: openRunArg)
        }
    }

    func applicationShouldHandleReopen(_ sender: NSApplication, hasVisibleWindows flag: Bool) -> Bool {
        if !flag {
            AICrossWindowController.shared.showMainWindow()
        }
        return true
    }

    func applicationShouldTerminateAfterLastWindowClosed(_ sender: NSApplication) -> Bool {
        false
    }

    private static func parseOpenRunArgument() -> String? {
        let args = CommandLine.arguments
        if let idx = args.firstIndex(of: "--open-run"), idx + 1 < args.count {
            return args[idx + 1]
        }
        return nil
    }

    // MARK: - 原生 macOS 菜单栏与快捷键（⌘1–⌘5, ⌘R, ⌘,, ⌘W, ⌘Q, 标准编辑）

    private func installMainMenu() {
        let mainMenu = NSMenu()

        // 1. 应用菜单
        let appMenuItem = NSMenuItem()
        let appMenu = NSMenu()
        appMenu.addItem(withTitle: "关于 AI Cross", action: #selector(NSApplication.orderFrontStandardAboutPanel(_:)), keyEquivalent: "")
        appMenu.addItem(.separator())
        let prefsItem = NSMenuItem(title: "派发设置…", action: #selector(openPreferencesAction), keyEquivalent: ",")
        prefsItem.target = self
        appMenu.addItem(prefsItem)
        appMenu.addItem(.separator())
        appMenu.addItem(withTitle: "隐藏 AI Cross", action: #selector(NSApplication.hide(_:)), keyEquivalent: "h")
        let hideOthers = NSMenuItem(title: "隐藏其他", action: #selector(NSApplication.hideOtherApplications(_:)), keyEquivalent: "h")
        hideOthers.keyEquivalentModifierMask = [.command, .option]
        appMenu.addItem(hideOthers)
        appMenu.addItem(withTitle: "全部显示", action: #selector(NSApplication.unhideAllApplications(_:)), keyEquivalent: "")
        appMenu.addItem(.separator())
        appMenu.addItem(withTitle: "退出 AI Cross", action: #selector(NSApplication.terminate(_:)), keyEquivalent: "q")
        appMenuItem.submenu = appMenu
        mainMenu.addItem(appMenuItem)

        // 2. 编辑菜单（支持输入框复制粘贴全选撤销）
        let editMenuItem = NSMenuItem()
        let editMenu = NSMenu(title: "编辑")
        editMenu.addItem(withTitle: "撤销", action: Selector(("undo:")), keyEquivalent: "z")
        editMenu.addItem(withTitle: "重做", action: Selector(("redo:")), keyEquivalent: "Z")
        editMenu.addItem(.separator())
        editMenu.addItem(withTitle: "剪切", action: #selector(NSText.cut(_:)), keyEquivalent: "x")
        editMenu.addItem(withTitle: "拷贝", action: #selector(NSText.copy(_:)), keyEquivalent: "c")
        editMenu.addItem(withTitle: "粘贴", action: #selector(NSText.paste(_:)), keyEquivalent: "v")
        editMenu.addItem(withTitle: "全选", action: #selector(NSText.selectAll(_:)), keyEquivalent: "a")
        editMenuItem.submenu = editMenu
        mainMenu.addItem(editMenuItem)

        // 3. 导航菜单（⌘1–⌘5 与 ⌘R）
        let navMenuItem = NSMenuItem()
        let navMenu = NSMenu(title: "显示")
        for (idx, tab) in PageTab.allCases.enumerated() {
            let item = NSMenuItem(title: tab.label, action: #selector(switchTabAction(_:)), keyEquivalent: "\(idx + 1)")
            item.tag = idx
            item.target = self
            navMenu.addItem(item)
        }
        navMenu.addItem(.separator())
        let refreshItem = NSMenuItem(title: "刷新状态", action: #selector(refreshAction), keyEquivalent: "r")
        refreshItem.target = self
        navMenu.addItem(refreshItem)
        navMenuItem.submenu = navMenu
        mainMenu.addItem(navMenuItem)

        // 4. 窗口菜单
        let windowMenuItem = NSMenuItem()
        let windowMenu = NSMenu(title: "窗口")
        let showMain = NSMenuItem(title: "主窗口", action: #selector(reopenMainWindowAction), keyEquivalent: "0")
        showMain.target = self
        windowMenu.addItem(showMain)
        windowMenu.addItem(withTitle: "最小化", action: #selector(NSWindow.performMiniaturize(_:)), keyEquivalent: "m")
        windowMenu.addItem(withTitle: "关闭窗口", action: #selector(NSWindow.performClose(_:)), keyEquivalent: "w")
        windowMenuItem.submenu = windowMenu
        mainMenu.addItem(windowMenuItem)
        NSApp.windowsMenu = windowMenu

        NSApp.mainMenu = mainMenu
    }

    @objc private func openPreferencesAction() {
        AICrossWindowController.shared.showMainWindow()
        AppStore.shared.showSettingsSheet = true
    }

    @objc private func switchTabAction(_ sender: NSMenuItem) {
        let tabs = PageTab.allCases
        guard sender.tag >= 0, sender.tag < tabs.count else { return }
        AICrossWindowController.shared.showMainWindow()
        AppStore.shared.selectTab(tabs[sender.tag])
    }

    @objc private func refreshAction() {
        Task { await AppStore.shared.reloadAll(showToast: true) }
    }

    @objc private func reopenMainWindowAction() {
        AICrossWindowController.shared.showMainWindow()
    }
}

@main
enum AICrossMain {
    @MainActor private static let delegate = AICrossAppDelegate()

    static func main() {
        MainActor.assumeIsolated {
            let app = NSApplication.shared
            app.delegate = delegate
            app.run()
        }
    }
}
