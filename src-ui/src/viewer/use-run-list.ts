import { useEffect, useState } from 'react';
import { commands, isTauri, type RunListItem } from '../tauri';

/** 顶栏计数、主页最近记录与完整列表共用一次读取。隐藏窗口暂停轮询。 */
export function useRunList(refreshKey: number) {
  const [runs, setRuns] = useState<RunListItem[] | null>(null);
  const [error, setError] = useState('');
  const [loadedKey, setLoadedKey] = useState(-1);
  useEffect(() => {
    let live = true;
    let pending = false;
    async function read() {
      if (pending) return;
      pending = true;
      try {
        const items = isTauri ? await commands.listRuns() : [];
        if (live) { setRuns(items); setError(''); }
      } catch (err) {
        if (live) { setRuns((old) => old ?? []); setError(String(err)); }
      } finally {
        pending = false;
        if (live) setLoadedKey(refreshKey);
      }
    }
    const whenVisible = () => { if (!document.hidden) void read(); };
    void read();
    const timer = window.setInterval(whenVisible, 5000);
    document.addEventListener('visibilitychange', whenVisible);
    return () => { live = false; window.clearInterval(timer); document.removeEventListener('visibilitychange', whenVisible); };
  }, [refreshKey]);
  return { runs, error, loadedKey };
}
