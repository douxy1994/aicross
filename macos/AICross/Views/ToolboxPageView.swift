import SwiftUI

// MARK: - 收纳式「高级配置」工具箱（把低频的本机模型测速、全部 6 种阵型、插件与短命令统一收纳）

struct ToolboxPageView: View {
    @ObservedObject var store: AppStore
    @Namespace private var toolboxGlassNS

    var body: some View {
        VStack(spacing: 0) {
            HStack {
                Spacer()
                GlassEffectContainer(spacing: 4) {
                    HStack(spacing: 4) {
                        ForEach(ToolboxSection.allCases) { sec in
                            let selected = store.toolboxSection == sec
                            Button {
                                withAnimation(.smooth(duration: 0.22)) {
                                    store.toolboxSection = sec
                                }
                            } label: {
                                HStack(spacing: 6) {
                                    Image(systemName: sec.symbol)
                                        .font(.system(size: 11.5, weight: selected ? .semibold : .medium))
                                    Text(sec.label)
                                        .font(.system(size: 12.5, weight: selected ? .semibold : .medium))
                                }
                                .foregroundStyle(selected ? .primary : .secondary)
                                .padding(.horizontal, 14)
                                .padding(.vertical, 6)
                                .contentShape(Capsule())
                                .background {
                                    if selected {
                                        Capsule()
                                            .fill(LGTheme.activeBlue.opacity(0.14))
                                            .glassEffect(.regular, in: .capsule)
                                            .glassEffectID("toolboxActivePill", in: toolboxGlassNS)
                                    }
                                }
                            }
                            .buttonStyle(.plain)
                        }
                    }
                    .padding(3)
                    .glassEffect(.regular, in: .capsule)
                }
                Spacer()
            }
            .padding(.top, 6)
            .padding(.bottom, 4)

            Group {
                switch store.toolboxSection {
                case .models:
                    ResourcesPageView(store: store)
                case .modes:
                    ModesPageView(store: store)
                case .shortcuts:
                    SkillPageView(store: store)
                }
            }
            .frame(maxWidth: .infinity, maxHeight: .infinity)
        }
    }
}
