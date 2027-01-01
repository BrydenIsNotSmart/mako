import { useSyncExternalStore } from 'react';
import { Directory, DownloadTask, File, Paths } from 'expo-file-system';
import { Api, ApiError, bytes, episodeCode, nowS, type Download, type PlaySession } from '@mako/core';
import { prefs } from './store.ts';

/* Videos kept on this phone. The list is a file next to them, so it is there without a server. */

export type KeptKind = 'movie' | 'episode';
export interface Kept {
  /** Its folder */ key: string; /** Which server and person it belongs to */ owner: string; kind: KeptKind; id: number; file?: number; titleId: number; title: string; /** Where an episode belongs and what it is called */ season: number | null; number: number | null; name: string | null; quality: number;
  /** waiting: the server has not been asked yet. making: the server converts it. coming: on its way here. */ step: 'waiting' | 'making' | 'coming' | 'paused' | 'ready' | 'failed'; error: string;
  /** What the server said about it */ d: Download | null; /** How far the server is, 0 to 1 */ made: number; /** Bytes that are here */ got: number; size: number; added: number;
  /** Where somebody stopped, in seconds, and when that was */ position: number; seen: number; over: boolean; /** The server has not heard of it yet */ unsent: boolean; /** Paused because the phone left the Wi-Fi */ wifi?: boolean;
}
export interface Wish { kind: KeptKind; id: number; titleId: number; title: string; season?: number | null; number?: number | null; name?: string | null; file?: number }

const root = new Directory(Paths.document, 'downloads'), index = new File(root, 'list.json'), fresh = () => new File(root, 'list.new');
let all: Kept[] | null = null, mine: Kept[] = [], owner = prefs.get('owner', ''), api: Api | null = null, timer: ReturnType<typeof setInterval> | undefined, busy = false, rest = 0, moving: { key: string; task?: DownloadTask } | null = null;
const ears = new Set<() => void>(), folder = (k: Kept) => new Directory(root, k.key), file = (k: Kept, name: string) => new File(root, k.key, name), video = (k: Kept) => file(k, `video.${k.d?.ext ?? 'mp4'}`);
/** Room that stays free, so that the phone itself keeps working. */
const SPARE = 300e6;

function open(): Kept[] {
  if (all) return all; all = [];
  try { root.create({ intermediates: true, idempotent: true }); const f = index.exists ? index : fresh(); if (f.exists) all = JSON.parse(f.textSync()) as Kept[]; } catch { /* starts over with an empty list */ }
  // What is left of something that was deleted while Mako was being closed.
  try { const known = new Set(all.map((k) => k.key)); for (const x of root.list()) if (x instanceof Directory && !known.has(x.name)) x.delete(); } catch { /* next time */ }
  for (const k of all) if (k.step === 'coming' || k.step === 'paused') { try { k.got = video(k).size; } catch { k.got = 0; } }
  told(); return all;
}
const told = () => { mine = (all ?? []).filter((k) => k.owner === owner); ears.forEach((f) => f()); };
/** Written next to the old one first: a phone that goes off in the middle still has a list. A file that was moved answers to its new name from then on, hence a new one each time. */
const save = () => { try { const f = fresh(); f.create({ overwrite: true, intermediates: true }); f.writeSync(JSON.stringify(all)); f.moveSync(new File(root, 'list.json'), { overwrite: true }); } catch { /* no room; it is still right in memory */ } };
const get = (key: string) => open().find((k) => k.key === key);
function change(key: string, b: Partial<Kept>, keep = true) { all = open().map((k) => (k.key === key ? { ...k, ...b } : k)); if (keep) save(); told(); }

const watch = (f: () => void) => { ears.add(f); return () => { ears.delete(f); }; };
/** What the person who is signed in keeps on this phone. */
export const useKept = () => useSyncExternalStore(watch, () => { open(); return mine; });
export const keptOf = (l: Kept[], kind: KeptKind, id: number) => l.find((k) => k.kind === kind && k.id === id);
export const ready = (l: Kept[]) => l.filter((k) => k.step === 'ready');
export const picture = (k: Kept, wide: boolean) => { try { const f = file(k, wide ? 'wide.jpg' : 'poster.jpg'); return f.exists ? f.uri : null; } catch { return null; } };
export const free = () => { try { return Paths.availableDiskSpace; } catch { return 0; } };

/** Files this large should not use up what somebody pays for by surprise. Whoever starts or resumes one away from the Wi-Fi means it. */
export function onCell(on: boolean) {
  for (const k of open().filter((x) => x.owner === owner)) { if (on && going(k)) { hold(k.key); change(k.key, { wifi: true }); } else if (!on && k.wifi && k.step === 'paused') carryOn(k.key); }
}

let heard = () => {};
/** Somebody is signed in and the server answers. Calls back when the server has heard of what was watched without it. Returns what to call when that ends. */
export function attend(a: Api, user: number, then: () => void) {
  api = a; heard = then; const o = `${a.key}:${user}`; if (o !== owner) { owner = o; prefs.set('owner', o); } open(); told(); rest = 0; void send(); go();
  // The old way may never say that it is closed. What is here stays, and the rest comes the new way.
  const off = a.onMove(() => { rest = 0; void send(); if (moving) stop(moving); go(); });
  return () => { off(); if (api === a) api = null; };
}
export function keep(w: Wish, quality: number) {
  if (keptOf(open().filter((k) => k.owner === owner), w.kind, w.id)) return;
  const k: Kept = { key: `${Date.now().toString(36)}${Math.random().toString(36).slice(2, 6)}`, owner, kind: w.kind, id: w.id, file: w.file, titleId: w.titleId, title: w.title, season: w.season ?? null, number: w.number ?? null, name: w.name ?? null, quality, step: 'waiting', error: '', d: null, made: 0, got: 0, size: 0, added: nowS(), position: 0, seen: 0, over: false, unsent: false };
  all = [...open(), k]; save(); told(); go();
}
export function hold(key: string) { const m = moving; change(key, { step: 'paused', wifi: false }); if (m?.key === key) stop(m); }
export function carryOn(key: string) { const k = get(key); if (!k) return; rest = 0; change(key, { step: k.d ? (k.d.state === 'ready' ? 'coming' : 'making') : 'waiting', error: '', wifi: false }); go(); }
export function drop(key: string) {
  const k = get(key), m = moving; if (!k) return; all = open().filter((x) => x.key !== key); save(); told(); if (m?.key === key) stop(m);
  if (k.d && k.step !== 'ready') void api?.delete(`/downloads/${k.d.id}`).catch(() => {});
  try { folder(k).delete(); } catch { /* swept away the next time Mako starts */ }
}
const stop = (m: NonNullable<typeof moving>) => { try { if (m.task?.state === 'active') m.task.pause(); } catch { /* it just finished */ } };

const going = (k: Kept) => k.owner === owner && (k.step === 'waiting' || k.step === 'making' || k.step === 'coming');
function go() { if (!timer) timer = setInterval(() => void tick(), 1500); void tick(); }
/** Asks the server for what is wanted, looks how far it is, and fetches one after the other. */
async function tick() {
  const a = api; if (!a || !open().some(going)) { clearInterval(timer); timer = undefined; return; }
  if (busy || Date.now() < rest) return; busy = true;
  try {
    const asked = open().filter((k) => going(k) && k.d);
    // A few at a time: the server makes the next one while this one is on its way.
    for (const k of open().filter((x) => going(x) && x.step === 'waiting').slice(0, Math.max(0, 3 - asked.length))) {
      try {
        const d = await a.post<Download>('/downloads', { kind: k.kind, id: k.id, file: k.file, quality: k.quality }), now = get(k.key);
        if (!now) { void a.delete(`/downloads/${d.id}`).catch(() => {}); continue; }
        // The rest of a file only fits what is here if it is the same file.
        if (now.got && (k.quality || now.d?.size !== d.size || now.d.file !== d.file)) { try { video(now).delete(); } catch { /* it was not there */ } now.got = 0; }
        change(k.key, { d, got: now.got, size: d.size, title: d.title, season: d.season, number: d.number, name: d.name, titleId: d.titleId, step: now.step === 'paused' ? 'paused' : d.state === 'ready' ? 'coming' : 'making' });
      } catch (e) { if (!away(e)) change(k.key, { step: 'failed', error: (e as Error).message }); else return; }
    }
    for (const k of open().filter((x) => going(x) && x.step === 'making')) {
      try { const d = await a.get<Download>(`/downloads/${k.d!.id}`); if (get(k.key)?.step !== 'making') continue; if (d.state === 'failed') change(k.key, { step: 'failed', error: d.error || 'The server could not prepare this one.', d: null }); else if (d.state === 'ready') change(k.key, { d, size: d.size, step: 'coming' }); else if (d.progress !== k.made || d.state !== k.d!.state) change(k.key, { d, made: d.progress }, false); }
      // A server that was started again has forgotten what it was making.
      catch (e) { if ((e as ApiError).status === 404) change(k.key, { d: null, made: 0, step: 'waiting' }); else if (away(e)) return; }
    }
    const k = open().find((x) => going(x) && x.step === 'coming'); if (k && !moving) void fetchIt(a, k);
  } finally { busy = false; }
}
/** The server could not be reached, so it is tried again in a while. */
const away = (e: unknown) => { const off = !(e instanceof ApiError) || !e.status || e.status >= 502; if (off) rest = Date.now() + 5000; return off; };
async function fetchIt(a: Api, k: Kept) {
  const d = k.d!, me: NonNullable<typeof moving> = (moving = { key: k.key }), to = video(k), on = () => get(k.key)?.step === 'coming';
  try {
    folder(k).create({ intermediates: true, idempotent: true }); let has = to.exists ? to.size : 0;
    // More than the whole file is not that file: something on the way sent parts of it twice.
    if (d.size && has > d.size) { to.delete(); has = 0; }
    if (free() < d.size - has + SPARE) { change(k.key, { step: 'failed', error: `There is not enough room on this phone. This needs ${bytes(d.size)}.` }); return; }
    const small = async (path: string, name: string) => { const f = file(k, name); if (f.exists && f.size || !on()) return; try { await File.downloadFileAsync(path, f, { headers: a.headers, idempotent: true }); } catch { try { f.delete(); } catch { /* nothing came */ } } };
    const extras = async () => { for (const [i, s] of d.subs.entries()) if (s.url) await small(a.url(s.url), `sub${i}.vtt`); if (d.poster) await small(a.image(d.poster, 400), 'poster.jpg'); const wide = d.still ?? d.backdrop; if (wide) await small(a.image(wide, 780), 'wide.jpg'); };
    await extras(); if (!on()) return;
    if (has < d.size || !d.size) {
      let last = 0; me.task = DownloadTask.fromSavable({ url: a.url(d.url), fileUri: to.uri, isDirectory: false, resumeData: String(has) }, { onProgress: ({ bytesWritten }) => { if (Date.now() - last > 400) { last = Date.now(); change(k.key, { got: bytesWritten }, false); } } });
      const done = await me.task.resumeAsync(); has = to.exists ? to.size : 0; if (!done || !on()) { if (get(k.key)) change(k.key, { got: has }); return; }
      if (d.size && has !== d.size) throw new Error('It is not all here');
    }
    // What did not come the first time gets another chance.
    await extras(); if (!on()) return;
    change(k.key, { step: 'ready', got: has, size: has, made: 1 }); void a.delete(`/downloads/${d.id}`).catch(() => {});
  } catch (e) {
    if (!on()) return; const said = String((e as Error).message);
    if (/HTTP 40[34]/.test(said)) change(k.key, { d: { ...d }, step: 'waiting', got: to.exists ? to.size : 0 });
    else if (/ENOSPC|No space/i.test(said)) change(k.key, { step: 'failed', error: 'There is not enough room on this phone.' });
    else { rest = Date.now() + 5000; change(k.key, { got: to.exists ? to.size : 0 }); }
  } finally { if (moving === me) moving = null; if (Date.now() >= rest) void tick(); }
}

/* Watching */
/** Remembers where somebody is. */
function stopped(key: string, position: number) {
  const k = get(key); if (!k || position < 1) return; const long = k.d?.duration ?? 0;
  change(key, { position, seen: nowS(), over: position >= (k.d?.over ?? long * 0.92), unsent: true });
}
/** Tells the server what was watched without it. */
export async function send() {
  const a = api, l = open().filter((k) => k.owner === owner && k.unsent); if (!a || !l.length) return;
  try { await a.post('/progress', l.map((k) => ({ kind: k.kind, id: k.id, position: k.position, duration: k.d?.duration ?? 0, at: Math.floor(k.seen) }))); for (const k of l) if (get(k.key)?.seen === k.seen) change(k.key, { unsent: false }); heard(); } catch { /* the next time the server is there */ }
}
/** Answers the player in place of a server, with what is on this phone. */
export class Shelf extends Api {
  private k: () => Kept | undefined;
  constructor(key: string) { super({ base: '', key: `kept:${key}`, device: '', platform: 'phone' }); this.k = () => get(key); }
  override url(path: string) { return path; }
  override async call<R>(method: string, path: string, body?: unknown): Promise<R> {
    const k = this.k(), b = (body ?? {}) as { start?: number; position?: number }; if (!k?.d) throw new ApiError('This video is not on this phone any more.', 404);
    if (path === '/play') return session(k, b.start) as R;
    if (method === 'POST' && path.startsWith('/play/') && b.position) stopped(k.key, b.position);
    return {} as R;
  }
}
/** The next episode that is here too. */
export const after = (k: Kept) => (k.kind !== 'episode' ? undefined : ready(mine).filter((x) => x.kind === 'episode' && x.titleId === k.titleId && (x.season! - k.season! || x.number! - k.number!) > 0).sort((a, b) => a.season! - b.season! || a.number! - b.number!)[0]);
export const lineOf = (k: Pick<Kept, 'season' | 'number' | 'name'>) => (k.season === null || k.number === null ? '' : `${episodeCode({ season: k.season, number: k.number })}${k.name ? ` · ${k.name}` : ''}`);
function session(k: Kept, start?: number): PlaySession {
  const d = k.d!, n = after(k);
  return { id: k.key, mode: 'direct', url: video(k).uri, hls: false, offset: 0, start: start ?? (k.over ? 0 : k.position), duration: d.duration, title: k.title, subtitle: k.kind === 'episode' ? lineOf(k) : d.year ? String(d.year) : '', titleId: k.titleId, audio: [], audioIndex: null,
    subs: d.subs.flatMap((s, i) => { const f = file(k, `sub${i}.vtt`); return f.exists ? [{ ...s, default: !!s.default, text: true, url: f.uri }] : []; }), markers: d.markers, chapters: d.chapters, height: k.quality, next: n ? { id: n.id, season: n.season, number: n.number, name: n.name || `Episode ${n.number}`, still: picture(n, true) } : null, previews: null };
}
