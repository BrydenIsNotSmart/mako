import { createContext, useContext, useEffect, useMemo, useRef, useState, useSyncExternalStore } from 'react';
import { keepPreviousData, QueryClient, useInfiniteQuery, useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import { ApiError, query, type Api } from './api.ts';
import { nowS, plural } from './format.ts';
import { airline, lineup, type Air, type Epg } from './live.ts';
import { details, WEAK, type Facts } from './details.ts';
import { STYLE, styleOf, type Style } from './theme.ts';
import type { Playback, PlayState } from './playback.ts';
import type { Backups, ComingItem, Reminder, Leagues, OnPage, Player, Team, ArtChoice, Extras, FoundSub, PersonPage, Playlist, PlaylistPage, QueueItem, Seen, Collection, CollectionPage, Recap, Device, Discover, DiscoverKind, Find, FindFull, FindKind, FindPage, GetApp, Request, Requests, Health, History, Home, LogLine, SignedIn, Stats, Storage, Kind, LibraryKind, Library, LineupData, Look, Match, Me, OnNow, Page, RecordOptions, Recordings, SearchResult, ServerInfo, Shelf, Shelves, Settings, Signals, Sources, Status, Title, User } from './types.ts';

export const newQueryClient = () => new QueryClient({ defaultOptions: { queries: { staleTime: 30_000, refetchOnWindowFocus: true, retry: (n, e) => n < 2 && !(e instanceof ApiError && e.status >= 400 && e.status < 500) } } });
/** Drops everything that was asked for as somebody else. The key of an answer says which server it came from, not who it was for. */
export const forgetAll = (q: QueryClient) => q.removeQueries({ predicate: (x) => !['me', 'server', 'invite'].includes(String(x.queryKey[1])) });
const Ctx = createContext<Api | null>(null);
export const ApiProvider = Ctx.Provider;
export function useApi(): Api { const a = useContext(Ctx); if (!a) throw new Error('No server'); return a; }

export const useGet = <T,>(key: readonly unknown[], path: string | null, o: { poll?: number | ((d: T | undefined) => number | false); keep?: boolean; stale?: number; calm?: boolean } = {}) => { const api = useApi(); return useQuery<T, Error>({ queryKey: [api.key, ...key], queryFn: () => api.get<T>(path!), enabled: path !== null, refetchInterval: typeof o.poll === 'function' ? (q) => (o.poll as (d: T | undefined) => number | false)(q.state.data) : o.poll, placeholderData: o.keep ? keepPreviousData : undefined, retryOnMount: !o.calm, ...(o.stale !== undefined && { staleTime: o.stale }) }); };
export const useServer = () => useGet<ServerInfo>(['server'], '/server');
/** Being signed out is an answer, not a failure to try again each time a screen asks. */
export const useMe = () => useGet<Me>(['me'], '/me', { calm: true });
export function useHome() {
  const q = useGet<Home>(['home'], '/home', { stale: 5_000 }), { refetch } = q, t = useGet<{ code: string; kind: string; id: number | string; who: string[] }[]>(['together'], '/together', { poll: 15_000, stale: 0 }).data?.map((x) => JSON.stringify([x.code, x.kind, x.id, x.who])).join();
  // Somebody who starts watching together shows up while others look at this page.
  const seen = useRef(t); useEffect(() => { if (t !== undefined && seen.current !== t) { if (seen.current !== undefined || t) void refetch(); seen.current = t; } }, [t, refetch]);
  return q;
}
export const useOnNow = (on: boolean) => useGet<OnNow[]>(['now'], on ? '/live/now' : null, { poll: 60_000 });
/** The On now page. Scores move, so it is asked for often while somebody looks. */
export const useOnPage = (on = true) => useGet<OnPage>(['on'], on ? '/live/on' : null, { poll: 20_000, stale: 5_000 });
export const useLeagues = () => useGet<Leagues>(['leagues'], '/live/teams', { stale: 5_000 });
export const useTeams = (league: string) => useGet<(Team & { /** Has a game in the guide */ soon: boolean })[]>(['teams', league], league && league !== 'mine' ? `/live/teams/${league}` : null, { stale: 600_000 });
export const useRecap = (year?: number) => useGet<Recap>(['recap', year], `/me/recap${query({ year, tz: -new Date().getTimezoneOffset() })}`, { keep: true });
const KINDS = { movie: ['/movies', 'Movies', 'movie'], show: ['/shows', 'TV shows', 'show'], mixed: ['/mixed', 'Movies and shows', 'title'], music: ['/music', 'Music', 'album'] } as const;
/** Where a tile of the Browse page leads. */
export const shelfPath = (s: Pick<Shelf, 'kind' | 'library'>) => KINDS[s.kind][0] + (s.library ? `?in=${s.library}` : '');
export const shelfLine = (s: Shelf) => (s.count === null ? '' : plural(s.count, KINDS[s.kind][2]));
/** What the Browse page shows. A server from before that page has one tile for each kind. */
export function useShelves() {
  const me = useMe().data, q = useGet<Shelves>(['browse', me?.apart], me?.apart === undefined ? null : '/browse?mixed=1', { stale: 5_000, keep: true }), music = me?.hasMusic;
  const old = useMemo((): Shelves => ({ apart: false, several: false, items: (['movie', 'show', ...(music ? ['music' as const] : [])] as const).map((kind) => ({ kind, library: 0, name: KINDS[kind][1], count: null, art: [], hue: null })) }), [music]);
  return { ...q, data: me && me.apart === undefined ? old : q.data };
}
/** The library a page is about, by the number in its address. One that is gone, or not kept separate any more, is everything of its kind. */
export function useShelf(kind: LibraryKind, id: number) {
  const q = useShelves(), it = id ? q.data?.items.find((s) => s.library === id && s.kind === kind) : undefined;
  return { library: it || !q.data ? id : 0, name: it?.name ?? KINDS[kind][1] };
}
/** Whether libraries stay separate, for this person on every device. */
export function useApart() {
  const api = useApi(), qc = useQueryClient(), me = useMe().data;
  return { able: me?.apart !== undefined, apart: !!me?.apart, set: async (apart: boolean) => { qc.setQueryData<Me>([api.key, 'me'], (m) => m && { ...m, apart }); try { await api.patch('/me', { apart }); } finally { await Promise.all(['me', 'browse', 'home'].map((k) => qc.invalidateQueries({ queryKey: [api.key, k] }))); } } };
}
/** The next episodes of the shows here and the new films in collections. */
export const useComing = () => useGet<ComingItem[]>(['coming'], '/coming', { stale: 300_000 });
/** Programmes this person wants to be told about. A server without that answers with an error, and then there are none. */
export const useReminders = (on = true) => useGet<Reminder[]>(['reminders'], on ? '/live/reminders' : null, { poll: 120_000, stale: 5_000 });
/** Says once that a programme somebody asked about begins, up to a minute before. TVs hear it from the server instead. */
export function useReminded(on: boolean, tell: (text: string, channel: string) => void) {
  const all = useReminders(on).data, told = useRef(new Set<number>()), [, again] = useState(0);
  useEffect(() => {
    if (!on) return; const n = nowS(), next = all?.filter((r) => !told.current.has(r.id) && r.stop > n).sort((a, b) => a.start - b.start) ?? [];
    for (const r of next.filter((r) => r.start - 60 <= n)) { told.current.add(r.id); if (n - r.start < 600) tell(`${r.title} ${r.start > n + 20 ? 'is about to begin' : 'has begun'} on ${r.channel}`, r.channelId); }
    const soon = next.find((r) => r.start - 60 > n); if (!soon) return;
    const t = setTimeout(() => again((x) => x + 1), Math.min((soon.start - 60 - n) * 1000 + 500, 3600_000)); return () => clearTimeout(t);
  });
}
export const useCollections = () => useGet<Collection[]>(['collections'], '/collections');
export const useCollection = (id: number) => useGet<CollectionPage>(['collection', id], `/collections/${id}`, { stale: 2_000 });
export const useTitle = (id: number, on = true) => useGet<Title>(['title', id], on ? `/titles/${id}` : null, { stale: 2_000 });
export const usePlaylists = (about?: { kind: string; id: number }, on = true) => useGet<Playlist[]>(['playlists', about?.kind, about?.id], on ? `/playlists${query({ kind: about?.kind, id: about?.id })}` : null, { stale: 2_000 });
export const usePlaylist = (id: number) => useGet<PlaylistPage>(['playlist', id], `/playlists/${id}`, { stale: 2_000 });
export const usePerson = (name: string) => useGet<PersonPage>(['person', name], `/people${query({ name })}`, { stale: 300_000 });
/** Asked for after the page itself, because the server may have to look on the internet. */
export const useExtras = (id: number, on = true) => useGet<Extras>(['extras', id], on ? `/titles/${id}/extras` : null, { stale: 600_000 });
export const useArtChoice = (id: number) => useGet<ArtChoice>(['art', id], `/titles/${id}/art`, { stale: 0 });
export const useFoundSubs = (o: { kind: string; id: number | string; file?: number | null; lang: string } | null) => useGet<FoundSub[]>(['foundsubs', o], o ? `/subtitles${query({ kind: o.kind, id: o.id, file: o.file ?? undefined, lang: o.lang })}` : null, { stale: 300_000 });
export function useSeen() {
  const api = useApi();
  return useInfiniteQuery({ queryKey: [api.key, 'seen'], initialPageParam: 0, queryFn: ({ pageParam }) => api.get<{ items: Seen[]; more?: boolean }>(`/me/history${query({ offset: pageParam })}`), getNextPageParam: (l, all) => (l.items.length >= 60 ? all.reduce((n, p) => n + p.items.length, 0) : undefined), staleTime: 5_000 });
}
export const useRecordings = () => { const q = useGet<Recordings>(['recordings'], '/recordings', { poll: (d) => (d?.recordings.some((r) => r.state === 'saving') ? 1_500 : 15_000), stale: 2_000 });
  // An older server knows nothing about libraries, commercials and so on.
  const data = useMemo(() => q.data && { ...PLAIN, ...q.data }, [q.data]); return { ...q, data }; };
const PLAIN: Pick<Recordings, 'places' | 'defaults' | 'findsAds'> = { places: [], defaults: { shows: 0, movies: 0, early: 60, late: 180, ads: false }, findsAds: false };
export const useStatus = (poll = 3_000) => useGet<Status>(['status'], '/status', { poll, stale: 0 });
export const useLibraries = (poll?: number) => useGet<Library[]>(['libraries'], '/libraries', { poll, stale: 0 });
export const useSources = (poll?: number) => useGet<Sources>(['sources'], '/live/sources', { poll, stale: 0 });
export const useSettings = () => useGet<Settings>(['settings'], '/settings', { stale: 0 });
export const useUsers = () => useGet<User[]>(['users'], '/users', { stale: 0 });
export const useInvites = () => useGet<{ code: string; expires: number; maxAge: number | null }[]>(['invites'], '/invites', { stale: 0 });
export const useDevices = () => useGet<{ current: number; devices: Device[] }>(['devices'], '/devices', { stale: 0 });
export const useSessions = (poll?: number) => useGet<SignedIn[]>(['sessions'], '/sessions', { poll, stale: 0 });
export const useHealth = (poll = 5_000) => useGet<Health>(['health'], '/health', { poll, stale: 0 });
/** Empty on servers from before there were any. */
export const useBackups = () => useGet<Backups>(['backups'], '/backups', { stale: 60_000 });
export const useStorage = () => useGet<Storage>(['storage'], '/storage', { stale: 60_000 });
export const useStats = (days: number, user: number) => useGet<Stats>(['stats', days, user], `/stats${query({ days, user: user || undefined })}`, { keep: true, stale: 10_000 });
export const useHistory = (user: number, offset: number, rough = false) => useGet<History>(['history', user, offset, rough], `/history${query({ user: user || undefined, offset: offset || undefined, rough: rough || undefined })}`, { keep: true, stale: 5_000 });
export const useLog = (poll?: number) => useGet<LogLine[]>(['log'], '/log', { poll, stale: 0 });
export const useMatches = (id: number, q: string | null) => useGet<Match[]>(['matches', id, q], q === null ? null : `/titles/${id}/matches${query({ q })}`);
export function useSearch(q: string) { const s = useDebounced(q.trim(), 180); return useGet<SearchResult>(['search', s], s ? `/search${query({ q: s })}` : null, { keep: true }); }

/** Titles that do not have to be on the server. */
export const useDiscover = (kind: DiscoverKind | '') => useGet<Discover>(['discover', kind], `/discover${query({ kind, music: 1 })}`, { keep: true, stale: 60_000 });
export function useFind(q: string, on = true) { const s = useDebounced(q.trim(), 350); return useGet<Find[]>(['finds', s], on && s.length > 1 ? `/discover/search${query({ q: s, music: 1 })}` : null, { keep: true, stale: 60_000 }); }
export function useFindList(row: string) {
  const api = useApi();
  return useInfiniteQuery({ queryKey: [api.key, 'findlist', row], initialPageParam: 1, queryFn: ({ pageParam }) => api.get<FindPage>(`/discover/list${query({ row, page: pageParam })}`), getNextPageParam: (l) => (l.page < l.pages ? l.page + 1 : undefined) });
}
export function useFound(kind: FindKind, id: string) {
  return useGet<FindFull>(['found', kind, id], `/discover/${kind}/${id}`, { stale: 5_000, poll: (d) => !!d?.requests.some((r) => r.state === 'approved') && 6_000 });
}
/** Everybody's for the owner, your own for the rest. */
export function useRequests(on = true) { return useGet<Requests>(['requests'], on ? '/requests' : null, { stale: 2_000, poll: (d) => (d?.items.some((r) => r.state === 'approved' && r.stage !== 'soon' && r.stage !== 'problem' && r.stage !== 'lost') ? 6_000 : 60_000) }); }
export const useApps = () => useGet<{ radarr: GetApp; sonarr: GetApp; /** Older servers do not know it */ lidarr?: GetApp }>(['apps'], '/apps', { stale: 0 });

export interface Browse { kind: Kind | ''; genre: string; sort: string; /** Any order, but the same one for every part of the list */ seed?: number; unwatched: boolean; list?: boolean; /** Only this library */ library?: number; /** The first year of ten */ decade?: number; quality?: '4k' | 'hd' | 'sd' | '' }
const PAGE = 120;
export function useTitles(b: Browse) {
  const api = useApi();
  return useInfiniteQuery({ queryKey: [api.key, 'titles', b], initialPageParam: 0, queryFn: ({ pageParam }) => api.get<Page>(`/titles${query({ ...b, offset: pageParam, limit: PAGE })}`), getNextPageParam: (last, all) => { const n = all.length * PAGE; return n < last.total ? n : undefined; }, placeholderData: keepPreviousData });
}
export function useLineup(on = true) {
  const api = useApi();
  const q = useQuery({ queryKey: [api.key, 'lineup'], queryFn: () => api.get<LineupData>('/live', 120_000), staleTime: 300_000, enabled: on });
  const data = q.data;
  const parsed = useMemo(() => (data ? lineup(data) : null), [data]);
  return { ...q, lineup: parsed, favorites: data?.favorites ?? NONE };
}
const NONE: string[] = [];
const ASKED = ['requests', 'found', 'discover', 'finds', 'findlist', 'me'];

/** Sends a change, then refreshes whatever it could have touched. */
let sending = 0;
/** The look of this person, and how to change it. It shows at once here, and on their other devices with the next request. */
export function useStyle() {
  const api = useApi(), q = useQueryClient(), me = useMe().data, key = [api.key, 'me'];
  const send = (b: Record<string, unknown>, now: Partial<Me>) => { q.setQueryData<Me>(key, (m) => m && { ...m, ...now }); sending++; return api.patch('/me', b).finally(() => { /* Asked in between, the server would answer with the choice before the last one. */ if (!--sending) void q.invalidateQueries({ queryKey: key }); }); };
  return { style: styleOf(me?.look), /** The server is new enough to keep it */ able: !!me?.look,
    change: (b: Partial<Style>) => send({ look: b }, { look: { ...me?.look, ...b } }), reset: () => send({ look: null }, { look: STYLE }), face: (face: string) => send({ face }, { face }), hue: (hue: number) => send({ hue }, { hue }),
    photo: (picture: string) => api.post<{ face: string }>('/me/face', { picture }).then((r) => { q.setQueryData<Me>(key, (m) => m && { ...m, face: r.face }); }) };
}
export function useAct() {
  const api = useApi(), qc = useQueryClient();
  const fresh = (...keys: string[]) => Promise.all(keys.map((k) => qc.invalidateQueries({ queryKey: [api.key, k] })));
  return useMemo(() => ({
    fresh,
    async listed(id: number, listed: boolean) {
      qc.setQueryData<Title>([api.key, 'title', id], (t) => t && { ...t, listed });
      try { await api.post(`/titles/${id}/list`, { listed }); } finally { await fresh('home', 'titles', 'title'); }
    },
    async thumb(id: number, up: boolean | null) {
      qc.setQueryData<Title>([api.key, 'title', id], (t) => t && { ...t, thumb: up });
      try { await api.post(`/titles/${id}/thumb`, { up }); } finally { await fresh('home', 'title'); }
    },
    async remind(channel: string, programme: number, on: boolean) { await api.post(`/live/programmes/${programme}/reminder`, { channel, on }); await fresh('reminders'); },
    async dropReminder(id: number) { qc.setQueryData<Reminder[]>([api.key, 'reminders'], (l) => l?.filter((x) => x.id !== id)); try { await api.delete(`/live/reminders/${id}`); } finally { await fresh('reminders'); } },
    async watched(kind: 'movie' | 'episode' | 'show', id: number, watched: boolean, season?: number) { await api.post('/watched', { kind, id, watched, season }); await fresh('home', 'titles', 'title', 'playlist', 'collection', 'seen'); },
    /** Where to go to play a playlist (p12) or show (t34) in a new order, or in its own with `plain`. */
    async shuffle(queue: string, plain = false) { const seed = plain ? 0 : 1 + Math.floor(Math.random() * 1e9), f = await api.get<QueueItem>(`/queue${query({ queue, seed: seed || undefined })}`); return `/watch/${f.kind}/${f.id}?queue=${queue}${seed ? `&seed=${seed}` : ''}`; },
    /** Takes it out of Continue watching. */
    async pass(id: number) { qc.setQueryData<Home>([api.key, 'home'], (h) => h && { ...h, continue: h.continue.filter((c) => c.id !== id) }); try { await api.post(`/titles/${id}/pass`); } finally { await fresh('home'); } },
    async makePlaylist(name: string) { const r = await api.post<{ id: number }>('/playlists', { name }); await fresh('playlists'); return r.id; },
    async putIn(list: number, kind: 'movie' | 'episode' | 'show', id: number, season?: number) { const r = await api.post<{ added: number }>(`/playlists/${list}/items`, { kind, id, season }); await fresh('playlists', 'playlist'); return r.added; },
    async takeOut(list: number, entry: number) { qc.setQueryData<PlaylistPage>([api.key, 'playlist', list], (p) => p && { ...p, items: p.items.filter((x) => x.entry !== entry) }); try { await api.delete(`/playlists/${list}/items/${entry}`); } finally { await fresh('playlists', 'playlist'); } },
    async orderList(list: number, ids: number[]) { qc.setQueryData<PlaylistPage>([api.key, 'playlist', list], (p) => p && { ...p, items: ids.flatMap((i) => p.items.find((x) => x.entry === i) ?? []) }); try { await api.post(`/playlists/${list}/order`, { ids }); } finally { await fresh('playlist'); } },
    async editList(list: number, b: { name?: string; shared?: boolean }) { await api.patch(`/playlists/${list}`, b); await fresh('playlists', 'playlist'); },
    async dropList(list: number) { await api.delete(`/playlists/${list}`); await fresh('playlists'); },
    async editTitle(id: number, b: Record<string, unknown>) { await api.patch(`/titles/${id}`, b); await fresh('title', 'titles', 'home', 'art', 'collection'); },
    async favorite(id: string, favorite: boolean) {
      qc.setQueryData<LineupData>([api.key, 'lineup'], (d) => d && { ...d, favorites: favorite ? [...d.favorites.filter((x) => x !== id), id] : d.favorites.filter((x) => x !== id) });
      try { await api.post(`/live/channels/${id}/favorite`, { favorite }); } catch (e) { void fresh('lineup'); throw e; } await fresh('now');
    },
    async follow(t: Team, follow: boolean) {
      const put = (l: Team[]) => (follow ? [...l.filter((x) => x.id !== t.id), t] : l.filter((x) => x.id !== t.id)), mark = (p: Player) => (p.id === t.id ? { ...p, mine: follow } : p);
      qc.setQueryData<Leagues>([api.key, 'leagues'], (d) => d && { ...d, teams: put(d.teams) }); qc.setQueryData<OnPage>([api.key, 'on'], (d) => d && { ...d, teams: put(d.teams), games: d.games.map((g) => ({ ...g, away: mark(g.away), home: mark(g.home) })) });
      try { await api.post('/live/teams', { id: t.id, league: t.league, follow }); } finally { await fresh('on', 'leagues'); }
    },
    /** Gives back why it will probably be missed, if so. */
    async record(channel: string, programme: number, series: boolean, options: Partial<RecordOptions> = {}) { const r = await api.post<{ clash?: string | null }>('/recordings', { channel, programme, series, options }); await fresh('recordings'); return r.clash ?? null; },
    async editRecording(id: number, o: Partial<RecordOptions>) { await api.patch(`/recordings/${id}`, o); await fresh('recordings'); },
    async editRule(id: number, o: Partial<RecordOptions>) { await api.patch(`/rules/${id}`, o); await fresh('recordings'); },
    async orderRules(ids: number[]) { try { await api.post('/rules/order', { ids }); } finally { await fresh('recordings'); } },
    async remark(id: number) { await api.post(`/titles/${id}/marks`); },
    async dropRecording(id: number) { await api.delete(`/recordings/${id}`); await fresh('recordings'); },
    /** `parts` are the seasons of a show, or which albums of an artist. */
    async ask(f: { kind: FindKind; id: string }, parts?: (number | string)[]) { try { return await api.post<Request>('/requests', { kind: f.kind, id: f.id, [f.kind === 'artist' ? 'albums' : 'seasons']: parts }); } finally { await fresh(...ASKED); } },
    async answer(id: number, approve: boolean, note = '') { try { await api.post(`/requests/${id}`, { approve, note }); } finally { await fresh(...ASKED); } },
    async dropRequest(id: number) { await api.delete(`/requests/${id}`); await fresh(...ASKED); },
    async dropRule(id: number) { await api.delete(`/rules/${id}`); await fresh('recordings'); },
  }), [api, qc]);
}
/** For forms and buttons: running state and a message that can be shown. */
export function useSend<A extends unknown[], T>(fn: (...a: A) => Promise<T>, done?: (r: T) => void) {
  const m = useMutation<T, Error, A>({ mutationFn: (a) => fn(...a), onSuccess: done });
  return { send: (...a: A) => m.mutate(a), busy: m.isPending, error: m.error?.message ?? '', ok: m.isSuccess, clear: m.reset };
}
/** Draws again when there is something new about this one guide, and not about any other. */
export const useGuide = (epg: Epg, guide: number) => { const now = () => epg.of(guide); return useSyncExternalStore(epg.subscribe, now, now); };
/** Where someone is on a live channel's timeline, with the guide laid over it. Null until the channel is on. */
/** `look`: where somebody looks around, instead of where they are. */
export function useAir(p: Playback, epg: Epg, guide: number, look: number | null = null): Air | null {
  // Once a second is enough for a bar that is hours long. While it waits, live still moves on.
  usePlaybackOf(p, (s) => [s.session, s.seeking, s.status, s.behind < 6, Math.floor(s.position), s.status !== 'playing' && Math.floor(s.edge)]); useGuide(epg, guide);
  const s = p.state, on = !!s.session?.live, from = on ? p.clock(s.from) : 0, to = on ? p.clock(s.edge) : 0;
  useEffect(() => { if (on) void epg.load(guide, from, to + 4 * 3600); }, [on, guide, Math.floor(from / 1800), Math.floor(to / 1800)]);
  return on ? airline(look === null ? s : { from: s.from, edge: s.edge, position: Math.min(look, s.edge), behind: Math.max(0, s.edge - look) }, (t) => p.clock(t), (a, b) => (guide ? epg.range(guide, a, b).list : [])) : null;
}
/** The hue of what a channel shows at this person's place in it, for the page to lean towards. The last one stays until the next is known. */
export function useAirHue(epg: Epg, guide: number, air: Air | null): number | null {
  useGuide(epg, guide); const { style } = useStyle(), id = useDebounced(air?.here?.[0] ?? epg.at(guide, nowS())?.[0], 350), on = !!id && style.art;
  const q = useGet<{ hue: number | null }>(['air-hue', id], on ? `/live/programmes/${id}/hue` : null, { keep: true, stale: Infinity });
  return on ? q.data?.hue ?? null : null;
}
/** One stream close up, for as long as someone looks. */
export const useLook = (id: string | null | undefined, poll = 2_000) => useGet<Look>(['look', id], id ? `/play/${id}` : null, { poll, stale: 0 });
/** The lines of the panel in the player. */
export function useDetails(p: Playback, on: boolean): Facts[] {
  usePlaybackOf(p, (s) => s.session); const s = p.state, { data } = useLook(on ? s.session?.id : null); useTick(on ? 1000 : 60_000);
  return on && s.session ? details(s.session.mode, p.measured, data ?? null, s.session.live ? s.behind : null) : [];
}
/** Says once per channel that its antenna signal is weak. */
export function useWeakSignal(p: Playback, say: (t: string) => void) {
  const [weak, id] = usePlaybackOf(p, (s) => [s.signal?.bars === 1, String(s.item?.id ?? '')] as const), told = useRef('');
  useEffect(() => { if (told.current && told.current !== id) told.current = ''; if (weak && !told.current) { told.current = id; say(WEAK); } }, [weak, id]);
}
/** Every antenna channel with its signal. Asked often while the owner has everything measured. */
export function useSignals() { const api = useApi(); return useQuery<Signals, Error>({ queryKey: [api.key, 'signals'], queryFn: () => api.get<Signals>('/live/signals'), staleTime: 0, refetchInterval: (q) => (q.state.data?.measuring ? 1000 : 10_000) }); }
/** Only what `pick` takes out of it: one thing, or a list of them. What asks for this is drawn again when one of them is another. */
export function usePlaybackOf<T>(p: Playback, pick: (s: PlayState) => T): T {
  const last = useRef<T>(undefined), get = () => { const n = pick(p.state), l = last.current; return Array.isArray(n) && Array.isArray(l) && n.length === l.length && n.every((x, i) => Object.is(x, l[i])) ? l : (last.current = n); };
  return useSyncExternalStore(p.subscribe, get, get);
}
/** All about what plays except the clock, which runs several times a second: where it is now has to be asked for with `usePlaybackOf`. Whether something can be skipped or comes next is in here. */
export function usePlayback(p: Playback): PlayState {
  usePlaybackOf(p, (s) => [s.status, s.error, s.item, s.session, s.duration, s.seeking, s.signal, s.subtitle, s.loadingSubs, s.quality, s.rate, s.delay, s.sleep, p.marker, p.upNext !== null, p.party]);
  return p.state;
}
export function useDebounced<T>(v: T, ms: number): T { const [s, set] = useState(v); useEffect(() => { const t = setTimeout(() => set(v), ms); return () => clearTimeout(t); }, [v, ms]); return s; }
/** Re-renders on a timer, for clocks and progress bars. In a tab nobody looks at it waits, and catches up when somebody does. */
export function useTick(ms: number) {
  const [n, set] = useState(0);
  useEffect(() => {
    const page = (globalThis as { document?: { hidden?: boolean; addEventListener?(n: string, f: () => void): void; removeEventListener?(n: string, f: () => void): void } }).document, go = () => { if (!page?.hidden) set((x) => x + 1); }, t = setInterval(go, ms);
    page?.addEventListener?.('visibilitychange', go); return () => { clearInterval(t); page?.removeEventListener?.('visibilitychange', go); };
  }, [ms]); return n;
}
