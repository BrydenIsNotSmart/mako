import type { AudioTrack, Card, Coming, ComingItem, Episode, MediaFile, SubTrack, Title } from './types.ts';

export const nowS = () => Date.now() / 1000;
const fTime = new Intl.DateTimeFormat(undefined, { hour: 'numeric', minute: '2-digit' });
const fDay = new Intl.DateTimeFormat(undefined, { weekday: 'long', month: 'short', day: 'numeric' });
const fDate = new Intl.DateTimeFormat(undefined, { year: 'numeric', month: 'short', day: 'numeric' });
const cache = new Map<number, string>();
/** Clock time of an epoch second. Cached, because a guide asks for the same ones constantly. */
export function time(s: number): string {
  let t = cache.get(s);
  if (!t) { if (cache.size > 5000) cache.clear(); t = fTime.format(s * 1000); cache.set(s, t); }
  return t;
}
const fMoment = new Intl.DateTimeFormat(undefined, { hour: 'numeric', minute: '2-digit', second: '2-digit' });
/** With seconds, for finding a moment. */
export const moment = (s: number) => fMoment.format(s * 1000);
export const midnight = (s: number, add = 0) => { const d = new Date(s * 1000); d.setHours(0, 0, 0, 0); d.setDate(d.getDate() + add); return d.getTime() / 1000; };
export function day(s: number): string {
  const d = Math.round((midnight(s) - midnight(nowS())) / 86400);
  return d === 0 ? 'Today' : d === 1 ? 'Tomorrow' : d === -1 ? 'Yesterday' : fDay.format(s * 1000);
}
export const date = (iso: string) => { const t = Date.parse(iso.length === 10 ? `${iso}T12:00:00` : iso); return Number.isNaN(t) ? '' : fDate.format(t); };
/** The day an episode was first on, in words while it is recent. */
export function airedOn(iso: string): string { const t = Date.parse(`${iso.slice(0, 10)}T12:00:00`), d = Number.isNaN(t) ? '' : day(t / 1000); return d === 'Today' || d === 'Yesterday' || d === 'Tomorrow' ? d : date(iso); }
export function ago(s: number | null | undefined): string {
  if (!s) return 'Never';
  const m = Math.floor((nowS() - s) / 60);
  return m < 2 ? 'Just now' : m < 60 ? `${m} min ago` : m < 1440 ? `${Math.floor(m / 60)} h ago` : m < 1440 * 30 ? `${Math.floor(m / 1440)} ${m < 2880 ? 'day' : 'days'} ago` : fDate.format(s * 1000);
}
/** "48 min", "2 h 6 min" */
export function span(sec: number): string { const m = Math.max(1, Math.round(sec / 60)); return m < 60 ? `${m} min` : `${Math.floor(m / 60)} h${m % 60 ? ` ${m % 60} min` : ''}`; }
/** "1:04:09" */
export function clock(sec: number): string {
  const s = Math.max(0, Math.floor(sec || 0)), h = Math.floor(s / 3600), m = Math.floor(s / 60) % 60, p = (n: number) => String(n).padStart(2, '0');
  return h ? `${h}:${p(m)}:${p(s % 60)}` : `${m}:${p(s % 60)}`;
}
export const count = (n: number) => Number(n || 0).toLocaleString();
export const plural = (n: number, one: string, many = `${one}s`) => `${count(n)} ${n === 1 ? one : many}`;
export function bytes(n: number): string { const u = ['B', 'KB', 'MB', 'GB', 'TB']; let i = 0; while (n >= 1000 && i < 4) { n /= 1000; i++; } return `${n < 10 && i > 2 ? n.toFixed(1) : Math.round(n)} ${u[i]}`; }

const MONTHS = ['January', 'February', 'March', 'April', 'May', 'June', 'July', 'August', 'September', 'October', 'November', 'December'];
type Placed = { season: number; number: number; name?: string };
const fShort = new Intl.DateTimeFormat(undefined, { month: 'short', day: 'numeric' });
/** The day a daily show's episode is from. Those are filed as season 2026, episode 706. */
export function episodeDay(e: Placed): Date | null { if (e.season < 1900) return null; const d = new Date(e.season, Math.floor(e.number / 100) - 1, e.number % 100, 12); return e.number > 100 && d.getMonth() === Math.floor(e.number / 100) - 1 ? d : null; }
export function episodeCode(e: Placed) { const d = episodeDay(e); return d ? fShort.format(d) : e.season === 0 ? `Special ${e.number}` : `S${e.season} E${e.number}`; }
/** An episode in one line. One that has no name of its own is called after its day, which is enough. */
export function episodeLine(e: Placed & { name: string }) { const d = episodeDay(e); return d && e.name === `${MONTHS[d.getMonth()]} ${d.getDate()}, ${d.getFullYear()}` ? e.name : `${episodeCode(e)} · ${e.name}`; }
/** What comes next in a playlist or show, in one line. */
export const nextLine = (n: { season: number | null; number: number | null; name: string; title?: string; kind?: string }) => (n.kind === 'movie' || n.season === null || n.number === null ? n.title || n.name : n.kind && n.title ? `${n.title}, ${episodeCode({ season: n.season, number: n.number })}` : episodeLine({ season: n.season, number: n.number, name: n.name }));
export const seasonName = (n: number) => (n === 0 ? 'Specials' : n > 1900 ? String(n) : `Season ${n}`);
/** The line of facts under a title. */
export function facts(t: Card & Partial<Title>): string[] {
  const out: string[] = [];
  if (t.year) out.push(String(t.year));
  if (t.kind === 'movie' && t.runtime) out.push(span(t.runtime * 60));
  if (t.kind === 'show' && t.episodes) { const n = new Set(t.episodes.filter((e) => e.season > 0).map((e) => e.season)).size; if (n) out.push(plural(n, 'season')); }
  if (t.certificate) out.push(t.certificate);
  if (t.genres.length) out.push(t.genres.slice(0, 2).join(', '));
  return out;
}
export function quality(f?: MediaFile): string[] {
  if (!f?.video) return [];
  const w = f.video.width, out = [w > 2600 ? '4K' : w > 1800 ? '1080p' : w > 1200 ? '720p' : 'SD'];
  if (f.video.dolby) out.push('Dolby Vision');
  else if (f.video.hdr) out.push('HDR');
  const ch = Math.max(0, ...f.audio.map((a) => a.channels));
  if (ch > 2) out.push(ch > 6 ? '7.1' : '5.1');
  return out;
}

const EDITIONS: [string, string][] = [
  ['directors cut', "Director's Cut"], ['director cut', "Director's Cut"],
  ['extended cut', 'Extended'], ['extended edition', 'Extended'], ['extended', 'Extended'],
  ['theatrical cut', 'Theatrical'], ['theatrical edition', 'Theatrical'], ['theatrical', 'Theatrical'],
  ['final cut', 'Final Cut'], ['ultimate cut', 'Ultimate Cut'], ['ultimate edition', 'Ultimate Edition'],
  ['special edition', 'Special Edition'], ['collectors edition', "Collector's Edition"],
  ['unrated cut', 'Unrated'], ['unrated edition', 'Unrated'], ['unrated', 'Unrated'],
  ['assembly cut', 'Assembly Cut'], ['open matte', 'Open Matte'], ['imax enhanced', 'IMAX'], ['imax', 'IMAX'],
  ['remastered', 'Remastered'], ['uncut', 'Uncut'], ['criterion', 'Criterion'], ['redux', 'Redux'], ['workprint', 'Workprint'], ['3d', '3D'],
];
/** Edition named in the file itself. Falls back to `path` for older servers that do not send `edition`. */
export function fileEdition(f: Pick<MediaFile, 'edition' | 'path'>): string {
  if (f.edition) return f.edition;
  if (!f.path) return '';
  const base = f.path.split(/[\\/]/).pop() ?? '', stem = base.replace(/\.[^.]+$/, '');
  const tag = stem.match(/[\[{]edition[-=:\s]+([^\]}]+)[\]}]/i);
  if (tag) { const s = tag[1].replace(/[._]/g, ' ').replace(/\s+/g, ' ').trim().slice(0, 40); if (s) return s; }
  const clean = ` ${stem.toLowerCase().replace(/['’]/g, '').replace(/[^a-z0-9]+/g, ' ').trim()} `;
  return EDITIONS.find(([k]) => clean.includes(` ${k} `))?.[1] ?? '';
}
const CODECS: Record<string, string> = { hevc: 'HEVC', h265: 'HEVC', h264: 'H.264', avc: 'H.264', av1: 'AV1', vp9: 'VP9', mpeg2video: 'MPEG-2', mpeg4: 'MPEG-4', vc1: 'VC-1' };
const videoCodec = (c?: string) => (c ? CODECS[c.toLowerCase()] ?? c.toUpperCase() : '');
const resolution = (f: MediaFile) => { if (!f.video) return ''; const w = f.video.width; return w > 2600 ? '4K' : w > 1800 ? '1080p' : w > 1200 ? '720p' : 'SD'; };
const dynRange = (f: MediaFile) => (f.video?.dolby ? 'Dolby Vision' : f.video?.hdr ? 'HDR' : '');
const audioCh = (f: MediaFile) => { const ch = Math.max(0, ...f.audio.map((a) => a.channels)); return ch > 6 ? '7.1' : ch > 2 ? '5.1' : ch === 2 ? 'Stereo' : ch === 1 ? 'Mono' : ''; };

/** Short labels for versions of the same film or episode, showing only what differs. */
export function versionLabels(files: MediaFile[]): string[] {
  if (!files.length) return [];
  const info = files.map((f) => ({ ed: fileEdition(f), res: resolution(f), range: dynRange(f), codec: videoCodec(f.video?.codec), size: f.size > 0 ? bytes(f.size) : '', audio: audioCh(f) }));
  const varies = <K extends keyof (typeof info)[number]>(k: K) => new Set(info.map((x) => x[k])).size > 1;
  const edV = varies('ed'), resV = varies('res'), rangeV = varies('range');
  const allEd = edV && info.every((x) => x.ed) && new Set(info.map((x) => x.ed)).size === info.length;
  const parts = info.map((x) => {
    const p: string[] = [];
    if (edV && x.ed) p.push(x.ed);
    if (x.res && !(allEd && !resV && !rangeV)) p.push(x.res);
    if (rangeV) {
      if (x.range) p.push(x.range);
      else if (info.some((o) => o.range && o.res === x.res && (!edV || o.ed === x.ed))) p.push('SDR');
    }
    return p;
  });
  const dups = (rows: string[][]) => rows.length - new Set(rows.map((r) => r.join(' · '))).size;
  for (const k of ['codec', 'size', 'audio'] as const) {
    if (dups(parts) === 0) break;
    if (!varies(k)) continue;
    const next = parts.map((p, i) => (info[i][k] ? [...p, info[i][k]] : p));
    if (dups(next) < dups(parts)) next.forEach((p, i) => { parts[i] = p; });
  }
  const labels = parts.map((p, i) => p.join(' · ') || info[i].size || `Version ${i + 1}`);
  const counts = new Map<string, number>();
  for (const l of labels) counts.set(l, (counts.get(l) ?? 0) + 1);
  const seen = new Map<string, number>();
  return labels.map((l) => { if ((counts.get(l) ?? 0) <= 1) return l; const n = (seen.get(l) ?? 0) + 1; seen.set(l, n); return `${l} · #${n}`; });
}

type Store = { get<T>(key: string, or: T): T; set(key: string, value: unknown): void };
const vKey = (user: number | undefined, kind: 'movie' | 'episode', id: number) => `${user ?? 0}:${kind[0]}:${id}`;
/** Which file this person last picked on this device for a film or episode. */
export function savedVersion(store: Store, user: number | undefined, kind: 'movie' | 'episode', id: number): number | undefined {
  const map = store.get<Record<string, number>>('versions', {}), v = map[vKey(user, kind, id)];
  return typeof v === 'number' && v > 0 ? v : undefined;
}
/** The chosen file from a title's or episode's list, falling back to `files[0]` (the server's own default). */
export function chosenFile(store: Store, user: number | undefined, kind: 'movie' | 'episode', id: number, files?: MediaFile[]): MediaFile | undefined {
  if (!files?.length) return undefined;
  if (files.length === 1) return files[0];
  const want = savedVersion(store, user, kind, id);
  return (want ? files.find((f) => f.id === want) : undefined) ?? files[0];
}
/** Remembers a chosen file on this device, keeping the stored map small. Picking the default clears the override. */
export function saveVersion(store: Store, user: number | undefined, kind: 'movie' | 'episode', id: number, fileId: number, defaultId?: number): void {
  const old = store.get<Record<string, number>>('versions', {}), k = vKey(user, kind, id), next: Record<string, number> = {};
  for (const [ek, ev] of Object.entries(old)) if (ek !== k) next[ek] = ev;
  if (defaultId === undefined || fileId !== defaultId) next[k] = fileId;
  const keys = Object.keys(next);
  if (keys.length > 100) for (const drop of keys.slice(0, keys.length - 100)) delete next[drop];
  store.set('versions', next);
}

export const LANG: Record<string, string> = { en: 'English', eng: 'English', fr: 'French', fre: 'French', fra: 'French', de: 'German', ger: 'German', deu: 'German', es: 'Spanish', spa: 'Spanish', it: 'Italian', ita: 'Italian', pt: 'Portuguese', por: 'Portuguese', nl: 'Dutch', dut: 'Dutch', nld: 'Dutch', sv: 'Swedish', swe: 'Swedish', no: 'Norwegian', nor: 'Norwegian', nob: 'Norwegian', da: 'Danish', dan: 'Danish', fi: 'Finnish', fin: 'Finnish', pl: 'Polish', pol: 'Polish', cs: 'Czech', cze: 'Czech', ces: 'Czech', hu: 'Hungarian', hun: 'Hungarian', ro: 'Romanian', rum: 'Romanian', ron: 'Romanian', ru: 'Russian', rus: 'Russian', uk: 'Ukrainian', ukr: 'Ukrainian', el: 'Greek', gre: 'Greek', ell: 'Greek', tr: 'Turkish', tur: 'Turkish', ar: 'Arabic', ara: 'Arabic', he: 'Hebrew', heb: 'Hebrew', hi: 'Hindi', hin: 'Hindi', ja: 'Japanese', jpn: 'Japanese', ko: 'Korean', kor: 'Korean', zh: 'Chinese', chi: 'Chinese', zho: 'Chinese', th: 'Thai', tha: 'Thai', vi: 'Vietnamese', vie: 'Vietnamese', id: 'Indonesian', ind: 'Indonesian', hr: 'Croatian', hrv: 'Croatian', sr: 'Serbian', srp: 'Serbian', bs: 'Bosnian', bos: 'Bosnian', sl: 'Slovenian', slv: 'Slovenian', bg: 'Bulgarian', bul: 'Bulgarian' };
export const language = (code: string) => LANG[code.toLowerCase()] ?? (code ? code.toUpperCase() : '');
const channels = (n: number) => (n > 6 ? '7.1' : n > 2 ? '5.1' : n === 2 ? 'Stereo' : 'Mono');
export const audioLabel = (a: AudioTrack) => { const l = language(a.lang); const extra = a.title && !a.title.toLowerCase().includes('stereo') && !/^surround|5\.1|7\.1/i.test(a.title) ? a.title : ''; return `${l || extra || `Track ${a.index + 1}`} · ${channels(a.channels)}${l && extra ? ` · ${extra}` : ''}`; };
export const subLabel = (s: SubTrack, i: number) => [language(s.lang) || s.title || `Track ${i + 1}`, s.forced ? 'Forced' : '', language(s.lang) && s.title && s.title.toLowerCase() !== language(s.lang).toLowerCase() ? s.title : ''].filter(Boolean).join(' · ');
export const initials = (name: string) => (name.match(/[\p{L}\p{N}]+/gu) ?? ['?']).slice(0, 2).map((w) => [...w][0]).join('').toUpperCase();
export const progressOf = (e?: Episode | null) => e?.progress ?? null;
/** "Friday on HBO: season 3 begins" */
export const nextOn = (c: Coming) => [c.when, c.network && `on ${c.network}`].filter(Boolean).join(' ') + (c.number === 1 ? `: season ${c.season} begins` : `: season ${c.season}, episode ${c.number}${c.name && !/^episode \d+$/i.test(c.name) ? `, ${c.name}` : ''}`);
const month = new Intl.DateTimeFormat(undefined, { month: 'long' }), monthYear = new Intl.DateTimeFormat(undefined, { month: 'long', year: 'numeric' });
/** The heading a day that is coming belongs under: this week, then next week, then by month. */
export function comingUnder(iso: string): string {
  const t = Date.parse(`${iso}T12:00:00`) / 1000, d = Math.round((midnight(t) - midnight(nowS())) / 86400), at = new Date(t * 1000);
  return d < 7 ? 'This week' : d < 14 ? 'Next week' : at.getFullYear() === new Date().getFullYear() || d < 200 ? `${d < 31 && at.getMonth() === new Date().getMonth() ? 'Later in ' : ''}${month.format(at)}` : monthYear.format(at);
}
/** What is coming, by when. */
export const comingGroups = (l: ComingItem[]): [string, ComingItem[]][] => [...l.reduce((m, x) => { const k = comingUnder(x.coming.date); m.set(k, [...(m.get(k) ?? []), x]); return m; }, new Map<string, ComingItem[]>())];
