import { describe, expect, it } from 'vitest';
import { reviewMode, scenarioPrompt, seatLabel, usableCounts, workChoices, workMode, WORK_STYLES } from '../start-view';
import type { ModeEntry, ResourceAgentEntry, SlashCommand, SlashList } from '../../tauri';

const modes: ModeEntry[] = WORK_STYLES.map(({ id, label }) => ({ id, name: label.split(' · ')[0], stages: [], default: false, builtin: true }));
const blind = modes[4];
const short: SlashCommand = {
  name: 'ax-blind', mode: blind.id, modeName: blind.name, note: '', path: 'test', state: '已写入', trigger: '/prompts:ax-blind',
};
const slash: SlashList = { host: 'codex', invoke: '$ai-cross', commands: [short] };

describe('主页场景', () => {
  it.each(WORK_STYLES)('使用已保存的工作模式：$label', ({ id }) => {
    expect(workMode(modes, id)?.id).toBe(id);
  });
  it('未知模式回退到经济模式，其次取首个可用模式', () => {
    expect(workMode([blind], 'missing')).toBe(blind);
    expect(workMode(modes, 'custom-id')?.id).toBe('builtin-economy');
    expect(workMode([], '')).toBeUndefined();
  });
  it('评审卡切换不改变工作模式，复制评审口令', () => {
    const jury = modes[5];
    const list = modes;
    expect(reviewMode(list, modes[0].id, jury.id)).toBe(jury);
    expect(workMode(list, modes[0].id)).toBe(modes[0]);
    expect(reviewMode(list, jury.id, 'missing')).toBe(jury);
    expect(reviewMode(list, modes[0].id)).toBe(blind);
    expect(scenarioPrompt('codex', slash, jury)).toBe('$ai-cross 按评审模式 帮我审一下刚才的改动');
    expect(scenarioPrompt('codex', { ...slash, commands: [{ ...short, mode: jury.id, trigger: '/ax-jury' }] }, jury))
      .toBe('/ax-jury 帮我审一下刚才的改动');
  });
  it('下拉按指定顺序列出六种内置及所有自定义模式', () => {
    const custom = { ...blind, builtin: false, id: 'solo', name: '单路执行' };
    const other = { ...custom, id: 'pair', name: '双人复核' };
    const choices = workChoices([custom, ...[...modes].reverse(), other]);
    expect(choices.map(({ id }) => id)).toEqual([
      'builtin-economy', 'builtin-shared', 'builtin-arena', 'builtin-swarm', 'builtin-blind', 'builtin-jury', 'solo', 'pair',
    ]);
    expect(choices.map(({ label }) => label)).toEqual([
      '经济模式 · 省流分工（推荐）', '共享模式 · 单人直出', '擂台模式 · 多路比稿', '蜂群模式 · 拆包并行',
      '盲审模式 · 多家挑错', '评审模式 · 多维评审', custom.name, other.name,
    ]);
  });
  it('保留已保存的自定义工作模式', () => {
    const custom = { id: 'custom-mode', name: '自定义模式', stages: [], default: false, builtin: false };
    expect(workMode([...modes, custom], custom.id)?.id).toBe(custom.id);
  });
  it('复制当前软件已写入的命令，带可直接使用的示例', () => {
    expect(scenarioPrompt('codex', slash, blind)).toBe('/prompts:ax-blind 帮我审一下刚才的改动');
    expect(scenarioPrompt('codex', slash, modes[3])).toContain('$ai-cross 按蜂群模式 帮我实现：');
  });
  it.each([{ stale: true }, { state: '未写入' }, { state: '被占用' }])('不复制失效短令', (invalid) => {
    expect(scenarioPrompt('codex', { ...slash, commands: [{ ...short, ...invalid }] }, blind))
      .toBe('$ai-cross 按盲审模式 帮我审一下刚才的改动');
  });
  it('旧软件没有短令列表时使用自身入口', () => {
    expect(scenarioPrompt('kimi', null, blind)).toContain('/skill:ai-cross');
  });
  it('区分审查员与蜂群并行席位', () => {
    expect(seatLabel(blind, '验证', 1, 2)).toBe('审查员 2');
    expect(seatLabel(modes[3], '执行', 2, 3)).toBe('并行写代码 3');
    expect(seatLabel(modes[3], '验收', 3, 1)).toBe('跨厂把关');
  });
  it('只统计已发现且可选的模型，同一厂商只计一次', () => {
    const agent: ResourceAgentEntry = { id: 'local', state: '可用', name: 'Local', note: '', version: '', models:
      ['已验证', '可用', '未验证'].map((state, n) => ({
        id: String(n), agent: 'local', provider: '', vendor: n === 1 ? 'Vendor' : 'vendor', resolved_id: '', state, note: '',
      })),
    };
    expect(usableCounts({ agents: [agent, { ...agent, state: '未安装' }], detected_at: '' })).toEqual({ models: 2, vendors: 1 });
    expect(usableCounts()).toEqual({ models: 0, vendors: 0 });
  });
});
