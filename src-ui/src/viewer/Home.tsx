// Home.tsx — 「派发记录」页（TASK-40；fix-49、fix-51-r1 改为工具行分段筛选 + 数字条 + 白卡表格：
// 时间 / 模式 / 任务 / 状态）。点一行进入查看页，查看页「返回」回到这里。数据经 list_runs 只读 run 摘要，
// 不派发、不改文件。

import { useState } from 'react';
import type { RunListItem } from '../tauri';
import { runStatusLabel, runStatusTone } from './run-view';
import {
  RUN_FILTERS,
  filterRuns,
  formatStartedAt,
  homeEmptyText,
  runRowCells,
  runsOverview,
  type RunFilter,
} from './run-list';
import { MODE_ICONS, modeKind } from '../config/mode-kind';
import { Icon } from '../components/common/Icon';
import { PageHeader } from '../components/common/PageHeader';
import { StatCards } from '../components/common/StatCards';
import './Home.css';

interface Props {
  runs: RunListItem[] | null;
  error: string;
  onOpenRun: (runId: string) => void;
}

export function Home({ runs, error, onOpenRun }: Props) {
  const [filter, setFilter] = useState<RunFilter>('all');
  const items = runs ?? [];
  const shown = filterRuns(items, filter);

  return (
    <div className="page">
      <PageHeader
        left={items.length > 0 && (
          <div className="segmented" role="tablist" aria-label="按状态筛选">
            {RUN_FILTERS.map((option) => (
              <button
                key={option.id}
                type="button"
                role="tab"
                aria-selected={filter === option.id}
                className={`segmented-item${filter === option.id ? ' selected' : ''}`}
                onClick={() => setFilter(option.id)}
              >
                {option.label}
              </button>
            ))}
          </div>
        )}
      />
      <div className="page-body">
        {error && <p className="cfg-error" role="alert">{error}</p>}
        {runs === null ? (
          <div className="home-empty">读取中…</div>
        ) : items.length === 0 ? (
          <div className="home-empty">
            <p>{homeEmptyText()}</p>
          </div>
        ) : (
          <>
            <StatCards items={runsOverview(items)} />
            <section className="card home-card">
              <table className="home-table">
                <thead>
                  <tr>
                    <th className="home-col-time">时间</th>
                    <th className="home-col-mode">模式</th>
                    <th>任务</th>
                    <th className="home-col-status">状态</th>
                  </tr>
                </thead>
                <tbody>
                  {shown.map((item) => {
                    const tone = runStatusTone(item.status);
                    const cells = runRowCells(item);
                    const kind = modeKind('', item.presetName);
                    return (
                      <tr
                        key={item.runId}
                        tabIndex={0}
                        onClick={() => onOpenRun(item.runId)}
                        onKeyDown={(event) => {
                          if (event.key === 'Enter' || event.key === ' ') {
                            event.preventDefault();
                            onOpenRun(item.runId);
                          }
                        }}
                      >
                        <td className="home-col-time">{formatStartedAt(item.startedAt)}</td>
                        <td className="home-col-mode">
                          <span className={`home-mode tone-${kind}`} title={cells.mode}>
                            <Icon name={MODE_ICONS[kind]} size={14} />
                            <span className="home-mode-name">{cells.mode}</span>
                          </span>
                        </td>
                        <td className="home-col-task" title={cells.task}>{cells.task || '—'}</td>
                        <td className="home-col-status">
                          <span className={`pill${tone === 'pill-alert' ? ' alert' : ''}`}>{runStatusLabel(item.status)}</span>
                        </td>
                      </tr>
                    );
                  })}
                </tbody>
              </table>
              {shown.length === 0 && <p className="home-filter-empty">无记录</p>}
            </section>
          </>
        )}
      </div>
    </div>
  );
}
