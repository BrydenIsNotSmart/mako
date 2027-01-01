import { useEffect, useState } from 'react';
import { NavLink } from 'react-router';
import { ago, useBackups, bytes, clock, count, date, day, plural, span, time, useAct, useApi, useHealth, useHistory, useLibraries, useLog, useMe, useSend, useSessions, useSettings, useSources, useLook, useStats, useStatus, useStorage, useUsers, choppy, details, happened, health as healthOf, mbps, secs, type Look, type PlayKind, type SignedIn, type Stats, type Stream, type Watch, type Well } from '@mako/core';
import { Art, attempt, Avatar, Bar, Confirm, Dialog, Field, I, Loading, Logo, Pop, Problem, Select, toast } from '../ui.tsx';
import { Bars, Ranked, Stack, Trend, Week, type Slot } from '../charts.tsx';
import { FactList, SignalBars } from '../player.tsx';
import { saveText } from '../platform.tsx';

export const Pane = ({ title, lead, side, children }: { title: string; lead?: string; side?: React.ReactNode; children: React.ReactNode }) => <div className="pane"><header className={side ? 'with-side' : undefined}><div><h1>{title}</h1>{lead && <p>{lead}</p>}</div>{side}</header>{children}</div>;
export const Wait = ({ q }: { q: { error: Error | null; refetch: () => unknown } }) => (q.error ? <Problem error={q.error} retry={() => void q.refetch()} /> : <Loading />);
/** Asks for a few words. They may be left out where `optional`. */
function Words({ title, text, label, start = '', yes, optional, run, onClose }: { title: string; text?: string; label: string; start?: string; yes: string; optional?: boolean; run: (t: string) => Promise<unknown>; onClose: () => void }) { const [v, set] = useState(start), s = useSend(() => run(v.trim()), onClose); return <Dialog title={title} onClose={onClose}><form style={{ display: 'grid', gap: 16 }} onSubmit={(e) => { e.preventDefault(); s.send(); }}>{text && <p className="soft">{text}</p>}<Field label={label} value={v} onChange={(e) => set(e.target.value)} maxLength={200} autoFocus />{s.error && <p className="err">{s.error}</p>}<div className="acts end"><button type="button" className="btn" onClick={onClose}>Cancel</button><button className="btn main" disabled={s.busy || (!optional && !v.trim())}>{yes}</button></div></form></Dialog>; }
export const deviceIcon = (p: string) => (p === 'tv' ? 'tv' : p === 'web' ? 'globe' : p === 'desktop' ? 'desktop' : 'phone') as 'tv' | 'globe' | 'desktop' | 'phone';
const HOW = { direct: 'Original file', remux: 'Original quality', transcode: 'Converting' } as const;

/** How well something plays, with a sign when it does not. */
const Health = ({ of, ready }: { of: Parameters<typeof healthOf>[0]; ready?: number | null }) => { const h = healthOf(of); return h && <span className={h.bad ? 'health bad' : 'health'}><I n={h.bad ? 'warn' : 'check'} />{h.text}{ready != null && ` · ${secs(ready)} ready to play`}</span>; };
/** One stream close up: what it is made of and how it has been going for the last ten minutes. */
function CloseUp({ x }: { x: Stream }) {
  const q = useLook(x.id), l = q.data;
  if (!l) return <div className="close-up"><p className="soft small">{q.error ? 'This stream has just ended.' : 'Loading'}</p></div>;
  const ready = l.past.filter((p) => p.buffer !== null);
  return <div className="close-up"><div className="two"><Trend title="Sending" points={l.past.map((p) => [p.t, p.kbps])} show={mbps} />{ready.length > 0 && <Trend title="Ready to play on the device" points={ready.map((p) => [p.t, p.buffer!])} show={secs} />}</div>
    <FactList groups={details(l.mode, l.heard, l, x.behind != null && x.behind <= 30 ? 0 : x.behind)} />{!l.heard && <p className="soft small">The app on this device does not report waiting or dropped frames. Update it to see them.</p>}</div>;
}

export function Overview() {
  const q = useStatus(2000), s = q.data, health = useHealth().data, store = useStorage().data, kept = useBackups().data, libs = useLibraries().data, sources = useSources().data, api = useApi(), { fresh } = useAct(), [ask, setAsk] = useState<'say' | 'restart' | { stop: Stream } | { say: Stream } | null>(null), [open, setOpen] = useState('');
  const keep = useSend(() => api.post('/backups'), () => { void fresh('backups', 'storage'); toast('Backed up'); });
  if (!s) return <Wait q={q} />;
  const feeds = sources?.sources ?? [], sending = s.streams.reduce((n, x) => n + x.kbps, 0), tell = (x: Stream, order: object) => attempt(api.post(`/tvs/${x.session}`, order).then(() => new Promise((r) => setTimeout(r, 400))).then(() => fresh('status')));
  const restart = async () => {
    const was = s.started; await api.post('/restart'); toast('Restarting');
    for (let i = 0; i < 40; i++) { await new Promise((r) => setTimeout(r, 1000)); const n = await api.get<{ started: number }>('/status', 3000).catch(() => null); if (n && n.started !== was) { toast('The server is back'); await fresh('status', 'health', 'log'); return; } }
    throw new Error('The server did not come back within 40 seconds. Look at it directly.');
  };
  return <Pane title="Overview" side={<div className="acts">
    <button className="btn" onClick={() => setAsk('say')}><I n="send" />Message TVs</button>
    <Pop button={(p) => <button className="btn" {...p}><I n="bolt" />Actions</button>}>{(c) => <>
      <button disabled={!libs?.length} onClick={() => { c(); attempt(Promise.all(libs!.map((l) => api.post(`/libraries/${l.id}/scan`))).then(() => fresh('libraries', 'status')), 'Checking every library for changes'); }}><I n="folder" />Check all libraries</button>
      {feeds.length > 0 && <button onClick={() => { c(); attempt(Promise.all(feeds.filter((f) => f.busy === null).map((f) => api.post(`/live/sources/${f.id}/refresh`))).then(() => fresh('sources')), 'Loading channels and guides again'); }}><I n="guide" />Refresh channels and guide</button>}
      <a href="/api/backup" download onClick={c}><I n="save" />Download a backup</a>
      <button onClick={() => { c(); setAsk('restart'); }}><I n="power" />Restart the server</button></>}</Pop></div>}>
    <div className="stats">{([[count(s.movies), 'Movies'], [count(s.shows), 'Shows'], [count(s.episodes), 'Episodes'], [count(s.users), s.users === 1 ? 'Person' : 'People'], ...(s.disk ? [[bytes(s.disk.free), 'Free disk space']] : []), [span(Math.max(60, Date.now() / 1000 - s.started)), 'Running']] as string[][]).map(([b, n]) => <div key={n}><b>{b}</b><span>{n}</span></div>)}</div>
    <section className="group"><h2>Playing now{s.streams.length > 0 && <span className="soft"> · {mbps(sending)} in total</span>}</h2>
      {s.streams.length ? <ul className="viewers">{s.streams.map((x) => <li key={x.id} className="panel">
        {x.kind === 'channel' ? <Logo id={x.item} name={x.label} has big /> : <div className={x.kind === 'track' ? 'shot tune' : 'shot'}><Art title={x.label} src={x.art} wide={x.kind !== 'track'} square={x.kind === 'track'} w={320} /></div>}
        <div className="grow"><b className="cut">{x.label}</b><p className="who-line"><Avatar name={x.user} hue={x.hue} face={x.face} />{x.user}<I n={deviceIcon(x.platform)} />{x.device}{!x.local && ' · Away from home'}</p>
          <p className="soft small">{HOW[x.mode]}{x.why && `: ${x.why[0].toLowerCase()}${x.why.slice(1)}`} · {mbps(x.kbps)}{x.paused ? ' · Paused' : ''}{(x.behind ?? 0) > 30 ? ` · ${span(x.behind!)} behind live` : ''}</p>
          {x.kind !== 'track' && <p className="soft small made">{[x.facts.codec, x.facts.height && `${x.facts.height}p`].filter(Boolean).join(' ')}{x.mode === 'transcode' && ` to ${x.facts.sent.video.split(',').slice(0, 2).join(',')}`}<Health of={x.heard} ready={x.heard?.buffer} /></p>}
          {x.duration > 0 && <div className="seek"><Bar at={x.position / x.duration} /><span className="num soft small">{clock(x.position)} / {clock(x.duration)}</span></div>}</div>
        <div className="viewer-acts">{x.kind !== 'track' && <button className="icon-btn" aria-expanded={open === x.id} onClick={() => setOpen(open === x.id ? '' : x.id)} aria-label="Stream details" title="Stream details"><I n="chart" /></button>}{x.on && <><button className="icon-btn" onClick={() => tell(x, { do: x.paused ? 'play' : 'pause' })} aria-label={x.paused ? 'Play' : 'Pause'} title={x.paused ? 'Play' : 'Pause'}><I n={x.paused ? 'play' : 'pause'} /></button><button className="icon-btn" onClick={() => setAsk({ say: x })} aria-label="Send a message" title="Send a message"><I n="send" /></button></>}<button className="icon-btn" onClick={() => setAsk({ stop: x })} aria-label="Stop this stream" title="Stop"><I n="stop" /></button></div>{open === x.id && <CloseUp x={x} />}</li>)}</ul> : <p className="soft">Nothing is playing.</p>}</section>
    {s.tuners.length > 0 && <section className="group"><h2>Channels on</h2><ul className="list">{s.tuners.map((t) => <li key={t.channel} className="line"><span className="dot ok" /><div className="grow"><b className="cut" style={{ display: 'block' }}>{t.name}</b><p>{[t.viewers ? `${plural(t.viewers, 'viewer')} on one connection` : t.recording ? '' : 'Nobody is watching, closes in a minute', t.recording && 'Recording', t.video, t.kbps > 0 && `${mbps(t.kbps)} coming in`].filter(Boolean).join(' · ')}</p>{t.signal && <p className="small" style={{ marginTop: 4 }}><SignalBars x={t.signal} /></p>}{(t.drops > 0 || (t.silence ?? 0) > 20) && <p className="health bad"><I n="warn" />{[t.drops > 0 && `Its connection broke ${plural(t.drops, 'time')}`, (t.silence ?? 0) > 20 && `Nothing came in for up to ${secs(t.silence!)}`].filter(Boolean).join(' · ')}</p>}</div><span className="num soft small">{span(t.buffered)} kept</span></li>)}</ul></section>}
    {s.tasks.length > 0 && <section className="group"><h2>Working on</h2>{s.tasks.map((t) => <div key={t.library} className="group" style={{ gap: 7 }}><span>{t.library}: <span className="soft">{t.task.stage}{t.task.total ? `, ${t.task.done} of ${t.task.total}` : ''}</span></span><Bar busy={!t.task.total} at={t.task.done / (t.task.total || 1)} /></div>)}</section>}
    {health && <section className="group"><h2>Health</h2><div className="trends"><Trend title="Sending" points={health.past.map((p) => [p.t, p.kbps])} show={mbps} />{health.known && <Trend title="Processor" top={100} points={health.past.map((p) => [p.t, p.cpu])} show={(v) => `${Math.round(v)}%`} />}{health.memory && <Trend title="Memory in use" top={health.memory} points={health.past.map((p) => [p.t, p.mem])} show={bytes} />}</div><p className="soft small">Processor and memory are those of the whole computer, not only of Mako.</p></section>}
    {store && <section className="group"><h2>Storage</h2><div className="two" style={{ alignItems: 'start' }}><section className="panel"><h2>Drives</h2>{store.drives.map((d) => <div key={d.holds.join()} className="drive"><div className="rank-line"><b>{bytes(d.free)} free</b><span>of {bytes(d.total)}</span></div><Bar at={1 - d.free / d.total} /><small className="soft">{d.holds.join(', ')}</small></div>)}</section>
      <Ranked title="What takes up space" none="Nothing yet." items={[...store.libraries.map((l) => ({ key: l.name, name: l.name, note: plural(l.files, 'file'), value: l.size })), { key: '*r', name: 'Recordings', value: store.recordings }, { key: '*w', name: 'Kept for rewinding', value: store.rewind }, { key: '*a', name: 'Artwork and subtitles', value: store.artwork }, { key: '*d', name: 'Database', value: store.database }, { key: '*b', name: 'Backups', value: store.backups ?? 0 }].filter((x) => x.value > 0).sort((a, b) => b.value - a.value).map((x) => ({ ...x, text: bytes(x.value) }))} /></div></section>}
    {kept && <section className="group"><h2>Backups</h2>
      <p className="soft">The server copies its database every day and keeps the last three, and one from before each of the last two updates. Accounts, settings and what everybody watched are in it, your videos and music are not. {kept.copies.length > 0 && `Together they take ${bytes(kept.copies.reduce((n, c) => n + c.size, 0))}.`} They are on the same disk as the server, so download one now and then.</p>
      {(keep.error || kept.failed) && <p className="health bad"><I n="warn" />{keep.error || `The last backup failed: ${kept.failed}.`}</p>}
      <ul className="list">{kept.copies.map((c) => <li key={c.name} className="line"><div className="grow"><b>{new Date(c.at * 1000).toLocaleString(undefined, { dateStyle: 'medium', timeStyle: 'short' })}</b><p>{c.before ? `Before the update to ${c.before}` : ago(c.at)} · {bytes(c.size)}</p></div><a className="btn quiet" href={`/api/backups/${encodeURIComponent(c.name)}`} download>Download</a></li>)}</ul>
      <div className="acts"><button className="btn" disabled={keep.busy} onClick={() => keep.send()}><I n="save" />{keep.busy ? 'Backing up' : 'Back up now'}</button></div></section>}
    <section className="group"><h2>Server</h2><ul className="list"><li className="line"><div className="grow"><b>Away from home</b><p>{{ '': 'Off', off: 'Off', working: 'Setting up', ready: 'Ready', problem: 'Needs attention' }[s.remote.state]}</p></div><NavLink className="btn" to="/settings/remote">Open</NavLink></li><li className="line"><div className="grow"><b>Video conversion</b><p>{s.encoder === 'Processor only' ? 'On the processor' : `On the graphics card (${s.encoder})`}</p></div><NavLink className="btn" to="/settings/playback">Open</NavLink></li><li className="line"><div className="grow"><b>Version</b><p>{s.version}</p></div><a className="btn quiet" href="https://github.com/BrydenIsNotSmart/mako" target="_blank" rel="noreferrer">Source code</a></li></ul></section>
    {ask === 'say' && <Words title="Message every TV" text="It appears for a few seconds on each TV that has Mako open." label="Message" yes="Send" onClose={() => setAsk(null)} run={async (text) => { const r = await api.post<{ sent: number }>('/announce', { text }); toast(r.sent ? `Shown on ${plural(r.sent, 'TV')}` : 'No TV has Mako open right now'); }} />}
    {ask === 'restart' && <Confirm title="Restart the server?" text={s.streams.length || s.tuners.some((t) => t.recording) ? `${[s.streams.length && `${plural(s.streams.length, 'person is', 'people are')} watching and will be interrupted`, s.tuners.some((t) => t.recording) && 'a recording will miss a few seconds'].filter(Boolean).join(', and ')}. It takes a few seconds.`.replace(/^./, (c) => c.toUpperCase()) : 'Nobody is watching right now. It takes a few seconds.'} yes="Restart" run={restart} onClose={() => setAsk(null)} />}
    {ask && typeof ask === 'object' && 'say' in ask && <Words title={`Message ${ask.say.device}`} label="Message" yes="Send" onClose={() => setAsk(null)} run={(text) => api.post(`/tvs/${ask.say.session}`, { do: 'say', text }).then(() => toast('Sent'))} />}
    {ask && typeof ask === 'object' && 'stop' in ask && <Words title={`Stop ${ask.stop.label}?`} text={`${ask.stop.user} is ${ask.stop.kind === 'track' ? 'listening' : 'watching'} on ${ask.stop.device}. That device cannot start this again for one minute.`} label="Reason, shown on the screen (optional)" optional yes="Stop" onClose={() => setAsk(null)} run={(message) => api.post(`/streams/${ask.stop.id}/end`, { message }).then(() => fresh('status'))} />}
  </Pane>;
}

const RANGES = [[7, '7 days'], [30, '30 days'], [90, '90 days'], [365, 'A year']] as const;
/** Every day of the range has a place, also the empty ones. A year goes by weeks. */
function periods(n: number, last?: string): { label: string; long: string; keys: string[] }[] {
  // Days are the server's, which can be in another time zone than this browser.
  const [y, m, day] = last?.split('-').map(Number) ?? [], today = day ? new Date(y, m - 1, day) : new Date(), all = Array.from({ length: n }, (_, i) => { const d = new Date(today.getFullYear(), today.getMonth(), today.getDate() - (n - 1 - i)); return { d, key: `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, '0')}-${String(d.getDate()).padStart(2, '0')}` }; });
  const short = (d: Date) => d.toLocaleDateString(undefined, n <= 7 ? { weekday: 'short' } : { month: 'short', day: 'numeric' });
  if (n <= 100) return all.map(({ d, key }) => ({ label: short(d), long: d.toLocaleDateString(undefined, { weekday: 'long', month: 'long', day: 'numeric' }), keys: [key] }));
  const out = []; for (let i = all.length % 7; i < all.length; i += 7) out.push({ label: short(all[i].d), long: `Week of ${all[i].d.toLocaleDateString(undefined, { month: 'long', day: 'numeric' })}`, keys: all.slice(i, i + 7).map((x) => x.key) }); return out;
}
const slots = (s: Stats): Slot[] => periods(s.days, s.today).map(({ label, long, keys }) => { const secs: Record<string, number> = {}; for (const [d, k, v] of s.byDay) if (keys.includes(d)) secs[k] = (secs[k] ?? 0) + v; return { label, long, secs }; });

const perHour = (w: Pick<Well, 'stalls' | 'secs'>) => (w.secs > 0 ? w.stalls / (w.secs / 3600) : 0), few = (n: number) => (n === 0 ? '0' : n < 0.1 ? 'under 0.1' : n < 10 ? n.toFixed(1) : count(Math.round(n)));
/** A few minutes say nothing about an hour. */
const ENOUGH = 900;
/** How well it all played. */
function Quality({ s }: { s: Stats }) {
  const { total: t, before: b, byDay, items, devices } = s.quality; if (!t.plays) return null;
  const smooth = (w: Well) => (w.plays ? (w.smooth / w.plays) * 100 : 0), lost = t.frames ? (t.dropped / t.frames) * 100 : null, was = b.plays >= 5 ? Math.round(smooth(t)) - Math.round(smooth(b)) : null;
  const tiles = [['Played without a hitch', `${Math.round(smooth(t))}%`, was === null ? `of ${plural(t.plays, 'play')}` : was === 0 ? 'Same as the period before' : `${Math.abs(was)} points ${was > 0 ? 'better' : 'worse'} than the period before`], ['Waiting for video', t.stalls ? secs(t.stalled) : 'Never', t.stalls ? `${plural(t.stalls, 'time')} in ${span(t.secs)}` : `in ${span(t.secs)}`], ['Dropped frames', lost === null ? '–' : t.dropped === 0 ? 'None' : lost < 0.01 ? 'Under 0.01%' : `${lost.toFixed(2)}%`, t.dropped ? `${count(t.dropped)} frames` : ''], ['First picture after', t.startup === null ? '–' : secs(t.startup), 'on average'], ['Errors', count(t.errors), t.errors ? 'Playback started again by itself' : '']];
  const marks = periods(s.days, s.today).map(({ label, long, keys }) => { const d = byDay.filter((x) => keys.includes(x.name)), all = { stalls: d.reduce((n, x) => n + x.stalls, 0), secs: d.reduce((n, x) => n + x.secs, 0) }, plays = d.reduce((n, x) => n + x.plays, 0); return { label, long, value: all.secs >= ENOUGH ? Math.round(perHour(all) * 100) / 100 : null, note: plural(plays, 'play') }; });
  const trouble = (x: Well) => [x.stalls > 0 && `Waited ${secs(x.stalled)} in all`, x.errors > 0 && plural(x.errors, 'error'), choppy(x) && `${((x.dropped / x.frames) * 100).toFixed(1)}% of frames dropped`].filter(Boolean).join(' · ');
  return <section className="group" style={{ gap: 14, marginTop: 16 }}><h2>Quality</h2>
    <div className="tiles">{tiles.map(([n, v, x]) => <div key={n} className="panel fact"><span>{n}</span><b>{v}</b>{x && <small>{x}</small>}</div>)}</div>
    <Bars title="Waits per hour watched" about="How often a picture stood still because the video had not arrived" head="Waits per hour" marks={marks} show={(v) => `${few(v)} an hour`} />
    <div className="two">
      <Ranked title="Where it went wrong" none="Everything played without waiting." items={items.map((x) => ({ key: x.name, name: x.name, note: trouble(x), value: x.stalls + x.errors, text: x.stalls ? plural(x.stalls, 'wait') : plural(x.errors, 'error') }))} />
      <Ranked title="Waits per hour, by device" none="" items={devices.filter((x) => x.secs >= ENOUGH).map((x) => ({ key: x.name, name: x.name, note: trouble(x) || 'No trouble', value: perHour(x), text: `${few(perHour(x))} an hour` })).sort((a, z) => z.value - a.value).slice(0, 10)} />
    </div></section>;
}
/** What the server had to do for it. */
function Work({ s }: { s: Stats }) {
  const list = (l: [string, number, number][]) => l.map(([name, v, n]) => ({ key: name, name, note: plural(n, 'play'), value: v, text: length(v) }));
  return <div className="trends" style={{ alignItems: 'stretch' }}>
    <Ranked title="How it was sent" none="" items={list(s.modes).map((x) => ({ ...x, name: { direct: 'Original file', remux: 'Original quality, repackaged', transcode: 'Converted' }[x.name] ?? x.name }))} />
    <Ranked title="Why videos were converted" none="Nothing had to be converted." items={list(s.reasons)} />
    {s.codecs.length > 0 && <Ranked title="Kinds of video watched" none="" items={list(s.codecs)} />}
  </div>;
}
/** One sitting from the history. */
function Past({ x, onClose }: { x: Watch; onClose: () => void }) {
  const look = x.facts && ({ ...x.facts, mode: x.mode, kbps: 0, bytes: x.bytes, started: x.started, ahead: null, channel: null, heard: null, events: [], past: [] } satisfies Look), live = x.kind === 'channel';
  return <Dialog title={x.title} onClose={onClose}><p className="soft">{[x.sub, `${day(x.started)}, ${time(Math.floor(x.started / 60) * 60)}`, `${x.user} on ${x.device}`].filter(Boolean).join(' · ')}</p>
    <FactList groups={details(x.mode, x.stalls === null ? null : { stalls: x.stalls, stalled: x.stalled ?? 0, errors: x.errors ?? 0, startup: x.startup, dropped: x.dropped, frames: x.frames }, look)} />
    {x.stalls === null && <p className="soft small">Nothing was measured this time.</p>}
    {!!x.events?.length && <section className="fact-list"><h3>What went wrong</h3><ol className="mishaps">{x.events.map((e, i) => <li key={i}><time>{time(Math.floor(e.t / 60) * 60)}</time><span>{happened(e)}{!live && e.at > 0 && <span className="soft"> at {clock(e.at)}</span>}</span></li>)}</ol></section>}</Dialog>;
}
const KIND: Record<PlayKind, string> = { movie: 'Movie', episode: 'TV show', channel: 'Live TV', recording: 'Recording', extra: 'Extra' };
const length = (s: number) => (s < 60 ? '0 min' : span(s)), part = (a: number, b: number) => `${b ? Math.round((a / b) * 100) : 0}%`;
export function Activity() {
  const [days, setDays] = useState(30), [user, setUser] = useState(0), [page, setPage] = useState(0), q = useStats(days, user), s = q.data, [rough, setRough] = useState(false), [past, setPast] = useState<Watch | null>(null), h = useHistory(user, page * 50, rough), users = useUsers().data ?? [], api = useApi(), { fresh } = useAct(), [clear, setClear] = useState(false);
  if (!s) return <Wait q={q} />;
  const t = s.total, b = s.before, more = t.secs - b.secs, known = s.since !== null && s.since < s.from, who = users.find((u) => u.id === user);
  return <Pane title="Activity" lead="What people watch on this server. It stays here, and only owners see it.">
    <div className="filters-row"><div className="chips" role="group" aria-label="Period">{RANGES.map(([d, n]) => <button key={d} className="chip" aria-pressed={d === days} onClick={() => setDays(d)}>{n}</button>)}</div><Select label="Person" value={user} onChange={(e) => { setUser(Number(e.target.value)); setPage(0); }}><option value={0}>Everyone</option>{users.map((u) => <option key={u.id} value={u.id}>{u.name}</option>)}</Select></div>
    {!t.plays ? <p className="soft">{s.since === null ? 'Nothing has been watched since this page was added. It fills up by itself from now on.' : 'Nothing was watched in this period.'}</p> : <div className="group" style={{ gap: 14, opacity: q.isPlaceholderData ? 0.55 : 1, transition: 'opacity .15s' }}>
      <div className="tiles">{([['Watched', length(t.secs), known ? (Math.abs(more) < 60 ? 'Same as the period before' : `${length(Math.abs(more))} ${more > 0 ? 'more' : 'less'} than the period before`) : ''], ['Plays', count(t.plays), t.people > 1 ? `By ${plural(t.people, 'person', 'people')}` : ''], ['Converted', part(t.converted, t.secs), 'of the time watched'], ['Away from home', part(t.away, t.secs), 'of the time watched'], ['Sent', bytes(t.bytes), '']] as const).map(([n, v, x]) => <div key={n} className="panel fact"><span>{n}</span><b>{v}</b>{x && <small>{x}</small>}</div>)}</div>
      <Stack slots={slots(s)} />
      <div className="two">
        <Ranked title="Most watched" none="No movies or shows in this period." items={s.titles.map((x) => ({ key: `${x.titleId}${x.title}`, name: x.title, note: `${plural(x.plays, 'play')}${x.people > 1 ? ` · ${x.people} people` : ''}`, value: x.secs, text: length(x.secs), pic: <div className="rank-pic"><Art title={x.title} src={x.art} w={120} /></div> }))} />
        {s.channels.length > 0 && <Ranked title="Channels" none="" items={s.channels.map((x) => ({ key: x.id, name: x.title, note: `${plural(x.plays, 'time')}${x.people > 1 ? ` · ${x.people} people` : ''}`, value: x.secs, text: length(x.secs), pic: <Logo id={x.id} name={x.title} has /> }))} />}
        {!user && <Ranked title="People" none="" items={s.people.map((x) => ({ key: x.id, name: x.name, note: `${plural(x.plays, 'play')} · Last ${ago(x.last).toLowerCase()}`, value: x.secs, text: length(x.secs), pic: <Avatar name={x.name} hue={x.hue} face={x.face} /> }))} />}
        <Ranked title="Devices" none="" items={s.devices.map((x) => ({ key: x.name, name: x.name, note: plural(x.plays, 'play'), value: x.secs, text: length(x.secs), pic: <span className="round"><I n={deviceIcon(x.platform)} /></span> }))} />
      </div>
      <Week hours={s.hours} />
      <Work s={s} /><Quality s={s} /></div>}
    {(!!h.data?.total || rough) && h.data && <section className="group"><header className="with-side"><h2>History{who ? ` of ${who.name}` : ''}</h2><div className="acts"><label className="check"><input type="checkbox" checked={rough} onChange={(e) => { setRough(e.target.checked); setPage(0); }} />Only with problems</label><button className="btn quiet" onClick={() => setClear(true)}><I n="trash" />Clear</button></div></header>
      {!h.data.total ? <p className="soft">Everything played without waiting or errors.</p> :
      <div className="table-wrap"><table className="table"><thead><tr><th>What</th>{!user && <th>Who</th>}<th>Device</th><th>When</th><th>Quality</th><th className="r">Watched</th></tr></thead><tbody>{h.data.items.map((x) => <tr key={x.id} className="opens" onClick={() => setPast(x)}><td><button><b>{x.title}</b></button><small>{x.sub || KIND[x.kind]}</small></td>{!user && <td><span className="who-line"><Avatar name={x.user} hue={x.hue} face={x.face} />{x.user}</span></td>}<td>{x.device}<small>{[HOW[x.mode], !x.local && 'Away'].filter(Boolean).join(' · ').replace('Converting', 'Converted')}</small></td><td>{day(x.started)}<small>{time(Math.floor(x.started / 60) * 60)}</small></td><td><Health of={x} />{x.stalls === null && <span className="soft">–</span>}<small>{[x.facts?.codec, x.facts?.height && `${x.facts.height}p`].filter(Boolean).join(' ')}</small></td><td className="r">{length(x.secs)}<small>{bytes(x.bytes)}</small></td></tr>)}</tbody></table></div>}
      {h.data.total > 50 && <div className="acts"><button className="btn" disabled={!page} onClick={() => setPage(page - 1)}><I n="left" />Newer</button><span className="soft small">{page * 50 + 1} to {Math.min(h.data.total, page * 50 + 50)} of {count(h.data.total)}</span><button className="btn" disabled={(page + 1) * 50 >= h.data.total} onClick={() => setPage(page + 1)}>Older<I n="right" /></button></div>}</section>}
    {past && <Past x={past} onClose={() => setPast(null)} />}
    {clear && <Confirm title={who ? `Clear the history of ${who.name}?` : 'Clear all history?'} text="These statistics start over. What people have watched and where they stopped is kept." yes="Clear" run={() => api.delete(`/history${user ? `?user=${user}` : ''}`).then(() => { setPage(0); return fresh('history', 'stats'); })} onClose={() => setClear(false)} />}
  </Pane>;
}

export function Devices() {
  const q = useSessions(10_000), api = useApi(), { fresh } = useAct(), [ask, setAsk] = useState<{ d: SignedIn; what: 'name' | 'say' | 'out' } | null>(null), me = useMe().data!; if (!q.data) return <Wait q={q} />;
  const groups = [['TVs', q.data.filter((d) => d.platform === 'tv')], ['Phones and tablets', q.data.filter((d) => !['tv', 'web', 'desktop'].includes(d.platform))], ['Computers', q.data.filter((d) => d.platform === 'desktop')], ['Browsers', q.data.filter((d) => d.platform === 'web')]] as const, close = () => setAsk(null);
  return <Pane title="Devices" lead="Everything that is signed in to this server, whoever it belongs to.">
    {groups.map(([n, l]) => l.length > 0 && <section key={n} className="group"><h2>{n}</h2><ul className="list">{l.map((d) => <li key={d.id} className="line"><I n={deviceIcon(d.platform)} /><div className="grow"><b>{d.device}</b><p>{[d.user, d.current ? 'This device' : d.on ? 'On now' : `Seen ${ago(d.seen).toLowerCase()}`, d.ip, `Signed in ${date(new Date(d.created * 1000).toISOString())}`].filter(Boolean).join(' · ')}</p></div>{d.on && <span className="dot ok" title="Mako is open" />}
      <Pop button={(p) => <button className="icon-btn" aria-label={`Options for ${d.device}`} {...p}><I n="more" /></button>}>{(c) => <><button onClick={() => { c(); setAsk({ d, what: 'name' }); }}><I n="key" />Rename</button>{d.on && <button onClick={() => { c(); setAsk({ d, what: 'say' }); }}><I n="send" />Send a message</button>}{!d.current && <button onClick={() => { c(); setAsk({ d, what: 'out' }); }}><I n="out" />Sign out</button>}</>}</Pop></li>)}</ul></section>)}
    {ask?.what === 'name' && <Words title="Rename device" label="Name" start={ask.d.device} yes="Save" onClose={close} run={(name) => api.patch(`/devices/${ask.d.id}`, { name }).then(() => fresh('sessions', 'devices'))} />}
    {ask?.what === 'say' && <Words title={`Message ${ask.d.device}`} label="Message" yes="Send" onClose={close} run={(text) => api.post(`/tvs/${ask.d.id}`, { do: 'say', text }).then(() => toast('Sent'))} />}
    {ask?.what === 'out' && <Confirm title={`Sign out ${ask.d.device}?`} text={`${ask.d.user === me.name ? 'You have' : `${ask.d.user} has`} to sign in on it again to watch.`} yes="Sign out" run={() => api.delete(`/devices/${ask.d.id}`).then(() => fresh('sessions', 'devices'))} onClose={close} />}
  </Pane>;
}
export function Log() {
  const q = useLog(5000), [bad, setBad] = useState(false), [find, setFind] = useState(''); if (!q.data) return <Wait q={q} />;
  const l = q.data.filter((x) => (!bad || x.level !== 'info') && (!find || x.text.toLowerCase().includes(find.toLowerCase())));
  const save = () => saveText('mako-log.txt', [...l].reverse().map((x) => `${new Date(x.t * 1000).toISOString()} ${x.level} ${x.text}`).join('\n'));
  return <Pane title="Log" lead="What the server has been doing since it started, newest first. Addresses are left out.">
    <div className="filters-row"><div className="chips"><button className="chip" aria-pressed={!bad} onClick={() => setBad(false)}>Everything</button><button className="chip" aria-pressed={bad} onClick={() => setBad(true)}>Only problems</button></div><input className="input" style={{ flex: '1 1 180px', maxWidth: 280, height: 40 }} placeholder="Find in the log" aria-label="Find in the log" value={find} onChange={(e) => setFind(e.target.value)} /><button className="btn" onClick={save} disabled={!l.length}><I n="save" />Save</button></div>
    {l.length ? <ol className="log">{l.map((x, i) => <li key={`${x.t}${i}`} className={x.level}><time>{new Date(x.t * 1000).toLocaleString(undefined, { month: 'short', day: 'numeric', hour: '2-digit', minute: '2-digit', second: '2-digit' })}</time><b>{{ info: 'Info', warn: 'Warning', error: 'Error' }[x.level]}</b><span>{x.text}</span></li>)}</ol> : <p className="soft">{bad ? 'No problems.' : 'Nothing here.'}</p>}
  </Pane>;
}
