import { useEffect, useRef, useState, useSyncExternalStore, type CSSProperties, type KeyboardEvent as KE, type PointerEvent as PE } from 'react';
import { audioLabel, bifPictures, clock, language, moment, nowS, previewIndex, time, type Air, QUALITIES, RATES, SLEEPS, SUB_LOOKS, SUB_SIZES, subLabel, useAct, useApi, useFoundSubs, useMe, useSend, useDetails, usePlayback, usePlaybackOf, type useTogether, type Facts, type FoundSub, type PlaySession, type Previews } from '@mako/core';
import type { Player } from './engine.ts';
import { who } from './platform.tsx';
import { attempt, copy, Dialog, I, Pop, prefs, Select, Spinner, toast, useMuted } from './ui.tsx';
export { Volume } from './ui.tsx';

/** How subtitles look here: their size and their kind, in one string. */
const looks = { ears: new Set<() => void>(), get: () => `${prefs.get('subSize', '1')} ${prefs.get('subLook', 'box')}`, on: (f: () => void) => { looks.ears.add(f); return () => { looks.ears.delete(f); }; }, set: (k: 'subSize' | 'subLook', v: string) => { prefs.set(k, v); looks.ears.forEach((f) => f()); } };
/** Puts the player's own video element into the page. */
export function Screen({ player, onClick, onDoubleClick }: { player: Player; onClick?: () => void; onDoubleClick?: (e: React.MouseEvent) => void }) {
  const box = useRef<HTMLDivElement>(null);
  useEffect(() => { const b = box.current!, v = player.engine.view; b.append(v); /* By then it may be on another page already. */ return () => { if (v.parentNode === b) v.remove(); }; }, [player]);
  return <div ref={box} style={{ position: 'absolute', inset: 0 }} onClick={onClick} onDoubleClick={onDoubleClick} />;
}
export function Captions({ player }: { player: Player }) {
  const c = usePlaybackOf(player.playback, () => player.playback.captions), look = useSyncExternalStore(looks.on, looks.get);
  return <div className={`cue-look ${look.split(' ')[1]}`} style={{ '--cue': look.split(' ')[0] } as CSSProperties}>{[false, true].map((top) => { const l = c.filter((x) => x.top === top); return l.length > 0 && <div key={String(top)} className={top ? 'cues top' : 'cues'}>{l.map((x) => x.lines.map((y, i) => <span key={`${x.start}${i}`} className={y.italic ? 'it' : undefined}>{y.text}</span>))}</div>; })}</div>;
}
export function Middle({ player, children }: { player: Player; children?: React.ReactNode }) {
  const s = usePlayback(player.playback), busy = s.status === 'loading' || s.seeking !== null, [slow, set] = useState(false);
  useEffect(() => { if (!busy) { set(false); return; } const t = setTimeout(() => set(true), 300); return () => clearTimeout(t); }, [busy]);
  return <div className="mid">{s.status === 'error' ? <div className="fail" role="alert"><b>{s.error}</b><p>{s.item?.kind === 'channel' && s.session ? 'Other channels may still work.' : ''}</p><div className="acts"><button className="btn main" onClick={() => player.playback.toggle()}>Try again</button>{children}</div></div> : busy && slow && <div className="spin" role="status" aria-label="Loading" />}</div>;
}
export function Unmute({ player }: { player: Player }) { const { muted } = useMuted(player), blocked = usePlaybackOf(player.playback, () => player.engine.blocked); return muted && blocked ? <button className="btn main unmute" onClick={() => player.engine.unmute()}><I n="mute" />Turn on sound</button> : null; }

export function SubtitleMenu({ player, onOpen }: { player: Player; onOpen?: (o: boolean) => void }) {
  const p = player.playback, s = usePlayback(p), ses = s.session, me = useMe().data, [more, setMore] = useState<'find' | 'look' | null>(null), can = !!me?.findsSubs && (s.item?.kind === 'movie' || s.item?.kind === 'episode');
  if (!ses || (!ses.subs.length && !can)) return null;
  const shut = () => { setMore(null); onOpen?.(false); }, show = (m: 'find' | 'look') => { setMore(m); setTimeout(() => onOpen?.(true)); };
  return <><Pop onToggle={onOpen} button={(b) => <button className="ctl" {...b} aria-label="Subtitles" title="Subtitles (C)" style={s.subtitle ? { boxShadow: 'inset 0 -3px 0 -1px var(--main)', borderRadius: 10 } : undefined}><I n="captions" /></button>}>{(close) => <><h3>Subtitles</h3>
    <button role="menuitemradio" aria-checked={!s.subtitle} onClick={() => { close(); void p.setSubtitle(null); }}>Off</button>
    {ses.subs.map((x, i) => <button key={x.id} role="menuitemradio" aria-checked={s.subtitle === x.id} onClick={() => { close(); void p.setSubtitle(x.id); }}><span className="cut" style={{ maxWidth: 300 }}>{subLabel(x, i)}</span></button>)}
    {s.subtitle && ses.subs.some((x) => x.id === s.subtitle && x.text) && <div className="line delay"><span className="grow">{s.delay ? `${Math.abs(s.delay).toFixed(1)} s ${s.delay > 0 ? 'later' : 'earlier'}` : 'On time'}</span><button className="icon-btn" aria-label="Subtitles earlier" title="Earlier (G)" onClick={() => p.setDelay(s.delay - 0.2)}><I n="minus" /></button><button className="icon-btn" aria-label="Subtitles later" title="Later (H)" onClick={() => p.setDelay(s.delay + 0.2)}><I n="plus" /></button></div>}
    <h3>More</h3>{can && <button onClick={() => { close(); show('find'); }}><I n="search" />Find on the internet</button>}<button onClick={() => { close(); show('look'); }}><I n="brush" />How they look</button></>}</Pop>
    {more === 'look' && <SubtitleLook onClose={shut} />}{more === 'find' && <FindSubtitles player={player} onClose={shut} />}</>;
}
function SubtitleLook({ onClose }: { onClose: () => void }) {
  const [size, look] = useSyncExternalStore(looks.on, looks.get).split(' ');
  return <Dialog title="How subtitles look" onClose={onClose}>
    <div className={`cue-try cue-look ${look}`} style={{ '--cue': size } as CSSProperties}><div className="cues"><span>Nobody said it would be easy.</span></div></div>
    <section className="group"><h2>Size</h2><div className="wraps">{SUB_SIZES.map(([k, n]) => <button key={k} className="chip" aria-pressed={k === size} onClick={() => looks.set('subSize', k)}>{n}</button>)}</div></section>
    <section className="group"><h2>Style</h2><div className="wraps">{SUB_LOOKS.map(([k, n]) => <button key={k} className="chip" aria-pressed={k === look} onClick={() => looks.set('subLook', k)}>{n}</button>)}</div></section>
    <p className="soft small">For this device. Subtitles that are pictures, as on Blu-ray, look the way they were made.</p></Dialog>;
}
const TONGUES = ['en', 'es', 'fr', 'de', 'it', 'pt-br', 'pt-pt', 'nl', 'pl', 'sv', 'da', 'no', 'fi', 'cs', 'hu', 'ro', 'ru', 'uk', 'el', 'tr', 'ar', 'he', 'hi', 'ja', 'ko', 'zh-cn', 'zh-tw', 'th', 'vi', 'id', 'hr', 'sr', 'sl', 'bg'];
const tongue = (c: string) => ({ 'pt-br': 'Portuguese (Brazil)', 'pt-pt': 'Portuguese', 'zh-cn': 'Chinese (simplified)', 'zh-tw': 'Chinese (traditional)' })[c] ?? language(c);
/** Subtitles other people made, from OpenSubtitles. Whoever finds good ones finds them for everybody on this server. */
function FindSubtitles({ player, onClose }: { player: Player; onClose: () => void }) {
  const p = player.playback, api = useApi(), { fresh } = useAct(), { item, session } = usePlayback(p), [lang, setLang] = useState(() => { const l = prefs.get<string>('findLang', navigator.language.toLowerCase()); return TONGUES.find((t) => t === l) ?? TONGUES.find((t) => t === l.split('-')[0]) ?? 'en'; });
  const what = item && session ? { kind: item.kind, id: item.id, file: session.file, lang } : null, q = useFoundSubs(what), [which, setWhich] = useState(0);
  const add = useSend(async (x: FoundSub) => { setWhich(x.id); const r = await api.post<{ track: Parameters<typeof p.addSubtitle>[0] }>('/subtitles', { kind: what!.kind, id: Number(what!.id), file: what!.file, sub: x.id, lang: x.lang, name: x.name, play: session!.id }); await p.addSubtitle(r.track); void fresh('foundsubs'); }, () => { toast('Subtitles added for everyone here'); onClose(); });
  return <Dialog title="Find subtitles" onClose={onClose}>
    <label className="line"><b className="grow">Language</b><Select label="Language" value={lang} onChange={(e) => { prefs.set('findLang', e.target.value); setLang(e.target.value); add.clear(); }}>{TONGUES.map((t) => <option key={t} value={t}>{tongue(t)}</option>)}</Select></label>
    {add.error && <p className="err" role="alert">{add.error}</p>}
    {q.isFetching && !q.data ? <div className="center" style={{ minHeight: 180 }}><Spinner /></div> : q.error ? <p className="err">{q.error.message}</p> : !q.data?.length ? <p className="soft">Nobody has made any in {tongue(lang)} for this yet.</p>
      : <ul className="pick-list">{q.data.map((x) => <li key={x.id}><button disabled={add.busy} onClick={() => add.send(x)}><span className="grow"><b className="cut">{x.name}</b><small>{[x.exact ? 'Made for this very file' : '', x.foreign ? 'Only foreign parts' : '', x.sdh ? 'With sounds described' : '', x.machine ? 'Translated by a machine' : '', `${x.downloads.toLocaleString()} downloads`].filter(Boolean).join(' · ')}</small></span>{add.busy && which === x.id ? <Spinner s /> : <I n={x.here ? 'check' : 'plus'} />}</button></li>)}</ul>}
    <p className="soft small">From OpenSubtitles. If they come too early or too late, move them in the subtitle menu.</p></Dialog>;
}
/** How well the antenna gets a channel: four bars, and a word for it. */
export const SignalBars = ({ x, word = true }: { x: { bars: number; word: string; quality: number | null; strength: number | null }; word?: boolean }) => <span className={`signal s${x.bars}`} title={`Antenna signal: ${x.word}${x.quality === null ? '' : `, ${x.quality}% quality, ${x.strength}% strength`}`}><i aria-hidden="true">{[1, 2, 3, 4].map((n) => <b key={n} className={n <= x.bars ? 'on' : ''} />)}</i>{word ? <span className="wide">{x.word}</span> : <span className="sr">{x.word}</span>}</span>;
/** Labels and values in groups. What explains a stutter has a sign next to it. */
export const FactList = ({ groups }: { groups: Facts[] }) => <div className="fact-list">{groups.map((g) => <section key={g.title}><h3>{g.title}</h3><dl>{g.rows.map((r, i) => <div key={r.label + i}><dt>{r.label}</dt><dd>{r.bad && <I n="warn" />}{r.value}</dd></div>)}</dl></section>)}</div>;
/** Whether the stream's details lie over the picture. Remembered, for whoever is chasing a stutter through several channels. */
export function useStreamDetails() { const [on, set] = useState(() => prefs.get('details', false)); return [on, () => { prefs.set('details', !on); set(!on); }] as const; }
export function StreamDetails({ player, onClose }: { player: Player; onClose: () => void }) {
  const g = useDetails(player.playback, true);
  return g.length > 0 && <aside className="stream-details" aria-label="Stream details" onClick={(e) => e.stopPropagation()}><header><h2>Stream details</h2><button className="icon-btn" onClick={onClose} aria-label="Close stream details" title="Close (I)"><I n="close" /></button></header><FactList groups={g} /></aside>;
}
/** Whether the picture fills the whole screen, with its edges cut off, instead of having black bars. Remembered. `now` is whether it has the screen for itself: in a page it is always whole. */
export function useFill(player: Player, now = true) {
  const [on, set] = useState(() => prefs.get('fill', false)); useEffect(() => { player.engine.fill(on && now); return () => player.engine.fill(false); }, [player, on, now]);
  return [on, () => { prefs.set('fill', !on); set(!on); }] as const;
}
export function SettingsMenu({ player, onOpen, details, fill }: { player: Player; onOpen?: (o: boolean) => void; details: readonly [boolean, () => void]; fill?: readonly [boolean, () => void] }) {
  const p = player.playback, s = usePlayback(p), ses = s.session;
  if (!ses) return null;
  return <Pop onToggle={onOpen} button={(b) => <button className="ctl" {...b} aria-label="Playback options" title="Playback options"><I n="sliders" /></button>}>{(close) => <>
    {ses.audio.length > 1 && <><h3>Audio</h3>{ses.audio.map((a) => <button key={a.index} role="menuitemradio" aria-checked={a.index === (ses.audioIndex ?? 0)} onClick={() => { close(); p.setAudio(a.index); }}>{audioLabel(a)}</button>)}</>}
    <h3>Quality</h3>{QUALITIES.filter((q) => !q.value || !ses.height || q.value < ses.height || q.value === s.quality).map((q) => <button key={q.value} role="menuitemradio" aria-checked={s.quality === q.value} onClick={() => { close(); p.setQuality(q.value); }}>{q.label}{!q.value && ses.height ? ` (${ses.height}p)` : ''}</button>)}
    {!ses.live && !p.party && <><h3>Speed</h3>{RATES.map((r) => <button key={r} role="menuitemradio" aria-checked={s.rate === r} onClick={() => { close(); p.setRate(r); }}>{r === 1 ? 'Normal' : `${r}×`}</button>)}</>}
    <h3>Sleep timer</h3><div className="wraps">{SLEEPS.map((m) => <button key={m} className="chip" onClick={() => { close(); p.setSleep(m); toast(`Turns itself off in ${m} minutes`); }}>{m} min</button>)}{!ses.live && <button className="chip" aria-pressed={s.sleep === 'end'} onClick={() => { close(); p.setSleep('end'); toast('Stops when this is over'); }}>When this ends</button>}</div>{s.sleep !== null && <button onClick={() => { close(); p.setSleep(null); }}><I n="close" />{typeof s.sleep === 'number' ? `Turn it off, ${Math.max(1, Math.round(s.sleep / 60000 - nowS() / 60))} min left` : 'Turn it off'}</button>}
    {fill && <><h3>Picture</h3><button role="menuitemcheckbox" aria-checked={fill[0]} title="Without black bars. The edges of the picture are cut off. (Z)" onClick={() => { close(); fill[1](); }}>Fill the screen</button></>}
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
      if (want) void fetch(api.url(want), { headers: api.headers }).then((r) => (r.ok ? r.arrayBuffer() : null)).then((b) => { const pics = b && bifPictures(b); if (pics && now.current === want) setGot({ pics, urls: [] }); }).catch(() => {});
    }
    if (got?.pics[n]) return got.urls[n] ??= URL.createObjectURL(new Blob([got.pics[n] as BlobPart], { type: 'image/jpeg' }));
    return api.url(`${p.url}${n}.jpg`);
  };
}
/** Where someone is and how long it is. While `on` is off nobody sees it, and it stands still. */
export function Times({ player, on }: { player: Player; on: boolean }) { const p = player.playback, s = p.state; usePlaybackOf(p, (x) => (on ? [Math.floor(x.position), Math.floor(x.duration)] : null)); return <span className="times">{clock(s.position)} <span className="soft">/ {clock(s.duration)}</span></span>; }
export function Scrubber({ player, on }: { player: Player; on: boolean }) {
  // The bar is drawn again once it is a hair longer, not each time the player says where it is.
  const p = player.playback, s = p.state; usePlaybackOf(p, (x) => (on ? [x.session, x.duration, Math.floor(x.position), Math.floor((x.position / (x.duration || 1)) * 2000), Math.floor((x.buffered / (x.duration || 1)) * 1000)] : null));
  const box = useRef<HTMLDivElement>(null), [hover, setHover] = useState<number | null>(null), [drag, setDrag] = useState<number | null>(null);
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
  const len = air.end - air.start, pct = (t: number) => `${Math.min(100, Math.max(0, ((t - air.start) / len) * 100))}%`, at = drag ?? air.position, show = drag ?? hover, shots = usePlayback(p).session?.previews, picture = usePictures(shots), [none, setNone] = useState('');
  const where = (e: PE) => { const r = box.current!.getBoundingClientRect(); return air.start + Math.min(1, Math.max(0, (e.clientX - r.left) / r.width)) * len; }, inside = (t: number) => Math.min(air.edge, Math.max(air.from, t));
  const name = show !== null ? air.shows.find((x) => show >= x[1] && show < x[2])?.[3] : undefined, note = show === null ? '' : show < air.from - 5 ? 'Not kept' : show > air.edge + 5 ? 'Not aired yet' : show > air.edge - 5 ? 'Live' : '', pic = show !== null && !note ? picture(p.moment(show)) : null, seen = !!pic && pic !== none;
  const key = (e: KE) => { const d = { ArrowLeft: -10, ArrowRight: 30, PageDown: -300, PageUp: 300 }[e.key]; if (d) { e.preventDefault(); e.stopPropagation(); p.skip(d); } else if (e.key === 'End') { e.preventDefault(); p.goLive(); } else if (e.key === 'Home') { e.preventDefault(); p.seek(p.state.from); } };
  return <div className="airline"><time>{time(air.start)}</time>
    <div ref={box} className="scrub air" role="slider" tabIndex={0} aria-label="Position on the channel" aria-valuemin={Math.round(air.from)} aria-valuemax={Math.round(air.edge)} aria-valuenow={Math.round(at)} aria-valuetext={air.behind ? `${time(at)}, ${clock(air.behind)} behind live` : 'Live'} onKeyDown={key}
      onPointerDown={(e) => { e.currentTarget.setPointerCapture(e.pointerId); setDrag(inside(where(e))); }} onPointerMove={(e) => { const t = where(e); setHover(t); if (drag !== null) setDrag(inside(t)); }}
      onPointerUp={() => { if (drag !== null) p.seek(p.moment(drag)); setDrag(null); }} onPointerCancel={() => setDrag(null)} onPointerLeave={() => setHover(null)}>
      <div className="track"><i className="buf" style={{ left: pct(air.from), width: `calc(${pct(air.edge)} - ${pct(air.from)})` }} /><i className="pos" style={{ left: pct(air.from), width: `calc(${pct(at)} - ${pct(air.from)})` }} />{air.shows.filter((x) => x[1] > air.start && x[1] < air.end).map((x) => <span key={x[0]} className="gap" style={{ left: pct(x[1]) }} />)}</div>
      <span className="edge" style={{ left: pct(air.edge) }}>{(air.behind > 0 || drag !== null) && <b>Live</b>}</span>
      <span className="knob" style={{ left: pct(at) }} />{show !== null && <span className={seen ? 'tip shot' : 'tip'} style={{ left: pct(show), translate: `-${pct(show)}` }}>{seen && <img src={pic!} alt="" onError={() => setNone(pic!)} style={{ aspectRatio: `${shots!.width} / ${shots!.height}` }} />}<span>{name ? `${name} · ` : ''}{note || moment(show)}</span></span>}
    </div><time>{time(air.end)}</time></div>;
}
/** Shows the controls while someone is moving, and hides them again. */
export function useAwake(hold: boolean, ms = 3000) {
  const [awake, set] = useState(true), t = useRef<ReturnType<typeof setTimeout>>(undefined), [moves, move] = useState(0), last = useRef(0);
  const poke = () => { set(true); /* Counted once a second, because a mouse moves a hundred times in that. */ if (Date.now() - last.current > 1000) { last.current = Date.now(); move((n) => n + 1); } clearTimeout(t.current); if (!hold) t.current = setTimeout(() => set(false), ms); };
  useEffect(() => { poke(); return () => clearTimeout(t.current); }, [hold]);
  return { awake: awake || hold, moves, poke, rest: () => { clearTimeout(t.current); if (!hold) set(false); } };
}
export const typing = (e: KeyboardEvent) => e.ctrlKey || e.metaKey || e.altKey || /INPUT|TEXTAREA|SELECT/.test((e.target as HTMLElement).tagName) || !!document.querySelector('dialog[open]');
