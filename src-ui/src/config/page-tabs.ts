export const PAGE_TABS = [
  { id: 'home', label: '主页' },
  { id: 'runs', label: '协作记录' },
  { id: 'toolbox', label: '高级配置' },
] as const;

export const TOOLBOX_TABS = [
  { id: 'resources', label: '本机模型' },
  { id: 'modes', label: '全部阵型' },
  { id: 'skill', label: '插件与短令' },
] as const;

export type PageTab = typeof PAGE_TABS[number]['id'];
export type ToolboxTab = typeof TOOLBOX_TABS[number]['id'];
export const DEFAULT_PAGE_TAB: PageTab = 'home';
export const PAGE_TAB_STORAGE_KEY = 'aicross.page-tab';
const TOOLBOX_KEY = 'aicross.toolbox-tab';
type TabStorage = Pick<Storage, 'getItem' | 'setItem'>;

export function pageTabStorage(): TabStorage | null {
  try { return typeof window === 'undefined' ? null : window.localStorage; }
  catch { return null; }
}

function read(storage: TabStorage | null, key: string) {
  try { return storage?.getItem(key); }
  catch { return null; }
}

function write(storage: TabStorage | null, key: string, value: string) {
  try { storage?.setItem(key, value); } catch { /* 存储受限时本次导航仍可使用。 */ }
}

function isToolboxTab(value: unknown): value is ToolboxTab {
  return TOOLBOX_TABS.some(({ id }) => id === value);
}

export function readPageTab(storage: TabStorage | null): PageTab {
  const value = read(storage, PAGE_TAB_STORAGE_KEY);
  if (isToolboxTab(value)) return 'toolbox';
  return PAGE_TABS.find(({ id }) => id === value)?.id ?? DEFAULT_PAGE_TAB;
}

export function readToolboxTab(storage: TabStorage | null): ToolboxTab {
  const legacy = read(storage, PAGE_TAB_STORAGE_KEY);
  const value = isToolboxTab(legacy) ? legacy : read(storage, TOOLBOX_KEY);
  return isToolboxTab(value) ? value : 'resources';
}

export function writePageTab(storage: TabStorage | null, tab: PageTab) {
  write(storage, PAGE_TAB_STORAGE_KEY, tab);
}

export function writeToolboxTab(storage: TabStorage | null, tab: ToolboxTab) {
  write(storage, TOOLBOX_KEY, tab);
}
