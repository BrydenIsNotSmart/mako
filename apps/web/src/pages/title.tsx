import { lazy, Suspense, useLayoutEffect, useRef, useState } from 'react';
import { Link, useNavigate, useParams } from 'react-router';
import { airedOn, bytes, chosenFile, episodeCode, episodeDay, facts, hueOf, nextOn, quality, saveVersion, seasonName, span, useAct, useApi, useExtras, useMatches, useMe, useSend, useTitle, versionLabels, type Episode, type Extras, type MediaFile, type Title } from '@mako/core';
import { CollectionRail } from './collections.tsx';
import { CastRail, PosterCard, POSTERS, PutIn } from '../cards.tsx';
import { DownloadDialog } from '../downloads.tsx';
import { who } from '../platform.tsx';
import { Art, attempt, Bar, Bones, Chips, Dialog, I, Img, Pop, Problem, Rail, Spinner, toast, useHue, useTitleTag } from '../ui.tsx';
import { prefs } from '../prefs.ts';
import { EditTitle } from './edit.tsx';

const OnTv = lazy(() => import('./ontv.tsx'));
/** A description. A long one shows its beginning, and the rest when somebody wants it. */
function Words({ text }: { text: string }) {
  const box = useRef<HTMLParagraphElement>(null), [all, setAll] = useState(false), [long, setLong] = useState(false);
  useLayoutEffect(() => { const e = box.current!, look = () => { if (!all) setLong(e.scrollHeight > e.clientHeight + 4); }, o = new ResizeObserver(look); look(); o.observe(e); return () => o.disconnect(); }, [all, text]);
  return <><p ref={box} className={all ? 'desc' : 'desc clamp four'}>{text}</p>{long && <button className="link-btn" aria-expanded={all} onClick={() => setAll(!all)}>{all ? 'Less' : 'More'}</button>}</>;
}
export function TitlePage() {
  const id = Number(useParams().id), q = useTitle(id), t = q.data;
  useHue(t ? t.hue ?? hueOf(t.title) : null); useTitleTag(t?.title);
  if (q.error) return <Problem error={q.error} retry={() => void q.refetch()} />;
  return t ? <About key={id} t={t} /> : <Bones of="title" />;
}
type Put = { kind: 'movie' | 'episode' | 'show'; id: number; season?: number; name: string };
type Copy = { kind: 'movie' | 'episode'; id: number; file?: number; name: string; height?: number };
function Versions({ files, active, pick }: { files: MediaFile[]; active: number; pick: (id: number) => void }) {
  const labels = versionLabels(files);
  return <div className="versions" role="radiogroup" aria-label="Version" onClick={(e) => e.stopPropagation()}>
    {files.map((f, i) => <button key={f.id} role="radio" aria-checked={f.id === active} title={f.path} onClick={() => pick(f.id)}>{labels[i]}</button>)}
  </div>;
}
function About({ t }: { t: Title }) {
  const me = useMe().data!, act = useAct(), go = useNavigate(), able = me.findsSubs !== undefined, extras = useExtras(t.id, able).data, [open, setOpen] = useState<'fix' | 'edit' | null>(null), [put, setPut] = useState<Put | null>(null), [copy, setCopy] = useState<Copy | null>(null), [clip, setClip] = useState<Extras['web'][number] | null>(null), [noLogo, setNoLogo] = useState(false), [, setRev] = useState(0), api = useApi();
  const episode = t.next?.id ?? t.episodes?.[0]?.id; useLayoutEffect(() => { void api.post(`/titles/${t.id}/ready${episode ? `?episode=${episode}` : ''}`).catch(() => {}); }, [api, t.id, episode]);
  const movie = t.kind === 'movie', file = movie ? chosenFile(prefs, me.id, 'movie', t.id, t.files) : t.files[0], next = t.next, firstEp = next ?? t.episodes?.[0], epFile = !movie && firstEp ? chosenFile(prefs, me.id, 'episode', firstEp.id, firstEp.files) : undefined, at = movie ? (t.position ?? 0) : 0, len = file?.duration ?? (t.runtime ?? 0) * 60;
  const pickFile = (fid: number) => { saveVersion(prefs, me.id, 'movie', t.id, fid, t.files[0]?.id); setRev((n) => n + 1); };
  const fileQ = movie && t.files.length > 1 && file ? `?file=${file.id}` : !movie && firstEp?.files && firstEp.files.length > 1 && epFile ? `?file=${epFile.id}` : '';
  const to = movie ? `/watch/movie/${t.id}${fileQ}` : firstEp ? `/watch/episode/${firstEp.id}${fileQ}` : null;
  const overTo = movie ? `/watch/movie/${t.id}?from=0${t.files.length > 1 && file ? `&file=${file.id}` : ''}` : to ? `${to}${fileQ ? '&' : '?'}from=0` : null;
  const label = movie ? (at > 0 ? 'Resume' : 'Play') : next ? `${next.progress ? 'Resume' : 'Play'} ${episodeCode(next)}` : 'Watch again';
  const own = extras?.here.find((x) => x.what === 'Trailer'), web = extras?.web.find((x) => x.what === 'Trailer'), show = (x: Extras['web'][number]) => (who.platform === 'desktop' ? undefined : (e: React.MouseEvent) => { e.preventDefault(); setClip(x); });
  return <div style={{ position: 'relative' }}>
    <div className="sheer" aria-hidden="true" style={{ marginTop: -64 }}>{t.backdrop && <Img src={t.backdrop} w={1920} eager />}</div>
    <section className="about">
      <h1 className="head">{t.logo && !noLogo ? <img className="title-logo" src={api.image(t.logo, 780)} alt={t.title} onError={() => setNoLogo(true)} /> : t.title}</h1>
      <p className="facts">{facts(t).map((f) => <span key={f} className={f === t.certificate ? 'cert' : undefined}>{f}</span>)}{t.rating ? <span>{t.rating.toFixed(1)} out of 10</span> : null}{t.over && !t.coming && <span>Ended</span>}</p>
      {t.tagline && <p className="tagline">{t.tagline}</p>}
      {t.overview && <Words text={t.overview} />}
      {t.coming && <p className="next-on"><I n="calendar" /><span><b>New episode</b> {nextOn(t.coming)}</span></p>}
      {at > 0 && <div className="when" style={{ marginTop: 20 }}><Bar at={at / len} />{span(len - at)} left</div>}
      <div className="acts" style={{ marginTop: 20 }}>
        {to && <Link className="btn main" to={to}><I n="play" />{label}</Link>}
        {at > 0 && overTo && <Link className="btn" to={overTo}><I n="replay" />Start over</Link>}
        {own ? <Link className="btn" to={`/watch/extra/${own.id}`}><I n="film" />Trailer</Link> : web && <a className="btn" href={tube(web.youtube)} target="_blank" rel="noreferrer" onClick={show(web)}><I n="film" />Trailer</a>}
        {movie && <button className="icon-btn solid seen" aria-pressed={t.watched} aria-label={t.watched ? 'Mark as not watched' : 'Mark as watched'} title={t.watched ? 'Watched. Click to undo.' : 'Mark as watched'} onClick={() => attempt(act.watched('movie', t.id, !t.watched), t.watched ? 'Marked as not watched' : 'Marked as watched')}><I n="check" /></button>}
        <button className="btn my-list" aria-pressed={t.listed} onClick={() => attempt(act.listed(t.id, !t.listed))}><I n="heart" /><span>{t.listed ? 'In my list' : 'My list'}</span></button>
        {t.thumb !== undefined && <span className="thumbs" role="group" aria-label="What you think of it">{([[true, 'thumbUp', 'I like this', 'More like this will come up on your home page'], [false, 'thumbDown', 'Not for me', 'You will see less like this']] as const).map(([up, icon, name, said]) => <button key={icon} className="icon-btn solid" aria-pressed={t.thumb === up} aria-label={name} title={name} onClick={() => attempt(act.thumb(t.id, t.thumb === up ? null : up), t.thumb === up ? undefined : said)}><I n={icon} /></button>)}</span>}
        <Pop button={(p) => <button className="icon-btn solid" aria-label="More" {...p}><I n="more" /></button>}>{(close) => <>
          {!movie && <button onClick={() => { close(); attempt(act.watched('show', t.id, !t.watched), t.watched ? 'Marked as not watched' : 'Marked as watched'); }}><I n="check" />{t.watched ? 'Mark as not watched' : 'Mark as watched'}</button>}
          {able && !movie && (t.episodes?.length ?? 0) > 1 && <button onClick={() => { close(); attempt(act.shuffle(`t${t.id}`).then((p) => go(p))); }}><I n="shuffle" />Shuffle episodes</button>}
          {able && <button onClick={() => { close(); setPut({ kind: t.kind, id: t.id, name: t.title }); }}><I n="queue" />Add to a playlist</button>}
          {me.download && movie && <button onClick={() => { close(); setCopy({ kind: 'movie', id: t.id, file: t.files.length > 1 ? file?.id : undefined, name: t.title, height: file?.video?.height }); }}><I n="save" />Download</button>}
          {me.admin && <><h3>For the owner</h3>{able && <button onClick={() => { close(); setOpen('edit'); }}><I n="pencil" />Edit details and artwork</button>}
            <button onClick={() => { close(); setOpen('fix'); }}><I n="search" />This is something else</button>
            <button onClick={() => { close(); attempt(act.remark(t.id), 'Mako looks for intros and credits again'); }}><I n="refresh" />Find intros and credits again</button></>}
        </>}</Pop>
      </div>
      {movie && file && t.files.length > 1 && <Versions files={t.files} active={file.id} pick={pickFile} />}
      {file && movie && <p className="tech" title={file.path}>{[...quality(file), bytes(file.size)].map((x) => <span key={x}>{x}</span>)}</p>}
    </section>
    {t.episodes && t.episodes.length > 0 && <Episodes t={t} user={me.id} able={able} put={setPut} copy={me.download ? setCopy : undefined} onPick={() => setRev((n) => n + 1)} />}
    {!!t.showings?.length && <Suspense><OnTv title={t.title} kind={t.kind} all={t.showings} /></Suspense>}
    {t.people.length > 0 && <CastRail people={t.people} open={able} />}
    {extras && extras.here.length + extras.web.length > 0 && <Rail title="Trailers and extras" width="clamp(200px, 19vw, 290px)" mid="40%">
      {extras.here.map((x) => <li key={x.id}><Link className="card" to={`/watch/extra/${x.id}`}><Art title={x.name} src={t.backdrop} wide><span className="hover-play"><I n="play" /></span></Art><b className="cut">{x.name}</b><small>{x.what}</small></Link></li>)}
      {extras.web.map((x) => <li key={x.youtube}><a className="card" href={tube(x.youtube)} target="_blank" rel="noreferrer" onClick={show(x)}><Art title={x.name} src={x.image ?? t.backdrop} wide w={400}><span className="hover-play"><I n="play" /></span></Art><b className="cut">{x.name}</b><small>{x.what} · YouTube</small></a></li>)}</Rail>}
    {t.collection && <CollectionRail c={t.collection} />}
    {t.similar.length > 0 && <Rail title={movie ? 'More like this' : 'Similar shows'} width={POSTERS}>{t.similar.map((c) => <li key={c.id}><PosterCard c={c} /></li>)}</Rail>}
    {open === 'fix' && <FixMatch t={t} onClose={() => setOpen(null)} />}{open === 'edit' && <EditTitle t={t} onClose={() => setOpen(null)} />}
    {put && <PutIn {...put} onClose={() => setPut(null)} />}{copy && <DownloadDialog {...copy} onClose={() => setCopy(null)} />}{clip && <Clip x={clip} onClose={() => setClip(null)} />}
  </div>;
}
const tube = (id: string) => `https://www.youtube.com/watch?v=${encodeURIComponent(id)}`;
/** A trailer from YouTube, on this page. */
export const Clip = ({ x, onClose }: { x: { youtube: string; name: string }; onClose: () => void }) => <Dialog title={x.name} className="clip" onClose={onClose}><iframe src={`https://www.youtube-nocookie.com/embed/${encodeURIComponent(x.youtube)}?autoplay=1&rel=0`} title={x.name} allow="autoplay; encrypted-media; fullscreen; picture-in-picture" allowFullScreen referrerPolicy="strict-origin-when-cross-origin" /><p className="soft small">Plays from YouTube. <a href={tube(x.youtube)} target="_blank" rel="noreferrer" style={{ textDecoration: 'underline' }}>Open it there</a></p></Dialog>;

function Episodes({ t, user, able, put, copy, onPick }: { t: Title; user: number; able: boolean; put: (p: Put) => void; copy?: (c: Copy) => void; onPick: () => void }) {
  const seasons = [...new Set(t.episodes!.map((e) => e.season))], [s, setS] = useState(t.next?.season ?? seasons[0]), act = useAct(), go = useNavigate();
  const list = t.episodes!.filter((e) => e.season === s), done = list.every((e) => e.watched), left = list.filter((e) => !e.watched).length;
  return <section className="row-sec season"><header className="season-head">
    {seasons.length > 1 ? <Chips label="Season">{seasons.map((n) => <button key={n} className="chip" aria-pressed={n === s} onClick={() => setS(n)}>{seasonName(n)}</button>)}</Chips> : <h2>{seasonName(s)}</h2>}
    <span className="soft small season-left">{done ? 'All watched' : left < list.length ? `${left} of ${list.length} to watch` : `${list.length} ${list.length === 1 ? 'episode' : 'episodes'}`}</span><span className="grow" />
    {t.find && <Link className="btn quiet" to={`/discover/show/${t.find}`}><I n="plus" />More seasons</Link>}
    <Pop button={(p) => <button className="icon-btn" aria-label={`Options for ${seasonName(s)}`} title="Options" {...p}><I n="more" /></button>}>{(c) => <>
      <button onClick={() => { c(); attempt(act.watched('show', t.id, !done, s)); }}><I n="check" />{done ? 'Mark season as not watched' : 'Mark season as watched'}</button>
      {able && <button onClick={() => { c(); put({ kind: 'show', id: t.id, season: s, name: seasonName(s) }); }}><I n="queue" />Add season to a playlist</button>}</>}</Pop></header>
    <ul className="eps">{list.map((e) => { const f = chosenFile(prefs, user, 'episode', e.id, e.files), fq = e.files && e.files.length > 1 && f ? `?file=${f.id}` : ''; return <Ep key={e.id} e={e} file={f} next={e.id === t.next?.id} title={t.title} open={() => go(`/watch/episode/${e.id}${fq}`)} pick={(fid) => { saveVersion(prefs, user, 'episode', e.id, fid, e.files?.[0]?.id); onPick(); }} put={able ? () => put({ kind: 'episode', id: e.id, name: e.name }) : undefined} copy={copy && (() => copy({ kind: 'episode', id: e.id, file: e.files && e.files.length > 1 ? f?.id : undefined, name: e.name, height: f?.video?.height }))} />; })}</ul>
  </section>;
}
function Ep({ e, file, next, title, open, pick, put, copy }: { e: Episode; file?: MediaFile; next: boolean; title: string; open: () => void; pick: (id: number) => void; put?: () => void; copy?: () => void }) {
  const act = useAct(), mark = () => attempt(act.watched('episode', e.id, !e.watched)), many = (e.files?.length ?? 0) > 1;
  return <li className={next ? 'ep next' : 'ep'} onClick={open}>
    <Art title={title} src={e.still} wide><span className="hover-play"><I n="play" /></span>{e.watched && <span className="badge seen"><I n="check" /></span>}{e.progress ? <Bar at={e.progress} /> : null}</Art>
    <div><h3><button onClick={(x) => { x.stopPropagation(); open(); }}>{!episodeDay(e) && <span>{e.number}</span>}{e.name}</button></h3><small>{[e.runtime ? span(e.runtime * 60) : '', e.aired && !episodeDay(e) ? airedOn(e.aired) : ''].filter(Boolean).join(' · ')}</small>{many && file && <Versions files={e.files!} active={file.id} pick={pick} />}{e.overview && <p className="clamp">{e.overview}</p>}</div>
    <div className="ep-acts" onClick={(x) => x.stopPropagation()}><button className="icon-btn seen" aria-pressed={e.watched} aria-label={e.watched ? `Mark ${e.name} as not watched` : `Mark ${e.name} as watched`} title={e.watched ? 'Watched. Click to undo.' : 'Mark as watched'} onClick={mark}><I n="check" /></button>
      {(put || copy) && <Pop button={(p) => <button className="icon-btn" aria-label={`Options for ${e.name}`} title="Options" {...p}><I n="more" /></button>}>{(c) => <>{e.progress ? <Link to={`/watch/episode/${e.id}?from=0${many && file ? `&file=${file.id}` : ''}`} onClick={c}><I n="replay" />Start over</Link> : null}{put && <button onClick={() => { c(); put(); }}><I n="queue" />Add to a playlist</button>}{copy && <button onClick={() => { c(); copy(); }}><I n="save" />Download</button>}</>}</Pop>}</div>
  </li>;
}
function FixMatch({ t, onClose }: { t: Title; onClose: () => void }) {
  const api = useApi(), act = useAct(), [text, setText] = useState(t.title), [q, setQ] = useState(t.title), m = useMatches(t.id, q);
  const pick = useSend((provider: string, id: string) => api.post(`/titles/${t.id}/matches`, { provider, id }), () => { void act.fresh('title', 'titles', 'home', 'extras'); toast('Details updated'); onClose(); });
  return <Dialog title="What is it really?" onClose={onClose}>
    <p className="soft" style={{ marginTop: -8 }}>If Mako took it for something else, choose the right one here.</p>
    <form className="acts" style={{ flexWrap: 'nowrap' }} onSubmit={(e) => { e.preventDefault(); setQ(text.trim()); }}><input className="input" value={text} onChange={(e) => setText(e.target.value)} aria-label="Title to look for" /><button className="btn main" style={{ height: 44 }}>Search</button></form>
    {pick.error && <p className="err">{pick.error}</p>}
    {m.isFetching ? <div className="center" style={{ minHeight: 160 }}><Spinner /></div> : m.error ? <p className="err">{m.error.message}</p> : m.data?.length ? <div className="hits" style={{ padding: 0, margin: '0 -12px' }}>{m.data.map((x) => <button key={x.provider + x.id} className="hit" disabled={pick.busy} onClick={() => pick.send(x.provider, x.id)}><Art title={x.title} src={x.poster} w={120} /><span className="grow"><b>{x.title}{x.year ? ` (${x.year})` : ''}</b><small className="clamp" style={{ WebkitLineClamp: 2 }}>{x.overview}</small></span></button>)}</div>
      : <p className="soft">{t.kind === 'movie' ? 'Nothing found. Movie details need a free TMDB key, which you can add in server settings.' : 'Nothing found. Try the original name of the show.'}</p>}
  </Dialog>;
}
