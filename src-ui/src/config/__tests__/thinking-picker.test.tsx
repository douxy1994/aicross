import { renderToStaticMarkup } from 'react-dom/server';
import { describe, expect, it, vi } from 'vitest';
import { ThinkingPicker } from '../ThinkingPicker';
import type { ModeSeatNode } from '../../tauri';

function node(overrides: Partial<ModeSeatNode> = {}): ModeSeatNode {
  return {
    role: '执行',
    visibility: '共享',
    write: '只读',
    source: '位置',
    seat: null,
    effective: null,
    ...overrides,
  };
}

function seat(agent: string, model = 'model-1', thinking = '') {
  return { agent, provider: null, model, tier: '', thinking, fallback: null };
}

function markup(value: ModeSeatNode, disabled = false) {
  return renderToStaticMarkup(<ThinkingPicker node={value} disabled={disabled} onChange={vi.fn()} />);
}

describe('ThinkingPicker', () => {
  it('未选模型时显示禁用的思考按钮', () => {
    const html = markup(node());
    expect(html).toContain('class="pill thinking-empty"');
    expect(html).toContain('disabled=""');
    expect(html).toContain('选择模型后可设置思考强度');
  });

  it.each([
    ['有效值标记模型自带', { ...seat('claude'), thinking: '由模型决定' }],
    ['kimi 按 agent 标记模型自带', seat('kimi')],
    ['agy 型号自带档位', seat('agy', 'example-low', '由模型决定：low')],
  ])('%s', (_name, effective) => {
    const html = markup(node({ effective }));
    expect(html).toContain('class="pill"');
    expect(html).toContain('>模型自带</span>');
    expect(html).not.toContain('<select');
  });

  it('agy 无型号档位时允许按位置设置', () => {
    expect(markup(node({ effective: seat('agy', 'example', '中') }))).toContain('<select');
  });

  it('普通模型提供六个思考强度选项', () => {
    const html = markup(node({ effective: seat('claude') }));
    expect(html).toContain('思考·中');
    expect(html.match(/<option /g)).toHaveLength(6);
    for (const label of ['默认（按位置预设：中）', '关（最快）', '低', '中', '高', '超高（xhigh 深度推理）']) {
      expect(html).toContain(label);
    }
  });

  it('显示位置预设并反映有效调整后的强度', () => {
    const presetHtml = markup(node({
      presetThinking: '高',
      effective: seat('claude'),
    }));
    expect(presetHtml).toContain('思考·高');
    expect(presetHtml).toContain('默认（按位置预设：高）');

    const adjustedHtml = markup(node({
      presetThinking: '高',
      effective: { ...seat('claude'), thinking: '已调整为：低' },
    }), true);
    expect(adjustedHtml).toContain('思考·低');
    expect(adjustedHtml).toContain('disabled=""');
  });
});
