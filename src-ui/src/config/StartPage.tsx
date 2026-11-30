import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import { commands, isTauri, type CliLinkStatus, type ConfigSnapshot, type HostEntry, type RunListItem, type SkillStatus, type SlashList } from '../tauri';
import { AgentIcon } from '../components/common/AgentIcon';
import { ConfirmDialog } from '../components/common/ConfirmDialog';
import { Icon } from '../components/common/Icon';
import { formatStartedAt } from '../viewer/run-list';
import { runStatusLabel, runStatusTone } from '../viewer/run-view';
import { modeIsReady, needsFirstDetect, seatOptions } from './config-view';
import { MODE_ICONS, modeKind } from './mode-kind';
import { ScenarioCard } from './ScenarioCard';
import { canUpgradeHere, findHostStatus, hostLocations, staleExternal } from './skill-view';
import { reviewMode, scenarioPrompt, usableCounts, workMode } from './start-view';

interface Props {
  active: boolean;
  host: HostEntry | null;
  hosts: HostEntry[] | null;
  onSelectHost: (id: string) => void;
  refreshKey: number;
  onRefreshDone: (key: number, ok: boolean) => void;
  onDetected: () => Promise<HostEntry[]>;
  onGoModes: () => void;
  onGoResources: () => void;
  runs: RunListItem[];
  onOpenRun: (id: string) => void;
  onGoRuns: () => void;
}

interface HomeData {
  host: string;
  snapshot: ConfigSnapshot;
  skills: SkillStatus;
  slash: SlashList | null;
  cli: CliLinkStatus | null;
}

export function StartPage({ host, hosts, active, refreshKey, onRefreshDone, onDetected, onSelectHost, onGoResources,
  onGoModes, runs, onOpenRun, onGoRuns }: Props) {
  const hostId = host?.id ?? '';
  const [data, setData] = useState<HomeData | null>(null);
  const [loadError, setLoadError] = useState('');
  const [error, setError] = useState('');
  const [result, setResult] = useState<{ synced: number; notes: string[] } | null>(null);
  const [upgrade, setUpgrade] = useState<{ host: string; path: string } | null>(null);
  const [busy, setBusy] = useState('');
  const seq = useRef(0);
  const lock = useRef(false);
  const currentHost = useRef(hostId);
  useEffect(() => { currentHost.current = hostId; }, [hostId]);

  const load = useCallback(async (id: string) => {
    const ticket = ++seq.current;
    try {
      const [snapshot, skills, slash, cli] = await Promise.all([
        commands.configSnapshot(id || null), commands.skillStatus(), id ? commands.slashList(id) : null,
        commands.cliLinkStatus().catch(() => null),
      ]);
      if (ticket === seq.current) { setData({ host: id, snapshot, skills, slash, cli }); setLoadError(''); }
      return true;
    } catch (err) {
      if (ticket === seq.current) setLoadError(String(err));
      return false;
    }
  }, []);
  useEffect(() => {
    if (!active || !isTauri) return;
    let live = true;
    void load(hostId).then((ok) => { if (live) onRefreshDone(refreshKey, ok); });
    return () => { live = false; ++seq.current; };
  }, [active, hostId, load, refreshKey, onRefreshDone]);

  const perform = async (label: string, action: () => Promise<unknown>) => {
    if (lock.current) return;
    lock.current = true;
    setBusy(label); setError('');
    try { await action(); }
    catch (err) { setError(String(err)); }
    finally {
      await load(currentHost.current);
      lock.current = false; setBusy('');
    }
  };
  const setup = async (id: string) => {
    const result = await commands.setupAllHosts(id);
    try {
      const cli = await commands.cliLinkStatus();
      if (cli.needed && !cli.linked) await commands.cliLinkInstall();
    } catch (error) {
      result.notes = [...result.notes, `命令行接入：${String(error)}`];
    }
    setResult(result);
  };
  const scan = () => void perform('扫描中…', async () => {
    setResult(null);
    await commands.resourcesDetect();
    const fresh = await onDetected();
    const target = fresh.find((item) => item.id === hostId) ?? fresh[0];
    if (!target) throw new Error('尚未找到编程软件，请在「本机模型」检查安装路径。');
    onSelectHost(target.id);
    const stale = staleExternal(findHostStatus(await commands.skillStatus(), target.id));
    if (stale && canUpgradeHere(stale)) {
      setUpgrade({ host: target.id, path: stale.path });
      return;
    }
    setBusy('配置中…');
    await setup(target.id);
  });

  const view = data?.host === hostId ? data : null;
  const snapshot = view?.snapshot;
  const resources = snapshot?.resources;
  const options = useMemo(() => seatOptions(resources), [resources]);
  const modes = snapshot?.config.modes ?? [];
  const blind = reviewMode(modes, snapshot?.config.defaultMode ?? '', snapshot?.config.reviewMode);
  const work = workMode(modes, snapshot?.config.defaultMode ?? '');
  const skillHost = findHostStatus(view?.skills, hostId);
  const installed = hostLocations(skillHost).find((location) => location.kind !== 'none');
  const ready = !!(host && resources && !needsFirstDetect(resources) && installed && !staleExternal(skillHost)
    && blind && modeIsReady(blind) && work && modeIsReady(work));
  const { models, vendors } = usableCounts(resources);
  const hostName = host?.name || '本机编程软件';
  const cli = view?.cli;
  return (
    <div className="page"><div className="page-body start-body">
      {(error || loadError) && <p className="cfg-error" role="alert">{error || loadError}</p>}
      <section className={`card home-hero${ready ? ' ready' : ''}`}>
        <span className="hero-mark"><Icon name={ready ? 'check' : 'sparkles'} size={26} /></span>
        <div className="hero-copy">
          <h1>{ready ? `${hostName} 已准备就绪` : '配好你的模型搭档'}</h1>
          <p>{ready ? `在下方调整人选，将口令复制到 ${hostName} 即可开始。` : '扫描本机模型，安装插件和短令，为每个编程软件配好跨厂商搭档。'}</p>
          <div className="hero-badges">
            {resources && <span className="pill">{vendors} 家厂商 · {models} 个模型</span>}
            {result && <span className="pill" title="最近一次全自动配置的结果">已同步 {result.synced} 个软件</span>}
            {installed && <span className="pill">{installed.version ? `插件 v${installed.version.replace(/^v/, '')}` : '插件已安装'}</span>}
            {cli?.needed && (cli.linked !== null
              ? <span className="pill">命令行已接入</span>
              : <button className="btn small" disabled={!isTauri || !!busy} onClick={() => void perform('接入中…', async () => {
                await commands.cliLinkInstall();
              })}>接入命令行</button>)}
          </div>
        </div>
        <button className={`btn${ready ? '' : ' primary'}`} disabled={!isTauri || !!busy || !!upgrade} onClick={scan}>
          <Icon name={ready ? 'refresh' : 'sparkles'} />{busy && busy !== '保存中…' ? busy : ready ? '重新扫描配好' : '一键全自动配好'}
        </button>
      </section>
      {hosts && hosts.length > 0 && (
        <section className="card home-host-strip" aria-label="主 agent">
          <span className="home-host-label">主 agent</span>
          <div className="segmented home-host-pills" role="radiogroup" aria-label="选择主 agent">
            {hosts.map((item) => {
              const selected = item.id === hostId;
              return (
                <button
                  key={item.id}
                  type="button"
                  role="radio"
                  aria-checked={selected}
                  className={`segmented-item${selected ? ' selected' : ''}`}
                  onClick={() => onSelectHost(item.id)}
                >
                  <AgentIcon agent={item.id} size={16} />
                  <span>{item.name || item.id}</span>
                </button>
              );
            })}
          </div>
        </section>
      )}
      {result && result.notes.length > 0 && <details className="card setup-notes" open={result.synced === 0 || undefined}>
        <summary>配置说明（{result.notes.length}）</summary>
        <ul>{result.notes.map((note, i) => <li key={i}>{note}</li>)}</ul>
        <button className="btn" onClick={onGoResources}>查看模型</button>
      </details>}
      <div className="home-scenarios">
        {[{ review: true, mode: blind }, { review: false, mode: work }].map(({ review, mode }) => (
          <ScenarioCard key={`${hostId}:${review}:${mode?.id}`} review={review} host={hostId}
            mode={mode} modes={modes} options={options} disabled={!host || !!busy || !!upgrade}
            prompt={mode && host ? scenarioPrompt(hostId, view?.slash ?? null, mode, review) : ''}
            write={(action) => void perform('保存中…', action)} onGoModes={onGoModes} />
        ))}
      </div>
      {runs.length > 0 && <section className="card recent-runs">
        <header><h2>最近协作记录</h2><button className="btn small" onClick={onGoRuns}>查看全部（{runs.length}）</button></header>
        {runs.slice(0, 3).map((run) => {
          const kind = modeKind('', run.presetName);
          return <button key={run.runId} className="recent-run" onClick={() => onOpenRun(run.runId)}>
            <span className={`icon-block toned tone-${kind}`} title={run.presetName}><Icon name={MODE_ICONS[kind]} size={16} /></span>
            <strong>{run.taskTitle || '未命名任务'}</strong><time dateTime={run.startedAt}>{formatStartedAt(run.startedAt)}</time>
            <span className={`pill${runStatusTone(run.status) === 'pill-alert' ? ' alert' : ''}`}>{runStatusLabel(run.status)}</span>
          </button>;
        })}
      </section>}
      {upgrade && <ConfirmDialog title="升级旧版插件" confirmLabel="备份并升级" onCancel={() => setUpgrade(null)} onConfirm={() => {
        const target = upgrade; setUpgrade(null);
        void perform('配置中…', async () => { await commands.skillUpgrade(target.host, target.path); await setup(target.host); });
      }}>将备份 {upgrade.host} 的旧版插件，再继续配置。其他软件管理的插件保持原状。</ConfirmDialog>}
    </div></div>
  );
}
