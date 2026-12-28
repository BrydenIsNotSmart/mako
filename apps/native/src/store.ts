import { File, Paths } from 'expo-file-system';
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
/** The queue of the music is far too long for the keystore, and written often. It lies in a file of its own. Written next to the old one first, so that there always is a whole one. */
const queue = () => new File(Paths.document, 'music.json');
export const musicPrefs: Prefs = {
  get<T>(k: string, or: T): T { if (k !== 'music.queue') return prefs.get(k, or); try { const f = queue(); return f.exists ? ((JSON.parse(f.textSync()) as T) ?? or) : or; } catch { return or; } },
  set(k, v) { if (k !== 'music.queue') { prefs.set(k, v); return; } try { if (v === null) { const f = queue(); if (f.exists) f.delete(); return; } const f = new File(Paths.document, 'music.new'); f.create({ overwrite: true }); f.writeSync(JSON.stringify(v)); f.moveSync(queue(), { overwrite: true }); } catch { /* no room; it still plays */ } },
};
