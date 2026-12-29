/** The On now page of Live TV: games with their teams, and movies and shows by kind. */
import { day, nowS, span, time } from './format.ts';
import type { Airing, Game, OnPage, ShowRow, Team } from './types.ts';

export type OnSection = { id: string; title: string } & ({ kind: 'games'; items: Game[]; /** The page with all of them */ more?: string } | { kind: 'airings'; items: Airing[]; posters: boolean; more?: string });
/** "2nd 6:52", "Final", "7:00 PM" or "Tomorrow, 7:00 PM". */
export function gameWhen(g: Game): string {
  if (g.state === 'live') return g.detail || 'Live'; if (g.state === 'over') return g.detail || 'Final';
  return day(g.start) === 'Today' ? time(g.start) : `${day(g.start)}, ${time(g.start)}`;
}
/** Where it can be seen: "NBC", or "ESPN and 3 more". */
export const gameWhere = (g: Game) => (g.on[0]?.name ?? '') + (g.on.length > 1 ? ` and ${g.on.length - 1} more` : '');
/** One line for a screen reader, or a menu. */
export const gameName = (g: Game) => `${g.away.short} ${g.away.score !== null ? `${g.away.score}, ` : 'at '}${g.home.short}${g.home.score !== null ? ` ${g.home.score}` : ''}`;
export const airingLine = (a: Airing) => `${a.name} · ${span(Math.max(0, a.stop - nowS()))} left`;
/** The same programme the way the guide has it. */
export const airingRow = (a: Airing): ShowRow => [a.programme, a.start, a.stop, a.title, a.sub, '', a.season, a.episode, a.fresh === null ? null : a.fresh ? 1 : 0, a.movie ? 1 : 0, a.tag];
/** Two colours for a card, dark enough for white text. Teams nobody knows get none. */
export const gameColors = (g: Game): [string, string] | null => (g.away.color || g.home.color ? [`#${g.away.color || g.home.color}`, `#${g.home.color || g.away.color}`] : null);

/** The choices on top: everything, sports, and each kind that has something on. */
export function onViews(d: OnPage): { id: string; name: string }[] {
  const sport = d.games.length || d.rows.some((r) => r.id === 'sports');
  return [{ id: '', name: 'All' }, ...(sport ? [{ id: 'sports', name: 'Sports' }] : []), ...d.rows.filter((r) => r.id !== 'sports').map((r) => ({ id: r.id, name: r.id === 'factual' ? 'Documentaries' : r.title }))];
}
/** What the page shows for one of them. */
export function onSections(d: OnPage, view: string): OnSection[] {
  const out: OnSection[] = [], games = (id: string, title: string, items: Game[], more?: string) => { if (items.length) out.push({ id, title, kind: 'games', items, more }); };
  const near = d.games.filter((g) => !g.far), ours = (g: Game) => g.away.mine || g.home.mine, mine = d.games.filter(ours), rest = near.filter((g) => !ours(g)), rows = (l: OnPage['rows'], more = false) => { for (const r of l) out.push({ id: r.id, title: r.title, kind: 'airings', items: r.items, posters: r.id === 'movies', more: more ? r.id : undefined }); };
  if (view && view !== 'sports') { rows(d.rows.filter((r) => r.id === view)); return out; }
  games('mine', 'Your teams', mine);
  if (view === 'sports') { for (const l of d.leagues) games(l.id, l.name, near.filter((g) => g.league === l.id)); rows(d.rows.filter((r) => r.id === 'sports')); return out; }
  const on = rest.filter((g) => g.state !== 'next'), first = d.rows.filter((r) => r.id === 'movies' || r.id === 'series');
  games('live', 'Games on now', on, 'sports'); rows(first, true); games('next', 'Coming up', rest.filter((g) => g.state === 'next').slice(0, 30), 'sports'); rows(d.rows.filter((r) => !first.includes(r)), true);
  return out;
}
/** Teams that fit what somebody typed. */
export const findTeams = <X extends Team>(l: X[], q: string) => { const s = q.trim().toLowerCase(); return s ? l.filter((t) => t.name.toLowerCase().includes(s) || t.abbr.toLowerCase() === s) : l; };
/** The same colours as three stops, mixed into a dark grey, for apps that cannot mix colours themselves. */
export function gameTint(g: Game): [string, string, string] {
  const base = [30, 33, 44], c = gameColors(g), mix = (h: string) => `#${base.map((b, i) => Math.round(b + (parseInt(h.slice(1 + i * 2, 3 + i * 2), 16) - b) * 0.46).toString(16).padStart(2, '0')).join('')}`;
  return c ? [mix(c[0]), '#1e212c', mix(c[1])] : ['#262a38', '#262a38', '#262a38'];
}
