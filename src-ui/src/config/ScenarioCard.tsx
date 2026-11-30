import { createPortal } from 'react-dom';
import { useState } from 'react';
import { commands, type ModeEntry } from '../tauri';
import { ConfirmDialog } from '../components/common/ConfirmDialog';
import { Icon } from '../components/common/Icon';
import { flowColumns, optionsWithCurrent, seatDraft, seatFromDraft, seatRowState, type SeatOption } from './config-view';
import { canDecrease, canIncrease, decreaseConfirmText, seatsLostOnDecrease } from './mode-count';
import { MODE_ICONS, modeKind } from './mode-kind';
import { ModelPicker } from './ModelPicker';
import { ThinkingPicker } from './ThinkingPicker';
import { CopyButton } from './SlashCard';
import { seatLabel, WORK_STYLES } from './start-view';

interface Props {
  review?: boolean;
  host: string;
  mode?: ModeEntry;
  modes: ModeEntry[];
  options: SeatOption[];
  prompt: string;
  disabled: boolean;
  write: (action: () => Promise<unknown>) => void;
  onGoModes: () => void;
}

export function ScenarioCard({ review, host, mode, modes, options, prompt, disabled, write, onGoModes }: Props) {
  const [reduction, setReduction] = useState<{ next: number; text: string } | null>(null);
  const kind = modeKind(mode?.id ?? (review ? 'builtin-blind' : 'builtin-economy'), '');
  const count = mode?.count;
  const style = WORK_STYLES.find((item) => item.id === mode?.id);
  const changeCount = (delta: number) => {
    if (!count || !mode) return;
    const next = count.value + delta;
    const lost = delta < 0 ? seatsLostOnDecrease(mode, count.role, next) : 0;
    if (lost) setReduction({ next, text: decreaseConfirmText(count.role, next, lost) });
    else write(() => commands.configSetCount(host, mode.id, next));
  };
  return (
    <section className="card scenario-card">
      <header className="scenario-head">
        <span className={`icon-block toned tone-${kind}`}><Icon name={MODE_ICONS[kind]} size={20} /></span>
        <h2>{review ? '找别家挑错' : '派别家干活'}</h2>
        <select className="pill-select work-select" aria-label={review ? '审查方式' : '配合方式'} value={mode?.id ?? ''}
          disabled={disabled || !mode} onChange={({ target: { value } }) => {
            if (value === 'more') onGoModes();
            else write(() => review ? commands.configSetReviewMode(host, value) : commands.configSetDefaultMode(host, value));
          }}>
          {review
            ? modes.filter((item) => !item.builtin || item.id === 'builtin-blind' || item.id === 'builtin-jury').map((item) => <option key={item.id} value={item.id}>{item.name}</option>)
            : WORK_STYLES.map(({ id, label }) => <option key={id} value={id} disabled={!modes.some((m) => m.id === id)}>{label}</option>)}
          {!review && modes.filter((item) => !item.builtin).map((item) => <option key={item.id} value={item.id}>{item.name}</option>)}
          <option value="more">查看全部阵型…</option>
        </select>
        {count && <div className="count-stepper">
          <span className="count-label">
            {review ? `${mode?.stages.flat().length} 个审查位` : mode?.id === 'builtin-economy' ? `验证 × ${count.value}` : `${count.value} 路并行`}
          </span>
          <button className="icon-btn count-btn" aria-label="减少席位" disabled={disabled || !canDecrease(count)} onClick={() => changeCount(-1)}><Icon name="minus" size={14} /></button>
          <button className="icon-btn count-btn" aria-label="增加席位" disabled={disabled || !canIncrease(count)} onClick={() => changeCount(1)}><Icon name="plus" size={14} /></button>
        </div>}
        <p>{mode?.description || style?.hint || (review ? '各模型独立审查同一份材料。' : '')}</p>
      </header>
      <div className="scenario-seats">
        {!mode && <p className="scenario-empty">配好后可在这里选择模型和思考强度。</p>}
        {mode && flowColumns(mode.stages).flatMap(({ seats }) => seats.map(({ node, stage, index }) => {
          const draft = seatDraft(node);
          const state = seatRowState(node);
          const locked = disabled || state.presetFixed;
          const save = (changes: Partial<typeof draft>) => {
            const seat = seatFromDraft({ ...draft, ...changes });
            if (seat) write(() => commands.configSetSeat(host, mode.id, stage, index, seat));
          };
          return (
            <div className="scenario-seat" key={`${stage}:${index}`}>
              <span className="scenario-role">{!review && <b>{stage}</b>}{seatLabel(mode, node.role, stage, index)}</span>
              <ThinkingPicker node={node} disabled={disabled} onChange={(thinking) => save({ thinking })} />
              <ModelPicker value={draft.personKey} options={optionsWithCurrent(options, draft.personKey)}
                placeholder="选择模型" disabled={locked} alert={!!state.invalid} empty={state.missing}
                extra={node.seat ? { key: 'clear', label: '清除人选' } : null}
                onSelect={(key) => key === 'clear' ? write(() => commands.configClearSeat(host, mode.id, stage, index)) : save({ personKey: key })} />
              {state.reason && <p className="cfg-error">{state.reason}</p>}
            </div>
          );
        }))}
      </div>
      <footer className="scenario-footer">
        {prompt ? <><code>{prompt}</code><CopyButton text={prompt} actionLabel="复制口令" primary /></> : <span>配置完成后显示口令</span>}
      </footer>
      {reduction && mode && createPortal(<ConfirmDialog title={reduction.text} confirmLabel="减少" onCancel={() => setReduction(null)} onConfirm={() => {
        const { next } = reduction; setReduction(null);
        write(() => commands.configSetCount(host, mode.id, next));
      }} />, document.body)}
    </section>
  );
}
