import type { ModeEntry, ResourcesOutput, SlashList } from '../tauri';
import { isSelectableState } from './config-view';
import { modeCommand } from './slash-view';

export const WORK_STYLES = [
  { id: 'builtin-economy', label: '经济模式 · 省流分工（推荐）', hint: '先定方案，再写代码，由另一家模型验收。' },
  { id: 'builtin-shared', label: '共享模式 · 单人直出', hint: '由选定的模型读取上下文并直接作答。' },
  { id: 'builtin-arena', label: '擂台模式 · 多路比稿', hint: '几个模型各做一份，你来挑选要采用的版本。' },
  { id: 'builtin-swarm', label: '蜂群模式 · 拆包并行', hint: '拆开任务并行写代码，完成后交给另一家模型把关。' },
  { id: 'builtin-blind', label: '盲审模式 · 多家挑错', hint: '多家模型独立审查同一份材料，分别指出问题。' },
  { id: 'builtin-jury', label: '评审模式 · 多维评审', hint: '各位评审按不同视角检查同一份材料。' },
] as const;

export function workChoices(modes: ModeEntry[]) {
  return [...WORK_STYLES, ...modes.filter((m) => !m.builtin).map(({ id, name }) => ({ id, label: name }))];
}

export function workMode(modes: ModeEntry[], id: string) {
  return modes.find((mode) => mode.id === id) ?? modes.find((mode) => mode.id === 'builtin-economy') ?? modes[0];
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

export function scenarioPrompt(host: string, slash: SlashList | null, mode: ModeEntry, review = false) {
  const reviewing = review || mode.id === 'builtin-blind' || mode.id === 'builtin-jury';
  return `${modeCommand(host, slash, mode)} ${reviewing ? '帮我审一下刚才的改动' : '帮我实现：'}`;
}

export function seatLabel(mode: ModeEntry, role: string, stage: number, index: number) {
  if (mode.id === 'builtin-blind') return `审查员 ${index}`;
  if (mode.id === 'builtin-arena') return `选手 ${index}`;
  if (mode.id === 'builtin-swarm' && stage === 2) return `并行写代码 ${index}`;
  const names: Record<string, string> = { 出方案: '定方案', 执行: '写代码', 验收: '跨厂把关', 拆分: '拆分' };
  return names[role] ?? role;
}
