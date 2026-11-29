import { describe, expect, it } from 'vitest';
import {
  DEFAULT_PAGE_TAB,
  PAGE_TABS,
  PAGE_TAB_STORAGE_KEY,
  TOOLBOX_TABS,
  readToolboxTab,
  readPageTab,
  writePageTab,
  writeToolboxTab,
} from '../page-tabs';

function memoryStorage(initial: Record<string, string> = {}) {
  const data = { ...initial };
  return {
    data,
    getItem: (key: string) => (key in data ? data[key] : null),
    setItem: (key: string, value: string) => { data[key] = value; },
  };
}

const throwing = {
  getItem: () => { throw new Error('denied'); },
  setItem: () => { throw new Error('denied'); },
};

describe('页签', () => {
  it('主页签精确为主页、协作记录、高级配置，首次打开进主页', () => {
    expect(PAGE_TABS).toEqual([
      { id: 'home', label: '主页' },
      { id: 'runs', label: '协作记录' },
      { id: 'toolbox', label: '高级配置' },
    ]);
    expect(DEFAULT_PAGE_TAB).toBe('home');
  });

  it('高级配置子页签精确为本机模型、全部阵型、插件与短令', () => {
    expect(TOOLBOX_TABS).toEqual([
      { id: 'resources', label: '本机模型' },
      { id: 'modes', label: '全部阵型' },
      { id: 'skill', label: '插件与短令' },
    ]);
  });

  it('写入后读回同一页签', () => {
    const storage = memoryStorage();
    writePageTab(storage, 'runs');
    expect(storage.data[PAGE_TAB_STORAGE_KEY]).toBe('runs');
    expect(readPageTab(storage)).toBe('runs');
    writePageTab(storage, 'toolbox');
    expect(readPageTab(storage)).toBe('toolbox');
  });

  it('迁移旧页签并在无效值时回到默认', () => {
    expect(readPageTab(memoryStorage())).toBe('home');
    expect(readPageTab(memoryStorage({ [PAGE_TAB_STORAGE_KEY]: 'start' }))).toBe('home');
    expect(readPageTab(memoryStorage({ [PAGE_TAB_STORAGE_KEY]: 'terminal' }))).toBe('home');
    expect(readPageTab(memoryStorage({ [PAGE_TAB_STORAGE_KEY]: 'resources' }))).toBe('toolbox');
    expect(readPageTab(memoryStorage({ [PAGE_TAB_STORAGE_KEY]: 'modes' }))).toBe('toolbox');
    expect(readPageTab(memoryStorage({ [PAGE_TAB_STORAGE_KEY]: 'skill' }))).toBe('toolbox');
    expect(readPageTab(null)).toBe('home');
  });

  it('记住高级配置子页签，旧主页签值也可迁移', () => {
    const storage = memoryStorage();
    expect(readToolboxTab(storage)).toBe('resources');
    writeToolboxTab(storage, 'modes');
    expect(readToolboxTab(storage)).toBe('modes');
    writeToolboxTab(storage, 'skill');
    expect(readToolboxTab(storage)).toBe('skill');
    expect(readToolboxTab(memoryStorage({ [PAGE_TAB_STORAGE_KEY]: 'modes' }))).toBe('modes');
    expect(readToolboxTab(memoryStorage({ [PAGE_TAB_STORAGE_KEY]: 'runs' }))).toBe('resources');
  });

  it('存储被禁时回默认且读写不向外抛', () => {
    expect(readPageTab(throwing)).toBe('home');
    expect(readToolboxTab(throwing)).toBe('resources');
    expect(() => writePageTab(throwing, 'toolbox')).not.toThrow();
    expect(() => writeToolboxTab(throwing, 'skill')).not.toThrow();
    expect(() => writePageTab(null, 'toolbox')).not.toThrow();
    expect(() => writeToolboxTab(null, 'skill')).not.toThrow();
  });
});
