import { useEffect, useRef, useState, type CSSProperties, type ReactNode, type Ref, type RefObject } from 'react';
import { Link, useNavigate, useSearchParams } from 'react-router';
import { plural, query, useApi, useLongTitles, useMe, useShelf, type Browse, type Kind, type Long, type Page } from '@mako/core';
import { PosterCard } from '../cards.tsx';
import { Blank, useNear, type Ways } from '../long.tsx';
import { attempt, Bones, Chips, Empty, I, Pop, prefs, Problem, Select, toast, useTitleTag } from '../ui.tsx';

const SORTS = [['title', 'By name'], ['added', 'Newest first'], ['year', 'By year'], ['rating', 'Best rated'], ['runtime', 'Shortest first'], ['random', 'Any order']] as const;
const KIND = { movie: 'movies', show: 'shows', mixed: 'movies or shows' };
const SIZES = [['4k', '4K'], ['hd', 'HD'], ['sd', 'SD']] as const;
export function LibraryPage({ kind: of }: { kind: Kind | 'mixed' | '' }) {
  const [q, setQ] = useSearchParams(), me = useMe().data!, api = useApi(), go = useNavigate(), able = me.findsSubs !== undefined, shelf = useShelf(of || 'movie', of ? Number(q.get('in')) || 0 : 0), name = of ? shelf.name : 'My list'; useTitleTag(name);
  // A mixed library shows everything, or only its movies or its shows.
  const mixed = of === 'mixed', part = q.get('kind'), kind: Kind | '' = !mixed ? of : part === 'movie' || part === 'show' ? part : '';
  const chosen = q.get('sort') ?? prefs.get(`sort.${of}`, 'title'), sort = chosen === 'runtime' && kind !== 'movie' ? 'title' : chosen, genre = q.get('genre') ?? '', unwatched = q.has('unwatched'), decade = Number(q.get('decade')) || undefined, quality = (q.get('quality') ?? '') as Browse['quality'], picked = [unwatched, decade, quality].filter(Boolean).length;
  const set = (k: string, v: string) => setQ((p) => { const n = new URLSearchParams(p); if (v) n.set(k, v); else n.delete(k); return n; }, { replace: true, preventScrollReset: true });
  const want = { kind, genre, sort, unwatched, decade, quality, list: !of, library: shelf.library || undefined }, [seed] = useState(() => 1 + Math.floor(Math.random() * 1e6)), r = useLongTitles({ ...want, seed: sort === 'random' ? seed : undefined }), [busy, setBusy] = useState(false), ways = useRef<Ways>(null), top = r.top;
  /** What fits movies need not fit shows, so the other filters start over. */
  const only = (k: Kind | '') => setQ((p) => { const n = new URLSearchParams(p); for (const x of ['kind', 'genre', 'decade', 'quality']) n.delete(x); if (k) n.set('kind', k); return n; }, { replace: true, preventScrollReset: true });
  if (r.error) return <Problem error={r.error} retry={() => void r.refetch()} />;
  if (!top) return <Bones of="grid" />;
  if (!top.total && !genre && !picked && !(mixed && kind)) return of ? <Empty title={`No ${KIND[of]} yet`}><p>{me.admin ? `Point Mako at the folder where your ${KIND[of]} are kept.` : 'The owner of this server has not added any.'}</p>{me.admin && <Link className="btn main" to="/settings/libraries"><I n="plus" />Add a library</Link>}</Empty>
    : <Empty title="Your list is empty"><p>Add a movie or show to your list from its page, and it will be here on every device.</p><Link className="btn main" to="/browse">Browse the library</Link></Empty>;
  /** One title out of everything that is shown now, for evenings when nobody can decide. */
  const surprise = () => { setBusy(true); attempt(api.get<Page>(`/titles${query({ ...want, sort: 'random', limit: 1 })}`).then((p) => { if (p.items[0]) go(`/title/${p.items[0].id}`); else toast('Nothing matches.'); }).finally(() => setBusy(false))); };
  return <>
    <div className="tools lib">
      <h1>{name}</h1><span className="soft total">{plural(top.total, kind === 'movie' ? 'movie' : kind === 'show' ? 'show' : 'title')}</span>
      {kind === 'movie' && !shelf.library && <Link className="btn slim" to="/collections">Collections</Link>}
      <span className="grow" />
      {able && top.total > 1 && <button className="btn slim" onClick={surprise} disabled={busy} title="Pick one of these for me"><I n="shuffle" /><span className="wide">Surprise me</span></button>}
      <Pop button={(p) => <button className="btn slim" {...p}><I n="filter" />Filter{picked > 0 && <span className="count plain">{picked}</span>}</button>}>{() => <div className="filter-pop">
        <label className="line"><b className="grow">Not watched yet</b><input type="checkbox" role="switch" className="switch" checked={unwatched} onChange={(e) => set('unwatched', e.target.checked ? '1' : '')} /></label>
        {!!top.decades?.length && <><h3>From the</h3><div className="wraps">{top.decades.map((d) => <button key={d} className="chip" aria-pressed={d === decade} onClick={() => set('decade', d === decade ? '' : String(d))}>{d}s</button>)}</div></>}
        {able && kind === 'movie' && <><h3>Picture</h3><div className="wraps">{SIZES.map(([k, n]) => <button key={k} className="chip" aria-pressed={k === quality} onClick={() => set('quality', k === quality ? '' : k)}>{n}</button>)}</div></>}
        {picked > 0 && <button onClick={() => setQ((p) => { const n = new URLSearchParams(p); for (const k of ['unwatched', 'decade', 'quality']) n.delete(k); return n; }, { replace: true, preventScrollReset: true })}><I n="close" />Clear these filters</button>}</div>}</Pop>
      <Select label="Sort by" value={sort} onChange={(e) => { if (e.target.value !== 'random') prefs.set(`sort.${of}`, e.target.value); set('sort', e.target.value); }}>{SORTS.filter(([k]) => able || (k !== 'runtime' && k !== 'random')).filter(([k]) => k !== 'runtime' || kind === 'movie').map(([k, n]) => <option key={k} value={k}>{n}</option>)}</Select>
    </div>
    {(mixed || top.genres.length > 1) && <Chips className="genres" label={mixed ? 'Kind and genre' : 'Genre'}><button className="chip" aria-pressed={!genre && !(mixed && kind)} onClick={() => (mixed ? only('') : set('genre', ''))}>All</button>{mixed && <>{(['movie', 'show'] as const).map((k) => <button key={k} className="chip" aria-pressed={k === kind} onClick={() => only(k === kind ? '' : k)}>{k === 'movie' ? 'Movies' : 'TV shows'}</button>)}{top.genres.length > 0 && <i className="cleft" />}</>}{top.genres.map((g) => <button key={g} className="chip" aria-pressed={g === genre} onClick={() => set('genre', g === genre ? '' : g)}>{g}</button>)}</Chips>}
    {top.total ? <Grid name="grid" list={r} ways={ways} cell={(c) => <PosterCard c={c} />} /> : <Empty title="Nothing matches"><p>{unwatched ? 'You have watched everything here.' : mixed && kind && !genre && !picked ? `There are no ${KIND[kind]} in this library.` : 'Try fewer filters.'}</p><button className="btn" onClick={() => setQ((p) => new URLSearchParams(p.has('in') ? { in: p.get('in')! } : {}), { replace: true })}>Clear filters</button></Empty>}
    {!!top.letters?.length && <Letters at={top.letters} ways={ways} />}
    <p className="sr" role="status">{plural(top.total, 'title')}</p>
  </>;
}
const ALPHABET = ['#', ...'ABCDEFGHIJKLMNOPQRSTUVWXYZ'];
/** Any number of cards. Those far from the screen are not in the page. */
export function Grid<T extends { id: number }>({ name, list, cell, ways, square }: { name: string; list: Long<T>; cell: (x: T) => ReactNode; ways?: Ref<Ways>; square?: boolean }) {
  const n = useNear(name, list.total, true, ways); useEffect(() => list.see(n.from, n.to));
  return <div className="near" ref={n.box} style={n.tall}><ul className={name} ref={n.list as Ref<HTMLUListElement>} style={{ ...n.shift, ...(list.isPlaceholderData && { opacity: 0.5 }) } as CSSProperties}>{Array.from({ length: n.to - n.from }, (_, k) => { const i = n.from + k, x = list.at(i); return <li key={x ? `${i} ${x.id}` : i} aria-setsize={list.total} aria-posinset={i + 1}>{x ? cell(x) : <Blank square={square} />}</li>; })}</ul></div>;
}
/** Jumps to a letter in a long library. */
export function Letters({ at, ways }: { at: [string, number][]; ways: RefObject<Ways | null> }) {
  const [here, setHere] = useState(at[0][0]);
  useEffect(() => {
    let raf = 0; const look = () => { raf ||= requestAnimationFrame(() => { raf = 0; const n = ways.current?.top() ?? 0; setHere(at.findLast(([, i]) => i <= n)?.[0] ?? at[0][0]); }); };
    look(); addEventListener('scroll', look, { passive: true }); addEventListener('resize', look); return () => { cancelAnimationFrame(raf); removeEventListener('scroll', look); removeEventListener('resize', look); };
  }, [at]);
  return <nav className="az" aria-label="Jump to a letter">{ALPHABET.map((c) => { const n = at.find((x) => x[0] === c)?.[1]; return <button key={c} disabled={n === undefined} aria-current={here === c} tabIndex={here === c ? 0 : -1} onClick={() => ways.current?.go(n!)}
    onKeyDown={(e) => { const d = { ArrowDown: 'nextElementSibling', ArrowUp: 'previousElementSibling' }[e.key] as 'nextElementSibling' | undefined; if (!d) return; e.preventDefault(); let x = e.currentTarget[d] as HTMLButtonElement | null; while (x?.disabled) x = x[d] as HTMLButtonElement | null; x?.focus(); }}>{c}</button>; })}</nav>;
}
