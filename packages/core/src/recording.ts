import { date, day, midnight, plural } from './format.ts';
import type { Recording, RecordOptions, Recordings, Rule, ShowRow } from './types.ts';

/** "S14 E9", or the date for a show that is on every day. */
export function episodeOf(r: { season?: number | null; episode?: number | null; date?: string }): string {
  if (r.date && (!r.episode || (r.season ?? 0) > 1900)) return date(r.date);
  if ((r.season ?? 0) > 1900) return '';
  return r.season && r.episode ? `S${r.season} E${r.episode}` : r.episode ? `Episode ${r.episode}` : '';
}
/** The one word a guide puts with a show. A repeat gets none. */
export const tagOf = (p: ShowRow): '' | 'Live' | 'Premiere' | 'New' => p[10] === 1 ? 'Live' : p[10] === 2 ? 'Premiere' : p[8] === 1 ? 'New' : '';
/** What the guide says about a show in its list: the number, and whether it is live or new. */
export const airing = (p: ShowRow) => ({ episode: episodeOf({ season: p[6], episode: p[7] }), tag: tagOf(p), movie: p[9] === 1 });
export const placeName = (d: Recordings, id: number) => d.places.find((p) => p.id === id)?.name ?? 'Recordings folder';

export interface Choice { value: number | boolean; label: string }
/** One line of the form for a recording. Every app draws the same lines in its own way. */
export interface Ask { id: keyof RecordOptions; label: string; value: number | boolean; text: string; choices: Choice[] }
const MINUTES = [0, 1, 2, 3, 4, 5, 10, 15, 30, 60];
export function recordForm(d: Recordings, what: { series: boolean; movie: boolean; channel: string }, o: RecordOptions): Ask[] {
  const min = (how: string, now: number): Choice[] => [...new Set([...MINUTES.map((m) => m * 60), now])].sort((a, b) => a - b).map((s) => ({ value: s, label: s ? `${Math.round(s / 6) / 10} min ${how}` : 'On time' }));
  const ask = (id: Ask['id'], label: string, choices: Choice[]): Ask => ({ id, label, choices, value: o[id], text: choices.find((c) => c.value === o[id])?.label ?? choices[0].label });
  const out: Ask[] = [];
  if (what.series) out.push(ask('onlyNew', 'Episodes', [{ value: true, label: 'New ones only' }, { value: false, label: 'New ones and repeats' }]), ask('anywhere', 'Channel', [{ value: false, label: what.channel ? `Only ${what.channel}` : 'Only this channel' }, { value: true, label: 'Any channel' }]));
  out.push(ask('library', 'Save in', [...d.places.filter((p) => p.kind === (what.movie ? 'movie' : 'show') && p.ready).map((p) => ({ value: p.id, label: p.name })), { value: 0, label: 'Recordings folder' }]));
  out.push(ask('early', 'Start', min('early', o.early)), ask('late', 'Stop', min('late', o.late)));
  if (what.series) out.push(ask('keep', 'Keep', [...new Set([0, 1, 3, 5, 10, 20, 50, o.keep])].sort((a, b) => a - b).map((n) => ({ value: n, label: n ? `The latest ${n}` : 'Every episode' }))));
  if (d.findsAds) out.push(ask('ads', 'Commercials', [{ value: true, label: 'Find them, to skip' }, { value: false, label: 'Leave them alone' }]));
  return out;
}
/** What a new recording starts with. Repeats are only left out when the guide knows which ones they are. */
export const startWith = (d: Recordings, movie: boolean, knows: boolean): RecordOptions => ({ library: movie ? d.defaults.movies : d.defaults.shows, onlyNew: knows, anywhere: false, early: d.defaults.early, late: d.defaults.late, keep: 0, ads: d.defaults.ads });
/** The next choice, for remotes and fingers: pressing a line moves it on. */
export const turn = (a: Ask): number | boolean => a.choices[(a.choices.findIndex((c) => c.value === a.value) + 1) % a.choices.length].value;

export const ruleLine = (d: Recordings, r: Rule): string => [r.onlyNew ? 'New episodes' : 'New episodes and repeats', r.anywhere ? 'any channel' : r.channel, placeName(d, r.library), r.keep ? `keeps the latest ${r.keep}` : '', r.recorded ? `${plural(r.recorded, 'recording')} so far` : ''].filter(Boolean).join(' · ');
/** The line under a title in the schedule and the list of recordings. */
export const recordingLine = (r: Recording): string => [episodeOf(r), r.sub, r.channel].filter(Boolean).join(' · ');

/** Upcoming recordings by day, soonest first. */
export function schedule(d: Recordings): { day: string; list: Recording[] }[] {
  const out: { at: number; day: string; list: Recording[] }[] = [];
  for (const r of d.recordings.filter((x) => x.state === 'scheduled').sort((a, b) => a.start - b.start)) { const at = midnight(r.start), last = out[out.length - 1]; if (last?.at === at) last.list.push(r); else out.push({ at, day: day(r.start), list: [r] }); }
  return out;
}
export const underway = (d: Recordings) => d.recordings.filter((r) => r.state === 'recording' || r.state === 'saving');
export const finished = (d: Recordings) => d.recordings.filter((r) => r.state === 'done' || r.state === 'failed');
/** Moves one series up or down, and gives the new order. */
export function moved(rules: Rule[], id: number, by: number): number[] { const ids = rules.map((r) => r.id), at = ids.indexOf(id), to = at + by; if (at < 0 || to < 0 || to >= ids.length) return ids; ids.splice(to, 0, ids.splice(at, 1)[0]); return ids; }
/** Where pressing Play goes: the episode in its library, or the recording itself. */
export const playOf = (r: Recording) => r.play ?? { kind: 'recording' as const, id: r.id };
