import { useEffect, useMemo, useRef, useState, useSyncExternalStore } from 'react';
import { Link, useNavigate, useParams, useSearchParams } from 'react-router';
import { useQuery } from '@tanstack/react-query';
import { clock, day, Epg, filterChannels, nowS, plural, span, time, useAct, useApi, useLineup, useMe, usePlayback, useAir, useRecordings, useTick, type Air, type Channel, type Filter, type Programme, type Recording, type ShowRow } from '@mako/core';
import { createPlayer } from '../engine.ts';
import { Guide } from '../guide.ts';
import { AirBar, fullscreen, Middle, pip, Screen, SettingsMenu, StreamDetails, SubtitleMenu, Captions, typing, Unmute, useAwake, useStreamDetails, Volume } from '../player.tsx';
import { Art, attempt, Bar, Dialog, Empty, I, Loading, Logo, Pop, prefs, Problem, useTitleTag } from '../ui.tsx';

export default function Live() { const { tab } = useParams(); return tab === 'recordings' ? <Recorded /> : <Watching />; }

function Watching() {
  const me = useMe().data!, l = useLineup(me.hasLive); useTitleTag('Live TV');
  if (!me.hasLive) return <Empty title="Live TV"><p>{me.admin ? 'Connect an M3U playlist, an Xtream account or an HDHomeRun tuner to get a full TV guide here.' : 'The owner of this server has not connected any channels yet.'}</p>{me.admin && <Link className="btn main" to="/settings/live"><I n="plus" />Connect live TV</Link>}</Empty>;
  if (l.error) return <Problem error={l.error} retry={() => void l.refetch()} />;
  return l.lineup ? <Station lineup={l.lineup} favorites={l.favorites} /> : <Loading />;
}
function Station({ lineup, favorites }: { lineup: NonNullable<ReturnType<typeof useLineup>['lineup']>; favorites: string[] }) {
  const api = useApi(), act = useAct(), [q, setQ] = useSearchParams(), recs = useRecordings().data;
  const [player] = useState(() => createPlayer(api)), [epg] = useState(() => new Epg(api)), p = player.playback, s = usePlayback(p);
  const [recents, setRecents] = useState<string[]>(() => prefs.get('recents', [])), [filter, setFilter] = useState<Filter>(() => prefs.get('filter', { type: 'all' })), [guided, setGuided] = useState(() => prefs.get('guided', false));
  const [id, setId] = useState(() => q.get('ch') ?? recents.find((x) => lineup.byId.has(x)) ?? favorites.find((x) => lineup.byId.has(x)) ?? lineup.channels[0]?.id ?? ''), ch = lineup.byId.get(id) ?? lineup.channels[0];
  const [theater, setTheater] = useState(false), [over, setOver] = useState(false), [tall, setTall] = useState(() => prefs.get('tall', false)), [menu, setMenu] = useState(false), [info, setInfo] = useState<{ c: Channel; p: ShowRow } | null>(null);
  const wake = useAwake(menu || s.status !== 'playing', 2600), box = useRef<HTMLDivElement>(null), page = useRef<HTMLDivElement>(null), guide = useRef<Guide>(null), back = useRef(''), details = useStreamDetails();
  const list = useMemo(() => filterChannels(lineup, filter, favorites, recents, guided), [lineup, filter, favorites, filter.type === 'recent' ? recents : null, guided]);

  const air = useAir(p, epg, s.item?.id === ch?.id ? ch?.guide ?? 0 : 0);
  const tune = (c: Channel) => { if (c.id === p.state.item?.id && p.state.status !== 'error') { if (p.state.behind > 6) p.goLive(); return; } back.current = id; setId(c.id); void p.open({ kind: 'channel', id: c.id }); const r = [c.id, ...recents.filter((x) => x !== c.id)].slice(0, 30); setRecents(r); prefs.set('recents', r); };
  const zap = (d: number) => { const at = list.findIndex((c) => c.id === id); if (list.length) tune(list[(at + d + list.length) % list.length]); };
  useEffect(() => { const c = q.get('ch') && lineup.byId.get(q.get('ch')!); if (c) { tune(c); guide.current?.reveal(c.id, false); setQ({}, { replace: true }); } }, [q]);
  useEffect(() => { if (ch && !q.get('ch')) void p.open({ kind: 'channel', id: ch.id }); return () => void p.close(); }, []);
  const handlers = useRef({ tune, setInfo }); handlers.current = { tune, setInfo };
  useEffect(() => { const g = new Guide(box.current!, api, epg, { onPlay: (c) => handlers.current.tune(c), onInfo: (c, x) => handlers.current.setInfo({ c, p: x }) }); guide.current = g; g.setData(list, lineup.horizon); g.toNow(false); g.reveal(id, true); return () => { g.destroy(); guide.current = null; }; }, []);
  const firstList = useRef(true);
  useEffect(() => { guide.current?.setData(list, lineup.horizon); if (firstList.current) firstList.current = false; else guide.current?.toTop(); }, [list]);
  const recorded = useMemo(() => new Map(recs?.recordings.filter((r) => r.state !== 'failed').map((r) => [`${r.channelId}:${r.start}`, r.state])), [recs]);
  useEffect(() => { const g = guide.current; if (!g) return; g.currentId = id; g.favorites = new Set(favorites); g.recorded = new Set(recorded.keys()); g.refresh(); }, [id, favorites, recorded]);
  const full = () => { if (document.fullscreenElement) { void document.exitFullscreen(); } else { setTheater(true); fullscreen(page.current); } };
  useEffect(() => { const f = () => { if (!document.fullscreenElement) { setTheater(false); setOver(false); } }; document.addEventListener('fullscreenchange', f); return () => document.removeEventListener('fullscreenchange', f); }, []);
  useEffect(() => {
    const key = (e: KeyboardEvent) => {
      if (typing(e)) return; const k = e.key.toLowerCase(), on = (e.target as HTMLElement).tagName === 'BUTTON';
      const run: Record<string, (() => void) | false> = { ' ': !on && (() => p.toggle()), m: () => player.engine.toggleMute(), t: () => { setTheater(!theater); setOver(false); }, f: full, arrowleft: () => p.skip(-10), arrowright: () => p.skip(30), l: () => p.goLive(), i: details[1], g: () => { if (theater) setOver(!over); else { setTall(!tall); prefs.set('tall', !tall); } }, b: () => { const c = lineup.byId.get(back.current); if (c) tune(c); }, escape: theater && (() => (over ? setOver(false) : setTheater(false))), pageup: () => zap(-1), pagedown: () => zap(1), arrowup: theater && !over && (() => zap(-1)), arrowdown: theater && !over && (() => zap(1)) };
      const f = run[k]; if (!f) return; e.preventDefault(); wake.poke(); f();
    };
    addEventListener('keydown', key); return () => removeEventListener('keydown', key);
  });
  if (!ch) return <Empty title="No channels"><p>The sources that are connected have no channels in them.</p></Empty>;
  const isF = (f: Filter) => filter.type === f.type && (f.type !== 'group' || filter.type !== 'group' || f.group === filter.group), pick = (f: Filter) => { setFilter(f); prefs.set('filter', f); };
  const chip = (f: Filter, name: string, n?: number) => <button key={name} className="chip" aria-pressed={isF(f)} onClick={() => pick(f)}>{name}{n !== undefined && <small>{n}</small>}</button>;
  const playing = s.status === 'playing' || (s.status === 'loading' && !player.engine.video.paused) || s.seeking !== null, late = !!air?.behind;
  useEffect(() => { const g = guide.current; if (g) { g.air = air && late ? { from: air.from, edge: air.edge, position: air.position } : null; g.refresh(); } }, [late, air && Math.floor(air.position / 15)]);
  return <div ref={page} className={`live-page${theater ? ' theater' : ''}${tall && !theater ? ' full-guide' : ''}`}>
    <div className="live-stage">
      <div className={`player ${wake.awake ? 'awake' : 'idle'}`} onPointerMove={wake.poke} onPointerLeave={wake.rest}>
        <Screen player={player} onClick={() => { wake.poke(); if (over) setOver(false); }} onDoubleClick={full} /><Captions player={player} /><Middle player={player} /><Unmute player={player} />{details[0] && <StreamDetails player={player} onClose={details[1]} />}
        {theater && <div className="wtop"><button className="ctl" onClick={() => { if (document.fullscreenElement) void document.exitFullscreen(); setTheater(false); setOver(false); }} aria-label="Leave theater"><I n="left" /></button><Logo id={ch.id} name={ch.name} has={ch.logo} big /><div className="grow"><b className="cut">{air?.here?.[3] ?? ch.name}</b><span className="cut">{[ch.name, air?.here && `${time(air.here[1])} to ${time(air.here[2])}`, air?.here?.[4]].filter(Boolean).join(' · ')}</span></div></div>}
        <div className="shade">{air && <AirBar player={player} air={air} />}<div className="ctl-row">
          <button className="ctl keep" onClick={() => p.toggle()} aria-label={playing ? 'Pause' : 'Play'}><I n={playing ? 'pause' : 'play'} /></button><button className="ctl" onClick={() => p.skip(-10)} aria-label="Back 10 seconds" title="Back 10 seconds (←)"><I n="back10" /></button><button className="ctl" disabled={!late} onClick={() => p.skip(30)} aria-label="Forward 30 seconds" title="Forward 30 seconds (→)"><I n="forward30" /></button>
          {air?.restart && <button className="ctl wide" onClick={() => p.seek(p.moment(air.restart!))} aria-label="Start over" title="Start over"><I n="replay" /></button>}<Volume player={player} />
          <button className={late ? 'live-tag late' : 'live-tag'} onClick={() => p.goLive()} title={late ? 'Jump to live (L)' : 'You are watching live'}><i />{late ? 'Go to live' : 'Live'}</button>{late && <span className="times wide">{clock(air!.behind)} behind</span>}<span className="grow" />
          <SubtitleMenu player={player} onOpen={setMenu} /><SettingsMenu player={player} onOpen={setMenu} details={details} />
          {theater && <button className={`ctl${over ? ' lit' : ''}`} onClick={() => setOver(!over)} aria-label="Guide" title="Guide (G)"><I n="guide" /></button>}
          {document.pictureInPictureEnabled && <button className="ctl wide" onClick={() => pip(player.engine.video)} aria-label="Picture in picture" title="Picture in picture"><I n="pip" /></button>}
          <button className="ctl wide" onClick={() => { setTheater(!theater); setOver(false); }} aria-label="Theater" title="Theater (T)"><I n="theater" /></button>
          <button className="ctl keep" onClick={full} aria-label="Full screen" title="Full screen (F)"><I n="full" /></button>
        </div></div>
      </div>
      <OnAir ch={ch} epg={epg} air={air} favorite={favorites.includes(ch.id)} recorded={recorded} open={(x) => setInfo({ c: ch, p: x })} />
    </div>
    <div className={`guide${over ? ' shown' : ''}`}>
      <div className="filters"><div className="chips" role="group" aria-label="Channels">{chip({ type: 'all' }, 'All', lineup.channels.length)}{favorites.length > 0 && chip({ type: 'favorites' }, 'Favorites', favorites.length)}{recents.length > 0 && chip({ type: 'recent' }, 'Recent')}{lineup.groups.length > 1 && lineup.groups.map((g) => chip({ type: 'group', group: g.name }, g.name, g.count))}</div>
        {lineup.guided < lineup.channels.length && lineup.guided > 0 && <label className="check wide"><input type="checkbox" checked={guided} onChange={(e) => { setGuided(e.target.checked); prefs.set('guided', e.target.checked); }} />With guide</label>}
        <Link className="btn quiet" to="/live/recordings"><I n="record" /><span className="wide">Recordings</span></Link>
        <button className="icon-btn wide" onClick={() => { setTall(!tall); prefs.set('tall', !tall); }} aria-pressed={tall} aria-label="Taller guide" title="Taller guide (G)"><I n="expand" /></button></div>
      {!list.length && <div className="none"><h3>Nothing here</h3><p>{filter.type === 'favorites' ? 'Press the heart on a channel to keep it here.' : 'No channels match.'}</p></div>}
      <div ref={box} style={{ flex: 1, minHeight: 0, display: 'flex', flexDirection: 'column' }} />
    </div>
    {info && <Showing c={info.c} p={info.p} replay={air && info.c.id === id && info.p[1] < air.edge && info.p[2] > air.from + 30 ? () => { setInfo(null); p.seek(p.moment(Math.max(info.p[1], air.from))); } : undefined} whole={!!air && info.p[1] >= air.from} recorded={recorded.get(`${info.c.id}:${info.p[1]}`)} onClose={() => setInfo(null)} watch={() => { setInfo(null); tune(info.c); }} />}
  </div>;
}
export const useProgramme = (id?: number) => { const api = useApi(); return useQuery({ queryKey: ['', 'programme', id], queryFn: () => api.get<Programme>(`/live/programmes/${id}`), enabled: !!id, staleTime: Infinity }).data; };
function OnAir({ ch, epg, air, favorite, recorded, open }: { ch: Channel; epg: Epg; air: Air | null; favorite: boolean; recorded: Map<string, Recording['state']>; open: (p: ShowRow) => void }) {
  useSyncExternalStore(epg.subscribe, epg.snapshot); useTick(20_000); const act = useAct(), late = air?.behind ?? 0, n = late ? air!.position : nowS();
  useEffect(() => { void epg.load(ch.guide, n, n + 6 * 3600); }, [ch.id, Math.floor(n / 3600)]);
  const p = epg.at(ch.guide, n), full = useProgramme(p?.[0]), next = ch.guide ? epg.range(ch.guide, n, n + 6 * 3600).list.filter((x) => x[1] > n).slice(0, 4) : [];
  return <div className="info">
    <div className="who"><Logo id={ch.id} name={ch.name} has={ch.logo} big /><div><b>{ch.name}</b><span>Channel {ch.num}{ch.quality && ` · ${ch.quality}`}</span></div></div>
    <h1 className="head">{p?.[3] ?? ch.name}</h1>
    {p ? <div className="when"><time>{time(p[1])} to {time(p[2])}</time><Bar at={(n - p[1]) / (p[2] - p[1])} />{span(p[2] - n)} left</div> : <p className="soft">{ch.guide ? 'Nothing is listed right now.' : 'This channel has no schedule.'}</p>}
    {(p?.[4] || full?.desc) && <p className="desc clamp">{p?.[4] && <b>{p[4]}. </b>}{full?.desc}</p>}
    <div className="acts"><button className="btn" aria-pressed={favorite} onClick={() => attempt(act.favorite(ch.id, !favorite))}><I n="heart" />{favorite ? 'Favorite' : 'Add to favorites'}</button>{p && <RecordButton c={ch} p={p} on={recorded.get(`${ch.id}:${p[1]}`)} />}</div>
    {next.length > 0 && <ul className="queue">{next.map((x) => <li key={x[0]}><button onClick={() => open(x)}><span>{time(x[1])}</span><b className="cut">{x[3]}</b></button></li>)}</ul>}
  </div>;
}
function RecordButton({ c, p, on, main }: { c: Channel; p: ShowRow; on?: Recording['state']; main?: boolean }) {
  const act = useAct();
  if (on) return <Link className="btn" to="/live/recordings"><I n="record" />{{ scheduled: 'Will record', recording: 'Recording', saving: 'Saving', done: 'Recorded', failed: '' }[on]}</Link>;
  return <Pop button={(b) => <button className={main ? 'btn main' : 'btn'} {...b}><I n="record" />Record</button>}>{(close) => <><button onClick={() => { close(); attempt(act.record(c.id, p[0], false), p[1] <= nowS() ? `Recording ${p[3]}` : `${p[3]} will be recorded`); }}>Just this one</button><button onClick={() => { close(); attempt(act.record(c.id, p[0], true), `Every showing of ${p[3]} on ${c.name} will be recorded`); }}>Every showing on this channel</button></>}</Pop>;
}
function Showing({ c, p, recorded, onClose, watch, replay, whole }: { c: Channel; p: ShowRow; replay?: () => void; whole?: boolean; recorded?: Recording['state']; onClose: () => void; watch: () => void }) {
  const full = useProgramme(p[0]), past = p[2] < nowS();
  return <Dialog title={p[3]} onClose={onClose}>
    <div className="who"><Logo id={c.id} name={c.name} has={c.logo} big /><div><b>{c.name}</b><span>{day(p[1])}, {time(p[1])} to {time(p[2])}</span></div></div>
    {p[4] && <p><b>{p[4]}</b></p>}{full?.desc && <p className="soft">{full.desc}</p>}
    <div className="acts" style={{ minHeight: 40 }}>{replay && <button className="btn main" onClick={replay}><I n="replay" />{whole ? 'Watch from the start' : 'Watch what is kept'}</button>}{!past && <RecordButton c={c} p={p} on={recorded} main={!replay} />}<button className="btn" onClick={watch}>Watch {c.name}</button></div>
  </Dialog>;
}
function Recorded() {
  const q = useRecordings(), act = useAct(), go = useNavigate(), [drop, setDrop] = useState<Recording | null>(null); useTitleTag('Recordings');
  if (q.error) return <Problem error={q.error} retry={() => void q.refetch()} />; if (!q.data) return <Loading />;
  const { recordings: r, rules } = q.data, going = r.filter((x) => x.state === 'recording' || x.state === 'saving'), next = r.filter((x) => x.state === 'scheduled').reverse(), done = r.filter((x) => x.state === 'done' || x.state === 'failed');
  const row = (x: Recording) => <li key={x.id} className="rec-row">
    <Art title={x.title} src={x.still} wide />
    <div className="grow"><b className="cut" style={{ display: 'block' }}>{x.title}</b><p className="soft small cut">{[x.sub, x.channel, `${day(x.start)}, ${time(x.start)}`, x.duration ? span(x.duration) : ''].filter(Boolean).join(' · ')}</p>{x.state === 'saving' && <p className="small soft">Saving</p>}{x.error && <p className="err">{x.error}</p>}{x.state === 'recording' && <p className="small" style={{ color: 'var(--live)', fontWeight: 600 }}>Recording now, {span(x.stop - nowS())} left</p>}</div>
    {x.state === 'done' && <button className="btn main" onClick={() => go(`/watch/recording/${x.id}`)}><I n="play" />Play</button>}
    {x.state === 'done' ? <button className="icon-btn" aria-label={`Delete ${x.title}`} title="Delete" onClick={() => setDrop(x)}><I n="trash" /></button> : x.state !== 'saving' && <button className="btn quiet" onClick={() => attempt(act.dropRecording(x.id))}>{x.state === 'recording' ? 'Stop' : x.state === 'failed' ? 'Remove' : 'Cancel'}</button>}
  </li>;
  const group = (name: string, l: Recording[]) => l.length > 0 && <section><h2 style={{ fontSize: 17 }}>{name}</h2><ul>{l.map(row)}</ul></section>;
  return <><div className="tools"><h1>Recordings</h1><span className="grow" /><Link className="btn" to="/live"><I n="guide" />Open the guide</Link></div>
    {r.length || rules.length ? <div className="recs">{group('Recording now', going)}{group('Recorded', done)}{group('Coming up', next)}
      {rules.length > 0 && <section><h2 style={{ fontSize: 17 }}>Series</h2><ul className="list">{rules.map((x) => <li key={x.id} className="line"><div className="grow"><b>{x.title}</b><p>Every showing on {x.channel}</p></div><button className="btn quiet" onClick={() => attempt(act.dropRule(x.id), 'No more showings will be recorded')}>Stop recording</button></li>)}</ul></section>}</div>
      : <Empty title="No recordings yet"><p>Pick any show in the guide and choose Record. It is saved on the server and can be watched on every device.</p></Empty>}
    {drop && <Dialog title={`Delete ${drop.title}?`} onClose={() => setDrop(null)}><p className="soft">The recording is removed from the server for everyone.</p><div className="acts end"><button className="btn" onClick={() => setDrop(null)}>Keep</button><button className="btn main" onClick={() => { attempt(act.dropRecording(drop.id)); setDrop(null); }}>Delete</button></div></Dialog>}
  </>;
}
