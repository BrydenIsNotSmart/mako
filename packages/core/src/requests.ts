import { date, plural, span } from './format.ts';
import type { DiscoverKind, Find, FindFull, FindKind, FindSeason, Request } from './types.ts';

export const isMusic = (kind?: string) => kind === 'album' || kind === 'artist';
/** The program that finds it. */
export const finderOf = (kind: FindKind | 'music') => (kind === 'movie' ? 'Radarr' : kind === 'show' ? 'Sonarr' : 'Lidarr');

/** What a request is doing, in one line that everybody understands. */
export function requestLine(r: Pick<Request, 'state' | 'stage' | 'detail' | 'progress' | 'note'> & { kind?: FindKind }): string {
  const more = (a: string, b: string) => (b ? `${a}, ${b}` : a);
  if (r.state === 'waiting') return 'Waiting for approval';
  if (r.state === 'declined') return r.note ? `Declined: ${r.note}` : 'Declined';
  if (r.state === 'done') return isMusic(r.kind) ? 'Ready to play' : 'Ready to watch';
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
/** "Dummy", "Dummy and Third", "5 albums" */
export function albumsLine(a: { title: string }[]): string { return a.length > 2 ? `${a.length} albums` : a.map((x) => x.title).join(' and '); }
/** The button that sends the choice: "Request Dummy", "Request 2 albums". */
export const askAlbums = (a: { title: string }[]) => (a.length ? `Request ${a.length === 1 ? a[0].title : plural(a.length, 'album')}` : 'Choose albums');
/** What of it was asked for: seasons, albums, or who an album is by. */
export const requestPart = (r: Pick<Request, 'kind' | 'seasons' | 'albums' | 'artist'>): string => (r.kind === 'album' ? r.artist ?? '' : r.kind === 'artist' ? albumsLine(r.albums ?? []) : seasonsLine(r.seasons));
export const requestTitle = (r: Pick<Request, 'title' | 'seasons'> & Partial<Pick<Request, 'kind' | 'albums' | 'artist'>>) => (r.kind === 'album' && r.artist ? `${r.title} by ${r.artist}` : r.kind === 'artist' && r.albums?.length ? `${r.title}, ${albumsLine(r.albums)}` : r.seasons.length ? `${r.title}, ${seasonsLine(r.seasons).toLowerCase()}` : r.title);
/** Seasons that can still be asked for. */
export const openSeasons = (f: Pick<FindFull, 'seasons'>): FindSeason[] => f.seasons.filter((s) => s.state === '' || s.state === 'partly');
/** Albums of an artist that can still be asked for. */
export const openAlbums = (f: Pick<FindFull, 'albums'>): Find[] => f.albums?.filter((a) => a.state === '' || a.state === 'partly') ?? [];
/** Everything somebody made, by what it is. The newest come first. */
export function albumGroups(all: Find[]): { name: string; items: Find[] }[] {
  const of = (...k: string[]) => all.filter((a) => k.includes(a.what || 'album'));
  return [{ name: 'Albums', items: of('album') }, { name: 'Singles and EPs', items: of('single', 'ep') }, { name: 'Live albums', items: of('live') }, { name: 'Compilations', items: of('compilation') }, { name: 'Remixes', items: of('remix') }].filter((g) => g.items.length);
}
export const canAsk = (f: FindFull) => f.may && (f.kind === 'movie' ? f.state === '' : f.kind === 'album' ? f.state === '' || f.state === 'partly' : f.kind === 'artist' ? openAlbums(f).length > 0 : openSeasons(f).length > 0);
export const seasonLine = (s: FindSeason): string => (s.state === 'here' ? 'On this server' : s.state === 'coming' ? (s.have ? `${s.have}${s.episodes ? ` of ${s.episodes}` : ' here'}, more on the way` : 'On its way') : s.state === 'waiting' ? 'Waiting for approval' : s.state === 'partly' ? `${s.have}${s.episodes ? ` of ${s.episodes}` : ''} episodes here` : [s.episodes ? `${s.episodes} ${s.episodes === 1 ? 'episode' : 'episodes'}` : '', s.aired ? s.aired.slice(0, 4) : ''].filter(Boolean).join(' · '));
/** What of a movie or show can be watched already: "On this server", "Seasons 1 to 5 are on this server". */
export function hereLine(f: Pick<FindFull, 'kind' | 'state' | 'seasons'>): string {
  if (f.state !== 'here' || isMusic(f.kind)) return '';
  const full = f.seasons.filter((s) => s.state === 'here').map((s) => s.number);
  if (f.kind === 'movie' || !f.seasons.length || full.length === f.seasons.length) return 'On this server';
  return full.length ? `${seasonsLine(full)} ${full.length === 1 ? 'is' : 'are'} on this server` : 'Some episodes are on this server';
}
/** The short word on a poster. */
export const findWord = (f: Pick<Find, 'state' | 'progress'>) => (f.state === 'here' ? 'On this server' : f.state === 'partly' ? 'Partly here' : f.state === 'waiting' ? 'Requested' : f.state === 'coming' ? (f.progress ? `${Math.round(f.progress * 100)}%` : 'On its way') : '');
/** "Movie", "Show", "Album", "Single" and so on. */
export const findKind = (f: Pick<Find, 'kind' | 'what'>) => (f.kind === 'movie' ? 'Movie' : f.kind === 'show' ? 'Show' : f.kind === 'artist' ? 'Artist' : { single: 'Single', ep: 'EP', live: 'Live album', compilation: 'Compilation', remix: 'Remixes', album: 'Album' }[f.what || 'album']);
/** The small line under a card: who an album is by, else the year. */
export const findLine = (f: Find) => (f.kind === 'album' ? f.artist ?? '' : f.kind === 'artist' ? 'Artist' : f.year ? String(f.year) : '');
/** Everything Discover can show here, for the choice at the top. */
export function discoverKinds(kinds?: DiscoverKind[]): [DiscoverKind | '', string][] {
  const all = ([['movie', 'Movies'], ['show', 'TV shows'], ['music', 'Music']] as [DiscoverKind, string][]).filter(([k]) => (kinds ?? ['movie', 'show']).includes(k));
  return all.length > 1 ? [['', 'All'], ...all] : [];
}
/** What a search found that is not here: some movies and shows, and as much music. */
export function awayOf(all: Find[] | undefined, most = 6): Find[] {
  let films = 0, tunes = 0;
  return (all ?? []).filter((f) => f.state !== 'here' && (isMusic(f.kind) ? tunes++ : films++) < most);
}
/** The line of facts under a title that is not here. */
export function findFacts(f: FindFull): string[] {
  if (f.kind === 'artist') return [f.genres.slice(0, 3).join(', '), f.albums?.length ? plural(albumGroups(f.albums).find((g) => g.name === 'Albums')?.items.length ?? 0, 'album') : ''].filter((x) => x && x !== '0 albums');
  if (f.kind === 'album') return [findKind(f), f.date && date(f.date) ? (f.date.length === 10 ? date(f.date) : f.date.slice(0, 4)) : f.year ? String(f.year) : '', f.songs ? plural(f.songs, 'song') : '', f.duration ? span(f.duration) : '', f.genres.slice(0, 2).join(', '), f.network ?? ''].filter(Boolean);
  return [f.year ? String(f.year) : '', f.kind === 'movie' && f.runtime ? (f.runtime < 60 ? `${f.runtime} min` : `${Math.floor(f.runtime / 60)} h${f.runtime % 60 ? ` ${f.runtime % 60} min` : ''}`) : '', f.kind === 'show' && f.seasons.length ? `${f.seasons.length} ${f.seasons.length === 1 ? 'season' : 'seasons'}` : '', f.certificate ?? '', f.genres.slice(0, 2).join(', '), f.network ?? ''].filter(Boolean);
}
