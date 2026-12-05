import type { ModeSeatNode } from '../tauri';
import { THINKING_OPTIONS } from './config-view';
import { Icon } from '../components/common/Icon';

export function ThinkingPicker({ node, disabled, onChange }: {
  node: ModeSeatNode;
  disabled: boolean;
  onChange: (level: string) => void;
}) {
  if (!(node.seat ?? node.effective)?.model) {
    return <button className="pill thinking-empty" disabled title="选择模型后可设置思考强度">思考</button>;
  }
  const effective = node.effective?.thinking ?? '';
  if (effective.startsWith('由模型决定') || (node.effective?.agent ?? node.seat?.agent) === 'kimi') {
    return <span className="pill" title="该模型的思考强度由型号自身决定，无需手动切换">模型自带</span>;
  }
  const preset = node.presetThinking?.trim() || '中';
  const value = node.seat?.thinking || '';
  const level = effective.replace(/^已调整为：/, '') || value || preset;
  return (
    <label className="thinking-picker">
      <span aria-hidden="true">思考·{level}</span><Icon name="chevron-down" size={12} />
      <select aria-label={`${node.role}思考强度：${level}`} value={value} disabled={disabled}
        onChange={(event) => onChange(event.target.value)}>
        {THINKING_OPTIONS.map((option) => (
          <option key={option.value} value={option.value}>
            {option.value === '' ? `默认（按位置预设：${preset}）` : option.label}
          </option>
        ))}
      </select>
    </label>
  );
}
