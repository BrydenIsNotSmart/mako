import { useEffect, useMemo, useRef } from 'react';
import { Link, useSearchParams } from 'react-router';
import { plural, useMe, useTitles, type Kind } from '@mako/core';
import { Empty, I, Loading, PosterCard, prefs, Problem, Select, useTitleTag } from '../ui.tsx';

export function LibraryPage({ kind }: { kind: Kind | '' }) {
  const [q, setQ] = useSearchParams(), me = useMe().data!, name = kind === 'movie' ? 'Movies' : kind === 'show' ? 'TV shows' : 'My list'; useTitleTag(name);
  const sort = q.get('sort') ?? prefs.get(`sort.${kind}`, 'title'), genre = q.get('genre') ?? '', unwatched = q.has('unwatched');
  const set = (k: string, v: string) => setQ((p) => { const n = new URLSearchParams(p); if (v) n.set(k, v); else n.delete(k); return n; }, { replace: true, preventScrollReset: true });
  const r = useTitles({ kind, genre, sort, unwatched, list: !kind });
  const items = useMemo(() => r.data?.pages.flatMap((p) => p.items) ?? [], [r.data]), top = r.data?.pages[0];
  const end = useRef<HTMLDivElement>(null);
  useEffect(() => { if (!r.hasNextPage) return; const o = new IntersectionObserver((e) => { if (e[0].isIntersecting && !r.isFetchingNextPage) void r.fetchNextPage(); }, { rootMargin: '1200px' }); o.observe(end.current!); return () => o.disconnect(); }, [r.hasNextPage, r.isFetchingNextPage, items.length]);
  if (r.error) return <Problem error={r.error} retry={() => void r.refetch()} />;
  if (!top) return <Loading />;
  if (!top.total && !genre && !unwatched) return kind ? <Empty title={kind === 'movie' ? 'No movies yet' : 'No shows yet'}><p>{me.admin ? `Point Mako at the folder where your ${kind === 'movie' ? 'movies' : 'shows'} are kept.` : 'The owner of this server has not added any.'}</p>{me.admin && <Link className="btn main" to="/settings/libraries"><I n="plus" />Add a library</Link>}</Empty>
    : <Empty title="Your list is empty"><p>Add a movie or show to your list from its page, and it will be here on every device.</p></Empty>;
  return <>
    <div className="tools">
      <h1>{name}</h1>
      {kind === 'movie' && <Link className="chip" to="/collections">Collections</Link>}
      <div className="chips" role="group" aria-label="Genre"><button className="chip" aria-pressed={!genre} onClick={() => set('genre', '')}>All</button>{top.genres.map((g) => <button key={g} className="chip" aria-pressed={g === genre} onClick={() => set('genre', g === genre ? '' : g)}>{g}</button>)}</div>
      <label className="check"><input type="checkbox" checked={unwatched} onChange={(e) => set('unwatched', e.target.checked ? '1' : '')} />Unwatched</label>
      <Select label="Sort by" value={sort} onChange={(e) => { prefs.set(`sort.${kind}`, e.target.value); set('sort', e.target.value); }}><option value="title">By name</option><option value="added">Newest first</option><option value="year">By year</option><option value="rating">Best rated</option></Select>
    </div>
    {items.length ? <ul className="grid" style={r.isPlaceholderData ? { opacity: 0.5 } : undefined}>{items.map((c) => <li key={c.id}><PosterCard c={c} /></li>)}</ul> : <Empty title="Nothing matches"><p>{unwatched ? 'You have watched everything here.' : 'Try another genre.'}</p><button className="btn" onClick={() => setQ({}, { replace: true })}>Clear filters</button></Empty>}
    <div ref={end} /><p className="sr" role="status">{plural(top.total, 'title')}</p>
  </>;
}
