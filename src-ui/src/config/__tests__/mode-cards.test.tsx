import { renderToStaticMarkup } from 'react-dom/server';
import { describe, expect, it, vi } from 'vitest';
import type { ModeEntry } from '../../tauri';
import { ScenarioCard } from '../ScenarioCard';
import { CopyButton } from '../SlashCard';
import { scenarioPrompt, WORK_STYLES } from '../start-view';

describe('阵型卡片', () => {
  const modes: ModeEntry[] = WORK_STYLES.map(({ id, label }) => ({
    id, name: label.split(' · ')[0], stages: [], builtin: true, default: false,
  }));
  const custom = { ...modes[0], id: 'solo', name: '单路执行模式', builtin: false };
  const jury: ModeEntry = { ...modes[5], count: { role: '评审员', min: 1, max: 5, default: 2, value: 3 } };
  const list = [...modes.slice(0, 5), jury, custom];

  it('工作卡可选中评审，显示所有选项、自身说明、人数和对应口令', () => {
    const html = renderToStaticMarkup(<ScenarioCard host="claude" mode={jury} modes={list} options={[]}
      disabled={false} prompt={scenarioPrompt('claude', null, jury, false)} write={vi.fn()} onGoModes={vi.fn()} />);
    for (const mode of list) expect(html).toContain(`<option value="${mode.id}"`);
    expect(html).toContain('value="builtin-jury" selected=""');
    expect(html).toContain('各位评审按不同视角');
    expect(html).toContain('评审员 × 3');
    expect(html).toContain('aria-label="减少席位"');
    expect(html).toContain('aria-label="增加席位"');
    expect(html).toContain('<code>/ai-cross 按评审模式 帮我审一下刚才的改动</code>');
  });

  it('整枚口令胶囊都是复制按钮，口令本身以 code 显示', () => {
    const command = '/ai-cross 按单路执行模式';
    const html = renderToStaticMarkup(<CopyButton text={`${command} `} showCommand actionLabel={`复制阵型口令：${command}`} />);
    expect(html).toMatch(/<button[^>]*aria-label="复制阵型口令：\/ai-cross 按单路执行模式"[^>]*><code>\/ai-cross 按单路执行模式<\/code>.*<\/button>/);
  });
});
