import { useEffect, useMemo, useRef, useState, useSyncExternalStore } from 'react';
import { Link, useSearchParams } from 'react-router';
import { Epg, nowS, span, useApi, useLineup, useMe, usePlayback, useQuiet, useTick, type Channel, type Lineup } from '@mako/core';
import { shut } from '../mini.tsx';
import { createPlayer, fullscreen, useFull } from '../platform.tsx';
import { Captions, Middle, Screen, typing, useAwake } from '../player.tsx';
import { Dialog, Empty, I, Loading, Logo, prefs, Problem, toast, useTitleTag } from '../ui.tsx';

const MOST = 4;
/** Up to four channels next to each other. One of them is heard. */
export default function Multi() {
  const me = useMe().data!, l = useLineup(me.hasLive); useTitleTag('Multiview');
  if (!me.hasLive) return <Empty title="Live TV"><p>There are no channels here yet.</p></Empty>;
  if (l.error) return <Problem error={l.error} retry={() => void l.refetch()} />;
  return l.lineup ? <Wall lineup={l.lineup} favorites={l.favorites} /> : <Loading />;
}
function Wall({ lineup, favorites }: { lineup: Lineup; favorites: string[] }) {
  const api = useApi(), [q, setQ] = useSearchParams(), [epg] = useState(() => new Epg(api)), box = useRef<HTMLDivElement>(null), full = useFull(), wake = useAwake(false, 3500);
  // What was on last time is there again.
  const ids = useMemo(() => [...new Set((q.get('ch') ?? prefs.get('wall', '')).split(',').filter((x) => lineup.byId.has(x)))].slice(0, MOST), [q, lineup]);
  const [heard, setHeard] = useState(ids[0] ?? ''), [big, setBig] = useState(() => prefs.get('wallBig', false)), [adding, setAdding] = useState(!ids.length || ids.length === 1), loud = ids.includes(heard) ? heard : ids[0];
  const put = (l: string[]) => { prefs.set('wall', l.join(',')); setQ({ ch: l.join(',') }, { replace: true }); };
  useEffect(() => { shut(); if (!q.get('ch') && ids.length) put(ids); }, []);
  const order = big && loud ? [loud, ...ids.filter((x) => x !== loud)] : ids, layout = () => { prefs.set('wallBig', !big); setBig(!big); };
  useEffect(() => {
    const key = (e: KeyboardEvent) => { if (typing(e)) return; const k = e.key.toLowerCase(), n = Number(k); if (n >= 1 && ids[n - 1]) setHeard(ids[n - 1]); else if (k === 'f') fullscreen(box.current); else if (k === 'l') layout(); else return; e.preventDefault(); wake.poke(); };
    addEventListener('keydown', key); return () => removeEventListener('keydown', key);
  });
  return <div className={`wall-page ${wake.awake ? 'awake' : 'idle'}`} ref={box} onPointerMove={wake.poke}>
    <div className="tools wall-top"><Link className="icon-btn" to="/live" aria-label="Back to Live TV"><I n="left" /></Link><h1>Multiview</h1><span className="grow" />
      {ids.length < MOST && <button className="btn slim" onClick={() => setAdding(true)}><I n="plus" />Add a channel</button>}{ids.length > 1 && <button className="btn slim" onClick={layout} title="One large (L)"><I n={big ? 'grid' : 'theater'} /><span className="wide">{big ? 'All the same size' : 'One large'}</span></button>}
      <button className="btn slim" onClick={() => fullscreen(box.current)} title="Full screen (F)"><I n={full ? 'small' : 'full'} /><span className="wide">{full ? 'Leave full screen' : 'Full screen'}</span></button></div>
    {ids.length ? <ul className={`wall n${ids.length}${big && ids.length > 1 ? ' big' : ''}`}>{ids.map((id) => <li key={id} className={order[0] === id ? 'li first' : 'li'} style={{ order: order.indexOf(id) }}><Tile ch={lineup.byId.get(id)!} epg={epg} loud={id === loud} listen={() => setHeard(id)} drop={() => put(ids.filter((x) => x !== id))} /></li>)}</ul>
      : <Empty title="Watch several channels at once"><p>Pick up to four. Click one to hear it.</p><button className="btn main" onClick={() => setAdding(true)}><I n="plus" />Add a channel</button></Empty>}
    {adding && <Pick lineup={lineup} favorites={favorites} epg={epg} on={ids} onClose={() => setAdding(false)} pick={(c) => { const l = [...ids, c.id]; put(l); if (l.length >= MOST) setAdding(false); }} />}
  </div>;
}
function Tile({ ch, epg, loud, listen, drop }: { ch: Channel; epg: Epg; loud: boolean; listen: () => void; drop: () => void }) {
  const api = useApi(), [player] = useState(() => createPlayer(api)), p = player.playback, { status } = usePlayback(p);
  useSyncExternalStore(epg.subscribe, epg.snapshot); useTick(30_000); const n = nowS(), on = epg.at(ch.guide, n);
  useEffect(() => { void p.open({ kind: 'channel', id: ch.id }); return () => void p.close(); }, []);
  useEffect(() => { void epg.load(ch.guide, n, n + 3 * 3600); }, [ch.guide, Math.floor(n / 3600)]);
  useEffect(() => player.engine.hush?.(!loud), [loud, status === 'playing']); useQuiet(loud && status === 'playing', () => p.pause());
  return <div className={loud ? 'tile loud' : 'tile'}><Screen player={player} onClick={() => { if (status === 'paused') p.toggle(); listen(); }} />{loud && <Captions player={player} />}<Middle player={player} />
    <div className="tile-what"><Logo id={ch.id} name={ch.name} has={ch.logo} /><span className="grow"><b className="cut">{on?.[3] ?? ch.name}</b><small className="cut">{[ch.name, on && `${span(on[2] - n)} left`].filter(Boolean).join(' · ')}</small></span>
      <button className="ctl" aria-pressed={loud} onClick={listen} aria-label={loud ? `You hear ${ch.name}` : `Listen to ${ch.name}`} title={loud ? 'You hear this one' : 'Listen to this one'}><I n={loud ? 'volume' : 'mute'} /></button><button className="ctl" onClick={drop} aria-label={`Take ${ch.name} away`} title="Take it away"><I n="close" /></button></div></div>;
}
/** A list of channels with what is on them: favorites and the last ones first. */
function Pick({ lineup, favorites, epg, on, pick, onClose }: { lineup: Lineup; favorites: string[]; epg: Epg; on: string[]; pick: (c: Channel) => void; onClose: () => void }) {
  const [text, setText] = useState(''), t = text.trim().toLowerCase(), n = nowS(); useSyncExternalStore(epg.subscribe, epg.snapshot);
  const list = useMemo(() => { const first = [...favorites, ...prefs.get<string[]>('recents', [])].flatMap((x) => lineup.byId.get(x) ?? []), all = [...new Set([...first, ...lineup.channels])]; return (t ? all.filter((c) => c.key.includes(t) || String(c.num) === t || epg.at(c.guide, n)?.[3].toLowerCase().includes(t)) : all).slice(0, 60); }, [t, lineup, epg.snapshot()]);
  useEffect(() => { epg.need(new Map([[Math.floor(n / 21600), new Set(list.flatMap((c) => c.guide || []))]])); }, [list.map((c) => c.id).join()]);
  return <Dialog title={on.length ? 'Add a channel' : 'Choose channels'} onClose={onClose}><p className="soft" style={{ marginTop: -8 }}>{on.length ? `${on.length} of ${MOST}. Each one uses a stream of your TV source.` : 'Up to four. Each one uses a stream of your TV source.'}</p>
    <input className="input" type="search" placeholder="Channel, number or what is on" aria-label="Look for a channel" value={text} onChange={(e) => setText(e.target.value)} />
    <ul className="pick-list tall">{list.map((c) => { const x = epg.at(c.guide, n), there = on.includes(c.id); return <li key={c.id}><button disabled={there} onClick={() => { if (on.length >= MOST) toast(`${MOST} is the most`); else pick(c); }}><Logo id={c.id} name={c.name} has={c.logo} /><span className="grow"><b className="cut">{x?.[3] ?? c.name}</b><small className="cut">{c.name} · {c.num}</small></span><I n={there ? 'check' : 'plus'} /></button></li>; })}</ul>
    {!list.length && <p className="soft">No channel matches.</p>}{on.length > 0 && <div className="acts end"><button className="btn main" onClick={onClose}>Done</button></div>}</Dialog>;
}
