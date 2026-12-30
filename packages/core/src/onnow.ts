/** The On now page of Live TV: games with their teams, and movies and shows by kind. */
import { day, nowS, span, time } from './format.ts';
import type { Airing, Game, OnPage, Player, ShowRow, Team } from './types.ts';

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
/** The colour of a team's half of a card. An older server only has the team's own colour, which can be too bright for white text and logos. */
export function teamBack(t: Player): string {
  if (t.back) return `#${t.back}`; if (!/^[0-9a-f]{6}$/i.test(t.color)) return '#2c3242';
  const c = [0, 2, 4].map((i) => parseInt(t.color.slice(i, i + 2), 16)), k = Math.min(1, 96 / Math.max(1, c[0] * 0.299 + c[1] * 0.587 + c[2] * 0.114));
  return `#${c.map((v, i) => Math.max([38, 40, 47][i], Math.round(v * k)).toString(16).padStart(2, '0')).join('')}`;
}
/** The logo that goes on it. */
export const teamMark = (t: Team | Player) => ('mark' in t && t.mark) || t.logo;
/** A team that lost, once that is certain. */
export const gameLost = (g: Game, t: Player) => g.state === 'over' && t.score !== null && !t.won && (g.home.won || g.away.won);
/** Under the teams: "NHL · ESPN and 1 more". */
export const gameLine = (g: Game, league: string) => [g.note || league, gameWhere(g)].filter(Boolean).join(' · ');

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
