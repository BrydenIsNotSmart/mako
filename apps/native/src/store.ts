import * as SecureStore from 'expo-secure-store';
import type { Prefs, Style } from '@mako/core';

const read = <T,>(k: string): T | null => { try { const v = SecureStore.getItem(k); return v ? JSON.parse(v) : null; } catch { return null; } };
const write = (k: string, v: unknown) => { try { if (v === null) void SecureStore.deleteItemAsync(k); else SecureStore.setItem(k, JSON.stringify(v)); } catch { /* a locked keystore must not stop playback */ } };

export interface Saved { id: string; name: string; addresses: string[]; token: string | null; /** Known before the server answers, so the app opens in it */ look?: Partial<Style> | null }
export const saved = { get: () => read<Saved>('server'), set: (s: Saved | null) => write('server', s) };
let all: Record<string, unknown> | null = null;
export const prefs: Prefs = {
  get<T>(k: string, or: T): T { all ??= read<Record<string, unknown>>('prefs') ?? {}; return k in all ? (all[k] as T) : or; },
  set(k, v) { all = { ...(all ?? read<Record<string, unknown>>('prefs') ?? {}), [k]: v }; write('prefs', all); },
};
