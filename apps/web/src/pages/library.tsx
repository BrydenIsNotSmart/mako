import { useEffect, useMemo, useRef, useState } from 'react';
import { Link, useNavigate, useSearchParams } from 'react-router';
import { plural, query, useApi, useMe, useShelf, useTitles, type Browse, type Kind, type Page } from '@mako/core';
import { PosterCard } from '../cards.tsx';
import { attempt, Bones, Chips, Empty, I, Pop, prefs, Problem, Select, toast, useTitleTag } from '../ui.tsx';

const SORTS = [['title', 'By name'], ['added', 'Newest first'], ['year', 'By year'], ['rating', 'Best rated'], ['runtime', 'Shortest first'], ['random', 'Any order']] as const;
const SIZES = [['4k', '4K'], ['hd', 'HD'], ['sd', 'SD']] as const;
export function LibraryPage({ kind }: { kind: Kind | '' }) {
  const [q, setQ] = useSearchParams(), me = useMe().data!, api = useApi(), go = useNavigate(), able = me.findsSubs !== undefined, shelf = useShelf(kind || 'movie', kind ? Number(q.get('in')) || 0 : 0), name = kind ? shelf.name : 'My list'; useTitleTag(name);
  const sort = q.get('sort') ?? prefs.get(`sort.${kind}`, 'title'), genre = q.get('genre') ?? '', unwatched = q.has('unwatched'), decade = Number(q.get('decade')) || undefined, quality = (q.get('quality') ?? '') as Browse['quality'], picked = [unwatched, decade, quality].filter(Boolean).length;
  const set = (k: string, v: string) => setQ((p) => { const n = new URLSearchParams(p); if (v) n.set(k, v); else n.delete(k); return n; }, { replace: true, preventScrollReset: true });
  const want = { kind, genre, sort, unwatched, decade, quality, list: !kind, library: shelf.library || undefined }, r = useTitles(want), [busy, setBusy] = useState(false);
  const items = useMemo(() => { const seen = new Set<number>(); return r.data?.pages.flatMap((p) => p.items).filter((c) => !seen.has(c.id) && seen.add(c.id)) ?? []; }, [r.data]), top = r.data?.pages[0];
  const end = useRef<HTMLDivElement>(null);
  useEffect(() => { if (!r.hasNextPage || !end.current) return; const o = new IntersectionObserver((e) => { if (e[0].isIntersecting && !r.isFetchingNextPage) void r.fetchNextPage(); }, { rootMargin: '1200px' }); o.observe(end.current); return () => o.disconnect(); }, [r.hasNextPage, !!r.error, r.isFetchingNextPage, items.length]);
  if (r.error) return <Problem error={r.error} retry={() => void r.refetch()} />;
  if (!top) return <Bones of="grid" />;
  if (!top.total && !genre && !picked) return kind ? <Empty title={kind === 'movie' ? 'No movies yet' : 'No shows yet'}><p>{me.admin ? `Point Mako at the folder where your ${kind === 'movie' ? 'movies' : 'shows'} are kept.` : 'The owner of this server has not added any.'}</p>{me.admin && <Link className="btn main" to="/settings/libraries"><I n="plus" />Add a library</Link>}</Empty>
    : <Empty title="Your list is empty"><p>Add a movie or show to your list from its page, and it will be here on every device.</p></Empty>;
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
      <Select label="Sort by" value={sort} onChange={(e) => { if (e.target.value !== 'random') prefs.set(`sort.${kind}`, e.target.value); set('sort', e.target.value); }}>{SORTS.filter(([k]) => able || (k !== 'runtime' && k !== 'random')).filter(([k]) => k !== 'runtime' || kind === 'movie').map(([k, n]) => <option key={k} value={k}>{n}</option>)}</Select>
    </div>
    {top.genres.length > 1 && <Chips className="genres" label="Genre"><button className="chip" aria-pressed={!genre} onClick={() => set('genre', '')}>All</button>{top.genres.map((g) => <button key={g} className="chip" aria-pressed={g === genre} onClick={() => set('genre', g === genre ? '' : g)}>{g}</button>)}</Chips>}
    {items.length ? <ul className="grid" style={r.isPlaceholderData ? { opacity: 0.5 } : undefined}>{items.map((c) => <li key={c.id}><PosterCard c={c} /></li>)}</ul> : <Empty title="Nothing matches"><p>{unwatched ? 'You have watched everything here.' : 'Try fewer filters.'}</p><button className="btn" onClick={() => setQ((p) => new URLSearchParams(p.has('in') ? { in: p.get('in')! } : {}), { replace: true })}>Clear filters</button></Empty>}
    {!!top.letters?.length && <Letters at={top.letters} more={async () => { const n = await r.fetchNextPage(); return !n.error && n.hasNextPage; }} />}
    <div ref={end} /><p className="sr" role="status">{plural(top.total, 'title')}</p>
  </>;
}
const ALPHABET = ['#', ...'ABCDEFGHIJKLMNOPQRSTUVWXYZ'];
/** Jumps to a letter in a long library. What lies in between is loaded on the way. */
export function Letters({ at, more, rows: what = '.grid > li' }: { at: [string, number][]; more: () => Promise<boolean>; rows?: string }) {
  const [here, setHere] = useState(at[0][0]), [busy, setBusy] = useState(''), rows = () => document.querySelectorAll<HTMLElement>(what), run = useRef(0);
  useEffect(() => {
    let raf = 0; const look = () => { raf ||= requestAnimationFrame(() => {
      raf = 0; const l = rows(), top = l[0]?.offsetTop; if (top === undefined) return;
      let across = 1; while (across < l.length && l[across].offsetTop === top) across++;
      const high = across < l.length ? l[across].offsetTop - top : 1, n = Math.max(0, Math.floor((90 - l[0].getBoundingClientRect().top + high * 0.1) / high)) * across + across - 1;
      setHere(at.findLast(([, i]) => i <= n)?.[0] ?? at[0][0]);
    }); };
    look(); addEventListener('scroll', look, { passive: true }); addEventListener('resize', look); return () => { cancelAnimationFrame(raf); removeEventListener('scroll', look); removeEventListener('resize', look); };
  }, [at]);
  const jump = async (c: string, n: number) => {
    const mine = ++run.current; setBusy(c);
    for (let on = true; on && rows().length <= n && mine === run.current;) { on = await more(); await new Promise(requestAnimationFrame); }
    if (mine !== run.current) return; setBusy(''); const l = rows(); l[Math.min(n, l.length - 1)]?.scrollIntoView({ block: 'start' });
  };
  useEffect(() => () => { run.current++; }, []);
  return <nav className="az" aria-label="Jump to a letter">{ALPHABET.map((c) => { const n = at.find((x) => x[0] === c)?.[1]; return <button key={c} className={busy === c ? 'wait' : undefined} disabled={n === undefined} aria-current={here === c} tabIndex={here === c ? 0 : -1} onClick={() => void jump(c, n!)}
    onKeyDown={(e) => { const d = { ArrowDown: 'nextElementSibling', ArrowUp: 'previousElementSibling' }[e.key] as 'nextElementSibling' | undefined; if (!d) return; e.preventDefault(); let x = e.currentTarget[d] as HTMLButtonElement | null; while (x?.disabled) x = x[d] as HTMLButtonElement | null; x?.focus(); }}>{c}</button>; })}</nav>;
}
