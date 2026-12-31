import type { Api } from './api.ts';
import type { ChannelRow, LineupData, ShowRow } from './types.ts';

export interface Channel { id: string; num: number; name: string; quality: string; group: number; genre: string; guide: number; logo: boolean; key: string }
export interface Lineup { channels: Channel[]; byId: Map<string, Channel>; groups: { name: string; ix: number; count: number }[]; horizon: number; guided: number }
export function lineup(d: LineupData): Lineup {
  const counts = new Array(d.groups.length).fill(0);
  const channels = d.channels.map(([id, num, name, quality, group, genre, guide, logo]: ChannelRow) => { counts[group]++; return { id, num, name, quality, group, genre, guide, logo: !!logo, key: name.toLowerCase() }; });
  return { channels, byId: new Map(channels.map((c) => [c.id, c])), groups: d.groups.map((name, ix) => ({ name: name || 'Other', ix, count: counts[ix] })), horizon: d.horizon ?? 0, guided: channels.filter((c) => c.guide).length };
}
/** The rows somebody is about to get to are asked for together with the ones they see: `first` and `last` are the channels that lack something. */
export const around = (list: Channel[], first: number, last: number, back = 10, on = 40): number[] => [...new Set(list.slice(Math.max(0, first - back), last + on + 1).map((c) => c.guide).filter(Boolean))];
export type Filter = { type: 'all' | 'favorites' | 'recent' } | { type: 'group'; group: string };
export function filterChannels(l: Lineup, f: Filter, favorites: string[], recents: string[], guidedOnly: boolean): Channel[] {
  const pick = (ids: string[]) => ids.map((id) => l.byId.get(id)).filter((c): c is Channel => !!c);
  let out = l.channels;
  if (f.type === 'favorites') out = pick(favorites); else if (f.type === 'recent') out = pick(recents);
  else if (f.type === 'group') { const g = l.groups.find((g) => g.name === f.group); out = g ? l.channels.filter((c) => c.group === g.ix) : l.channels; }
  return guidedOnly ? out.filter((c) => c.guide) : out;
}

const BLOCK = 6 * 3600;
/** Guide data, fetched in 6 hour blocks and only for rows that are on screen. */
export class Epg {
  private blocks = new Map<string, ShowRow[]>(); private pending = new Map<string, Promise<void>>(); private wanted = new Map<number, Set<number>>(); private timer?: ReturnType<typeof setTimeout>; private listeners = new Set<() => void>();
  version = 0; private own = new Map<number, number>(); private api: Api;
  constructor(api: Api) { this.api = api; }
  subscribe = (fn: () => void) => { this.listeners.add(fn); return () => { this.listeners.delete(fn); }; };
  snapshot = () => this.version;
  /** Changes only when there is something new about this guide, for a list where every row looks after itself. */
  of(guide: number) { return this.own.get(guide) ?? 0; }
  private changed() { this.version++; for (const l of this.listeners) l(); }
  reset() { this.blocks.clear(); this.pending.clear(); for (const [g, n] of this.own) this.own.set(g, n + 1); this.changed(); }

  /** Shows overlapping [from, to), plus the blocks that are not here yet. */
  range(guide: number, from: number, to: number): { list: ShowRow[]; missing: number[] } {
    const list: ShowRow[] = [], missing: number[] = [];
    for (let b = Math.floor(from / BLOCK); b * BLOCK < to; b++) {
      const got = this.blocks.get(`${guide}:${b}`);
      if (!got) { missing.push(b); continue; }
      for (const p of got) if (p[2] > from && p[1] < to && !(list.length && list[list.length - 1][1] >= p[1])) list.push(p);
    }
    return { list, missing };
  }
  at(guide: number, t: number): ShowRow | undefined { return guide ? this.range(guide, t, t + 1).list[0] : undefined; }
  /** The latest call wins, so rows that flew past in a fast scroll are never fetched. */
  want(map: Map<number, Set<number>>) { this.wanted = map; clearTimeout(this.timer); this.timer = setTimeout(() => { for (const [b, g] of this.wanted) void this.fetch(b, [...g]); }, 50); }
  /** Fetches all of it now. Anything already on its way is not asked for twice. */
  need(map: Map<number, Set<number>>) { for (const [b, g] of map) void this.fetch(b, [...g]); }
  /** One block of these guides. What could not be fetched is left out. */
  async block(b: number, guides: number[]): Promise<Record<number, ShowRow[]>> { await this.fetch(b, guides); const out: Record<number, ShowRow[]> = {}; for (const g of guides) { const l = this.blocks.get(`${g}:${b}`); if (l) out[g] = l; } return out; }
  async load(guide: number, from: number, to: number) { if (!guide) return []; await Promise.all(this.range(guide, from, to).missing.map((b) => this.fetch(b, [guide]))); return this.range(guide, from, to).list; }
  private async fetch(b: number, guides: number[]) {
    const waits: Promise<void>[] = [], need: number[] = [];
    for (const g of guides) { const k = `${g}:${b}`; if (this.blocks.has(k)) continue; const p = this.pending.get(k); if (p) waits.push(p); else need.push(g); }
    for (let i = 0; i < need.length; i += 200) {
      const part = need.slice(i, i + 200);
      const job = this.api.get<Record<string, ShowRow[]>>(`/live/epg?from=${b * BLOCK}&to=${(b + 1) * BLOCK}&ch=${part.join(',')}`).then((r) => {
        if (this.blocks.size > 20_000) this.blocks.clear();
        for (const g of part) { this.blocks.set(`${g}:${b}`, r[g] ?? []); this.own.set(g, this.of(g) + 1); }
        this.changed();
      }).catch(() => {}).finally(() => { for (const g of part) this.pending.delete(`${g}:${b}`); });
      for (const g of part) this.pending.set(`${g}:${b}`, job);
      waits.push(job);
    }
    await Promise.all(waits);
  }
}

/** The bar under a live picture, in clock times: what aired, how much of it can still be watched, where live is and where this person is. */
export interface Air { start: number; end: number; from: number; edge: number; position: number; shows: ShowRow[]; /** On at this person's position */ here?: ShowRow; live?: ShowRow; /** Seconds behind live, 0 when watching live */ behind: number; /** Where "start over" goes, if the beginning is still there or the start of the buffer is all there is */ restart: number | null }
const HALF = 1800;
/** One step along a channel with a remote, from picture to picture, in moments of the channel. `null` starts from live, and Infinity means live. */
export function stepAir(at: number | null, by: number, from: number, edge: number, every = 10): number {
  const t = (Math.floor(Math.min(at ?? edge, edge) / every) + by * Math.max(1, Math.round(10 / every)) + 0.5) * every;
  return t >= edge - 3 ? Infinity : Math.max(from + 1, t);
}
export function airline(p: { position: number; from: number; edge: number; behind: number }, clock: (t: number) => number, shows: (from: number, to: number) => ShowRow[]): Air {
  const [from, edge, position] = [clock(p.from), clock(p.edge), clock(p.position)];
  const list = shows(from, edge + 1), live = list.find((x) => edge >= x[1] && edge < x[2]), first = list.find((x) => from >= x[1] && from < x[2]);
  // At the live edge, half a minute of delay should not show the programme that just ended.
  const at = p.behind < 6 ? edge : position, here = list.find((x) => at >= x[1] && at < x[2]);
  const start = Math.min(first?.[1] ?? from, from), end = Math.max(live?.[2] ?? start + HALF, edge + 60);
  const begun = here ? Math.max(here[1], from) : from;
  return { start, end, from, edge, position: Math.min(position, edge), shows: list, here, live, behind: p.behind < 6 ? 0 : p.behind, restart: position - begun > 20 ? begun : null };
}
