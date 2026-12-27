import { useState } from 'react';
import { Link, useParams } from 'react-router';
import { hueOf, plural, requestLine, useAct, useCollection, useCollections, type CollectionItem, type CollectionPage as Page, type MissingPart } from '@mako/core';
import { PosterCard } from '../cards.tsx';
import { Art, attempt, Bones, Empty, I, Img, Problem, Rail, toast, useHue, useTitleTag } from '../ui.tsx';

const told = (c: { have: number; total: number; watched: number }) => [c.have < c.total ? `${c.have} of ${c.total} here` : plural(c.total, 'film'), c.watched ? (c.watched === c.have ? 'all watched' : `${c.watched} watched`) : ''].filter(Boolean).join(' · ');

export function CollectionsPage() {
  const q = useCollections(); useTitleTag('Collections');
  if (q.error) return <Problem error={q.error} retry={() => void q.refetch()} />;
  if (!q.data) return <Bones of="grid" />;
  if (!q.data.length) return <Empty title="No collections yet"><p>Films that belong together, like the parts of a series, are gathered here by themselves. That needs a TMDB key, or a set named in the films' NFO files.</p></Empty>;
  return <>
    <div className="tools"><h1>Collections</h1><Link className="chip" to="/movies">All movies</Link></div>
    <ul className="grid">{q.data.map((c) => <li key={c.id}><Link className="card" to={`/collection/${c.id}`}>
      <Art title={c.name} src={c.poster}>{c.have && c.watched >= c.have ? <span className="badge seen" title="Watched"><I n="check" /></span> : <span className="badge" title={told(c)}>{c.have}/{c.total}</span>}</Art>
      <b className="cut">{c.name}</b><small className="cut">{told(c)}</small>
    </Link></li>)}</ul>
  </>;
}

export function CollectionPage() {
  const id = Number(useParams().id), q = useCollection(id), c = q.data;
  useHue(c ? hueOf(c.name) : null); useTitleTag(c?.name);
  if (q.error) return <Problem error={q.error} retry={() => void q.refetch()} />;
  return c ? <Whole c={c} /> : <Bones of="title" />;
}
function Whole({ c }: { c: Page }) {
  const act = useAct(), [busy, setBusy] = useState(false);
  const free = c.items.filter((x): x is MissingPart => !x.here && !x.request);
  // Asks one at a time, so a weekly limit stops the rest with its own message.
  const askAll = async () => {
    setBusy(true); let n = 0;
    try { for (const p of free) { await act.ask({ kind: 'movie', id: String(p.tmdb) }); n++; } toast(`Asked for ${plural(n, 'film')}`); }
    catch (e) { toast(n ? `Asked for ${plural(n, 'film')}. ${(e as Error).message}` : (e as Error).message); }
    finally { setBusy(false); await act.fresh('collection', 'collections', 'title'); }
  };
  const next = c.next, started = c.watched > 0;
  return <div style={{ position: 'relative' }}>
    <div className="sheer" aria-hidden="true" style={{ marginTop: -64 }}>{c.backdrop && <Img src={c.backdrop} w={1920} eager />}</div>
    <section className="about">
      <p className="kicker">Collection</p>
      <h1 className="head">{c.name}</h1>
      <p className="facts"><span>{told(c)}</span></p>
      {c.overview && <p className="desc">{c.overview}</p>}
      <div className="acts" style={{ marginTop: 20 }}>
        {next && <Link className="btn main" to={`/watch/movie/${next.id}`}><I n="play" />{started ? `Next: ${next.title}` : `Start with ${next.title}`}</Link>}
        {c.ask && free.length > 0 && <button className="btn" disabled={busy} onClick={() => void askAll()}><I n="plus" />{free.length === 1 ? `Ask for ${free[0].title}` : `Ask for the ${free.length} missing`}</button>}
      </div>
    </section>
    <section className="row-sec"><header><h2>In order</h2></header>
      <ul className="grid">{c.items.map((x, i) => <li key={x.here ? `t${x.id}` : `m${x.tmdb}`}><Part x={x} n={i + 1} ask={!!c.ask} /></li>)}</ul>
    </section>
  </div>;
}
/** A film of the collection, whether it is here or not. */
function Part({ x, n, ask }: { x: CollectionItem; n?: number; ask: boolean }) {
  if (x.here) return <div className="part">{n && <span className="nth">{n}</span>}<PosterCard c={x} /></div>;
  const line = x.request ? requestLine(x.request) : x.soon ? (x.date ? `Out ${x.date}` : 'Not out yet') : ask ? 'Not here, can be asked for' : 'Not here';
  const card = <><Art title={x.title} src={x.poster}><span className="badge" title={line}>{x.request ? <I n="list" /> : <I n="plus" />}</span></Art><b className="cut">{x.title}</b><small className="cut">{[x.year, line].filter(Boolean).join(' · ')}</small></>;
  return <div className="part missing">{n && <span className="nth">{n}</span>}{ask ? <Link className="card" to={`/discover/movie/${x.tmdb}`} title={line}>{card}</Link> : <span className="card">{card}</span>}</div>;
}
/** On a film's page: the others it belongs with. */
export function CollectionRail({ c }: { c: Page }) {
  return <Rail title={`${c.name}: ${told(c)}`} more={`/collection/${c.id}`} width="clamp(116px, 11.4vw, 178px)">{c.items.map((x) => <li key={x.here ? `t${x.id}` : `m${x.tmdb}`}><Part x={x} ask={c.ask ?? true} /></li>)}</Rail>;
}
