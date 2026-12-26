import { useState } from 'react';
import { Link, useNavigate, useParams } from 'react-router';
import { bytes, date, episodeCode, facts, hueOf, initials, quality, seasonName, span, useAct, useApi, useMatches, useMe, useSend, useTitle, type Episode, type Title } from '@mako/core';
import { CollectionRail } from './collections.tsx';
import { Art, attempt, Bar, Dialog, Field, I, Img, Loading, Pop, PosterCard, Problem, Rail, Spinner, toast, useHue, useTitleTag } from '../ui.tsx';

export function TitlePage() {
  const id = Number(useParams().id), q = useTitle(id), t = q.data;
  useHue(t ? t.hue ?? hueOf(t.title) : null); useTitleTag(t?.title);
  if (q.error) return <Problem error={q.error} retry={() => void q.refetch()} />;
  return t ? <About key={id} t={t} /> : <Loading />;
}
function About({ t }: { t: Title }) {
  const me = useMe().data!, act = useAct(), [fix, setFix] = useState(false), [noLogo, setNoLogo] = useState(false), api = useApi();
  const file = t.files[0], movie = t.kind === 'movie', next = t.next, at = movie ? (t.position ?? 0) : 0, len = file?.duration ?? (t.runtime ?? 0) * 60;
  const to = movie ? `/watch/movie/${t.id}` : next ? `/watch/episode/${next.id}` : t.episodes?.[0] ? `/watch/episode/${t.episodes[0].id}` : null;
  const label = movie ? (at > 0 ? 'Resume' : 'Play') : next ? `${next.progress ? 'Resume' : 'Play'} ${episodeCode(next)}` : 'Watch again';
  return <div style={{ position: 'relative' }}>
    <div className="sheer" aria-hidden="true" style={{ marginTop: -64 }}>{t.backdrop && <Img src={t.backdrop} w={1920} eager />}</div>
    <section className="about">
      <h1 className="head">{t.logo && !noLogo ? <img className="title-logo" src={api.image(t.logo, 780)} alt={t.title} onError={() => setNoLogo(true)} /> : t.title}</h1>
      <p className="facts">{facts(t).map((f) => <span key={f} className={f === t.certificate ? 'cert' : undefined}>{f}</span>)}{t.rating ? <span>{t.rating.toFixed(1)} out of 10</span> : null}</p>
      {t.tagline && <p className="tagline">{t.tagline}</p>}
      {t.overview && <p className="desc">{t.overview}</p>}
      {at > 0 && <div className="when" style={{ marginTop: 20 }}><Bar at={at / len} />{span(len - at)} left</div>}
      <div className="acts" style={{ marginTop: 20 }}>
        {to && <Link className="btn main" to={to}><I n="play" />{label}</Link>}
        {at > 0 && <Link className="btn" to={`${to}?from=0`}><I n="replay" />Start over</Link>}
        <button className="btn" aria-pressed={t.listed} onClick={() => attempt(act.listed(t.id, !t.listed))}><I n="heart" />{t.listed ? 'In my list' : 'My list'}</button>
        <Pop button={(p) => <button className="icon-btn solid" aria-label="More" {...p}><I n="more" /></button>}>{(close) => <>
          <button onClick={() => { close(); attempt(act.watched(movie ? 'movie' : 'show', t.id, !t.watched), t.watched ? 'Marked as not watched' : 'Marked as watched'); }}><I n="check" />{t.watched ? 'Mark as not watched' : 'Mark as watched'}</button>
          {me.admin && <button onClick={() => { close(); setFix(true); }}><I n="search" />Fix details and artwork</button>}
          {me.admin && <button onClick={() => { close(); attempt(act.remark(t.id), 'Mako looks for intros and credits again'); }}><I n="refresh" />Find intros and credits again</button>}
        </>}</Pop>
      </div>
      {file && movie && <p className="tech" title={file.path}>{[...quality(file), bytes(file.size), ...(t.files.length > 1 ? [`${t.files.length} versions`] : [])].map((x) => <span key={x}>{x}</span>)}</p>}
    </section>
    {t.episodes && t.episodes.length > 0 && <Episodes t={t} />}
    {t.people.length > 0 && <Rail title="Cast" width="clamp(92px, 9vw, 128px)" mid="40%">{t.people.map((p, i) => <li key={i} className="person"><span className="face">{p.image ? <Img src={p.image} w={200} /> : initials(p.name)}</span><b>{p.name}</b><small>{p.role}</small></li>)}</Rail>}
    {t.collection && <CollectionRail c={t.collection} />}
    {t.similar.length > 0 && <Rail title={movie ? 'More like this' : 'Similar shows'} width="clamp(116px, 11.4vw, 178px)">{t.similar.map((c) => <li key={c.id}><PosterCard c={c} /></li>)}</Rail>}
    {fix && <FixMatch t={t} onClose={() => setFix(false)} />}
  </div>;
}
function Episodes({ t }: { t: Title }) {
  const seasons = [...new Set(t.episodes!.map((e) => e.season))], [s, setS] = useState(t.next?.season ?? seasons[0]), act = useAct(), go = useNavigate();
  const list = t.episodes!.filter((e) => e.season === s), done = list.every((e) => e.watched);
  return <section className="row-sec"><header style={{ alignItems: 'center' }}>
    {seasons.length > 1 ? <div className="chips" role="group" aria-label="Season">{seasons.map((n) => <button key={n} className="chip" aria-pressed={n === s} onClick={() => setS(n)}>{seasonName(n)}</button>)}</div> : <h2>{seasonName(s)}</h2>}
    {t.find && <Link className="btn quiet" to={`/discover/show/${t.find}`}><I n="plus" />More seasons</Link>}
    <span className="grow" /><button className="btn quiet" onClick={() => attempt(act.watched('show', t.id, !done, s))}><I n="check" />{done ? 'Mark as not watched' : 'Mark season as watched'}</button></header>
    <ul className="eps">{list.map((e) => <Ep key={e.id} e={e} next={e.id === t.next?.id} title={t.title} open={() => go(`/watch/episode/${e.id}`)} />)}</ul>
  </section>;
}
function Ep({ e, next, title, open }: { e: Episode; next: boolean; title: string; open: () => void }) {
  const act = useAct();
  return <li className={next ? 'ep next' : 'ep'} onClick={open}>
    <Art title={title} src={e.still} wide><span className="hover-play"><I n="play" /></span>{e.watched && <span className="badge seen"><I n="check" /></span>}{e.progress ? <Bar at={e.progress} /> : null}</Art>
    <div><h3><button onClick={(x) => { x.stopPropagation(); open(); }}><span>{e.number}</span>{e.name}</button></h3><small>{[e.runtime ? span(e.runtime * 60) : '', e.aired ? date(e.aired) : ''].filter(Boolean).join(' · ')}</small>{e.overview && <p className="clamp">{e.overview}</p>}</div>
    <button className="icon-btn" aria-pressed={e.watched} aria-label={e.watched ? `Mark ${e.name} as not watched` : `Mark ${e.name} as watched`} title={e.watched ? 'Mark as not watched' : 'Mark as watched'} onClick={(x) => { x.stopPropagation(); attempt(act.watched('episode', e.id, !e.watched)); }}><I n="check" /></button>
  </li>;
}
function FixMatch({ t, onClose }: { t: Title; onClose: () => void }) {
  const api = useApi(), act = useAct(), [text, setText] = useState(t.title), [q, setQ] = useState(t.title), m = useMatches(t.id, q);
  const pick = useSend((provider: string, id: string) => api.post(`/titles/${t.id}/matches`, { provider, id }), () => { void act.fresh('title', 'titles', 'home'); toast('Details updated'); onClose(); });
  return <Dialog title="Fix details and artwork" onClose={onClose}>
    <form className="acts" style={{ flexWrap: 'nowrap' }} onSubmit={(e) => { e.preventDefault(); setQ(text.trim()); }}><input className="input" value={text} onChange={(e) => setText(e.target.value)} aria-label="Title to look for" /><button className="btn main">Search</button></form>
    {pick.error && <p className="err">{pick.error}</p>}
    {m.isFetching ? <div className="center" style={{ minHeight: 160 }}><Spinner /></div> : m.error ? <p className="err">{m.error.message}</p> : m.data?.length ? <div className="hits" style={{ padding: 0, margin: '0 -12px' }}>{m.data.map((x) => <button key={x.provider + x.id} className="hit" disabled={pick.busy} onClick={() => pick.send(x.provider, x.id)}><Art title={x.title} src={x.poster} w={120} /><span className="grow"><b>{x.title}{x.year ? ` (${x.year})` : ''}</b><small className="clamp" style={{ WebkitLineClamp: 2 }}>{x.overview}</small></span></button>)}</div>
      : <p className="soft">{t.kind === 'movie' ? 'Nothing found. Movie details need a free TMDB key, which you can add in server settings.' : 'Nothing found. Try the original name of the show.'}</p>}
  </Dialog>;
}
