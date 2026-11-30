import SwiftUI

// MARK: - 零门槛「主页」：一键全自动配好 + 挑错/干活双场景直控卡 + 最近记录

struct StartPageView: View {
    @ObservedObject var store: AppStore
    @State private var copiedTag: String = ""
    @State private var confirmUpgradeLoc: SkillLocation? = nil

    private var resources: ResourcesOutput? { store.snapshot?.resources }
    private var detected: Bool { resources != nil && resources?.needsFirstDetect == false }
    private var modes: [ModeEntry] { store.snapshot?.config.modes ?? [] }
    private var defaultModeId: String { store.snapshot?.config.defaultMode ?? "" }
    private var seatOptions: [SeatOption] { DisplayHelpers.buildSeatOptions(from: resources) }

    private var hostName: String {
        store.currentHost?.name ?? (store.selectedHostId.isEmpty ? "编程软件" : store.selectedHostId)
    }

    private var usableModelCount: Int {
        seatOptions.filter { !$0.disabled }.count
    }

    private var usableVendorCount: Int {
        guard let agents = resources?.agents else { return 0 }
        var vendors = Set<String>()
        for a in agents where a.isConfirmedInstalled {
            for m in a.models where m.isSelectable {
                let fam = DisplayHelpers.familyName(of: m.vendor)
                if !fam.isEmpty { vendors.insert(fam) }
            }
        }
        return vendors.count
    }

    private var activeSkillVersion: String? {
        guard let loc = store.currentSkillHost?.locations.first(where: { $0.kind != "none" && $0.readByThisHost != false }) else {
            return nil
        }
        return loc.version.isEmpty ? "已安装" : loc.version
    }

    private var staleExternalSkill: SkillLocation? {
        store.currentSkillHost?.locations.first {
            $0.kind == "external" && $0.readByThisHost != false && $0.outdated == true && ($0.manager ?? "") != "skills-manager"
        }
    }

    private var reviewSelection: ReviewModeSelection {
        ReviewModeSelection(snapshot: store.snapshot)
    }

    private var workMode: ModeEntry? {
        WorkModes.current(in: modes, defaultModeId: defaultModeId)
    }

    private var isAllReady: Bool {
        guard detected, !store.selectedHostId.isEmpty, activeSkillVersion != nil else { return false }
        guard let r = reviewSelection.current, let w = workMode else { return false }
        return r.isReady && w.isReady
    }

    var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 18) {
                if let banner = store.bannerMessage {
                    GlassNoticeBanner(
                        icon: store.bannerIsError ? "exclamationmark.triangle.fill" : "checkmark.circle.fill",
                        message: banner,
                        isAlert: store.bannerIsError,
                        onDismiss: { store.clearBanner() }
                    )
                }

                heroReadinessCard

                HStack(alignment: .top, spacing: 16) {
                    reviewScenarioCard
                    workScenarioCard
                }

                if !store.runs.isEmpty {
                    recentRunsStrip
                }
            }
            .trackCardColumnBounds()
            .padding(.horizontal, 28)
            .padding(.top, 10)
            .padding(.bottom, 32)
            .frame(maxWidth: LGTheme.pageMaxWidth)
            .frame(maxWidth: .infinity)
        }
        .scrollIndicators(.hidden)
        .task {
            await store.refreshRunsList()
        }
        .alert(
            "升级旧版插件",
            isPresented: Binding(
                get: { confirmUpgradeLoc != nil },
                set: { if !$0 { confirmUpgradeLoc = nil } }
            )
        ) {
            Button("备份并一键配好") {
                if let loc = confirmUpgradeLoc {
                    confirmUpgradeLoc = nil
                    Task { await store.runOneClickSetup(upgradeExternalPath: loc.path) }
                }
            }
            Button("取消", role: .cancel) {}
        } message: {
            Text("检测到旧版外部安装的 ai-cross（\(confirmUpgradeLoc?.version ?? "旧版")），升级后将自动备份原目录并完成全自动配置。")
        }
    }

    // MARK: - 1. 顶部英雄就绪卡（一键全自动配好）

    private var heroReadinessCard: some View {
        GlassCard(isActive: !isAllReady && !store.hosts.isEmpty) {
            HStack(spacing: 18) {
                ZStack {
                    Circle()
                        .fill((isAllReady ? LGTheme.emerald : LGTheme.activeBlue).opacity(0.15))
                        .frame(width: 52, height: 52)
                    if store.isSettingUp || store.isDetecting {
                        ProgressView()
                            .controlSize(.regular)
                    } else {
                        Image(systemName: isAllReady ? "checkmark.seal.fill" : "wand.and.stars")
                            .font(.system(size: 24, weight: .semibold))
                            .foregroundStyle(isAllReady ? LGTheme.emerald : LGTheme.activeBlue)
                    }
                }

                VStack(alignment: .leading, spacing: 6) {
                    if store.isSettingUp {
                        Text(store.setupStepText.isEmpty ? "正在全自动配置…" : store.setupStepText)
                            .font(.system(size: 17, weight: .semibold))
                        Text("正在自动完成模型扫描、插件安装、终端命令关联与跨厂商搭档分配")
                            .font(.system(size: 13))
                            .foregroundStyle(.secondary)
                    } else if store.hostsLoaded && store.hosts.isEmpty {
                        Text("尚未检测到编程软件")
                            .font(.system(size: 17, weight: .semibold))
                        Text("请先安装 Claude Code、Codex、Kimi Code 或 Antigravity 后点击右侧扫描")
                            .font(.system(size: 13))
                            .foregroundStyle(.secondary)
                    } else if isAllReady {
                        HStack(spacing: 10) {
                            Text("\(hostName) 已准备就绪")
                                .font(.system(size: 17, weight: .semibold))
                            statusBadgesRow
                        }
                        Text("下方直接点击任意模型即可换人，复制口令粘贴回 \(hostName) 对话框就能开始多模型协作")
                            .font(.system(size: 13))
                            .foregroundStyle(.secondary)
                    } else {
                        HStack(spacing: 10) {
                            Text("一键为 \(hostName) 开启多模型协作")
                                .font(.system(size: 17, weight: .semibold))
                            statusBadgesRow
                        }
                        Text("点一次按钮即可自动扫描本机模型、装好插件、生成短口令并配好跨厂商搭档")
                            .font(.system(size: 13))
                            .foregroundStyle(.secondary)
                    }

                    if !store.syncAllHostsMessage.isEmpty && !store.isSettingUp {
                        Text(store.syncAllHostsMessage)
                            .font(.system(size: 12.5, weight: .medium))
                            .foregroundStyle(LGTheme.emerald)
                    }
                }

                Spacer(minLength: 12)

                if isAllReady {
                    Button {
                        Task { await store.runOneClickSetup(forceDetect: true) }
                    } label: {
                        Label("重新扫描配好", systemImage: "arrow.clockwise")
                    }
                    .buttonStyle(.glass)
                    .disabled(store.isSettingUp || store.isDetecting)
                } else {
                    Button {
                        if let stale = staleExternalSkill {
                            confirmUpgradeLoc = stale
                        } else {
                            Task { await store.runOneClickSetup(forceDetect: !detected) }
                        }
                    } label: {
                        Label(store.isSettingUp ? "配置中…" : "一键全自动配好", systemImage: "sparkles")
                            .font(.system(size: 14, weight: .semibold))
                            .padding(.horizontal, 6)
                            .padding(.vertical, 3)
                    }
                    .buttonStyle(.glassProminent)
                    .tint(LGTheme.emerald)
                    .controlSize(.large)
                    .disabled(store.isSettingUp || store.isDetecting)
                }
            }
            .padding(.horizontal, 22)
            .padding(.vertical, 18)
        }
    }

    private var statusBadgesRow: some View {
        HStack(spacing: 6) {
            if usableModelCount > 0 {
                GlassPill(
                    text: usableVendorCount > 1 ? "\(usableVendorCount) 家厂商 · \(usableModelCount) 个模型" : "\(usableModelCount) 个可用模型",
                    tone: .ok
                )
            }
            if let ver = activeSkillVersion {
                GlassPill(text: "插件 \(ver)", tone: .muted, monospaced: true)
            }
            if store.cliInstalledPath != nil {
                GlassPill(text: "终端已通", tone: .ok)
            }
        }
    }

    // MARK: - 2A. 左卡：找别家挑错（独立交叉审查）

    private var reviewScenarioCard: some View {
        let selection = reviewSelection
        let reviewMode = selection.current
        return GlassCard {
            // 卡片头
            HStack(spacing: 12) {
                ModeIconBadge(kind: reviewMode?.kind ?? .blind, size: 40)

                VStack(alignment: .leading, spacing: 2) {
                    Text("找别家挑错")
                        .font(.system(size: 16, weight: .bold))
                    Text("多家模型各自盲审代码或方案，互不串通")
                        .font(.system(size: 12))
                        .foregroundStyle(.secondary)
                        .lineLimit(1)
                }

                Spacer()

                if selection.choices.count > 1 {
                    reviewStyleSwitcher(selection)
                }

                if let mode = reviewMode, let cnt = mode.count {
                    seatStepper(mode: mode, count: cnt, label: "\(mode.allSeats.count) 个审查位")
                }
            }
            .padding(.horizontal, 20)
            .padding(.top, 18)
            .padding(.bottom, 12)

            Divider().opacity(0.5)

            // 审查员席位列表
            if let mode = reviewMode {
                let seats = mode.allSeats
                VStack(spacing: 0) {
                    ForEach(Array(seats.enumerated()), id: \.offset) { idx, item in
                        if idx > 0 {
                            Divider().padding(.leading, 20).opacity(0.4)
                        }
                        quickSeatRow(
                            modeId: mode.id,
                            stepBadge: nil,
                            label: "审查员 \(idx + 1)",
                            stage: item.stage,
                            index: item.index,
                            node: item.node
                        )
                    }
                }
            } else {
                emptyModePlaceholder
            }

            Spacer(minLength: 0)

            Divider().opacity(0.5)

            // 底部一键复制口令条
            promptCopyFooter(
                prompt: reviewPromptExample,
                tag: "review",
                hint: "复制后回 \(hostName) 粘贴发送："
            )
        }
        .frame(maxWidth: .infinity)
    }

    private func reviewStyleSwitcher(_ selection: ReviewModeSelection) -> some View {
        styleSwitcher(title: selection.title) {
            Section("审查方式") {
                ForEach(selection.choices) { mode in
                    Button {
                        Task { await store.selectReviewMode(mode.id) }
                    } label: {
                        if mode.id == selection.current?.id {
                            Label(mode.name, systemImage: "checkmark")
                        } else {
                            Text(mode.name)
                        }
                    }
                }
            }
        }
    }

    // MARK: - 2B. 右卡：派别家干活（多模型分工执行）

    private var workScenarioCard: some View {
        let currentWork = workMode

        return GlassCard {
            // 卡片头 + 干活方式切换
            HStack(spacing: 12) {
                ModeIconBadge(kind: currentWork?.kind ?? .economy, size: 40)

                VStack(alignment: .leading, spacing: 2) {
                    Text("派别家干活")
                        .font(.system(size: 16, weight: .bold))
                    Text(friendlyWorkSubtitle(for: currentWork))
                        .font(.system(size: 12))
                        .foregroundStyle(.secondary)
                        .lineLimit(1)
                }

                Spacer()

                workStyleSwitcher(current: currentWork)
                if let mode = currentWork, let count = mode.count {
                    seatStepper(mode: mode, count: count, label: "\(count.role) × \(count.value)")
                }
            }
            .padding(.horizontal, 20)
            .padding(.top, 18)
            .padding(.bottom, 12)

            Divider().opacity(0.5)

            // 分工流水线席位列表
            if let mode = currentWork {
                let seats = mode.allSeats
                VStack(spacing: 0) {
                    ForEach(Array(seats.enumerated()), id: \.offset) { idx, item in
                        if idx > 0 {
                            Divider().padding(.leading, 20).opacity(0.4)
                        }
                        quickSeatRow(
                            modeId: mode.id,
                            stepBadge: seats.count > 1 ? item.stage : nil,
                            label: friendlyRoleLabel(role: item.node.role, kind: mode.kind, index: idx + 1),
                            stage: item.stage,
                            index: item.index,
                            node: item.node
                        )
                    }
                }
            } else {
                emptyModePlaceholder
            }

            Spacer(minLength: 0)

            Divider().opacity(0.5)

            // 底部一键复制口令条
            promptCopyFooter(
                prompt: workPromptExample,
                tag: "work",
                hint: "复制后回 \(hostName) 粘贴并补上你的需求："
            )
        }
        .frame(maxWidth: .infinity)
    }

    private func workStyleSwitcher(current: ModeEntry?) -> some View {
        let workChoices = WorkModes.choices(in: modes)
        return styleSwitcher(title: current?.name ?? "配合方式") {
            Section("选择干活配合方式") {
                ForEach(workChoices, id: \.id) { choice in
                    Button {
                        Task { await store.setDefaultMode(choice.id) }
                    } label: {
                        if current?.id == choice.id {
                            Label(choice.title, systemImage: "checkmark")
                        } else {
                            Text(choice.title)
                        }
                    }
                    .disabled(!modes.contains { $0.id == choice.id })
                }
            }
            Divider()
            Button {
                store.openToolbox(.modes)
            } label: {
                Label("查看全部 6 种与自定义阵型…", systemImage: "slider.horizontal.3")
            }
        }
    }

    private func seatStepper(mode: ModeEntry, count: ModeCount, label: String) -> some View {
        ScenarioSeatStepper(mode: mode, count: count, label: label) { next in
            Task { await store.setModeCount(modeId: mode.id, count: next) }
        }
        .id(store.selectedHostId + ":" + mode.id)
    }

    private func styleSwitcher<Content: View>(title: String, @ViewBuilder content: () -> Content) -> some View {
        Menu(content: content) {
            HStack(spacing: 4) {
                Text(title)
                    .font(.system(size: 11.5, weight: .medium))
                Image(systemName: "chevron.up.chevron.down")
                    .font(.system(size: 9, weight: .semibold))
            }
            .padding(.horizontal, 6)
            .padding(.vertical, 2)
        }
        .buttonStyle(.glass)
        .menuIndicator(.hidden)
        .controlSize(.small)
    }

    // MARK: - 直观换人单行（直接在主页点选任意模型）

    private func quickSeatRow(
        modeId: String,
        stepBadge: Int?,
        label: String,
        stage: Int,
        index: Int,
        node: ModeSeatNode
    ) -> some View {
        let eff = node.effective
        let selectedKey = eff.map { SeatOption.makeKey(agent: $0.agent, provider: $0.provider, model: $0.model) }
        let displayTitle: String = {
            guard let eff else { return "点击选模型" }
            return eff.model
        }()

        return HStack(spacing: 10) {
            if let step = stepBadge {
                Text("\(step)")
                    .font(.system(size: 11.5, weight: .bold, design: .rounded))
                    .monospacedDigit()
                    .foregroundStyle(.secondary)
                    .frame(width: 20, height: 20)
                    .background(Color.primary.opacity(0.07), in: Circle())
            }

            Text(label)
                .font(.system(size: 13, weight: .medium))
                .foregroundStyle(.primary)
                .lineLimit(1)

            if !node.invalidStateLabel.isEmpty {
                GlassPill(text: node.invalidStateLabel, tone: .alert)
                    .help(node.ruleViolation)
            }

            Spacer(minLength: 6)

            ThinkingLevelPicker(node: node) { next in
                Task { await store.updateSeat(modeId: modeId, stage: stage, index: index, seat: next) }
            }

            ModelQuickPicker(
                options: seatOptions,
                selectedAgent: eff?.agent,
                selectedKey: selectedKey,
                title: displayTitle,
                placeholder: "选择模型",
                clearTitle: "清空此位置",
                maxWidth: 235,
                onClear: {
                    Task { await store.clearSeat(modeId: modeId, stage: stage, index: index) }
                },
                onSelect: { opt in
                    let prev = node.baseSeat
                    let next = Seat(
                        agent: opt.agent,
                        provider: opt.provider,
                        model: opt.model,
                        tier: prev?.tier ?? "",
                        thinking: prev?.thinking ?? "",
                        fallback: prev?.fallback,
                        origin: nil
                    )
                    Task { await store.updateSeat(modeId: modeId, stage: stage, index: index, seat: next) }
                }
            )
            .disabled(node.isPresetFixed)
        }
        .padding(.horizontal, 20)
        .padding(.vertical, 10)
        .frame(minHeight: 46)
    }

    private var emptyModePlaceholder: some View {
        HStack {
            Text("点上方「一键全自动配好」后自动填入推荐模型")
                .font(.system(size: 12.5))
                .foregroundStyle(.secondary)
            Spacer()
        }
        .padding(.horizontal, 20)
        .padding(.vertical, 24)
    }

    private func promptCopyFooter(prompt: String, tag: String, hint: String) -> some View {
        let isJustCopied = copiedTag == tag
        return VStack(alignment: .leading, spacing: 7) {
            Text(hint)
                .font(.system(size: 11.5))
                .foregroundStyle(.secondary)

            HStack(spacing: 10) {
                Text(prompt)
                    .font(.system(size: 12.5, weight: .medium, design: .monospaced))
                    .foregroundStyle(.primary)
                    .lineLimit(1)
                    .truncationMode(.tail)
                    .textSelection(.enabled)

                Spacer(minLength: 6)

                Button {
                    store.copyText(prompt)
                    copiedTag = tag
                    Task { @MainActor in
                        try? await Task.sleep(nanoseconds: 1_800_000_000)
                        if copiedTag == tag { copiedTag = "" }
                    }
                } label: {
                    Label(isJustCopied ? "已复制" : "复制口令", systemImage: isJustCopied ? "checkmark" : "doc.on.doc")
                        .font(.system(size: 12, weight: .semibold))
                }
                .buttonStyle(.glassProminent)
                .disabled(prompt.isEmpty)
                .tint(isJustCopied ? LGTheme.activeBlue : LGTheme.emerald)
                .controlSize(.small)
            }
            .padding(.horizontal, 12)
            .padding(.vertical, 9)
            .background(Color.primary.opacity(0.045), in: RoundedRectangle(cornerRadius: 10, style: .continuous))
        }
        .padding(.horizontal, 20)
        .padding(.vertical, 14)
    }

    // MARK: - 3. 底部最近协作记录条

    private var recentRunsStrip: some View {
        GlassCard {
            GlassRow(showTopDivider: false, verticalPadding: 11) {
                Label("最近协作记录", systemImage: "clock.arrow.trianglehead.counterclockwise.rotate.90")
                    .font(.system(size: 14, weight: .semibold))
                Spacer()
                Button {
                    store.selectTab(.runs)
                } label: {
                    HStack(spacing: 3) {
                        Text("查看全部（\(store.runs.count)）")
                        Image(systemName: "chevron.right")
                            .font(.system(size: 10, weight: .semibold))
                    }
                    .font(.system(size: 12, weight: .medium))
                }
                .buttonStyle(.glass)
                .controlSize(.small)
            }

            ForEach(store.runs.prefix(3)) { item in
                let kind = ModeKind.from(id: "", name: item.presetName)
                Button {
                    Task { await store.openRun(item.runId) }
                } label: {
                    GlassRow(verticalPadding: 10) {
                        ModeIconBadge(kind: kind, size: 22)
                        Text(item.presetName.isEmpty ? "默认" : item.presetName)
                            .font(.system(size: 12.5, weight: .medium))
                            .foregroundStyle(.secondary)
                            .frame(width: 90, alignment: .leading)

                        Text(item.taskTitle.isEmpty ? item.runId : item.taskTitle)
                            .font(.system(size: 13))
                            .foregroundStyle(.primary)
                            .lineLimit(1)

                        Spacer()

                        Text(DisplayHelpers.formatTimestamp(item.startedAt))
                            .font(.system(size: 11.5, design: .monospaced))
                            .foregroundStyle(.tertiary)

                        GlassPill(
                            text: DisplayHelpers.formatRunStatus(item.status),
                            tone: item.status == "running" ? .active : (["done", "ok"].contains(item.status) ? .ok : .alert)
                        )

                        Image(systemName: "chevron.right")
                            .font(.system(size: 10.5, weight: .semibold))
                            .foregroundStyle(.tertiary)
                    }
                    .contentShape(Rectangle())
                }
                .buttonStyle(.plain)
            }
        }
    }

    // MARK: - 口令与文案映射辅助

    private var reviewPromptExample: String {
        guard let mode = reviewSelection.current else { return "" }
        return "\(DisplayHelpers.modeCommand(for: mode, hostId: store.selectedHostId, slashList: store.slashList)) 帮我审一下刚才的改动"
    }

    private var workPromptExample: String {
        guard let mode = workMode else { return "" }
        let command = DisplayHelpers.modeCommand(for: mode, hostId: store.selectedHostId, slashList: store.slashList)
        return mode.kind == .blind || mode.kind == .jury ? "\(command) 帮我审一下刚才的改动" : "\(command) 帮我实现："
    }

    private func friendlyWorkSubtitle(for mode: ModeEntry?) -> String {
        switch mode?.kind ?? .economy {
        case .economy: return "强模型定方案，执行模型写代码，再换另一家验收"
        case .shared: return "直接交给选定的那一个模型看上下文并作答"
        case .arena: return "几家各自独立做一份，你挑最好的一版采用"
        case .swarm: return "把大活拆成几块并行做完，最后合并"
        case .blind: return "多家模型独立审查同一份材料，分别指出问题"
        case .jury: return "各位评审按不同视角检查同一份材料"
        case .custom:
            if let description = mode?.guideText, !description.isEmpty { return description }
            return "按设定的多模型流程自动配合完成"
        }
    }

    private func friendlyRoleLabel(role: String, kind: ModeKind, index: Int) -> String {
        if kind == .arena { return "选手 \(index)" }
        if kind == .shared { return "执行模型" }
        switch role {
        case "出方案": return "定方案"
        case "执行": return "写代码"
        case "验收": return "跨厂把关"
        case "验证": return "独立复核"
        case "拆分": return "拆分子任务"
        default: return role
        }
    }

}

private struct ScenarioSeatStepper: View {
    let mode: ModeEntry
    let count: ModeCount
    let label: String
    let save: (Int) -> Void
    @State private var confirmDecrease = false

    var body: some View {
        HStack(spacing: 5) {
            Text(label)
                .font(.system(size: 11.5, weight: .medium))
                .monospacedDigit()
                .foregroundStyle(.secondary)
                .lineLimit(1)

            UniformStepperButton(systemImage: "minus", disabled: count.value <= count.min, accessibilityLabel: "减少席位") {
                if mode.seatsLost(onDecreaseTo: count.value - 1, role: count.role) > 0 {
                    confirmDecrease = true
                } else {
                    save(count.value - 1)
                }
            }

            UniformStepperButton(systemImage: "plus", disabled: count.value >= count.max, accessibilityLabel: "增加席位") {
                save(count.value + 1)
            }
        }
        .alert("减少席位会清除已设置的人选", isPresented: $confirmDecrease) {
            Button("确认减少", role: .destructive) { save(count.value - 1) }
            Button("取消", role: .cancel) {}
        } message: {
            Text("将移除「\(mode.name)」末尾的\(count.role)席位。")
        }
    }
}

struct UniformStepperButton: View {
    let systemImage: String
    let disabled: Bool
    let accessibilityLabel: String
    let action: () -> Void

    var body: some View {
        Button(action: action) {
            Image(systemName: systemImage)
                .font(.system(size: 10.5, weight: .bold))
                .frame(width: 24, height: 22)
                .contentShape(RoundedRectangle(cornerRadius: 6, style: .continuous))
        }
        .buttonStyle(.plain)
        .foregroundStyle(disabled ? .tertiary : .primary)
        .glassEffect(.regular, in: .rect(cornerRadius: 6))
        .opacity(disabled ? 0.45 : 1.0)
        .disabled(disabled)
        .accessibilityLabel(accessibilityLabel)
    }
}
