import { createContext, useContext, useEffect, useMemo, useRef, useSyncExternalStore } from 'react';
import { keepPreviousData, useInfiniteQuery, useQueryClient } from '@tanstack/react-query';
import { ApiError, query, type Api } from './api.ts';
import { useApi, useGet } from './hooks.ts';
import type { Prefs } from './playback.ts';

/* ---------- What the server says ---------- */

export interface Artist { id: number; name: string; image: string | null; hue: number | null; albums: number; liked: boolean }
export interface Album { id: number; title: string; artist: string; artistId: number; year: number | null; cover: string | null; hue: number | null; kind: 'album' | 'ep' | 'single' | 'live' | 'compilation' | ''; songs: number; liked: boolean }
export interface Track {
  id: number; title: string; /** Everybody on it, as the file says it */ artist: string; /** Null when that artist has no page of their own */ artistId: number | null; album: string; albumId: number; /** Whoever the album is by */ by: string; cover: string | null; hue: number | null; disc: number; number: number; duration: number;
  format: string; kbps: number; rate: number; bits: number; /** Decibels to add, so that all songs are about as loud */ gain: number; explicit: boolean; liked: boolean; plays: number; /** Its place in a playlist */ entry: number | null;
}
export interface ArtistPage extends Artist { bio: string; discography: Album[]; appears: Album[]; similar: Artist[]; popular: Track[]; songs: number; duration: number; /** Where Discover has them, to ask for more */ find?: string }
export interface AlbumPage extends Album { genres: string[]; label: string; added: number; duration: number; tracks: Track[]; more: Album[]; path?: string }
export interface Mix { from: string; title: string; note: string; image: string | null; hue: number | null }
export type MusicRow = { id: string; title: string } & ({ kind: 'album'; items: Album[] } | { kind: 'artist'; items: Artist[] } | { kind: 'track'; items: Track[] } | { kind: 'mix'; items: Mix[] });
export interface Genre { name: string; albums: number; cover: string | null; hue: number | null }
export interface MusicFront { counts: { artists: number; albums: number; tracks: number }; rows: MusicRow[]; genres: Genre[] }
export interface MusicList { id: number; name: string; shared: boolean; updated: number; mine: boolean; by: string; songs: number; duration: number; art: string[] }
export interface MusicListPage extends MusicList { tracks: Track[] }
export interface Lyrics { lines: { at: number | null; text: string }[]; synced: boolean; from: string }
export interface MusicHits { artists: Artist[]; albums: Album[]; tracks: Track[] }
export interface MusicPage<T> { total: number; items: T[]; letters: [string, number][]; genres?: string[]; decades?: number[]; duration?: number }
export interface MusicBrowse { sort?: string; genre?: string; liked?: boolean; decade?: number; /** Only this library */ library?: number }

/* ---------- Words ---------- */

/** "Album · 1997". */
export const albumLine = (a: Album, by = true) => [by ? a.artist : a.kind === 'ep' ? 'EP' : a.kind === 'single' ? 'Single' : a.kind === 'live' ? 'Live' : a.kind === 'compilation' ? 'Compilation' : '', a.year].filter(Boolean).join(' · ');
const FORMATS: Record<string, string> = { mp3: 'MP3', flac: 'FLAC', aac: 'AAC', adts: 'AAC', alac: 'Apple Lossless', opus: 'Opus', vorbis: 'Ogg Vorbis', wav: 'WAV', wma: 'WMA' };
/** "FLAC 24-bit, 96 kHz" or "MP3, 320 kbps". */
export function soundOf(t: Track): string {
  const f = FORMATS[t.format] ?? t.format.split('-')[0].toUpperCase(), whole = t.bits > 0;
  return whole ? `${f} ${t.bits}-bit, ${Math.round(t.rate / 100) / 10} kHz` : `${f}, ${t.kbps} kbps`;
}
/** Which line is sung at a moment, -1 before the first. */
export function lineAt(l: Lyrics, t: number): number { if (!l.synced) return -1; let a = 0, b = l.lines.length; while (a < b) { const m = (a + b) >> 1; if ((l.lines[m].at ?? 0) <= t + 0.15) a = m + 1; else b = m; } return a - 1; }
export const SOUND_QUALITIES: [number, string][] = [[0, 'Original'], [320, 'High, 320 kbps'], [192, 'Medium, 192 kbps'], [128, 'Low, 128 kbps']];
/** The parts of an album that came on several discs. One part when it did not. */
export function discs(t: Track[]): { disc: number; tracks: Track[] }[] { const out: { disc: number; tracks: Track[] }[] = []; for (const x of t) { const l = out[out.length - 1]; if (l?.disc === x.disc) l.tracks.push(x); else out.push({ disc: x.disc, tracks: [x] }); } return out; }

/* ---------- The player ---------- */

/** One song as whatever makes the sound gets it. `n` is new for every time a song is handed over. */
export interface Song { n: number; url: string; /** 0 to 1, to make up for how loud it is */ level: number; /** mp3, flac and so on, as it is sent */ format: string; title: string; artist: string; album: string; art: string | null; duration: number }
/** What makes the sound on a platform. It is told what comes next, so that it can have it ready and go on without a gap. */
export interface Deck { load(now: Song, next: Song | null, start: number, play: boolean): void; next(song: Song | null): void; play(): void; pause(): void; seek(t: number): void; stop(): void }
export interface DeckEvents {
  time(position: number): void; playing(): void; paused(): void; waiting(): void; /** It went on to the next by itself. */ moved(n: number): void; /** The last thing it had is over. */ ended(): void; failed(n: number): void;
  /** Buttons outside of the app: a headset, the keyboard, the lock screen. */ order(what: 'play' | 'pause' | 'toggle' | 'next' | 'previous' | 'stop'): void;
}
export interface Queued { /** Stays with this place in the queue, also when the same song is in it twice */ uid: number; track: Track; /** Put there by Mako when the queue ran out */ added?: boolean }
export type Repeat = 'off' | 'all' | 'one';
export interface MusicState {
  status: 'idle' | 'loading' | 'playing' | 'paused'; queue: Queued[]; index: number; /** What was started: an album, a playlist, a mix */ title: string; from: string; shuffle: boolean; repeat: Repeat; error: string;
  /** When the music goes off: a moment, or once this song is over */ sleep: number | 'song' | null; /** Keeps going with music like it once the queue is over */ more: boolean; /** What people liked since their pages were loaded, by kind and number */ likes: Record<string, boolean>;
}
const NOTHING = { status: 'idle', queue: [], index: -1, title: '', from: '', error: '' } as const;
const EXT: Record<string, string> = { mp3: 'mp3', flac: 'flac', aac: 'm4a', alac: 'm4a', adts: 'aac', opus: 'ogg', vorbis: 'ogg', wav: 'wav', wma: 'wma' };
interface Kept { queue: Queued[]; index: number; position: number; title: string; from: string; shuffle: boolean; repeat: Repeat; back: number[] }

/** Plays music: what is on, what comes next, and telling the server about it. The same on every platform; only the deck differs. */
export class MusicPlayer implements DeckEvents {
  state: MusicState; position = 0; deck!: Deck;
  private api: Api; private prefs: Prefs; /** Formats this device plays by itself */ private can: string[];
  private ears = new Set<() => void>(); private clocks = new Set<() => void>();
  private key: { id: string; limit: number } | null = null; private asking: Promise<void> | null = null;
  private run = 0; private count = 0; private uids = 0; private now: (Song & { uid: number; kbps: number }) | null = null; private ahead: (Song & { uid: number; kbps: number }) | null = null;
  private tries = 0; private skips = 0; private told = 0; private kept = 0; private loading = false; private more = 0; /** The order before it was shuffled */ private back: number[] = [];
  private clock?: ReturnType<typeof setTimeout>;
  constructor(api: Api, can: string[], prefs: Prefs) {
    this.api = api; this.can = can; this.prefs = prefs; this.state = { ...NOTHING, queue: [], shuffle: false, repeat: 'off', sleep: null, more: prefs.get('music.more', true), likes: {} };
    const k = prefs.get<Kept | null>('music.queue', null);
    if (k?.queue?.length && k.queue[k.index]) { this.uids = Math.max(...k.queue.map((q) => q.uid)); this.back = k.back ?? []; this.position = k.position; this.state = { ...this.state, status: 'paused', queue: k.queue, index: k.index, title: k.title, from: k.from, shuffle: k.shuffle, repeat: k.repeat }; }
    api.onMove?.(() => { this.key = null; if (this.now) void this.prepare(); });
  }
  subscribe = (f: () => void) => { this.ears.add(f); return () => { this.ears.delete(f); }; }; snapshot = () => this.state;
  onClock = (f: () => void) => { this.clocks.add(f); return () => { this.clocks.delete(f); }; }; atClock = () => this.position;
  private set(p: Partial<MusicState>) { this.state = { ...this.state, ...p }; for (const f of [...this.ears]) f(); }
  private at(t: number) { this.position = t; for (const f of [...this.clocks]) f(); }
  get track(): Track | null { return this.state.queue[this.state.index]?.track ?? null; }
  get duration() { return this.track?.duration ?? 0; }

  /* What to play */

  /** Plays what is behind something: `album:3`, `artist:3`, `liked`, `radio-track:3`. With `at`, it begins with that song. */
  async start(from: string, o: { shuffle?: boolean; at?: number; title?: string } = {}) {
    const run = ++this.run; const r = await this.api.get<{ title: string; tracks: Track[] }>(`/music/queue${query({ from, shuffle: o.shuffle && o.at === undefined })}`); if (run !== this.run) return;
    this.playList(r.tracks, { from, title: o.title ?? r.title, shuffle: o.shuffle, at: o.at === undefined ? undefined : Math.max(0, r.tracks.findIndex((t) => t.id === o.at)) });
  }
  /** Plays these songs, beginning with the one at `at`. */
  playList(tracks: Track[], o: { from?: string; title?: string; shuffle?: boolean; at?: number } = {}) {
    if (!tracks.length) return; let queue = tracks.map((track) => ({ uid: ++this.uids, track })), index = o.at ?? 0; this.back = [];
    if (o.shuffle) { this.back = queue.map((q) => q.uid); const first = o.at === undefined ? undefined : queue.splice(index, 1); queue = [...(first ?? []), ...mixed(queue)]; index = 0; }
    this.skips = this.tries = 0; this.set({ queue, index, title: o.title ?? '', from: o.from ?? '', shuffle: !!o.shuffle, error: '' }); void this.go(0, true);
  }
  /** Puts songs right after this one, or at the end. Starts them when nothing is on. */
  async add(what: Track[] | string, where: 'next' | 'end') {
    const tracks = typeof what === 'string' ? (await this.api.get<{ tracks: Track[] }>(`/music/queue${query({ from: what })}`)).tracks : what, s = this.state;
    if (!s.queue.length) { this.playList(tracks); return tracks.length; }
    // What Mako added by itself waits behind what somebody asked for.
    const own = s.queue.findIndex((q, i) => i > s.index && q.added), queue = [...s.queue]; queue.splice(where === 'next' ? s.index + 1 : own < 0 ? queue.length : own, 0, ...tracks.map((track) => ({ uid: ++this.uids, track })));
    this.set({ queue }); this.changed(); return tracks.length;
  }
  jump(i: number) { if (!this.state.queue[i]) return; this.skips = this.tries = 0; this.set({ index: i }); void this.go(0, true); }
  remove(i: number) {
    const s = this.state; if (!s.queue[i]) return; const queue = s.queue.filter((_, n) => n !== i);
    if (!queue.length) { this.clear(); return; }
    const on = i === s.index, index = i < s.index || s.index >= queue.length ? s.index - 1 : s.index; this.set({ queue, index }); if (on) void this.go(0, s.status === 'playing' || s.status === 'loading'); else this.changed();
  }
  move(from: number, to: number) {
    const s = this.state, queue = [...s.queue], uid = queue[s.index]?.uid; if (!queue[from] || to < 0 || to >= queue.length || from === to) return;
    queue.splice(to, 0, ...queue.splice(from, 1).map((q) => ({ ...q, added: undefined }))); this.set({ queue, index: queue.findIndex((q) => q.uid === uid) }); this.changed();
  }
  /** Only what is still to come goes. */
  clearNext() { const s = this.state; this.set({ queue: s.queue.slice(0, s.index + 1) }); this.changed(); }
  clear() { this.run++; const k = this.key; this.now = this.ahead = null; this.deck?.stop(); clearTimeout(this.clock); this.set({ ...NOTHING, queue: [], shuffle: false, sleep: null }); this.at(0); this.prefs.set('music.queue', null); this.key = null; if (k) void this.api.delete(`/music/play/${k.id}`).catch(() => {}); }

  /** Somebody else may be next: what this one liked goes too. */
  leave() { this.clear(); this.set({ likes: {} }); }

  /* Buttons */

  toggle() { if (this.state.status === 'playing' || this.state.status === 'loading') this.pause(); else this.play(); }
  play() { if (!this.track) return; if (!this.now) { void this.go(this.position, true); return; } this.set({ status: 'playing', error: '' }); this.deck.play(); }
  pause() { if (this.state.status === 'idle') return; this.loading = false; if (this.now) this.deck.pause(); else this.run++; if (this.state.status !== 'paused') { this.set({ status: 'paused' }); this.keep(); void this.tell(); } }
  next() { const i = this.after(true); if (i !== null) { this.jump(i); return; } if (this.state.more && this.track) void this.extend().then((n) => { if (n) this.jump(this.state.index + 1); }); }
  previous() { const s = this.state; if (this.position > 4 || (s.index === 0 && s.repeat !== 'all')) this.seek(0); else this.jump(s.index > 0 ? s.index - 1 : s.queue.length - 1); }
  seek(t: number) { t = Math.max(0, Math.min(t, this.duration - 0.5)); this.at(t); if (this.now) { this.deck.seek(t); void this.tell(); } }
  skip(by: number) { this.seek(this.position + by); }
  order(what: 'play' | 'pause' | 'toggle' | 'next' | 'previous' | 'stop') { if (what === 'stop') this.pause(); else this[what](); }
  setRepeat(repeat: Repeat) { this.set({ repeat }); this.changed(); }
  cycleRepeat() { const r = this.state.repeat; this.setRepeat(r === 'off' ? 'all' : r === 'all' ? 'one' : 'off'); }
  setShuffle(on: boolean) {
    const s = this.state, now = s.queue[s.index]; if (!now) return;
    if (on) { this.back = s.queue.map((q) => q.uid); this.set({ shuffle: true, queue: [now, ...mixed(s.queue.filter((q) => q !== now))], index: 0 }); }
    else { const at = new Map(this.back.map((u, i) => [u, i])), queue = [...s.queue].sort((a, b) => (at.get(a.uid) ?? 1e9) - (at.get(b.uid) ?? 1e9)); this.set({ shuffle: false, queue, index: queue.indexOf(now) }); }
    this.changed();
  }
  setMore(more: boolean) { this.prefs.set('music.more', more); this.set({ more, queue: more ? this.state.queue : this.state.queue.filter((q, i) => !q.added || i <= this.state.index) }); this.changed(); }
  /** Minutes from now, `song` for the end of this one, null for never. */
  setSleep(s: number | 'song' | null) { this.set({ sleep: typeof s === 'number' ? Date.now() + s * 60_000 : s }); this.timer(); this.changed(); }
  private timer() { clearTimeout(this.clock); const s = this.state.sleep; if (typeof s === 'number') this.clock = setTimeout(() => this.drowse(), Math.max(0, s - Date.now())); }
  /** Also looked at with the clock of the music, because a phone in a pocket stops all others. */
  private drowse() { const s = this.state.sleep; if (typeof s === 'number' && Date.now() >= s - 50) { this.set({ sleep: null }); clearTimeout(this.clock); this.pause(); } }
  get quality() { return this.prefs.get('music.quality', 0); }
  setQuality(q: number) { this.prefs.set('music.quality', q); if (this.now) void this.go(this.position, this.state.status === 'playing'); }
  get level() { return this.prefs.get('music.level', true); }
  setLevel(on: boolean) { this.prefs.set('music.level', on); if (this.now) void this.go(this.position, this.state.status === 'playing'); }

  async like(kind: 'track' | 'album' | 'artist', id: number, on: boolean) {
    const k = `${kind}:${id}`, was = this.state.likes[k]; this.set({ likes: { ...this.state.likes, [k]: on } });
    try { await this.api.post('/music/like', { kind, id, on }); } catch (e) { const likes = { ...this.state.likes }; if (was === undefined) delete likes[k]; else likes[k] = was; this.set({ likes }); throw e; }
  }

  /* Behind the buttons */

  /** The place of what comes next. `asked` is for the button, which also gets past a song on repeat. */
  private after(asked = false): number | null { const s = this.state; if (s.repeat === 'one' && !asked) return s.index; return s.index + 1 < s.queue.length ? s.index + 1 : s.repeat === 'all' && s.queue.length ? 0 : null; }
  private async open() { if (this.key) return; this.asking ??= this.api.post<{ key: string; limit: number }>('/music/play').then((r) => { this.key = { id: r.key, limit: r.limit }; }).finally(() => { this.asking = null; }); await this.asking; }
  private song(q: Queued): Song & { uid: number; kbps: number } {
    const t = q.track, k = this.key!, able = this.can.includes(t.format); let kbps = able ? 0 : 320; const most = Math.min(this.quality || 9999, k.limit || 9999); if (most < 9999 && (!able || t.kbps > most * 1.15)) kbps = Math.min(320, most);
    // The server has these steps. Named as they are, two devices share one copy.
    if (kbps) kbps = [320, 192, 128].find((x) => x <= kbps) ?? 96;
    const ext = kbps ? 'mp3' : EXT[t.format] ?? 'bin';
    return { n: ++this.count, uid: q.uid, kbps, url: this.api.url(`/api/music/stream/${k.id}/${t.id}${kbps ? `-${kbps}` : ''}.${ext}`), level: this.level ? Math.min(1, 10 ** (t.gain / 20)) : 1, format: kbps ? 'mp3' : t.format, title: t.title, artist: t.artist, album: t.album, art: t.cover ? this.api.image(t.cover, 780) : null, duration: t.duration };
  }
  private async go(start: number, play: boolean) {
    const run = ++this.run; this.loading = true; this.at(start); this.set({ status: play ? 'loading' : 'paused' });
    try { await this.open(); } catch (e) { if (run === this.run) { this.now = null; this.set({ status: 'paused', error: (e as Error).message }); } return; }
    const q = this.state.queue[this.state.index]; if (run !== this.run || !q) return;
    this.now = this.song(q); const n = this.after(); this.ahead = n === null || this.state.sleep === 'song' ? null : this.song(this.state.queue[n]);
    this.deck.load(this.now, this.ahead, start, (this.state.status as string) !== 'paused'); this.keep(); void this.tell(); void this.lookAhead();
  }
  /** The queue is another one now, so what the deck has ready may be the wrong thing. */
  private changed() { void this.prepare(); this.keep(); void this.lookAhead(); }
  private async prepare() {
    if (!this.now) return; try { await this.open(); } catch { return; } if (!this.now) return;
    const n = this.after(), q = n === null || this.state.sleep === 'song' ? null : this.state.queue[n]; if (q && this.ahead?.uid === q.uid && this.ahead.url.includes(this.key!.id)) return; if (!q && !this.ahead) return;
    this.ahead = q ? this.song(q) : null; this.deck.next(this.ahead);
  }
  /** On the last song, there is time to find what could follow it. */
  private async lookAhead() { const s = this.state; if (s.more && s.repeat === 'off' && s.index === s.queue.length - 1) await this.extend(); }
  private async extend(): Promise<number> {
    const t = this.track, run = ++this.more; if (!t) return 0;
    const r = await this.api.get<{ tracks: Track[] }>(`/music/queue${query({ from: `radio-track:${t.id}` })}`).catch(() => null); if (!r || run !== this.more || this.track?.id !== t.id || !this.state.more) return 0;
    const had = new Set(this.state.queue.slice(-200).map((q) => q.track.id)), new_ = r.tracks.filter((x) => !had.has(x.id)).slice(0, 25); if (!new_.length) return 0;
    this.set({ queue: [...this.state.queue, ...new_.map((track) => ({ uid: ++this.uids, track, added: true }))] }); void this.prepare(); return new_.length;
  }
  /** Says what plays, so the server knows what was listened to and can show it to the owner. */
  private async tell() {
    const n = this.now, k = this.key, t = this.track; if (!n || !k || !t) return; this.told = Date.now();
    try { const r = await this.api.post<{ again: boolean }>(`/music/play/${k.id}`, { id: t.id, position: this.position, paused: this.state.status !== 'playing', kbps: n.kbps }); if (r.again && this.key === k) { this.key = null; void this.prepare(); } }
    catch (e) { if (!(e instanceof ApiError)) return; if (e.status === 410 && this.key === k) { this.key = null; void this.prepare(); } else if (e.status === 403) { this.pause(); this.set({ error: e.message }); } }
  }
  /** For when the app closes: the queue is kept, and this is what the server should still hear. */
  lastWord(): { path: string; body: { id: number; position: number; paused: true; kbps: number; bye: true } } | null { this.keep(); const t = this.track; return this.key && this.now && t ? { path: `/music/play/${this.key.id}`, body: { id: t.id, position: this.position, paused: true, kbps: this.now.kbps, bye: true } } : null; }
  async tellLast(w: { path: string; body: object }) { await this.api.post(w.path, w.body, 2500).catch(() => {}); }
  /** Remembers the queue on this device, for the next time the app opens. A very long one is cut down to what is near. */
  private keep() {
    this.kept = Date.now(); const s = this.state; if (!s.queue.length) return; const a = Math.max(0, s.index - 50);
    this.prefs.set('music.queue', { queue: s.queue.slice(a, s.index + 250), index: s.index - a, position: Math.floor(this.position), title: s.title, from: s.from, shuffle: s.shuffle, repeat: s.repeat, back: this.back.length < 400 ? this.back : [] } satisfies Kept);
  }

  /* From the deck */

  time(t: number) {
    if (!this.now) return; this.at(t); this.drowse(); if (this.state.status !== 'playing') return; const d = Date.now(); if (t > 5) this.tries = this.skips = 0; if (d - this.told > 10_000) void this.tell(); if (d - this.kept > 15_000) this.keep();
  }
  playing() { this.loading = false; if (this.now && this.state.status !== 'playing') { this.set({ status: 'playing', error: '' }); void this.tell(); } }
  paused() { if (this.now && !this.loading && this.state.status !== 'paused') { this.set({ status: 'paused' }); this.keep(); void this.tell(); } }
  waiting() { if (this.now && this.state.status === 'playing') this.set({ status: 'loading' }); }
  moved(n: number) {
    if (this.ahead?.n !== n) return; this.now = this.ahead; this.ahead = null; this.tries = this.skips = 0; const index = this.state.queue.findIndex((q) => q.uid === this.now!.uid);
    this.at(0); this.set({ index: index < 0 ? this.state.index : index, status: 'playing' }); void this.tell(); this.changed();
  }
  ended() {
    if (!this.now) return; if (this.state.sleep === 'song') { this.set({ sleep: null }); const i = this.after(true); if (i !== null) this.set({ index: i }); this.now = null; this.at(0); this.set({ status: 'paused' }); this.keep(); return; }
    const i = this.after(); if (i !== null) { this.set({ index: i }); void this.go(0, true); return; }
    // Over. It stays on the last song, ready to start again.
    this.set({ status: 'paused' }); void this.tell(); this.now = null; this.at(0); this.keep();
  }
  failed(n: number) {
    if (this.now?.n !== n) { if (this.ahead?.n === n) this.ahead = null; return; }
    const play = this.state.status !== 'paused', at = this.position;
    // The key may be gone because the server started again, or the server is reached another way by now.
    if (this.tries++ < 1) { this.key = null; void Promise.resolve(this.api.find?.()).finally(() => { if (this.now?.n === n) void this.go(at, play); }); return; }
    const name = this.track?.title ?? ''; if (this.skips++ < 2 && this.after(true) !== null && this.state.queue.length > 1) { this.tries = 0; this.set({ index: this.after(true)!, error: `${name} could not be played.` }); const e = this.state.error, on = this.go(0, play), run = this.run; void on.then(() => { /* Said even when the next song begins right away, but not over something newer. */ if (run === this.run && !this.state.error) this.set({ error: e }); }); return; }
    this.now = null; this.deck.stop(); this.set({ status: 'paused', error: 'The music stopped. The server cannot be reached, or the files are gone.' });
  }
}
function mixed<T extends { track: Track }>(v: T[]): T[] {
  const l = [...v]; for (let i = l.length - 1; i > 0; i--) { const j = Math.floor(Math.random() * (i + 1)); [l[i], l[j]] = [l[j], l[i]]; }
  // Two songs of one artist in a row do not feel like a shuffle.
  for (let i = 1; i < l.length; i++) { if (l[i].track.artist !== l[i - 1].track.artist) continue; const j = l.findIndex((x, n) => n > i && x.track.artist !== l[i - 1].track.artist); if (j < 0) break; [l[i], l[j]] = [l[j], l[i]]; }
  return l;
}

/* ---------- For the pages ---------- */

const Ctx = createContext<MusicPlayer | null>(null);
export const MusicProvider = Ctx.Provider;
export function useMusic(): MusicPlayer { const m = useContext(Ctx); if (!m) throw new Error('No music player'); return m; }
export function useMusicState(): MusicState { const m = useMusic(); return useSyncExternalStore(m.subscribe, m.snapshot, m.snapshot); }
/** Where in the song it is. Only for what shows it, because it changes several times a second. */
export function useMusicClock(): number { const m = useMusic(); return useSyncExternalStore(m.onClock, m.atClock, m.atClock); }
/** Whole seconds, for what does not have to move smoothly. */
export function useMusicSecond(): number { const m = useMusic(); const f = () => Math.floor(m.position); return useSyncExternalStore(m.onClock, f, f); }
/** Which song is on, and whether it plays. The rows of a list only change when one of these does. */
export function useOnAir(): { id: number; uid: number; playing: boolean; from: string } | null { const s = useMusicState(), q = s.queue[s.index], id = q?.track.id, uid = q?.uid, playing = s.status === 'playing' || s.status === 'loading', from = s.from; return useMemo(() => (id === undefined ? null : { id, uid: uid!, playing, from }), [id, uid, playing, from]); }
export function useLiked(kind: 'track' | 'album' | 'artist', x: { id: number; liked: boolean } | null | undefined): boolean { const m = useMusic(), f = () => (x ? m.state.likes[`${kind}:${x.id}`] ?? x.liked : false); return useSyncExternalStore(m.subscribe, f, f); }

const silent = () => () => {};
/** Music and a video do not play at once: whichever starts last goes on. */
export function useQuiet(video: boolean, pause: () => void) {
  // A video that is kept on a phone also plays where nobody is signed in, and there is no music.
  const m = useContext(Ctx), f = () => m?.state.status === 'playing' || m?.state.status === 'loading', on = useSyncExternalStore(m?.subscribe ?? silent, f, f), stop = useRef(pause), was = useRef(on); stop.current = pause;
  useEffect(() => { if (video) m?.pause(); }, [video, m]); useEffect(() => { if (on && !was.current) stop.current(); was.current = on; }, [on]);
}

export const useMusicFront = (library = 0) => useGet<MusicFront>(['music', 'front', library], `/music${query({ library: library || undefined })}`, { stale: 5_000 });
export const useAlbum = (id: number) => useGet<AlbumPage>(['music', 'album', id], `/music/albums/${id}`, { stale: 10_000 });
export const useArtist = (id: number) => useGet<ArtistPage>(['music', 'artist', id], `/music/artists/${id}`, { stale: 10_000 });
export const useMusicLists = (on = true) => useGet<{ lists: MusicList[]; liked: number; heard: number }>(['music', 'lists'], on ? '/music/playlists' : null, { stale: 2_000 });
export const useMusicList = (id: number) => useGet<MusicListPage>(['music', 'list', id], `/music/playlists/${id}`, { stale: 2_000 });
/** Songs behind `top`, `recent` and the like, as a page of their own. */
export const useMusicQueue = (from: string | null) => useGet<{ title: string; tracks: Track[] }>(['music', 'queue', from], from ? `/music/queue${query({ from })}` : null, { stale: 5_000 });
export const useLyrics = (id: number | undefined) => useGet<Lyrics>(['music', 'lyrics', id], id === undefined ? null : `/music/tracks/${id}/lyrics`, { stale: 3_600_000 });
const PART = 120;
export function useMusicPages<T extends { id: number }>(what: 'albums' | 'artists' | 'tracks', b: MusicBrowse) {
  const api = useApi(), q = useInfiniteQuery({ queryKey: [api.key, 'music', what, b], initialPageParam: 0, queryFn: ({ pageParam }) => api.get<MusicPage<T>>(`/music/${what}${query({ ...b, offset: pageParam, limit: PART })}`), getNextPageParam: (l, all) => (all.length * PART < l.total ? all.length * PART : undefined), placeholderData: keepPreviousData, staleTime: 10_000 });
  const items = useMemo(() => { const seen = new Set<number>(); return q.data?.pages.flatMap((p) => p.items).filter((x) => !seen.has(x.id) && seen.add(x.id)) ?? []; }, [q.data]);
  return { ...q, items, top: q.data?.pages[0] };
}
export function useMusicAct() {
  const api = useApi(), qc = useQueryClient(), m = useMusic();
  return useMemo(() => {
    const fresh = (...k: string[]) => Promise.all((k.length ? k : ['']).map((x) => qc.invalidateQueries({ queryKey: x ? [api.key, 'music', x] : [api.key, 'music'] })));
    return {
      fresh,
      async like(kind: 'track' | 'album' | 'artist', id: number, on: boolean) { await m.like(kind, id, on); await fresh('lists', 'front', 'queue', `${kind}s`); },
      async makeList(name: string) { const r = await api.post<{ id: number }>('/playlists', { name, music: true }); await fresh('lists'); return r.id; },
      /** Songs by number, or all there is behind an album, an artist or a playlist. Says how many were new to the list. */
      async putIn(list: number, what: number[] | string) { const r = await api.post<{ added: number }>(`/music/playlists/${list}`, typeof what === 'string' ? { from: what } : { ids: what }); await fresh('lists', 'list'); return r.added; },
      async takeOut(list: number, entry: number) { qc.setQueryData<MusicListPage>([api.key, 'music', 'list', list], (p) => p && { ...p, tracks: p.tracks.filter((t) => t.entry !== entry) }); try { await api.delete(`/playlists/${list}/items/${entry}`); } finally { await fresh('lists', 'list'); } },
      async orderList(list: number, ids: number[]) { qc.setQueryData<MusicListPage>([api.key, 'music', 'list', list], (p) => p && { ...p, tracks: ids.flatMap((i) => p.tracks.find((t) => t.entry === i) ?? []) }); try { await api.post(`/playlists/${list}/order`, { ids }); } finally { await fresh('list', 'lists'); } },
      async editList(list: number, b: { name?: string; shared?: boolean }) { await api.patch(`/playlists/${list}`, b); await fresh('lists', 'list'); },
      async dropList(list: number) { await api.delete(`/playlists/${list}`); await fresh('lists'); },
      async edit(what: 'albums' | 'artists', id: number, b: Record<string, unknown>) { await api.patch(`/music/${what}/${id}`, b); await fresh(); },
      async again(what: 'albums' | 'artists', id: number) { await api.post(`/music/${what}/${id}/again`, {}, 90_000); await fresh(); },
    };
  }, [api, qc, m]);
}
