import { date } from './format.ts';
import type { Find, FindFull, FindSeason, Request } from './types.ts';

/** What a request is doing, in one line that everybody understands. */
export function requestLine(r: Pick<Request, 'state' | 'stage' | 'detail' | 'progress' | 'note'>): string {
  const more = (a: string, b: string) => (b ? `${a}, ${b}` : a);
  if (r.state === 'waiting') return 'Waiting for approval';
  if (r.state === 'declined') return r.note ? `Declined: ${r.note}` : 'Declined';
  if (r.state === 'done') return 'Ready to watch';
  switch (r.stage) {
    case 'soon': return r.detail && date(r.detail) ? `Not out yet, expected ${date(r.detail)}` : 'Not out yet';
    case 'downloading': return more(`Downloading, ${Math.round((r.progress ?? 0) * 100)}%`, r.detail);
    case 'importing': case 'arriving': return 'Almost ready';
    case 'problem': return r.detail || 'Something went wrong. The owner can see why.';
    case 'lost': return 'No longer being looked for';
    default: return more('Looking for it', r.detail);
  }
}
export type Tone = 'wait' | 'busy' | 'good' | 'bad' | 'off';
export const requestTone = (r: Pick<Request, 'state' | 'stage'>): Tone => (r.state === 'waiting' ? 'wait' : r.state === 'done' ? 'good' : r.state === 'declined' || r.stage === 'lost' ? 'off' : r.stage === 'problem' ? 'bad' : 'busy');
/** "Season 2", "Seasons 1 to 4", "Seasons 1, 3 and 5" */
export function seasonsLine(n: number[]): string {
  if (!n.length) return '';
  if (n.length === 1) return `Season ${n[0]}`;
  if (n.length > 2 && n.every((x, i) => !i || x === n[i - 1] + 1)) return `Seasons ${n[0]} to ${n[n.length - 1]}`;
  return `Seasons ${n.slice(0, -1).join(', ')} and ${n[n.length - 1]}`;
}
export const requestTitle = (r: Pick<Request, 'title' | 'seasons'>) => (r.seasons.length ? `${r.title}, ${seasonsLine(r.seasons).toLowerCase()}` : r.title);
/** Seasons that can still be asked for. */
export const openSeasons = (f: Pick<FindFull, 'seasons'>): FindSeason[] => f.seasons.filter((s) => s.state === '' || s.state === 'partly');
export const canAsk = (f: FindFull) => f.may && (f.kind === 'movie' ? f.state === '' : openSeasons(f).length > 0);
export const seasonLine = (s: FindSeason): string => (s.state === 'here' ? 'On this server' : s.state === 'coming' ? 'On its way' : s.state === 'waiting' ? 'Waiting for approval' : s.state === 'partly' ? `${s.have}${s.episodes ? ` of ${s.episodes}` : ''} episodes here` : [s.episodes ? `${s.episodes} ${s.episodes === 1 ? 'episode' : 'episodes'}` : '', s.aired ? s.aired.slice(0, 4) : ''].filter(Boolean).join(' · '));
/** The short word on a poster. */
export const findWord = (f: Pick<Find, 'state' | 'progress'>) => (f.state === 'here' ? 'On this server' : f.state === 'waiting' ? 'Requested' : f.state === 'coming' ? (f.progress ? `${Math.round(f.progress * 100)}%` : 'On its way') : '');
/** The line of facts under a title that is not here. */
export function findFacts(f: FindFull): string[] {
  return [f.year ? String(f.year) : '', f.kind === 'movie' && f.runtime ? (f.runtime < 60 ? `${f.runtime} min` : `${Math.floor(f.runtime / 60)} h${f.runtime % 60 ? ` ${f.runtime % 60} min` : ''}`) : '', f.kind === 'show' && f.seasons.length ? `${f.seasons.length} ${f.seasons.length === 1 ? 'season' : 'seasons'}` : '', f.certificate ?? '', f.genres.slice(0, 2).join(', '), f.network ?? ''].filter(Boolean);
}
