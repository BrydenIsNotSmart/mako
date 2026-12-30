import type { Prefs, Style } from '@mako/core';

const read = <T,>(k: string): T | null => { try { const v = localStorage.getItem(`mako.tv.${k}`); return v ? JSON.parse(v) : null; } catch { return null; } };
const write = (k: string, v: unknown) => { try { if (v === null) localStorage.removeItem(`mako.tv.${k}`); else localStorage.setItem(`mako.tv.${k}`, JSON.stringify(v)); } catch { /* full, or not allowed; it still plays */ } };
export interface Saved { id: string; name: string; addresses: string[]; token: string | null; look?: Partial<Style> | null }
export const saved = { get: () => read<Saved>('server'), set: (s: Saved | null) => write('server', s) };
let all: Record<string, unknown> | null = null;
export const prefs: Prefs = {
  get<T>(k: string, or: T): T { all ??= read<Record<string, unknown>>('prefs') ?? {}; return k in all ? (all[k] as T) : or; },
  set(k, v) { all = { ...(all ?? read<Record<string, unknown>>('prefs') ?? {}), [k]: v }; write('prefs', all); },
};
export const musicPrefs: Prefs = { get: (k, or) => (k === 'music.queue' ? read<typeof or>(k) ?? or : prefs.get(k, or)), set: (k, v) => (k === 'music.queue' ? write(k, v) : prefs.set(k, v)) };
