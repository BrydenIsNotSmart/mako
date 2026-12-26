import { useEffect, useRef, useState, type CSSProperties, type KeyboardEvent as KE, type PointerEvent as PE } from 'react';
import { audioLabel, bifPictures, clock, previewIndex, time, type Air, QUALITIES, RATES, subLabel, useApi, useDetails, usePlayback, type useTogether, type Facts, type PlaySession, type Previews } from '@mako/core';
import type { Player } from './engine.ts';
import { who } from './platform.tsx';
import { attempt, copy, I, Pop, prefs } from './ui.tsx';

/** Puts the player's own video element into the page. */
export function Screen({ player, onClick, onDoubleClick }: { player: Player; onClick?: () => void; onDoubleClick?: () => void }) {
  const box = useRef<HTMLDivElement>(null);
  useEffect(() => { const b = box.current!, v = player.engine.view; b.append(v); return () => v.remove(); }, [player]);
  return <div ref={box} style={{ position: 'absolute', inset: 0 }} onClick={onClick} onDoubleClick={onDoubleClick} />;
}
export function Captions({ player }: { player: Player }) {
  usePlayback(player.playback); const c = player.playback.captions;
  return <>{[false, true].map((top) => { const l = c.filter((x) => x.top === top); return l.length > 0 && <div key={String(top)} className={top ? 'cues top' : 'cues'}>{l.map((x) => x.lines.map((y, i) => <span key={`${x.start}${i}`} className={y.italic ? 'it' : undefined}>{y.text}</span>))}</div>; })}</>;
}
export function Middle({ player, children }: { player: Player; children?: React.ReactNode }) {
  const s = usePlayback(player.playback), [slow, set] = useState(false);
  const busy = s.status === 'loading' || s.seeking !== null;
  useEffect(() => { if (!busy) { set(false); return; } const t = setTimeout(() => set(true), 300); return () => clearTimeout(t); }, [busy]);
  return <div className="mid">{s.status === 'error' ? <div className="fail" role="alert"><b>{s.error}</b><p>{s.item?.kind === 'channel' ? 'Other channels may still work.' : ''}</p><div className="acts"><button className="btn main" onClick={() => player.playback.toggle()}>Try again</button>{children}</div></div> : busy && slow && <div className="spin" role="status" aria-label="Loading" />}</div>;
}
export function useMuted(player: Player) { const v = player.engine, [s, set] = useState({ muted: v.muted, volume: v.volume }); useEffect(() => { const f = () => set({ muted: v.muted, volume: v.volume }); f(); return v.onSound(f); }, [v]); return { ...s, off: s.muted || s.volume === 0 }; }
export function Volume({ player }: { player: Player }) {
  const { off, volume } = useMuted(player);
  return <div className="vol keep"><button className="ctl" onClick={() => player.engine.toggleMute()} aria-label={off ? 'Unmute' : 'Mute'} title={off ? 'Unmute (M)' : 'Mute (M)'}><I n={off ? 'mute' : 'volume'} /></button>
    <input type="range" min={0} max={1} step={0.02} value={off ? 0 : volume} aria-label="Volume" style={{ '--v': `${(off ? 0 : volume) * 100}%` } as CSSProperties} onChange={(e) => player.engine.setVolume(Number(e.target.value))} /></div>;
}
export function Unmute({ player }: { player: Player }) { const { muted } = useMuted(player); usePlayback(player.playback); return muted && player.engine.blocked ? <button className="btn main unmute" onClick={() => player.engine.unmute()}><I n="mute" />Turn on sound</button> : null; }

export function SubtitleMenu({ player, onOpen }: { player: Player; onOpen?: (o: boolean) => void }) {
  const p = player.playback, s = usePlayback(p), ses = s.session;
  if (!ses?.subs.length) return null;
  return <Pop onToggle={onOpen} button={(b) => <button className="ctl" {...b} aria-label="Subtitles" title="Subtitles (C)" style={s.subtitle ? { boxShadow: 'inset 0 -3px 0 -1px var(--main)', borderRadius: 10 } : undefined}><I n="captions" /></button>}>{(close) => <><h3>Subtitles</h3>
    <button role="menuitemradio" aria-checked={!s.subtitle} onClick={() => { close(); void p.setSubtitle(null); }}>Off</button>
    {ses.subs.map((x, i) => <button key={x.id} role="menuitemradio" aria-checked={s.subtitle === x.id} onClick={() => { close(); void p.setSubtitle(x.id); }}>{subLabel(x, i)}</button>)}</>}</Pop>;
}
/** Labels and values in groups. What explains a stutter has a sign next to it. */
export const FactList = ({ groups }: { groups: Facts[] }) => <div className="fact-list">{groups.map((g) => <section key={g.title}><h3>{g.title}</h3><dl>{g.rows.map((r, i) => <div key={r.label + i}><dt>{r.label}</dt><dd>{r.bad && <I n="warn" />}{r.value}</dd></div>)}</dl></section>)}</div>;
/** Whether the stream's details lie over the picture. Remembered, for whoever is chasing a stutter through several channels. */
export function useStreamDetails() { const [on, set] = useState(() => prefs.get('details', false)); return [on, () => { prefs.set('details', !on); set(!on); }] as const; }
export function StreamDetails({ player, onClose }: { player: Player; onClose: () => void }) {
  const g = useDetails(player.playback, true);
  return g.length > 0 && <aside className="stream-details" aria-label="Stream details" onClick={(e) => e.stopPropagation()}><header><h2>Stream details</h2><button className="icon-btn" onClick={onClose} aria-label="Close stream details" title="Close (I)"><I n="close" /></button></header><FactList groups={g} /></aside>;
}
export function SettingsMenu({ player, onOpen, details }: { player: Player; onOpen?: (o: boolean) => void; details: readonly [boolean, () => void] }) {
  const p = player.playback, s = usePlayback(p), ses = s.session;
  if (!ses) return null;
  return <Pop onToggle={onOpen} button={(b) => <button className="ctl" {...b} aria-label="Playback options" title="Playback options"><I n="sliders" /></button>}>{(close) => <>
    {ses.audio.length > 1 && <><h3>Audio</h3>{ses.audio.map((a) => <button key={a.index} role="menuitemradio" aria-checked={a.index === (ses.audioIndex ?? 0)} onClick={() => { close(); p.setAudio(a.index); }}>{audioLabel(a)}</button>)}</>}
    <h3>Quality</h3>{QUALITIES.filter((q) => !q.value || !ses.height || q.value < ses.height || q.value === s.quality).map((q) => <button key={q.value} role="menuitemradio" aria-checked={s.quality === q.value} onClick={() => { close(); p.setQuality(q.value); }}>{q.label}{!q.value && ses.height ? ` (${ses.height}p)` : ''}</button>)}
    {!ses.live && !p.party && <><h3>Speed</h3>{RATES.map((r) => <button key={r} role="menuitemradio" aria-checked={s.rate === r} onClick={() => { close(); p.setRate(r); }}>{r === 1 ? 'Normal' : `${r}×`}</button>)}</>}
    <h3>{how(ses)}</h3><button role="menuitemcheckbox" aria-checked={details[0]} onClick={() => { close(); details[1](); }}>Stream details</button></>}</Pop>;
}
/** Starts a group, shows who is in it, and leaves it. */
export function TogetherMenu({ group, leave, onOpen }: { group: ReturnType<typeof useTogether>; leave: () => void; onOpen?: (o: boolean) => void }) {
  const link = who.platform === 'web';
  return <Pop onToggle={onOpen} button={(b) => <button className={group.party ? 'ctl lit' : 'ctl'} {...b} aria-label="Watch together" title="Watch together"><I n="people" /></button>}>{(close) => group.party ? <>
    <h3>Watching together</h3>{group.people.map((x, i) => <p key={i} className="one">{x}</p>)}{group.people.length < 2 && <p className="one">Others see this on their Home page and can join there.</p>}
    {link && <button onClick={() => { close(); copy(location.href); }}><I n="copy" />Copy link</button>}
    <button onClick={() => { close(); leave(); }}><I n="close" />Carry on alone</button></> : <>
    <h3>Watch together</h3><p className="one">Everyone who joins sees the same moment. Pausing and jumping count for all of you.</p><button onClick={() => { close(); attempt(group.begin()); }}><I n="people" />Start watching together</button></>}</Pop>;
}
const how = (s: PlaySession) => (s.mode === 'direct' ? 'Playing the original file' : s.mode === 'remux' ? 'Playing the original video' : 'Converted for this device');

/** The picture for a moment while scrubbing. All of them come in one file the first time someone points at the bar; until then they come one by one. */
function usePictures(p: Previews | null | undefined) {
  type Got = { pics: Uint8Array[]; urls: (string | undefined)[] };
  const api = useApi(), [got, setGot] = useState<Got | null>(null), asked = useRef(false), now = useRef(p?.bif); now.current = p?.bif;
  useEffect(() => { asked.current = false; setGot(null); }, [p?.bif]);
  useEffect(() => () => got?.urls.forEach((u) => u && URL.revokeObjectURL(u)), [got]);
  return (t: number) => {
    if (!p) return null;
    const n = previewIndex(p, t);
    if (!asked.current) {
      asked.current = true; const want = p.bif;
      void fetch(api.url(want), { headers: api.headers }).then((r) => (r.ok ? r.arrayBuffer() : null)).then((b) => { const pics = b && bifPictures(b); if (pics && now.current === want) setGot({ pics, urls: [] }); }).catch(() => {});
    }
    if (got?.pics[n]) return got.urls[n] ??= URL.createObjectURL(new Blob([got.pics[n] as BlobPart], { type: 'image/jpeg' }));
    return api.url(`${p.url}${n}.jpg`);
  };
}
export function Scrubber({ player }: { player: Player }) {
  const p = player.playback, s = usePlayback(p), box = useRef<HTMLDivElement>(null), [hover, setHover] = useState<number | null>(null), [drag, setDrag] = useState<number | null>(null);
  const len = s.duration || 1, at = drag ?? s.position, pct = (t: number) => `${Math.min(100, Math.max(0, (t / len) * 100))}%`;
  const where = (e: PE) => { const r = box.current!.getBoundingClientRect(); return Math.min(1, Math.max(0, (e.clientX - r.left) / r.width)) * len; };
  const chapters = s.session?.chapters ?? [], show = drag ?? hover, name = show !== null ? chapters.find((c) => show >= c.start && show < c.end)?.title : undefined;
  const key = (e: KE) => { const d = { ArrowLeft: -10, ArrowRight: 10, PageDown: -60, PageUp: 60 }[e.key]; if (d) { e.preventDefault(); e.stopPropagation(); p.skip(d); } };
  const shots = s.session?.previews, picture = usePictures(shots), pic = show !== null ? picture(show) : null;
  return <div ref={box} className="scrub" role="slider" tabIndex={0} aria-label="Position" aria-valuemin={0} aria-valuemax={Math.round(len)} aria-valuenow={Math.round(at)} aria-valuetext={`${clock(at)} of ${clock(len)}`} onKeyDown={key}
    onPointerDown={(e) => { e.currentTarget.setPointerCapture(e.pointerId); setDrag(where(e)); }} onPointerMove={(e) => { const t = where(e); setHover(t); if (drag !== null) setDrag(t); }}
    onPointerUp={() => { if (drag !== null) p.seek(drag); setDrag(null); }} onPointerCancel={() => setDrag(null)} onPointerLeave={() => setHover(null)}>
    <div className="track"><i className="buf" style={{ width: pct(s.buffered) }} /><i className="pos" style={{ width: pct(at) }} />{chapters.length < 60 && chapters.slice(1).map((c) => <span key={c.start} className="gap" style={{ left: pct(c.start) }} />)}</div>
    <span className="knob" style={{ left: pct(at) }} />{show !== null && <span className={pic ? 'tip shot' : 'tip'} style={{ left: pct(show), translate: `-${pct(show)}` }}>{pic && <img src={pic} alt="" style={{ aspectRatio: `${shots!.width} / ${shots!.height}` }} />}<span>{name ? `${name} · ` : ''}{clock(show)}</span></span>}
  </div>;
}
/** A live channel's timeline: what aired, how much of it is still here, where live is and where you are. */
export function AirBar({ player, air }: { player: Player; air: Air }) {
  const p = player.playback, box = useRef<HTMLDivElement>(null), [hover, setHover] = useState<number | null>(null), [drag, setDrag] = useState<number | null>(null);
  const len = air.end - air.start, pct = (t: number) => `${Math.min(100, Math.max(0, ((t - air.start) / len) * 100))}%`, at = drag ?? air.position, show = drag ?? hover;
  const where = (e: PE) => { const r = box.current!.getBoundingClientRect(); return air.start + Math.min(1, Math.max(0, (e.clientX - r.left) / r.width)) * len; }, inside = (t: number) => Math.min(air.edge, Math.max(air.from, t));
  const name = show !== null ? air.shows.find((x) => show >= x[1] && show < x[2])?.[3] : undefined, note = show === null ? '' : show < air.from - 5 ? 'Not kept' : show > air.edge + 5 ? 'Not aired yet' : '';
  const key = (e: KE) => { const d = { ArrowLeft: -10, ArrowRight: 30, PageDown: -300, PageUp: 300 }[e.key]; if (d) { e.preventDefault(); e.stopPropagation(); p.skip(d); } else if (e.key === 'End') { e.preventDefault(); p.goLive(); } else if (e.key === 'Home') { e.preventDefault(); p.seek(p.state.from); } };
  return <div className="airline"><time>{time(air.start)}</time>
    <div ref={box} className="scrub air" role="slider" tabIndex={0} aria-label="Position on the channel" aria-valuemin={Math.round(air.from)} aria-valuemax={Math.round(air.edge)} aria-valuenow={Math.round(at)} aria-valuetext={air.behind ? `${time(at)}, ${clock(air.behind)} behind live` : 'Live'} onKeyDown={key}
      onPointerDown={(e) => { e.currentTarget.setPointerCapture(e.pointerId); setDrag(inside(where(e))); }} onPointerMove={(e) => { const t = where(e); setHover(t); if (drag !== null) setDrag(inside(t)); }}
      onPointerUp={() => { if (drag !== null) p.seek(p.moment(drag)); setDrag(null); }} onPointerCancel={() => setDrag(null)} onPointerLeave={() => setHover(null)}>
      <div className="track"><i className="buf" style={{ left: pct(air.from), width: `calc(${pct(air.edge)} - ${pct(air.from)})` }} /><i className="pos" style={{ left: pct(air.from), width: `calc(${pct(at)} - ${pct(air.from)})` }} />{air.shows.filter((x) => x[1] > air.start && x[1] < air.end).map((x) => <span key={x[0]} className="gap" style={{ left: pct(x[1]) }} />)}</div>
      <span className="edge" style={{ left: pct(air.edge) }}>{(air.behind > 0 || drag !== null) && <b>Live</b>}</span>
      <span className="knob" style={{ left: pct(at) }} />{show !== null && <span className="tip" style={{ left: pct(show), translate: `-${pct(show)}` }}>{name ? `${name} · ` : ''}{note || clockTime(show)}</span>}
    </div><time>{time(air.end)}</time></div>;
}
/** With seconds, for finding a moment. */
const clockTime = (t: number) => new Date(t * 1000).toLocaleTimeString(undefined, { hour: 'numeric', minute: '2-digit', second: '2-digit' });
/** Shows the controls while someone is moving, and hides them again. */
export function useAwake(hold: boolean, ms = 3000) {
  const [awake, set] = useState(true), t = useRef<ReturnType<typeof setTimeout>>(undefined);
  const poke = () => { set(true); clearTimeout(t.current); if (!hold) t.current = setTimeout(() => set(false), ms); };
  useEffect(() => { poke(); return () => clearTimeout(t.current); }, [hold]);
  return { awake: awake || hold, poke, rest: () => { clearTimeout(t.current); if (!hold) set(false); } };
}
export const typing = (e: KeyboardEvent) => e.ctrlKey || e.metaKey || e.altKey || /INPUT|TEXTAREA|SELECT/.test((e.target as HTMLElement).tagName) || !!document.querySelector('dialog[open]');
