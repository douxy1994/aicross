// Windows 使用原生标题栏；页签切换仅隐藏页面，保留正在进行的操作。
import { useCallback, useEffect, useRef, useState } from 'react';
import { commands, isTauri, type HostEntry } from './tauri';
import { useRunList } from './viewer/use-run-list';
import { IS_MACOS } from './lib/os';
import { HostMenu } from './components/common/HostMenu';
import { Icon } from './components/common/Icon';
import { Home } from './viewer/Home';
import { RunViewer } from './viewer/RunViewer';
import { ModesPage } from './config/ModesPage';
import { ResourcesPage } from './config/ResourcesPage';
import { SkillPage } from './config/SkillPage';
import { StartPage } from './config/StartPage';
import { autoUpdateHosts } from './config/skill-view';
import { SettingsDialog } from './config/SettingsDialog';
import { PAGE_TABS, TOOLBOX_TABS, pageTabStorage, readPageTab, writePageTab, readToolboxTab, writeToolboxTab, type PageTab, type ToolboxTab } from './config/page-tabs';
import { onWindowDragDoubleClick, onWindowDragMouseDown } from './lib/window-drag';
import { readHost, writeHost } from './lib/host-select';
import './config/ConfigPages.css';

export function App() {
  // 查看页请求：runId + 递增序号（fix-37-r1 R1-9，同一个 run 再次 open 也
  // 要刷新）。null = 显示导航选中的页。
  const [viewerRequest, setViewerRequest] = useState<{ runId: string; seq: number } | null>(null);
  const [tab, setTab] = useState<PageTab>(() => readPageTab(pageTabStorage()));
  // 顶栏「刷新」：每点一次加一，各页把它放进读取的依赖里重新读取。
  const [refreshKey, setRefreshKey] = useState(0);

  // 主 agent：hosts_list 的结果（null 为还没读到）与当前选中的 id。
  const [hosts, setHosts] = useState<HostEntry[] | null>(null);
  const [hostId, setHostId] = useState('');

  // 模式页「去测试」：跳到资源页并展开该 agent 卡片（seq 每次递增，同一 agent 再点也生效）。
  const [focusAgent, setFocusAgent] = useState<{ agent: string; seq: number } | null>(null);
  // 顶栏「设置」打开的派发设置对话框（TASK-89）。
  const [settingsOpen, setSettingsOpen] = useState(false);

  const [tool, setTool] = useState<ToolboxTab>(() => readToolboxTab(pageTabStorage()));
  const [notice, setNotice] = useState('');
  const history = useRunList(refreshKey);
  const running = history.runs?.filter((item) => item.status === 'running').length ?? 0;
  const openRun = (runId: string) => setViewerRequest({ runId, seq: 0 });

  const selectTab = (next: PageTab) => {
    writeToolboxTab(pageTabStorage(), tool);
    setTab(next);
    writePageTab(pageTabStorage(), next);
  };

  const openTool = (next: ToolboxTab) => {
    selectTab('toolbox');
    setTool(next);
    writeToolboxTab(pageTabStorage(), next);
  };

  const selectHost = (id: string) => {
    setHostId(id);
    writeHost(pageTabStorage(), id);
  };

  /** 读主 agent 列表；当前选中的不在列表里时换成记住的或第一个。探测完、改厂商、刷新后重读。
   *  返回是否读成功（刷新按钮据此显示结果）。 */
  const loadHosts = useCallback(async (): Promise<HostEntry[]> => {
    if (!isTauri) return [];
    try {
      const list = await commands.hostsList();
      setHosts(list);
      setHostId((current) => (list.some((host) => host.id === current) ? current : readHost(pageTabStorage(), list)));
      return list;
    } catch (err) {
      setHosts((current) => current ?? []);
      throw err;
    }
  }, []);
  const refreshHosts = useCallback(() => loadHosts().then(() => true, () => false), [loadHosts]);

  // 顶栏刷新：点了以后图标旋转，直到主 agent 列表与当前页都重读完（最短 400ms），
  // 然后短暂显示「已刷新」或「刷新失败」；进行中再点不重复发起。当前页读完时经
  // onRefreshDone(key, ok) 回报；页面没有回报（如正忙、不在窗口里）时 10 秒后按完成算。
  const [refreshing, setRefreshing] = useState(false);
  const [refreshNote, setRefreshNote] = useState<'' | 'ok' | 'fail'>('');
  const pageWait = useRef<{ key: number; resolve: (ok: boolean) => void } | null>(null);
  const noteTimer = useRef<number | undefined>(undefined);
  const onRefreshDone = useCallback((key: number, ok: boolean) => {
    const wait = pageWait.current;
    if (wait && wait.key === key) {
      pageWait.current = null;
      wait.resolve(ok);
    }
  }, []);

  useEffect(() => { void refreshHosts(); }, [refreshHosts]);

  // 启动时把 aicross 自己装的旧版 skill 更新到内置版本（别人装的由页面提示确认后升级），
  // 更新过就让各页重读一次。
  useEffect(() => {
    if (!isTauri) return;
    void (async () => {
      try {
        const hostsToUpdate = autoUpdateHosts(await commands.skillStatus());
        for (const host of hostsToUpdate) await commands.skillInstall(host, 'global');
        if (hostsToUpdate.length > 0) setRefreshKey((key) => key + 1);
      } catch { /* 更新失败时 skill 页照常显示「需要升级」 */ }
    })();
  }, []);

  const currentHost = hosts?.find((host) => host.id === hostId) ?? null;

  useEffect(() => {
    if (!isTauri) return;
    commands.takePendingOpen()
      .then((runId) => { if (runId) setViewerRequest({ runId, seq: 0 }); })
      .catch(() => {});
    // R1-10：卸载可能早于异步注册完成——disposed 标志在注销完成时补拉销。
    let disposed = false;
    let unlisten: (() => void) | undefined;
    (async () => {
      try {
        const { listen } = await import('@tauri-apps/api/event');
        const fn = await listen<{ runId: string; seq: number }>('open-run-request', (event) => {
          setViewerRequest({ runId: event.payload.runId, seq: event.payload.seq });
        });
        if (disposed) fn();
        else unlisten = fn;
      } catch { /* event bridge unavailable (e.g. browser dev) — ignore */ }
    })();
    return () => { disposed = true; unlisten?.(); };
  }, []);

  // 查看页打开时导航高亮「派发记录」：查看页从那里进、关掉也回那里。
  const navSelected: PageTab = viewerRequest === null ? tab : 'runs';

  useEffect(() => {
    if (viewerRequest === null && tab === 'runs' && refreshKey > 0 && history.loadedKey === refreshKey) {
      onRefreshDone(refreshKey, !history.error);
    }
  }, [viewerRequest, tab, refreshKey, history.loadedKey, history.error, onRefreshDone]);

  const visible = viewerRequest === null;
  const refresh = async () => {
    if (refreshing) return;
    setRefreshing(true);
    setRefreshNote('');
    window.clearTimeout(noteTimer.current);
    const key = refreshKey + 1;
    const page = new Promise<boolean>((resolve) => {
      pageWait.current = { key, resolve };
      window.setTimeout(() => {
        if (pageWait.current?.key === key) {
          pageWait.current = null;
          resolve(false);
        }
      }, 10000);
    });
    setRefreshKey(key);
    const [hostsOk, pageOk] = await Promise.all([
      refreshHosts(),
      page,
      new Promise((resolve) => window.setTimeout(resolve, 400)),
    ]);
    setRefreshing(false);
    setRefreshNote(hostsOk && pageOk ? 'ok' : 'fail');
    noteTimer.current = window.setTimeout(() => setRefreshNote(''), 1500);
  };

  return (
    <>
      <header className="topbar" onMouseDown={IS_MACOS ? onWindowDragMouseDown : undefined} onDoubleClick={IS_MACOS ? onWindowDragDoubleClick : undefined}>
        <span className="topbar-brand">
          <img className="topbar-logo" src="/favicon.png" alt="" width={32} height={32} />
          <span className="topbar-name">AI Cross</span>
        </span>
        <div className="topbar-left">
          {visible && tab === 'toolbox' && (
            <HostMenu hosts={hosts} current={currentHost} onSelect={selectHost} />
          )}
        </div>
        <nav className="segmented topbar-nav" aria-label="页面">
          {PAGE_TABS.map((item) => (
            <button
              key={item.id}
              type="button"
              className={`segmented-item${item.id === navSelected ? ' selected' : ''}`}
              aria-current={item.id === navSelected ? 'page' : undefined}
              onClick={() => {
                setViewerRequest(null);
                selectTab(item.id);
              }}
            >
              {item.label}
              {item.id === 'runs' && running > 0 && <span className="nav-count" aria-label={`${running} 个任务运行中`}>{running}</span>}
            </button>
          ))}
        </nav>
        <div className="topbar-right">
          {refreshNote !== '' && (
            <span className={`topbar-refresh-note${refreshNote === 'fail' ? ' alert' : ''}`} role="status">
              {refreshNote === 'ok' ? '已刷新' : '刷新失败'}
            </span>
          )}
          <button
            type="button"
            className={`icon-btn topbar-refresh${refreshing ? ' spinning' : ''}`}
            title="刷新"
            aria-label="刷新"
            aria-busy={refreshing}
            onClick={() => void refresh()}
          >
            <Icon name="refresh" />
          </button>
          {isTauri && (
            <button
              type="button"
              className="icon-btn"
              title="设置"
              aria-label="设置"
              aria-haspopup="dialog"
              onClick={() => setSettingsOpen(true)}
            >
              <Icon name="sliders" />
            </button>
          )}
        </div>
      </header>
      <main className="app-content">
        {visible && tab === 'toolbox' && (
          <nav className="toolbox-nav segmented" aria-label="高级配置">
            {TOOLBOX_TABS.map(({ id, label }) => (
              <button key={id} className={`segmented-item${id === tool ? ' selected' : ''}`}
                aria-current={id === tool ? 'page' : undefined} onClick={() => openTool(id)}>{label}</button>
            ))}
          </nav>
        )}
        <div className="pane-stack">
          <div hidden={!visible || tab !== 'home'}>
            <StartPage active={visible && tab === 'home'} host={currentHost} hosts={hosts}
              onSelectHost={selectHost} refreshKey={refreshKey} onRefreshDone={onRefreshDone}
              onDetected={loadHosts} onGoModes={() => openTool('modes')} onGoResources={() => openTool('resources')}
              runs={history.runs ?? []} onOpenRun={openRun} onGoRuns={() => selectTab('runs')} />
          </div>
          <div hidden={!visible || tab !== 'runs'}>
            <Home runs={history.runs} error={history.error} onOpenRun={openRun} />
          </div>
          <div hidden={!visible || tab !== 'toolbox' || tool !== 'resources'}>
            <ResourcesPage active={visible && tab === 'toolbox' && tool === 'resources'} host={hostId}
              refreshKey={refreshKey} onRefreshDone={onRefreshDone} onDetected={refreshHosts}
              onGoModes={() => openTool('modes')} focusAgent={focusAgent} />
          </div>
          <div hidden={!visible || tab !== 'toolbox' || tool !== 'skill'}>
            <SkillPage key={hostId} active={visible && tab === 'toolbox' && tool === 'skill'} host={currentHost}
              hostsLoaded={hosts !== null} refreshKey={refreshKey} onRefreshDone={onRefreshDone}
              onGoDetect={() => openTool('resources')} onVendorChanged={refreshHosts} />
          </div>
          <div hidden={!visible || tab !== 'toolbox' || tool !== 'modes'}>
            <ModesPage key={hostId} active={visible && tab === 'toolbox' && tool === 'modes'} host={currentHost}
              hostsLoaded={hosts !== null} refreshKey={refreshKey} onRefreshDone={onRefreshDone}
              onGoDetect={() => openTool('resources')} onGoSkill={() => openTool('skill')}
              onGoTest={(agent) => {
                setFocusAgent((current) => ({ agent, seq: (current?.seq ?? 0) + 1 }));
                openTool('resources');
              }} onVendorChanged={refreshHosts} />
          </div>
        </div>
        {viewerRequest !== null && (
          <RunViewer
            key={viewerRequest.runId}
            runId={viewerRequest.runId}
            refreshSeq={viewerRequest.seq}
            refreshKey={refreshKey}
            onRefreshDone={onRefreshDone}
            onClose={() => {
              setViewerRequest(null);
              selectTab('runs');
            }}
          />
        )}
      </main>
      {settingsOpen && <SettingsDialog onNotice={setNotice} onClose={() => setSettingsOpen(false)} />}
      {notice && <aside className="app-notice" role="status">
        {notice}<button className="icon-btn" aria-label="关闭通知" onClick={() => setNotice('')}><Icon name="close" /></button>
      </aside>}
    </>
  );
}
