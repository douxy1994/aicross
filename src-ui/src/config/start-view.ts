import type { ModeEntry, ResourcesOutput, SlashList } from '../tauri';
import { isSelectableState } from './config-view';
import { modeKind } from './mode-kind';

export const WORK_STYLES = [
  { id: 'builtin-economy', label: '省流分工（推荐）', hint: '先定方案，再写代码，由另一家模型验收。' },
  { id: 'builtin-shared', label: '单人直出', hint: '由选定的模型读取上下文并直接作答。' },
  { id: 'builtin-arena', label: '多路比稿', hint: '几个模型各做一份，你来挑选要采用的版本。' },
  { id: 'builtin-swarm', label: '蜂群并行', hint: '拆开任务并行写代码，完成后交给另一家模型把关。' },
] as const;

export function workMode(modes: ModeEntry[], id: string) {
  const current = modes.find((mode) => mode.id === id);
  if (current && (!current.builtin || !['blind', 'jury'].includes(modeKind(current.id, current.name)))) return current;
  return modes.find((mode) => mode.id === 'builtin-economy');
}

/** 审卡独立于干活默认模式；旧引擎没有 reviewMode 时沿用盲审。 */
export function reviewMode(modes: ModeEntry[], defaultMode: string, reviewId?: string) {
  const selected = reviewId ? modes.find((mode) => mode.id === reviewId) : undefined;
  if (selected) return selected;
  const current = modes.find((mode) => mode.id === defaultMode);
  if (current && (current.id === 'builtin-blind' || current.id === 'builtin-jury')) return current;
  return modes.find((mode) => mode.id === 'builtin-blind');
}

export function usableCounts(resources?: ResourcesOutput) {
  const vendors = new Set<string>();
  let models = 0;
  for (const agent of resources?.agents ?? []) {
    if (agent.state !== '可用') continue;
    for (const model of agent.models.filter((m) => isSelectableState(m.state))) {
      ++models;
      const vendor = model.vendor?.trim().toLowerCase();
      if (vendor && vendor !== '其他' && vendor !== '未知') vendors.add(vendor);
    }
  }
  return { vendors: vendors.size, models };
}

export function scenarioPrompt(host: string, slash: SlashList | null, mode: ModeEntry, review = ['builtin-blind', 'builtin-jury'].includes(mode.id)) {
  const registered = slash?.commands.find((cmd) =>
    cmd.mode === mode.id && cmd.state === '已写入' && !cmd.stale && cmd.trigger);
  const prefix = slash?.invoke.trim() || ({ codex: '$ai-cross', kimi: '/skill:ai-cross', pi: '/skill:ai-cross' }[host] ?? '/ai-cross');
  if (review) {
    if (mode.id !== 'builtin-blind' && !registered) return `${prefix} 按${mode.name}审一下刚才的改动`;
    return registered ? `${registered.trigger} 帮我审一下刚才的改动` : `${prefix} 让别家盲审一下刚才的改动`;
  }
  return registered ? `${registered.trigger} 帮我实现：` : `${prefix} 帮我按${mode.name}实现：`;
}

export function seatLabel(mode: ModeEntry, role: string, stage: number, index: number) {
  if (mode.id === 'builtin-blind') return `审查员 ${index}`;
  if (mode.id === 'builtin-arena') return `选手 ${index}`;
  if (mode.id === 'builtin-swarm' && stage === 2) return `并行写代码 ${index}`;
  const names: Record<string, string> = { 出方案: '定方案', 执行: '写代码', 验收: '跨厂把关', 拆分: '拆分' };
  return names[role] ?? role;
}
