import { useEffect, useState } from 'react';
import { Link, useNavigate } from 'react-router';
import { episodeCode, facts, nowS, span, useHome, useMe, useOnNow, useTick, type Card, type OnNow } from '@mako/core';
import { Art, Bar, Empty, I, Img, Loading, Logo, PosterCard, Problem, Rail, useTitleTag } from '../ui.tsx';

export const watchPath = (c: Card) => (c.kind === 'movie' ? `/watch/movie/${c.id}` : c.episode ? `/watch/episode/${c.episode.id}` : `/title/${c.id}`);
export function HomePage() {
  const home = useHome(), me = useMe().data!, now = useOnNow(me.hasLive), go = useNavigate();
  const [at, setAt] = useState(0); useTitleTag(undefined);
  const h = home.data;
  // Something you are in the middle of comes first, then what is new.
  const first = h?.continue[0], picks = h ? [...(first ? [first] : []), ...h.hero.filter((c) => c.id !== first?.id)].slice(0, 5) : [];
  const hero = picks[at] ?? picks[0];
  useEffect(() => { if (at >= picks.length) setAt(0); }, [picks.length]);
  if (home.error) return <Problem error={home.error} retry={() => void home.refetch()} />;
  if (!h) return <Loading />;
  if (h.empty && !me.hasLive) return <Empty title={me.admin ? 'Your server is ready' : 'Nothing to watch yet'}><p>{me.admin ? 'Add a folder of movies or shows, or connect a TV source, and it will appear here.' : 'The owner of this server has not added anything yet.'}</p>{me.admin && <div className="acts"><Link className="btn main" to="/settings/libraries"><I n="plus" />Add a library</Link><Link className="btn" to="/settings/live">Connect live TV</Link></div>}</Empty>;
  const resume = hero && hero === first, e = hero?.episode, left = resume && hero.progress ? ((e?.runtime ?? hero.runtime ?? 0) * 60 * (1 - hero.progress)) : 0;
  const joins = h.rows.find((r) => r.id === 'together')?.items ?? [];
  return <>
    {joins.map((c) => c.together && <Link key={c.together.code} className="join" to={`/watch/${c.together.kind}/${c.together.id}?with=${c.together.code}`}><I n="people" /><span className="cut"><b>{c.title}</b> with {c.together.who.join(', ')}</span><span className="btn main">Join</span></Link>)}
    {hero && <section className="stage" aria-label="Featured">
      <div className="glow" aria-hidden="true">{hero.backdrop && <Img key={hero.id} src={hero.backdrop} w={320} eager />}</div>
      <Link className="screen" to={resume ? watchPath(hero) : `/title/${hero.id}`} aria-label={resume ? `Resume ${hero.title}` : hero.title}>
        {(e?.still || hero.backdrop) ? <Img key={hero.id} src={(e?.still?.startsWith('frame:') ? hero.backdrop ?? e.still : e?.still) ?? hero.backdrop!} w={1280} eager /> : <Art title={hero.title} src={null} wide />}
        {resume && hero.progress ? <span className="over"><Bar at={hero.progress} /></span> : null}
      </Link>
      <div className="info">
        <p className="kicker">{resume ? (hero.progress ? `Continue watching${left > 60 ? `, ${span(left)} left` : ''}` : 'Next episode') : 'Recently added'}</p>
        <h1 className="head">{hero.title}</h1>
        <p className="facts">{e ? <><b>{episodeCode(e)}</b><span>{e.name}</span></> : facts(hero).map((f) => <span key={f} className={f === hero.certificate ? 'cert' : undefined}>{f}</span>)}</p>
        <p className="desc clamp">{e?.overview || hero.overview}</p>
        <div className="acts">
          {hero.kind === 'movie' || e ? <Link className="btn main" to={watchPath(hero)}><I n="play" />{resume && hero.progress ? 'Resume' : 'Play'}</Link> : <Link className="btn main" to={`/title/${hero.id}`}>See episodes</Link>}
          <Link className="btn" to={`/title/${hero.id}`}>Details</Link>
        </div>
        {picks.length > 1 && <ul className="queue">{picks.map((c, i) => <li key={c.id}><button aria-current={c === hero} onClick={() => setAt(i)}><span>{c === first ? 'Resume' : c.year}</span><b className="cut">{c.title}</b></button></li>)}</ul>}
      </div>
    </section>}
    {h.continue.length > 1 && <Rail title="Continue watching" width="clamp(210px, 21vw, 330px)" mid="38%">{h.continue.slice(1).map((c) => <li key={c.id}><Link className="card" to={watchPath(c)}>
      <Art title={c.title} src={c.episode?.still ?? c.backdrop} wide w={560}><span className="hover-play"><I n="play" /></span>{c.progress ? <Bar at={c.progress} /> : null}</Art>
      <b className="cut">{c.title}</b><small className="cut">{c.episode ? `${episodeCode(c.episode)} · ${c.episode.name}` : c.runtime && c.progress ? `${span(c.runtime * 60 * (1 - c.progress))} left` : c.year}</small>
    </Link></li>)}</Rail>}
    {now.data && now.data.length > 0 && <Rail title="On now" more="/live" width="clamp(230px, 19vw, 290px)" mid="50%">{now.data.map((c) => <li key={c.id}><NowCard c={c} onClick={() => go(`/live?ch=${c.id}`)} /></li>)}</Rail>}
    {h.rows.filter((r) => r.id !== 'together').map((r) => <Rail key={r.id} title={r.title} more={r.id === 'list' ? '/list' : r.id === 'movies' ? '/movies?sort=added' : r.id === 'shows' ? '/shows?sort=added' : r.id === 'collections' ? '/collections' : undefined} width="clamp(116px, 11.4vw, 178px)">{r.items.map((c) => <li key={c.id}><PosterCard c={c} /></li>)}</Rail>)}
  </>;
}
function NowCard({ c, onClick }: { c: OnNow; onClick: () => void }) {
  useTick(30_000); const p = c.programme, n = nowS();
  return <button className={`now ${c.genre || 'other'}`} style={{ width: '100%' }} onClick={onClick}>
    <span className="who"><Logo id={c.id} name={c.name} has={c.logo} /><span className="cut">{c.name}</span></span>
    <b>{p?.title ?? 'Live'}</b>{p && <><small>{span(p.stop - n)} left</small><Bar at={(n - p.start) / (p.stop - p.start)} /></>}
  </button>;
}
