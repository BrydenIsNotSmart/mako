import { useDeferredValue, useState, type CSSProperties, type MouseEvent } from 'react';
import { Link, useNavigate, useSearchParams } from 'react-router';
import { airingLine, airingRow, day, findTeams, gameColors, gameName, gameWhen, initials, nowS, onSections, onViews, time, useAct, useLeagues, useLineup, useMe, useOnPage, useRecordings, useTeams, useTick, type Airing, type Game, type OnPage, type OnSection, type Player, type Team } from '@mako/core';
import { POSTERS } from '../cards.tsx';
import { Art, attempt, Bar, Chips, Dialog, Empty, I, Img, Loading, Logo, prefs, Problem, Rail, useTitleTag } from '../ui.tsx';
import { LiveTabs } from './dvr.tsx';
import { RecordButton, Showing } from './live.tsx';

/** What is on right now: games with their teams, then movies and shows by kind. */
export function OnNow() {
  const me = useMe().data!, q = useOnPage(me.hasLive), l = useLineup(me.hasLive).lineup, recs = useRecordings().data, go = useNavigate(), [s] = useSearchParams(); useTitleTag('On now'); useTick(20_000);
  const [game, setGame] = useState<string | null>(null), [show, setShow] = useState<Airing | null>(null), [pick, setPick] = useState(false), [asked, setAsked] = useState(() => prefs.get('teamsAsked', false));
  if (!me.hasLive) return <><LiveTabs now="on" /><Empty title="No channels yet"><p>{me.admin ? 'Connect live TV, and this page shows what is on.' : 'The owner of this server has not connected any channels yet.'}</p>{me.admin && <Link className="btn main" to="/settings/live"><I n="plus" />Connect live TV</Link>}</Empty></>;
  if (q.error && !q.data) return <Problem error={q.error} retry={() => void q.refetch()} />; if (!q.data) return <><LiveTabs now="on" /><Loading /></>;
  const d = q.data, views = onViews(d), view = views.some((v) => v.id === s.get('show')) ? s.get('show')! : '', list = onSections(d, view), sport = !view || view === 'sports', watch = (id: string) => void go(`/live?ch=${encodeURIComponent(id)}`);
  const open = (g: Game, more?: boolean) => { const on = g.on.filter((x) => x.start <= nowS()); if (!more && g.state !== 'over' && on.length === 1 && g.on.length === 1) watch(on[0].id); else setGame(g.id); };
  const recorded = (id: string, start: number) => recs?.recordings.find((r) => r.channelId === id && r.start === start && r.state !== 'failed')?.state, picked = d.games.find((g) => g.id === game), ch = show && l?.byId.get(show.id);
  const mine = list.some((x) => x.id === 'mine');
  return <div className="on-page"><LiveTabs now="on" />
    <div className="tools on-views"><Chips nav label="What to show">{views.map((v) => <Link key={v.id} className="chip" replace aria-current={v.id === view ? 'page' : undefined} to={v.id ? `/live/on?show=${v.id}` : '/live/on'}>{v.name}</Link>)}</Chips>{d.scores && sport && <button className="btn quiet" onClick={() => setPick(true)} aria-label={d.teams.length ? 'Your teams' : 'Choose teams'}><I n="heart" /><span className="wide">{d.teams.length ? 'Your teams' : 'Choose teams'}</span></button>}</div>
    {sport && d.scores && !d.teams.length && !asked && d.games.length > 0 && <div className="on-ask"><I n="heart" /><p className="grow"><b>Follow your teams</b><span>Their games come first here, up to a week ahead.</span></p><button className="btn main" onClick={() => setPick(true)}>Choose teams</button><button className="icon-btn" aria-label="Not now" onClick={() => { setAsked(true); prefs.set('teamsAsked', true); }}><I n="close" /></button></div>}
    {sport && d.scores && d.teams.length > 0 && !mine && <p className="on-none soft">None of your teams are on your channels in the next week.</p>}
    {!list.length && <Empty title="Nothing to show"><p>The guide has nothing for right now. The channels themselves may still be on.</p><Link className="btn main" to="/live"><I n="guide" />Open the guide</Link></Empty>}
    {list.map((x) => <Section key={x.id} x={x} d={d} grid={view === 'sports' ? x.id !== 'mine' : !!view} open={open} watch={watch} more={setShow} />)}
    {picked && <GameSheet g={picked} d={d} watch={watch} recorded={recorded} byId={l?.byId} onClose={() => setGame(null)} />}
    {show && ch && <Showing c={ch} p={airingRow(show)} recorded={recorded(show.id, show.start)} onClose={() => setShow(null)} watch={() => watch(show.id)} />}
    {pick && <TeamPicker onClose={() => setPick(false)} />}
  </div>;
}
function Section({ x, d, grid, open, watch, more }: { x: OnSection; d: OnPage; grid: boolean; open: (g: Game, more?: boolean) => void; watch: (id: string) => void; more: (a: Airing) => void }) {
  const items = x.kind === 'games' ? x.items.map((g) => <li key={g.id}><GameCard g={g} league={x.id === g.league ? '' : d.leagues.find((l) => l.id === g.league)?.name ?? ''} open={open} /></li>) : x.items.map((a) => <li key={`${a.id}.${a.programme}`}><AiringCard a={a} poster={x.posters} watch={watch} more={more} /></li>);
  const look = x.kind === 'games' ? 'games' : x.posters ? 'posters' : 'tv';
  if (grid) return <section className={`row-sec on-${look}`} aria-label={x.title}><header><h2>{x.title}</h2></header><ul className="grid">{items}</ul></section>;
  return <div className={`on-${look}`}><Rail title={x.title} more={x.more && `/live/on?show=${x.more}`} width={x.kind === 'games' ? 'clamp(244px, 21vw, 320px)' : x.posters ? POSTERS : 'clamp(168px, 16vw, 248px)'} mid={x.kind === 'games' ? '50%' : undefined}>{items}</Rail></div>;
}
/** A logo, or the first letters for a team that has none here. */
const Badge = ({ t, big }: { t: Team; big?: boolean }) => { const [bad, set] = useState(false); return <span className={big ? 'team-logo big' : 'team-logo'} aria-hidden="true">{t.logo && !bad ? <Img src={t.logo} w={big ? 160 : 96} onBad={() => set(true)} /> : <span>{t.abbr || initials(t.name)}</span>}</span>; };
const tint = (g: Game) => { const c = gameColors(g); return c ? ({ '--a': c[0], '--b': c[1] } as CSSProperties) : undefined; };
const Side = ({ t, g }: { t: Player; g: Game }) => <span className={`team-row${g.state === 'over' && t.score !== null && !t.won && (g.home.won || g.away.won) ? ' lost' : ''}`}><Badge t={t} />{t.rank > 0 && <small>{t.rank}</small>}<b className="cut">{t.short}</b>{t.mine && <I n="heart" />}{t.score !== null && <em>{t.score}</em>}</span>;
const When = ({ g }: { g: Game }) => <span className={`when-tag ${g.state}`}>{g.state === 'live' && <i />}{gameWhen(g)}</span>;
function GameCard({ g, league, open }: { g: Game; league: string; open: (g: Game, more?: boolean) => void }) {
  return <button className="game" style={tint(g)} aria-label={`${gameName(g)}, ${gameWhen(g)}, ${g.on.map((o) => o.name).join(', ')}`} onClick={() => open(g)} onContextMenu={(e) => { e.preventDefault(); open(g, true); }}>
    <span className="game-top">{(g.note || league) && <span className="cut">{g.note || league}</span>}<When g={g} /></span><Side t={g.away} g={g} /><Side t={g.home} g={g} />
    <span className="game-on">{g.on[0] && <><Logo id={g.on[0].id} name={g.on[0].name} has={g.on[0].logo} /><span className="cut">{g.on[0].name}</span></>}{g.on.length > 1 && <small>+{g.on.length - 1}</small>}</span>
  </button>;
}
function AiringCard({ a, poster, watch, more }: { a: Airing; poster: boolean; watch: (id: string) => void; more: (a: Airing) => void }) {
  const ask = (e: MouseEvent) => { e.preventDefault(); more(a); };
  return <><Link className="card" to={`/live?ch=${encodeURIComponent(a.id)}`} onContextMenu={ask}><Art title={a.title} src={a.art} wide={!poster} w={poster ? 400 : 520}><Bar at={Math.min(1, Math.max(0, (nowS() - a.start) / (a.stop - a.start)))} /><span className="hover-play"><I n="play" /></span></Art>
    <b className="cut">{a.title}{a.year ? <span className="soft"> {a.year}</span> : null}</b><small className="cut">{airingLine(a)}</small></Link><button className="card-more" onClick={ask} aria-label={`About ${a.title}`}><I n="more" /></button></>;
}
function GameSheet({ g, d, watch, recorded, byId, onClose }: { g: Game; d: OnPage; watch: (id: string) => void; recorded: (id: string, start: number) => ReturnType<typeof String> | undefined; byId?: Map<string, Parameters<typeof RecordButton>[0]['c']>; onClose: () => void }) {
  const act = useAct(), n = nowS(), league = d.leagues.find((l) => l.id === g.league)?.name;
  const side = (t: Player) => <div className="big-side"><Badge t={t} big /><b>{t.rank > 0 && <small>{t.rank} </small>}{t.short}</b>{t.id && d.scores && <button className="btn" aria-pressed={t.mine} aria-label={t.mine ? `Stop following ${t.name}` : `Follow ${t.name}`} onClick={() => attempt(act.follow(t, !t.mine))}><I n="heart" />{t.mine ? 'Following' : 'Follow'}</button>}</div>;
  return <Dialog title={[league, g.note].filter(Boolean).join(' · ')} onClose={onClose} className="game-sheet">
    <div className="versus" style={tint(g)}>{side(g.away)}<div className="score">{g.away.score !== null && g.home.score !== null && <strong>{g.away.score}<span>–</span>{g.home.score}</strong>}<When g={g} /></div>{side(g.home)}</div>
    <ul className="list">{g.on.map((o) => { const c = byId?.get(o.id), rec = recorded(o.id, o.start) as Parameters<typeof RecordButton>[0]['on']; return <li key={o.id + o.start} className="line"><Logo id={o.id} name={o.name} has={o.logo} /><div className="grow"><b className="cut" style={{ display: 'block' }}>{o.name}</b><p>{[`Channel ${o.num}`, o.start > n ? `${day(o.start)}, ${time(o.start)}` : `until ${time(o.stop)}`, o.note].filter(Boolean).join(' · ')}</p></div>
      <div className="acts">{c && o.stop > n && <RecordButton c={c} p={[o.programme, o.start, o.stop, o.title, '', '', null, null, null, 0, 0]} on={rec} />}{o.start <= n && <button className="btn main" onClick={() => watch(o.id)}><I n="play" />Watch</button>}</div></li>; })}</ul>
  </Dialog>;
}
export function TeamPicker({ onClose }: { onClose: () => void }) {
  const q = useLeagues(), act = useAct(), [league, setLeague] = useState(''), [text, setText] = useState(''), typed = useDeferredValue(text), at = league || q.data?.leagues[0]?.id || '', t = useTeams(at), mine = q.data?.teams ?? [];
  const tile = (x: Team, soon?: boolean) => { const on = mine.some((m) => m.id === x.id); return <li key={x.id}><button className="team" aria-pressed={on} style={{ '--a': `#${x.color || '444'}` } as CSSProperties} onClick={() => attempt(act.follow(x, !on))}><Badge t={x} big /><b>{x.name}</b>{soon && <small>In the guide</small>}{on && <span className="badge"><I n="check" /></span>}</button></li>; };
  const list = findTeams(t.data ?? [], typed);
  return <Dialog title="Your teams" onClose={onClose} className="teams"><p className="soft">Games of the teams you follow come first on the On now page. Everyone chooses their own.</p>
    {mine.length > 0 && <div className="wraps">{mine.map((x) => <button key={x.id} className="chip" onClick={() => attempt(act.follow(x, false))} aria-label={`Stop following ${x.name}`}>{x.short}<I n="close" /></button>)}</div>}
    {q.error ? <p className="err">{q.error.message}</p> : <><Chips label="League">{q.data?.leagues.map((l) => <button key={l.id} className="chip" aria-pressed={l.id === at} onClick={() => { setLeague(l.id); setText(''); }}>{l.name}</button>)}</Chips>
      <input className="input" type="search" placeholder="Find a team" aria-label="Find a team" value={text} onChange={(e) => setText(e.target.value)} />
      <div className="team-box">{t.error ? <p className="err">{t.error.message}</p> : !t.data ? <Loading /> : list.length ? <ul className="team-grid">{list.map((x) => tile(x, x.soon))}</ul> : <p className="soft">No team here matches.</p>}</div></>}
    <div className="acts end"><button className="btn main" onClick={onClose}>Done</button></div>
  </Dialog>;
}
