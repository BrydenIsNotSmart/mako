import { useEffect, useMemo, useRef, useState } from 'react';
import { Link, useNavigate, useParams, useSearchParams } from 'react-router';
import { ago, canAsk, date, findFacts, findWord, hueOf, nowS, openSeasons, requestLine, requestTitle, requestTone, seasonLine, seasonsLine, useAct, useApi, useDiscover, useFindList, useFound, useMe, useRequests, useSend, type Find, type FindFull, type Kind, type Request } from '@mako/core';
import { CastRail } from '../cards.tsx';
import { Clip } from './title.tsx';
import { who } from '../platform.tsx';
import { Art, attempt, Avatar, Bar, Bones, Chips, Dialog, Empty, Field, I, Img, Pop, Problem, Rail, toast, useHue, useTitleTag } from '../ui.tsx';

const POSTERS = 'clamp(116px, 11.4vw, 178px)';
export const findPath = (f: { kind: Kind; id: string }) => `/discover/${f.kind}/${f.id}`;
const Mark = ({ f }: { f: Find }) => <>{f.state === 'coming' || f.state === 'waiting' ? <span className="badge seen" title={findWord(f)}><I n={f.state === 'waiting' ? 'clock' : 'save'} /></span> : f.state === 'here' ? <span className="badge" title="On this server"><I n="play" /></span> : null}{f.progress ? <Bar at={f.progress} /> : null}</>;
export const FindCard = ({ f }: { f: Find }) => <Link className="card" to={findPath(f)}><Art title={f.title} src={f.poster}><Mark f={f} /></Art><b className="cut">{f.title}</b><small>{f.year ?? '\u00a0'}</small></Link>;

const KINDS: [Kind | '', string][] = [['', 'All'], ['movie', 'Movies'], ['show', 'TV shows']];
export function DiscoverPage() {
  const [q, setQ] = useSearchParams(), kind = (q.get('kind') ?? '') as Kind | '', d = useDiscover(kind), me = useMe().data!, r = useRequests(me.discover); useTitleTag('Discover');
  const going = r.data?.items.filter((x) => x.state === 'waiting' || x.state === 'approved') ?? [];
  if (!me.discover) return me.admin ? <Empty title="Discover movies and shows"><p>Connect Radarr or Sonarr, and your family can browse what is not here yet and ask for it.</p><Link className="btn main" to="/settings/requests">Set up requests</Link></Empty> : <Empty title="Nothing here"><p>Discover is turned off for your account.</p></Empty>;
  return <>
    <div className="tools">
      <h1>Discover</h1>
      <Chips label="Show">{KINDS.map(([k, n]) => <button key={k} className="chip" aria-pressed={k === kind} onClick={() => setQ(k ? { kind: k } : {}, { replace: true })}>{n}</button>)}</Chips>
      <Link className="btn" to="/requests"><I n="list" />Requests{me.waiting > 0 && <span className="count">{me.waiting}</span>}</Link>
    </div>
    {d.error ? <Problem error={d.error} retry={() => void d.refetch()} /> : !d.data ? <Bones of="home" /> : <div style={d.isPlaceholderData ? { opacity: 0.5 } : undefined}>
      {d.data.genres.length > 0 && <Chips className="genres" label="Genre">{d.data.genres.map((g) => <Link key={g.row} className="chip" to={`/discover/list/${g.row}`}>{g.name}</Link>)}</Chips>}
      {d.data.rows.map((row, i) => <div key={row.id}>
        {i === 0 ? <Rail title={row.title} more={row.more ? `/discover/list/${row.id}` : undefined} width="clamp(250px, 29vw, 460px)" mid="42%">{row.items.map((f) => <li key={f.kind + f.id}><Link className="card" to={findPath(f)}>
          <Art title={f.title} src={f.backdrop} wide w={640}><Mark f={f} /></Art><b className="cut">{f.title}</b><small className="cut">{[f.kind === 'movie' ? 'Movie' : 'Show', f.year, f.genres[0]].filter(Boolean).join(' · ')}</small></Link></li>)}</Rail>
          : <Rail title={row.title} more={row.more ? `/discover/list/${row.id}` : undefined} width={POSTERS}>{row.items.map((f) => <li key={f.kind + f.id}><FindCard f={f} /></li>)}</Rail>}
        {i === 0 && going.length > 0 && <Rail title={me.admin ? 'On the way' : 'Your requests'} more="/requests" width="clamp(250px, 24vw, 340px)" mid="50%">{going.map((x) => <li key={x.id}><Going r={x} /></li>)}</Rail>}
      </div>)}
      {!d.data.rows.length && <Empty title="Nothing to discover"><p>There is nothing suitable for this account right now.</p></Empty>}
    </div>}
  </>;
}
const Going = ({ r }: { r: Request }) => <Link className="going" to={findPath({ kind: r.kind, id: r.ref })}><Art title={r.title} src={r.poster} w={160} /><span className="grow"><b className="cut">{r.title}</b>{r.seasons.length > 0 && <small className="cut">{seasonsLine(r.seasons)}</small>}<Line r={r} /></span></Link>;
/** What it is doing now, with a bar while it downloads. */
export const Line = ({ r }: { r: Request }) => { const t = requestTone(r); return <><span className={`state ${t}`}><i />{requestLine(r)}</span>{r.stage === 'downloading' && <Bar at={r.progress ?? 0} />}</>; };

export function FindListPage() {
  const row = useParams().row!, r = useFindList(row), end = useRef<HTMLDivElement>(null), title = r.data?.pages[0].title; useTitleTag(title);
  const items = useMemo(() => { const seen = new Set<string>(); return r.data?.pages.flatMap((p) => p.items).filter((f) => { const k = f.kind + f.id; return !seen.has(k) && seen.add(k); }) ?? []; }, [r.data]);
  useEffect(() => { if (!r.hasNextPage || !end.current) return; const o = new IntersectionObserver((e) => { if (e[0].isIntersecting && !r.isFetchingNextPage) void r.fetchNextPage(); }, { rootMargin: '1200px' }); o.observe(end.current); return () => o.disconnect(); }, [r.hasNextPage, !!r.error, r.isFetchingNextPage, items.length]);
  if (r.error && !r.data) return <Problem error={r.error} retry={() => void r.refetch()} />;
  if (!r.data) return <Bones of="grid" />;
  const [, kind] = row.split(':');
  return <><div className="tools"><Link className="icon-btn solid" to={kind === 'movie' || kind === 'show' ? `/discover?kind=${kind}` : '/discover'} aria-label="Back to Discover"><I n="left" /></Link><h1>{title}</h1></div>
    {items.length ? <ul className="grid">{items.map((f) => <li key={f.kind + f.id}><FindCard f={f} /></li>)}</ul> : !r.hasNextPage && <Empty title="Nothing here"><p>Everything in this list is on the server already, or not for this account.</p></Empty>}<div ref={end} /></>;
}

export function FoundPage() {
  const { kind, id } = useParams() as { kind: Kind; id: string }, q = useFound(kind, id), f = q.data;
  useHue(f ? f.hue ?? hueOf(f.title) : null); useTitleTag(f?.title);
  if (q.error && !f) return <Problem error={q.error} retry={() => void q.refetch()} />;
  return f ? <Found key={kind + id} f={f} /> : <Bones of="title" />;
}
function Found({ f }: { f: FindFull }) {
  const me = useMe().data!, api = useApi(), act = useAct(), [noLogo, setNoLogo] = useState(false), [pick, setPick] = useState(false), [clip, setClip] = useState(false), free = openSeasons(f);
  const ask = useSend((s?: number[]) => act.ask(f, s), (r) => toast(r.state === 'waiting' ? 'Requested. The owner will take a look.' : 'Requested. It is being looked for.'));
  const more = f.kind === 'show' && f.seasons.some((s) => s.state !== '' ), app = f.kind === 'movie' ? 'Radarr' : 'Sonarr';
  return <div style={{ position: 'relative' }}>
    <div className="sheer" aria-hidden="true" style={{ marginTop: -64 }}>{f.backdrop && <Img src={f.backdrop} w={1920} eager />}</div>
    <section className="about">
      <h1 className="head">{f.logo && !noLogo ? <img className="title-logo" src={api.image(f.logo, 780)} alt={f.title} onError={() => setNoLogo(true)} /> : f.title}</h1>
      <p className="facts">{findFacts(f).map((x) => <span key={x} className={x === f.certificate ? 'cert' : undefined}>{x}</span>)}{f.rating ? <span>{f.rating.toFixed(1)} out of 10</span> : null}</p>
      {f.tagline && <p className="tagline">{f.tagline}</p>}{f.overview && <p className="desc">{f.overview}</p>}
      {f.requests.length > 0 && <ul className="asked">{f.requests.map((r) => <li key={r.id}><Asked r={r} /></li>)}</ul>}
      {f.state === 'coming' && !f.requests.length && <p className="state busy" style={{ marginTop: 20 }}><i />{f.kind === 'movie' ? `${app} is already looking for this` : `${app} is already looking for this show`}</p>}
      <div className="acts" style={{ marginTop: 20 }}>
        {f.titleId && <Link className="btn main" to={`/title/${f.titleId}`}><I n="play" />{f.kind === 'movie' ? 'Watch it here' : 'See episodes here'}</Link>}
        {canAsk(f) && <button className={f.titleId ? 'btn' : 'btn main'} disabled={ask.busy} onClick={() => (f.kind === 'show' && f.seasons.length > 1 ? setPick(true) : ask.send(f.kind === 'show' ? free.map((s) => s.number) : undefined))}><I n="plus" />{ask.busy ? 'Requesting' : more ? 'Request more seasons' : 'Request'}</button>}
        {f.trailer && <a className="btn" href={`https://www.youtube.com/watch?v=${encodeURIComponent(f.trailer)}`} target="_blank" rel="noreferrer" onClick={who.platform === 'desktop' ? undefined : (e) => { e.preventDefault(); setClip(true); }}><I n="film" />Trailer</a>}{clip && f.trailer && <Clip x={{ youtube: f.trailer, name: f.title }} onClose={() => setClip(false)} />}
      </div>
      {ask.error && !pick && <p className="err" role="alert" style={{ marginTop: 12 }}>{ask.error}</p>}
      {!f.may && me.admin && f.state === '' && <p className="soft small" style={{ marginTop: 14 }}>To request {f.kind === 'movie' ? 'movies' : 'shows'}, <Link to="/settings/requests" style={{ textDecoration: 'underline' }}>connect {app}</Link>.</p>}
    </section>
    {f.kind === 'show' && f.seasons.length > 0 && <section className="row-sec"><header><h2>Seasons</h2></header><ul className="season-list">{f.seasons.map((s) => <li key={s.number}><b>Season {s.number}</b><span className={`state ${{ here: 'good', coming: 'busy', waiting: 'wait', partly: 'off', '': '' }[s.state]}`}>{s.state !== '' && <i />}{seasonLine(s)}</span></li>)}</ul></section>}
    {f.people.length > 0 && <CastRail people={f.people} open={false} />}
    {f.similar.length > 0 && <Rail title={f.kind === 'movie' ? 'More like this' : 'Similar shows'} width={POSTERS}>{f.similar.map((x) => <li key={x.kind + x.id}><FindCard f={x} /></li>)}</Rail>}
    {pick && <Seasons f={f} busy={ask.busy} error={ask.error} send={(s) => ask.send(s)} onClose={() => { setPick(false); ask.clear(); }} done={ask.ok} />}
  </div>;
}
function Seasons({ f, busy, error, send, onClose, done }: { f: FindFull; busy: boolean; error: string; send: (s: number[]) => void; onClose: () => void; done: boolean }) {
  // Long running shows would be a lot at once, so then nothing is chosen for you.
  const free = openSeasons(f).map((s) => s.number), [on, set] = useState<number[]>(free.length <= 3 ? free : []), all = free.every((n) => on.includes(n));
  useEffect(() => { if (done) onClose(); }, [done]);
  return <Dialog title={`Request ${f.title}`} onClose={onClose}>
    {free.length > 1 && <label className="line pickall"><b className="grow">All seasons</b><input type="checkbox" className="tick" ref={(e) => { if (e) e.indeterminate = on.length > 0 && !all; }} checked={all} onChange={() => set(all ? [] : free)} /></label>}
    <ul className="list seasons">{f.seasons.map((s) => { const ok = free.includes(s.number); return <li key={s.number}><label className="line" style={ok ? undefined : { opacity: 0.6 }}><span className="grow"><b>Season {s.number}</b><p>{seasonLine(s) || '\u00a0'}</p></span>{ok ? <input type="checkbox" className="tick" checked={on.includes(s.number)} onChange={() => set(on.includes(s.number) ? on.filter((x) => x !== s.number) : [...on, s.number].sort((a, b) => a - b))} /> : <I n={s.state === 'here' ? 'check' : s.state === 'waiting' ? 'clock' : 'save'} />}</label></li>; })}</ul>
    {error && <p className="err" role="alert">{error}</p>}
    <div className="acts end"><button className="btn main" disabled={!on.length || busy} onClick={() => send(on)}>{busy ? 'Requesting' : on.length ? `Request ${seasonsLine(on).toLowerCase()}` : 'Choose seasons'}</button></div>
  </Dialog>;
}
/** One request on the page of what it is for. */
function Asked({ r }: { r: Request }) {
  const me = useMe().data!;
  return <><div className="grow"><Line r={r} /><small className="soft">{[r.seasons.length ? seasonsLine(r.seasons) : '', r.mine ? 'Requested by you' : `Requested by ${r.user}`].filter(Boolean).join(' · ')}</small></div>{me.admin && <Answer r={r} />}{!me.admin && r.mine && r.state === 'waiting' && <TakeBack r={r} />}</>;
}
const TakeBack = ({ r }: { r: Request }) => { const act = useAct(); return <button className="btn quiet" onClick={() => attempt(act.dropRequest(r.id), 'Request taken back')}>Take back</button>; };
/** The owner's side: yes, no, or try once more. */
function Answer({ r }: { r: Request }) {
  const act = useAct(), [no, setNo] = useState(false), yes = useSend(() => act.answer(r.id, true), () => toast(`${r.title} is being looked for`));
  useEffect(() => { if (yes.error) toast(yes.error); }, [yes.error]);
  return <div className="acts" style={{ flexWrap: 'nowrap' }}>
    {r.state === 'waiting' ? <><button className="btn main" disabled={yes.busy} onClick={() => yes.send()}>Approve</button><button className="btn" onClick={() => setNo(true)}>Decline</button></>
      : (r.stage === 'problem' || r.stage === 'lost') && r.state === 'approved' ? <button className="btn" disabled={yes.busy} onClick={() => yes.send()}><I n="refresh" />Try again</button> : null}
    {no && <Decline r={r} onClose={() => setNo(false)} />}
  </div>;
}
function Decline({ r, onClose }: { r: Request; onClose: () => void }) {
  const act = useAct(), [note, setNote] = useState(''), box = useRef<HTMLInputElement>(null), go = useSend(() => act.answer(r.id, false, note), onClose);
  useEffect(() => box.current?.focus(), []);
  return <Dialog title={`Decline ${r.title}?`} onClose={onClose}><form style={{ display: 'grid', gap: 16 }} onSubmit={(e) => { e.preventDefault(); go.send(); }}><Field ref={box} label="Say why (optional)" value={note} maxLength={200} onChange={(e) => setNote(e.target.value)} hint={r.mine ? undefined : `${r.user} sees this next to the request.`} />{go.error && <p className="err">{go.error}</p>}<div className="acts end"><button className="btn main" disabled={go.busy}>Decline</button></div></form></Dialog>;
}

export function RequestsPage() {
  const q = useRequests(), me = useMe().data!, act = useAct(), go = useNavigate(), d = q.data; useTitleTag('Requests');
  if (q.error && !d) return <Problem error={q.error} retry={() => void q.refetch()} />;
  if (!d) return <Bones of="list" />;
  const parts: [string, Request[]][] = [[me.admin ? 'Waiting for your answer' : 'Waiting for approval', d.items.filter((r) => r.state === 'waiting')], ['On the way', d.items.filter((r) => r.state === 'approved')], ['Earlier', d.items.filter((r) => r.state === 'done' || r.state === 'declined')]];
  const open = (r: Request) => go(r.titleId ? `/title/${r.titleId}` : findPath({ kind: r.kind, id: r.ref }));
  return <div className="narrow">
    <div className="tools" style={{ paddingInline: 0 }}><h1>Requests</h1><span className="grow" />{me.admin && <Link className="btn" to="/settings/requests"><I n="gear" />Settings</Link>}{me.discover && <Link className="btn wide" to="/discover"><I n="compass" />Discover</Link>}</div>
    {d.left !== null && <p className="soft">{d.left ? `You can request ${d.left} more this week.` : 'You have used all your requests for this week.'}</p>}
    {d.trouble.map((t) => <p key={t} className="state bad notice"><i />{t}</p>)}
    {!d.items.length && <Empty title="No requests yet"><p>{me.admin ? 'When someone asks for a movie or show, it appears here for you to approve.' : 'Find something in Discover and request it. You can follow it here until it is ready to watch.'}</p></Empty>}
    {parts.map(([name, list]) => list.length > 0 && <section key={name} className="group req-group"><h2>{name}</h2><ul>{list.map((r) => <li key={r.id} className="req"><button className="req-open" onClick={() => open(r)}><Art title={r.title} src={r.poster} w={160} /><span className="grow"><b>{requestTitle(r)}{r.year && !r.seasons.length ? <small> {r.year}</small> : null}</b><Line r={r} />
      <small className="by">{me.admin && <><Avatar name={r.user} hue={r.hue} face={r.face} />{r.user}</>}<span title={date(new Date(r.created * 1000).toISOString())}>{nowS() - r.created < 60 ? 'Just now' : ago(r.created)}</span></small></span></button>
      {me.admin && <Answer r={r} />}
      {(me.admin || r.state !== 'approved') && <Pop button={(p) => <button className="icon-btn" aria-label={`Options for ${r.title}`} {...p}><I n="more" /></button>}>{(c) => <><Link to={findPath({ kind: r.kind, id: r.ref })} onClick={c}><I n="compass" />See details</Link><button onClick={() => { c(); attempt(act.dropRequest(r.id), r.state === 'waiting' ? 'Request removed' : 'Removed from this list'); }}><I n="trash" />{r.state === 'waiting' && !me.admin ? 'Take back' : 'Remove from this list'}</button></>}</Pop>}</li>)}</ul></section>)}
  </div>;
}
