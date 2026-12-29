import { useState, type ReactNode } from 'react';
import { Link, useNavigate } from 'react-router';
import { bytes, day, episodeOf, finished, moved, nowS, placeName, playOf, plural, recordForm, recordingLine, ruleLine, schedule, span, startWith, time, underway, useAct, useMe, useRecordings, useTick, type Recording, type RecordOptions, type Recordings, type Rule } from '@mako/core';
import { Art, attempt, Chips, Dialog, Empty, I, Loading, Pop, Problem, Select, toast, useTitleTag } from '../ui.tsx';

const TABS = [['schedule', 'Schedule'], ['series', 'Series'], ['recordings', 'Recordings']] as const;
/** The pages of Live TV. `n` puts a number behind some of them. */
export const LiveTabs = ({ now, n = {} }: { now: string; n?: Record<string, number> }) => <div className="tools"><h1>Live TV</h1><Chips nav label="Live TV"><Link className="chip" to="/live">Guide</Link>{[['on', 'On now'] as const, ...TABS].map(([id, name]) => <Link key={id} className="chip" aria-current={id === now ? 'page' : undefined} to={`/live/${id}`}>{name}{n[id] > 0 && <small>{n[id]}</small>}</Link>)}</Chips></div>;
export default function Dvr({ tab }: { tab: string }) {
  const q = useRecordings(), me = useMe().data!, d = q.data, now = TABS.find((t) => t[0] === tab) ?? TABS[0]; useTitleTag(now[1]); useTick(30_000);
  const [edit, setEdit] = useState<Recording | Rule | null>(null), [drop, setDrop] = useState<Recording | Rule | null>(null), act = useAct();
  if (q.error) return <Problem error={q.error} retry={() => void q.refetch()} />; if (!d) return <Loading />;
  const mine = (x: { userId: number | null }) => me.record && (me.admin || x.userId === me.id), p: Page = { d, mine, edit: setEdit, drop: setDrop }, n: Record<string, number> = { schedule: d.recordings.filter((r) => r.state === 'scheduled' || r.state === 'recording').length, series: d.rules.length, recordings: finished(d).length };
  return <><LiveTabs now={now[0]} n={n} />
    <div className="recs">{now[0] === 'schedule' ? <Schedule {...p} /> : now[0] === 'series' ? <Series {...p} admin={me.admin} /> : <Recorded {...p} />}</div>
    {edit && ('ruleId' in edit ? <Edit d={d} title={edit.title} what={{ series: false, movie: edit.movie, channel: edit.channel }} start={{ ...edit, onlyNew: false, anywhere: false, keep: 0 }} save={(o) => act.editRecording(edit.id, { library: o.library, early: o.early, late: o.late, ads: o.ads })} onClose={() => setEdit(null)} />
      : <Edit d={d} title={edit.title} what={{ series: true, movie: false, channel: edit.channel }} start={edit} save={(o) => act.editRule(edit.id, o)} onClose={() => setEdit(null)} />)}
    {drop && ('ruleId' in drop ? <Dialog title={`Delete ${drop.title}?`} onClose={() => setDrop(null)}><p className="soft">{drop.play ? `It is removed from ${placeName(d, drop.library)} and from the server for everyone.` : 'The recording is removed from the server for everyone.'}</p><div className="acts end"><button className="btn" onClick={() => setDrop(null)}>Keep</button><button className="btn main" onClick={() => { attempt(act.dropRecording(drop.id)); setDrop(null); }}>Delete</button></div></Dialog>
      : <Dialog title={`Stop recording ${drop.title}?`} onClose={() => setDrop(null)}><p className="soft">What is planned is called off. Everything recorded so far stays.</p><div className="acts end"><button className="btn" onClick={() => setDrop(null)}>Keep recording</button><button className="btn main" onClick={() => { attempt(act.dropRule(drop.id)); setDrop(null); }}>Stop</button></div></Dialog>)}
  </>;
}
interface Page { d: Recordings; mine: (x: { userId: number | null }) => boolean; edit: (x: Recording | Rule) => void; drop: (x: Recording | Rule) => void }

function Schedule({ d, mine, edit }: Page) {
  const act = useAct(), going = underway(d), days = schedule(d);
  if (!going.length && !days.length) return <Empty title="Nothing is planned"><p>Pick a show in the guide and choose Record. It appears here with everything else that is coming up.</p><Link className="btn main" to="/live"><I n="guide" />Open the guide</Link></Empty>;
  const row = (x: Recording) => <li key={x.id} className="plan-row">
    <time>{time(x.start)}<small>{span(x.stop - x.start)}</small></time>
    <div className="grow"><b className="cut">{x.title}{x.fresh && <span className="new">New</span>}</b><p className="soft small cut">{recordingLine(x)}</p>
      {x.state === 'recording' ? <p className="small rec-now">Recording now, {span(x.stop + x.late - nowS())} left</p> : x.state === 'saving' ? <p className="small soft">Saving</p> : x.clash && <p className="warn small"><I n="clock" />{x.clash}</p>}</div>
    <span className="place wide">{placeName(d, x.library)}</span>
    {x.state === 'recording' && <Link className="btn" to={`/live?ch=${encodeURIComponent(x.channelId)}`} aria-label={`Watch ${x.title}`}><I n="play" /><span className="wide">Watch</span></Link>}
    {mine(x) && x.state !== 'saving' && <Pop button={(b) => <button className="icon-btn" aria-label={`Options for ${x.title}`} {...b}><I n="more" /></button>}>{(c) => <><button onClick={() => { c(); edit(x); }}><I n="sliders" />Options</button><button onClick={() => { c(); attempt(act.dropRecording(x.id), x.state === 'recording' ? 'Saving what was recorded so far' : x.ruleId ? 'This one is skipped. The rest of the series stays.' : undefined); }}><I n="close" />{x.state === 'recording' ? 'Stop now' : x.ruleId ? 'Skip this one' : 'Do not record'}</button></>}</Pop>}
  </li>;
  const missed = d.recordings.filter((r) => r.state === 'scheduled' && r.clash).length;
  return <>{missed > 0 && <p className="note"><b>{plural(missed, 'recording')} will probably be missed.</b> Too many are on at once. {d.rules.length > 1 ? <>The order in <Link to="/live/series">Series</Link> decides who goes first.</> : 'Skip one of them to make room.'}</p>}
    {going.length > 0 && <section><h2>Now</h2><ul>{going.map(row)}</ul></section>}{days.map((g) => <section key={g.day}><h2>{g.day}</h2><ul>{g.list.map(row)}</ul></section>)}</>;
}
function Series({ d, mine, edit, drop, admin }: Page & { admin: boolean }) {
  const act = useAct();
  if (!d.rules.length) return <Empty title="No series yet"><p>Record a show from the guide and choose The series. New episodes are then recorded by themselves.</p><Link className="btn main" to="/live"><I n="guide" />Open the guide</Link></Empty>;
  const soon = (r: Rule) => d.recordings.filter((x) => x.ruleId === r.id && x.state === 'scheduled').sort((a, b) => a.start - b.start), go = (r: Rule, by: number) => attempt(act.orderRules(moved(d.rules, r.id, by)));
  return <>{d.rules.length > 1 && <p className="note">When two are on at once and there is only room for one, the one higher up is recorded. The other is recorded later if it is shown again.</p>}
    <ul className="list">{d.rules.map((r, i) => { const s = soon(r); return <li key={r.id} className="line"><span className="rank">{i + 1}</span><div className="grow"><b>{r.title}</b><p>{ruleLine(d, r)}</p><p>{s.length ? `Next: ${day(s[0].start)}, ${time(s[0].start)}${episodeOf(s[0]) ? `, ${episodeOf(s[0])}` : ''}${s.length > 1 ? ` · ${s.length} planned` : ''}` : 'Nothing in the guide right now'}</p></div>
      {admin && d.rules.length > 1 && <span className="nudge"><button className="icon-btn" disabled={!i} aria-label={`Move ${r.title} up`} title="Record this first" onClick={() => go(r, -1)}><I n="up" /></button><button className="icon-btn" disabled={i === d.rules.length - 1} aria-label={`Move ${r.title} down`} title="Record this later" onClick={() => go(r, 1)}><I n="down" /></button></span>}
      {mine(r) && <Pop button={(b) => <button className="icon-btn" aria-label={`Options for ${r.title}`} {...b}><I n="more" /></button>}>{(c) => <><button onClick={() => { c(); edit(r); }}><I n="sliders" />Options</button><button onClick={() => { c(); drop(r); }}><I n="close" />Stop recording</button></>}</Pop>}</li>; })}</ul></>;
}
function Recorded({ d, mine, drop }: Page) {
  const go = useNavigate(), act = useAct(), [every, setEvery] = useState(false), list = finished(d), good = list.filter((x) => x.state === 'done'), bad = list.filter((x) => x.state !== 'done'), old = bad.filter(mine), few = every ? bad : bad.slice(0, 3);
  if (!list.length) return <Empty title="No recordings yet"><p>Pick any show in the guide and choose Record. It is saved on the server and can be watched on every device.</p><Link className="btn main" to="/live"><I n="guide" />Open the guide</Link></Empty>;
  const row = (x: Recording) => { const p = playOf(x); return <li key={x.id} className="rec-row"><Art title={x.title} src={x.still} wide />
    <div className="grow"><b className="cut" style={{ display: 'block' }}>{x.play && x.titleId ? <Link to={`/title/${x.titleId}`}>{x.title}</Link> : x.title}</b><p className="soft small cut">{recordingLine(x)}</p><p className="soft small cut">{[`${day(x.start)}, ${time(x.start)}`, x.duration ? span(x.duration) : '', x.size ? bytes(x.size) : '', x.state === 'done' ? placeName(d, x.library) : ''].filter(Boolean).join(' · ')}</p>{x.error && <p className={x.state === 'failed' ? 'err' : 'soft small'}>{x.error}</p>}</div>
    {x.state === 'done' && <button className="btn main" aria-label={`Play ${x.title}`} onClick={() => go(`/watch/${p.kind}/${p.id}`)}><I n="play" /><span className="wide">Play</span></button>}
    {mine(x) && (x.state === 'done' ? <button className="icon-btn" aria-label={`Delete ${x.title}`} title="Delete" onClick={() => drop(x)}><I n="trash" /></button> : <button className="icon-btn" aria-label={`Remove ${x.title} from this list`} title="Remove from this list" onClick={() => attempt(act.dropRecording(x.id))}><I n="close" /></button>)}</li>; };
  // What did not work stands apart, so that it does not bury what can be watched.
  return <>{good.length > 0 && <ul>{good.map(row)}</ul>}
    {bad.length > 0 && <section><header className="with-side"><h2>Not recorded</h2>{old.length > 1 && <button className="btn quiet" onClick={() => attempt(Promise.all(old.map((x) => act.dropRecording(x.id))), 'The list is clear')}>Clear all {old.length}</button>}</header><ul>{few.map(row)}</ul>{bad.length > few.length && <button className="btn slim" style={{ marginTop: 10 }} onClick={() => setEvery(true)}>Show {bad.length - few.length} more</button>}</section>}</>;
}

function Form({ d, what, o, set }: { d: Recordings; what: { series: boolean; movie: boolean; channel: string }; o: RecordOptions; set: (o: RecordOptions) => void }) {
  return <div className="form">{recordForm(d, what, o).map((a) => <label key={a.id} className="line"><b className="grow">{a.label}</b><Select label={a.label} value={String(a.value)} onChange={(e) => set({ ...o, [a.id]: a.choices.find((c) => String(c.value) === e.target.value)!.value })}>{a.choices.map((c) => <option key={String(c.value)} value={String(c.value)}>{c.label}</option>)}</Select></label>)}</div>;
}
function Edit({ d, title, what, start, save, onClose }: { d: Recordings; title: string; what: { series: boolean; movie: boolean; channel: string }; start: RecordOptions; save: (o: RecordOptions) => Promise<unknown>; onClose: () => void }) {
  const [o, set] = useState<RecordOptions>(() => ({ library: start.library, onlyNew: start.onlyNew, anywhere: start.anywhere, early: start.early, late: start.late, keep: start.keep, ads: start.ads }));
  return <Dialog title={title} onClose={onClose}><Form d={d} what={what} o={o} set={set} /><div className="acts end"><button className="btn" onClick={onClose}>Cancel</button><button className="btn main" onClick={() => { attempt(save(o), 'Saved'); onClose(); }}>Save</button></div></Dialog>;
}
/** What is recorded, and how. The common answer is one press away. */
export function RecordDialog({ channel, programme, onClose }: { channel: { id: string; name: string }; programme: { id: number; start: number; title: string; movie: boolean; fresh: boolean | null; note?: ReactNode }; onClose: () => void }) {
  const d = useRecordings().data, act = useAct(), p = programme, [series, setSeries] = useState(false), [o, set] = useState<RecordOptions | null>(null);
  if (!d) return <Dialog title={`Record ${p.title}`} onClose={onClose}><Loading /></Dialog>;
  const now = o ?? startWith(d, p.movie, p.fresh !== null), go = () => { onClose(); void act.record(channel.id, p.id, series, now).then((clash) => toast(clash ? `Planned, but it will probably be missed. ${clash}` : series ? `${p.title} is recorded from now on` : p.start <= nowS() ? `Recording ${p.title}` : `${p.title} will be recorded`), (e: Error) => toast(e.message)); };
  return <Dialog title={`Record ${p.title}`} onClose={onClose}>
    {!p.movie && <div className="chips" role="group" aria-label="What to record"><button className="chip" aria-pressed={!series} onClick={() => setSeries(false)}>This one</button><button className="chip" aria-pressed={series} onClick={() => setSeries(true)}>The series</button></div>}
    <Form d={d} what={{ series, movie: p.movie, channel: channel.name }} o={now} set={set} />
    <div className="acts end"><button className="btn" onClick={onClose}>Cancel</button><button className="btn main" onClick={go}><I n="record" />Record</button></div>
  </Dialog>;
}
