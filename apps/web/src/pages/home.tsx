import { useEffect, useRef, useState } from 'react';
import { Link, useNavigate } from 'react-router';
import { episodeLine, facts, nowS, span, useHome, useMe, useOnNow, useTick, useApi, type Card, type OnNow } from '@mako/core';
import { GoingCard, PosterCard, POSTERS, watchPath } from '../cards.tsx';
import { MusicRail } from '../music.tsx';
import { Art, Bar, Bones, Empty, Glow, I, Img, Logo, Problem, Rail, useTitleTag } from '../ui.tsx';

/** A title's own lettering where there is any. */
function Name({ c }: { c: Card }) { const api = useApi(), [bad, set] = useState(''); return <h1 className="head">{c.logo && bad !== c.logo ? <img className="title-logo" src={api.image(c.logo, 780)} alt={c.title} onError={() => set(c.logo!)} /> : c.title}</h1>; }
export function HomePage() {
  const home = useHome(), me = useMe().data!, now = useOnNow(me.hasLive), go = useNavigate();
  const [at, setAt] = useState(0); useTitleTag(undefined);
  const h = home.data;
  // Something you are in the middle of comes first, then what is new.
  const first = h?.continue[0], picks = h ? [...(first ? [first] : []), ...h.hero.filter((c) => c.id !== first?.id)].slice(0, 5) : [];
  const hero = picks[at] ?? picks[0];
  useEffect(() => { if (at >= picks.length) setAt(0); }, [picks.length]);
  // Shows what else there is, once around, unless somebody is reading, has chosen one, or does not want things to move.
  const box = useRef<HTMLElement>(null), [turns, setTurns] = useState(() => !matchMedia('(prefers-reduced-motion: reduce)').matches);
  useEffect(() => {
    if (!turns || picks.length < 2) return;
    const t = setInterval(() => { const e = box.current; if (!e || document.hidden || scrollY > 200 || e.matches(':hover, :focus-within') || document.querySelector('dialog[open], .pop')) return; setAt((n) => { const to = (n + 1) % picks.length; if (!to) setTurns(false); return to; }); }, 9000);
    return () => clearInterval(t);
  }, [turns, picks.length]);
  if (home.error) return <Problem error={home.error} retry={() => void home.refetch()} />;
  if (!h) return <Bones of="home" />;
  if (h.empty && !me.hasLive && !me.hasMusic) return <Empty title={me.admin ? 'Your server is ready' : 'Nothing to watch yet'}><p>{me.admin ? 'Add a folder of movies or shows, or connect a TV source, and it will appear here.' : 'The owner of this server has not added anything yet.'}</p>{me.admin && <div className="acts"><Link className="btn main" to="/settings/libraries"><I n="plus" />Add a library</Link><Link className="btn" to="/settings/live">Connect live TV</Link></div>}</Empty>;
  const resume = hero && hero === first, e = hero?.episode, left = resume && hero.progress ? ((e?.runtime ?? hero.runtime ?? 0) * 60 * (1 - hero.progress)) : 0;
  const joins = h.rows.find((r) => r.id === 'together')?.items ?? [];
  return <>
    {joins.map((c) => c.together && <Link key={c.together.code} className="join" to={`/watch/${c.together.kind}/${c.together.id}?with=${c.together.code}`}><I n="people" /><span className="cut"><b>{c.title}</b> with {c.together.who.join(', ')}</span><span className="btn main">Join</span></Link>)}
    {hero && <section className="stage" aria-label="Featured" ref={box}>
      <div className="glow" aria-hidden="true">{hero.backdrop && <Glow key={hero.id} src={hero.backdrop} fade />}</div>
      <Link className="screen" to={resume ? watchPath(hero) : `/title/${hero.id}`} aria-label={resume ? `Resume ${hero.title}` : hero.title}>
        {(e?.still || hero.backdrop) ? <Img key={hero.id} src={(e?.still?.startsWith('frame:') ? hero.backdrop ?? e.still : e?.still) ?? hero.backdrop!} w={1280} eager /> : <Art title={hero.title} src={null} wide />}
        {resume && <span className="hover-play"><I n="play" /></span>}{resume && hero.progress ? <span className="over"><Bar at={hero.progress} /></span> : null}
      </Link>
      <div className="info">
        <p className="kicker">{resume ? (hero.progress ? `Continue watching${left > 60 ? `, ${span(left)} left` : ''}` : 'Next episode') : 'Recently added'}</p>
        <Name key={hero.id} c={hero} />
        <p className="facts">{e ? <b>{episodeLine(e)}</b> : facts(hero).map((f) => <span key={f} className={f === hero.certificate ? 'cert' : undefined}>{f}</span>)}</p>
        <p className="desc clamp">{e?.overview || hero.overview}</p>
        <div className="acts">
          {hero.kind === 'movie' || e ? <Link className="btn main" to={watchPath(hero)}><I n="play" />{resume && hero.progress ? 'Resume' : 'Play'}</Link> : <Link className="btn main" to={`/title/${hero.id}`}>See episodes</Link>}
          <Link className="btn" to={`/title/${hero.id}`}>Details</Link>
        </div>
        {picks.length > 1 && <ul className="queue">{picks.map((c, i) => <li key={c.id}><button aria-current={c === hero} onClick={() => { setTurns(false); setAt(i); }}>{c.backdrop && <Img src={c.backdrop} w={160} />}<span className="grow"><b className="cut">{c.title}</b><small className="cut">{c === first ? (c.progress ? 'Continue watching' : 'Next episode') : [c.year, c.genres[0]].filter(Boolean).join(' · ')}</small></span></button></li>)}</ul>}
      </div>
    </section>}
    {h.continue.length > 1 && <Rail title="Continue watching" width="clamp(210px, 21vw, 330px)" mid="38%">{h.continue.slice(1).map((c) => <li key={c.id}><GoingCard c={c} sub={c.episode ? episodeLine(c.episode) : c.runtime && c.progress ? `${span(c.runtime * 60 * (1 - c.progress))} left` : c.year} /></li>)}</Rail>}
    {now.data && now.data.length > 0 && <Rail title="On now" more="/live" width="clamp(230px, 19vw, 290px)" mid="50%">{now.data.map((c) => <li key={c.id}><NowCard c={c} onClick={() => go(`/live?ch=${c.id}`)} /></li>)}</Rail>}
    {h.rows.filter((r) => r.id !== 'together').map((r) => <Rail key={r.id} title={r.title} more={r.id === 'list' ? '/list' : /^(movies|shows|mixed)/.test(r.id) ? r.id.replace(/^(\w+)(:(\d+))?$/, (_, k, __, n) => `/${k}?sort=added${n ? `&in=${n}` : ''}`) : r.id === 'collections' ? '/collections' : r.id === 'coming' ? '/coming' : r.id.startsWith('genre:') ? `/genre/${encodeURIComponent(r.id.slice(6))}` : undefined} width={POSTERS}>{r.items.map((c) => <li key={c.id}><PosterCard c={c} /></li>)}</Rail>)}
    {!!h.music?.again.length && <MusicRail more="/music" r={{ id: 'again', title: 'Listen again', kind: 'album', items: h.music.again }} />}{!!h.music?.new.length && <MusicRail more="/music/albums?sort=added" r={{ id: 'new', title: 'New music', kind: 'album', items: h.music.new }} />}
  </>;
}
function NowCard({ c, onClick }: { c: OnNow; onClick: () => void }) {
  useTick(30_000); const p = c.programme, n = nowS();
  return <button className={`now ${c.genre || 'other'}`} style={{ width: '100%' }} onClick={onClick}>
    <span className="who"><Logo id={c.id} name={c.name} has={c.logo} /><span className="cut">{c.name}</span></span>
    <b>{p?.title ?? 'Live'}</b>{p && <><small>{span(p.stop - n)} left</small><Bar at={(n - p.start) / (p.stop - p.start)} /></>}
  </button>;
}
