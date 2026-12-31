import { useParams, useSearchParams } from 'react-router';
import { plural, useLongTitles } from '@mako/core';
import { PosterCard } from '../cards.tsx';
import { Bones, Chips, Empty, Problem, useTitleTag } from '../ui.tsx';
import { Grid } from './library.tsx';

/** Movies and shows of one genre together, the best first. */
export function GenreTitles() {
  const { name = '' } = useParams(), [q, setQ] = useSearchParams(), kind = (q.get('kind') ?? '') as '' | 'movie' | 'show', r = useLongTitles({ kind, genre: name, sort: 'rating', unwatched: false }), top = r.top; useTitleTag(name);
  if (r.error) return <Problem error={r.error} retry={() => void r.refetch()} />; if (!top) return <Bones of="grid" />;
  const chip = (k: string, n: string) => <button className="chip" aria-pressed={kind === k} onClick={() => setQ(k ? { kind: k } : {}, { replace: true, preventScrollReset: true })}>{n}</button>;
  return <><div className="tools lib"><h1>{name}</h1><span className="soft total">{plural(top.total, 'title')}</span><span className="grow" /><Chips label="Kind">{chip('', 'All')}{chip('movie', 'Movies')}{chip('show', 'TV shows')}</Chips></div>
    {top.total ? <Grid name="grid" list={r} cell={(c) => <PosterCard c={c} />} /> : <Empty title="Nothing here"><p>There is nothing of this kind on the server.</p></Empty>}</>;
}
