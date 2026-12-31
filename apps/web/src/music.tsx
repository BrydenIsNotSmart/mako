import { memo, useEffect, useRef, useState, useSyncExternalStore, type CSSProperties, type KeyboardEvent as KE, type MouseEvent, type PointerEvent as PE, type ReactElement, type ReactNode, type Ref } from 'react';
import { Link, useLocation, useNavigate } from 'react-router';
import { albumLine, clock, initials, plural, soundOf, useLiked, useMusic, useMusicAct, useMusicClock, useMusicLists, useMusicState, useOnAir, useSend, type Album, type Artist, type Long, type MusicList, type MusicRow, type Mix, type Track } from '@mako/core';
import { Mosaic } from './cards.tsx';
import { useNear, type Ways } from './long.tsx';
import { useMusicPanel } from './platform.tsx';
import { Art, attempt, Dialog, Floating, I, Img, Rail, Spinner, toast, Volume } from './ui.tsx';
import type { Sound } from './sound.ts';

export const SQUARES = 'clamp(128px, 12.6vw, 196px)';
export const useSound = () => ({ engine: useMusic().deck as Sound });
/** The page something was started from. */
export function whereFrom(from: string): string | null { const [whole, id] = from.split(/:(.*)/s), [what, lib] = whole.split('@'), at = lib ? `?in=${lib}` : ''; return { album: `/music/album/${id}`, artist: `/music/artist/${id}`, popular: `/music/artist/${id}`, playlist: `/music/list/${id}`, genre: `/music/genre/${encodeURIComponent(id)}${at}`, liked: '/music/songs/liked', top: '/music/songs/top', recent: '/music/songs/recent' }[what] ?? null; }
/** Starts something, and says so when that does not work. */
export function usePlay() { const m = useMusic(); return (from: string, o?: { shuffle?: boolean; at?: number; title?: string }) => attempt(m.start(from, o)); }

/* ---------- The menu of a song, an album, an artist or a playlist ---------- */

type Thing = { kind: 'track'; t: Track; /** Taken out of the list it is shown in */ out?: () => void } | { kind: 'album'; a: Album } | { kind: 'artist'; a: Artist } | { kind: 'list'; l: MusicList };
let asked: { it: Thing; x: number; y: number } | null = null; const ears = new Set<() => void>(), ask = (a: typeof asked) => { asked = a; ears.forEach((f) => f()); };
export const asks = (it: Thing) => (e: MouseEvent) => { e.preventDefault(); e.stopPropagation(); const b = e.currentTarget.tagName === 'BUTTON' && e.type === 'click' && e.currentTarget.getBoundingClientRect(); ask({ it, ...(b ? { x: b.left, y: b.bottom + 6 } : { x: e.clientX, y: e.clientY }) }); };
const facts = (it: Thing) => (it.kind === 'track' ? { from: `track:${it.t.id}`, name: it.t.title, mix: `radio-track:${it.t.id}` } : it.kind === 'album' ? { from: `album:${it.a.id}`, name: it.a.title, mix: `radio-album:${it.a.id}` } : it.kind === 'artist' ? { from: `artist:${it.a.id}`, name: it.a.name, mix: `radio-artist:${it.a.id}` } : { from: `playlist:${it.l.id}`, name: it.l.name, mix: '' });
export function MusicMenu() {
  const a = useSyncExternalStore((f) => { ears.add(f); return () => { ears.delete(f); }; }, () => asked), m = useMusic(), play = usePlay(), [put, setPut] = useState<{ from: string; ids?: number[]; name: string } | null>(null);
  const it = a?.it, f = it && facts(it), done = (g: () => void) => () => { ask(null); g(); }, shut = () => ask(null);
  const add = (where: 'next' | 'end') => done(() => attempt(m.add(it!.kind === 'track' ? [it!.t] : f!.from, where).then((n) => toast(`${n === 1 && it!.kind === 'track' ? f!.name : plural(n, 'song')} ${where === 'next' ? 'will play next' : 'added to the queue'}`))));
  return <>{a && it && f && <Floating x={a.x} y={a.y} title={f.name} onClose={shut}>
    {it.kind !== 'track' && <><button role="menuitem" onClick={done(() => play(f.from))}><I n="play" />Play</button><button role="menuitem" onClick={done(() => play(f.from, { shuffle: true }))}><I n="shuffle" />Shuffle</button></>}
    <button role="menuitem" onClick={add('next')}><I n="next" />Play next</button>
    <button role="menuitem" onClick={add('end')}><I n="queue" />Add to the queue</button>
    <button role="menuitem" onClick={done(() => setPut({ from: f.from, ids: it.kind === 'track' ? [it.t.id] : undefined, name: f.name }))}><I n="plus" />Add to a playlist</button>
    {f.mix && <button role="menuitem" onClick={done(() => play(f.mix))}><I n="radio" />Start a mix</button>}
    {it.kind === 'track' && <Heart as="menu" kind="track" x={it.t} done={shut} />}{(it.kind === 'album' || it.kind === 'artist') && <Heart as="menu" kind={it.kind} x={it.a} done={shut} />}
    {it.kind === 'track' && <Link role="menuitem" to={`/music/album/${it.t.albumId}`} onClick={shut}><I n="disc" />Go to the album</Link>}
    {it.kind === 'track' && it.t.artistId !== null && <Link role="menuitem" to={`/music/artist/${it.t.artistId}`} onClick={shut}><I n="mic" />Go to the artist</Link>}
    {it.kind === 'album' && <Link role="menuitem" to={`/music/artist/${it.a.artistId}`} onClick={shut}><I n="mic" />Go to the artist</Link>}
    {it.kind === 'track' && it.out && <button role="menuitem" onClick={done(it.out)}><I n="trash" />Remove from this playlist</button>}
    {it.kind === 'track' && <p className="soft small" style={{ padding: '6px 11px 4px' }}>{soundOf(it.t)}</p>}
  </Floating>}{put && <PutSongs {...put} onClose={() => setPut(null)} />}</>;
}
/** Puts songs in a playlist, or in a new one. */
export function PutSongs({ from, ids, name, onClose }: { from: string; ids?: number[]; name: string; onClose: () => void }) {
  const q = useMusicLists(), act = useMusicAct(), [text, setText] = useState(''), mine = q.data?.lists.filter((l) => l.mine) ?? [], what = ids ?? from;
  const said = (n: number, to: string) => { toast(n ? `${n === 1 && ids ? name : plural(n, 'song')} added to ${to}` : `Already in ${to}`); onClose(); };
  const put = useSend((l: MusicList) => act.putIn(l.id, what).then((n) => said(n, l.name))), make = useSend(async () => { const n = text.trim(); said(await act.putIn(await act.makeList(n), what), n); });
  return <Dialog title="Add to a playlist" onClose={onClose}>
    {!q.data ? <div className="center" style={{ minHeight: 90 }}><Spinner /></div> : mine.length > 0 && <ul className="pick-list">{mine.map((l) => <li key={l.id}><button disabled={put.busy} onClick={() => put.send(l)}><Mosaic art={l.art} icon="music" /><span className="grow"><b className="cut">{l.name}</b><small>{l.songs ? plural(l.songs, 'song') : 'Empty'}</small></span><I n="plus" /></button></li>)}</ul>}
    <form className="acts" style={{ flexWrap: 'nowrap' }} onSubmit={(e) => { e.preventDefault(); if (text.trim()) make.send(); }}><input className="input" placeholder="New playlist" aria-label="Name of a new playlist" maxLength={80} value={text} onChange={(e) => setText(e.target.value)} autoFocus={!!q.data && !mine.length} /><button className="btn main" style={{ height: 44 }} disabled={!text.trim() || make.busy}>Create</button></form>
    {(put.error || make.error) && <p className="err" role="alert">{put.error || make.error}</p>}
  </Dialog>;
}
export function Heart({ kind, x, as, done }: { kind: 'track' | 'album' | 'artist'; x: { id: number; liked: boolean }; as?: 'menu' | 'solid'; done?: () => void }) {
  const on = useLiked(kind, x), act = useMusicAct(), go = (e: MouseEvent) => { e.stopPropagation(); done?.(); attempt(act.like(kind, x.id, !on)); }, name = on ? 'Do not like any more' : 'Like';
  return as === 'menu' ? <button role="menuitem" className={on ? 'loved' : undefined} onClick={go}><I n="heart" />{name}</button> : <button className={`icon-btn heart${as === 'solid' ? ' solid' : ''}`} aria-pressed={on} aria-label={name} title={name} onClick={go}><I n="heart" /></button>;
}

/* ---------- Cards and rows ---------- */

/** Three bars that move while something plays. */
export const Bars = ({ on }: { on: boolean }) => <span className={on ? 'bars' : 'bars off'} aria-hidden="true"><i /><i /><i /></span>;
/** Whether what is behind something is on right now, and the button for it. */
export function PlayDot({ from, name }: { from: string; name: string }) {
  const air = useOnAir(), m = useMusic(), play = usePlay(), mine = air?.from === from, on = mine && air.playing;
  return <button className={mine ? 'card-play on' : 'card-play'} aria-label={on ? 'Pause' : `Play ${name}`} title={on ? 'Pause' : 'Play'} onClick={() => (mine ? m.toggle() : play(from))}><I n={on ? 'pause' : 'play'} /></button>;
}
const More = ({ it, name }: { it: Thing; name: string }) => <button className="card-more" aria-label={`Options for ${name}`} title="Options" aria-haspopup="menu" onClick={asks(it)}><I n="more" /></button>;
export const AlbumCard = memo(function AlbumCard({ a, by = true }: { a: Album; by?: boolean }) {
  return <><Link className="card" to={`/music/album/${a.id}`} onContextMenu={asks({ kind: 'album', a })}><Art title={a.title} src={a.cover} square /><b className="cut">{a.title}</b><small className="cut">{albumLine(a, by) || '\u00a0'}</small></Link><PlayDot from={`album:${a.id}`} name={a.title} /><More it={{ kind: 'album', a }} name={a.title} /></>;
});
export const ArtistCard = memo(function ArtistCard({ a }: { a: Artist }) {
  return <Link className="person" to={`/music/artist/${a.id}`} onContextMenu={asks({ kind: 'artist', a })}><span className="face">{a.image ? <Img src={a.image} w={400} /> : initials(a.name)}</span><b className="cut">{a.name}</b></Link>;
});
export function ListCard({ l }: { l: MusicList }) {
  return <><Link className="card" to={`/music/list/${l.id}`} onContextMenu={asks({ kind: 'list', l })}><span className="art"><Mosaic art={l.art} icon="music" big /></span><b className="cut">{l.name}</b><small className="cut">{[l.mine ? '' : l.by, l.songs ? plural(l.songs, 'song') : 'Empty'].filter(Boolean).join(' · ')}</small></Link>{l.songs > 0 && <PlayDot from={`playlist:${l.id}`} name={l.name} />}<More it={{ kind: 'list', l }} name={l.name} /></>;
}
function MixCard({ x }: { x: Mix }) {
  const play = usePlay();
  return <><button className="card mix" style={{ '--c': x.hue ?? 264 } as CSSProperties} onClick={() => play(x.from, { title: x.title })}><span className="art s">{x.image && <Img src={x.image} w={400} />}<span className="mix-name"><I n="radio" />{x.title}</span></span><small className="cut">{x.note}</small></button><PlayDot from={x.from} name={x.title} /></>;
}
export function MusicRail({ r, more }: { r: MusicRow; more?: string }) {
  if (r.kind === 'track') return <section className="row-sec"><header><h2>{r.title}</h2>{more && <Link to={more}>See all</Link>}</header><Songs tracks={r.items} from="top" cover className="cols" /></section>;
  return <Rail title={r.title} more={more} width={r.kind === 'artist' ? 'clamp(104px, 10.4vw, 158px)' : SQUARES} mid="38%">{r.kind === 'album' ? r.items.map((a) => <li key={a.id}><AlbumCard a={a} /></li>) : r.kind === 'artist' ? r.items.map((a) => <li key={a.id}><ArtistCard a={a} /></li>) : r.items.map((x) => <li key={x.from}><MixCard x={x} /></li>)}</Rail>;
}
/** One song in a list. The whole row plays it. */
const SongRow = memo(function SongRow({ t, n, on, cover, album, artist, held, lead, play, out }: { t: Track; n: ReactNode; on: '' | 'plays' | 'waits'; cover?: boolean; album?: boolean; artist?: boolean; held?: boolean; lead?: ReactElement; play: (t: Track) => void; out?: (t: Track) => void }) {
  const gone = out && (() => out(t));
  return <li className={`song${on ? ' on' : ''}${held ? ' held' : ''}`} onContextMenu={asks({ kind: 'track', t, out: gone })}>{lead}
    <button className="open" onClick={() => play(t)} aria-label={`${on === 'plays' ? 'Pause' : 'Play'} ${t.title}`}>
      <span className="lead">{cover && <Art title="" src={t.cover} square w={120} />}<span className="num">{cover ? null : n}</span><I n={on === 'plays' ? 'pause' : 'play'} />{on && <Bars on={on === 'plays'} />}</span>
      <span className="grow"><b className="cut">{t.title}</b>{artist !== false && <small className="cut">{t.explicit && <abbr title="Explicit">E</abbr>}{t.artist}</small>}</span></button>
    {album && <Link className="of cut" to={`/music/album/${t.albumId}`}>{t.album}</Link>}
    <Heart kind="track" x={t} /><span className="num long">{clock(t.duration)}</span><button className="icon-btn dots" aria-label={`Options for ${t.title}`} title="Options" aria-haspopup="menu" onClick={asks({ kind: 'track', t, out: gone })}><I n="more" /></button>
  </li>;
}, (a, b) => { /* A grip is a new one each time, but does the same as long as the row is in the same place. */ const { lead: x, ...p } = a, { lead: y, ...q } = b; return x?.key === y?.key && (Object.keys({ ...p, ...q }) as (keyof typeof p)[]).every((k) => Object.is(p[k], q[k])); });
/** A list of songs. Playing one goes on with those after it. */
export function Songs({ tracks, from, title, cover, album, artist, className = '', order, out, play, wide, long, ways }: { tracks: Track[]; /** Instead of `tracks`, for a list that is loaded in parts */ long?: Long<Track>; ways?: Ref<Ways>; from: string; title?: string; cover?: boolean; album?: boolean; /** `false` leaves out who it is by, on an album where that is always the same */ artist?: (t: Track) => boolean; className?: string; order?: { list: Track[]; drag: number | null; box: React.RefObject<HTMLOListElement | null>; grip: (t: Track, i: number, name: string) => ReactElement }; out?: (t: Track) => void; play?: (t: Track) => void; wide?: boolean }) {
  const m = useMusic(), air = useOnAir(), latest = useRef<(t: Track) => void>(() => {});
  latest.current = (t) => { if (air?.id === t.id) m.toggle(); else if (play) play(t); else m.playList(tracks, { from, title, at: tracks.indexOf(t) }); };
  const go = useRef((t: Track) => latest.current(t)).current, drop = useRef(out); drop.current = out; const gone = useRef((t: Track) => drop.current?.(t)).current;
  const list = order?.list ?? tracks, total = long?.total ?? list.length, near = useNear(`songs ${className}`, total, !order, ways); useEffect(() => long?.see(near.from, near.to));
  const row = (i: number) => { const t = long ? long.at(i) : list[i]; return t ? <SongRow key={t.entry ?? t.id} t={t} n={className.includes('album') ? t.number || i + 1 : i + 1} on={air?.id === t.id ? (air.playing ? 'plays' : 'waits') : ''} cover={cover} album={album} artist={artist?.(t)} held={order?.drag === (t.entry ?? t.id)} lead={order?.grip(t, i, t.title)} play={go} out={out && gone} /> : <li key={`at${i}`} className="song" aria-hidden="true" />; };
  const rows = <ol className={`songs ${className}`} ref={(order?.box ?? near.list) as Ref<HTMLOListElement>} data-wide={wide || undefined} style={near.shift}>{Array.from({ length: near.to - near.from }, (_, k) => row(near.from + k))}</ol>;
  return order ? rows : <div className="near" ref={near.box} style={near.tall}>{rows}</div>;
}

/* ---------- What stays on every page ---------- */

/** Where the song is, to look at and to drag. */
export function MusicScrub({ times }: { times?: boolean }) {
  const m = useMusic(), at = useMusicClock(), box = useRef<HTMLDivElement>(null), [drag, setDrag] = useState<number | null>(null), [hover, setHover] = useState<number | null>(null), len = m.duration || 1, t = drag ?? at, pct = (x: number) => `${Math.min(100, Math.max(0, (x / len) * 100))}%`;
  const where = (e: PE) => { const r = box.current!.getBoundingClientRect(); return Math.min(1, Math.max(0, (e.clientX - r.left) / r.width)) * len; }, show = drag ?? hover;
  const key = (e: KE) => { const d = { ArrowLeft: -10, ArrowRight: 10 }[e.key]; if (d && !e.shiftKey) { e.preventDefault(); e.stopPropagation(); m.skip(d); } };
  return <div className="tune-line">{times && <time>{clock(t)}</time>}<div ref={box} className="scrub" role="slider" tabIndex={0} aria-label="Position in the song" aria-valuemin={0} aria-valuemax={Math.round(len)} aria-valuenow={Math.round(t)} aria-valuetext={`${clock(t)} of ${clock(len)}`} onKeyDown={key}
    onPointerDown={(e) => { e.currentTarget.setPointerCapture(e.pointerId); setDrag(where(e)); }} onPointerMove={(e) => { const x = where(e); setHover(x); if (drag !== null) setDrag(x); }} onPointerUp={() => { if (drag !== null) m.seek(drag); setDrag(null); }} onPointerCancel={() => setDrag(null)} onPointerLeave={() => setHover(null)}>
    <div className="track"><i className="pos" style={{ width: pct(t) }} /></div><span className="knob" style={{ left: pct(t) }} />{show !== null && <span className="tip" style={{ left: pct(show), translate: `-${pct(show)}` }}>{clock(show)}</span>}</div>{times && <time>{clock(len)}</time>}</div>;
}
export function MusicKeys({ big }: { big?: boolean }) {
  const m = useMusic(), s = useMusicState(), on = s.status === 'playing' || s.status === 'loading';
  return <div className={big ? 'tune-keys big' : 'tune-keys'}>
    <button className="ctl odd" aria-pressed={s.shuffle} aria-label="Shuffle" title={s.shuffle ? 'Back to the usual order' : 'Shuffle'} onClick={() => m.setShuffle(!s.shuffle)}><I n="shuffle" /></button>
    <button className="ctl back" aria-label="Previous song" title="Previous (Shift ←)" onClick={() => m.previous()}><I n="previous" /></button>
    <button className="ctl go" aria-label={on ? 'Pause' : 'Play'} title={on ? 'Pause (Space)' : 'Play (Space)'} onClick={() => m.toggle()}>{s.status === 'loading' ? <Slow><I n="pause" /></Slow> : <I n={on ? 'pause' : 'play'} />}</button>
    <button className="ctl" aria-label="Next song" title="Next (Shift →)" onClick={() => m.next()}><I n="next" /></button>
    <button className="ctl odd" aria-pressed={s.repeat !== 'off'} aria-label={s.repeat === 'one' ? 'Repeating this song' : s.repeat === 'all' ? 'Repeating everything' : 'Repeat'} title={s.repeat === 'one' ? 'Repeating this song' : s.repeat === 'all' ? 'Repeating everything' : 'Repeat'} onClick={() => m.cycleRepeat()}><I n={s.repeat === 'one' ? 'repeat1' : 'repeat'} /></button>
  </div>;
}
/** A song usually starts at once, so the wheel only comes when it does not. */
function Slow({ children }: { children: ReactNode }) { const [on, set] = useState(false); useEffect(() => { const t = setTimeout(() => set(true), 500); return () => clearTimeout(t); }, []); return on ? <Spinner s /> : <>{children}</>; }
/** The player at the bottom of every page while there is music. */
export function MusicBar() {
  const m = useMusic(), s = useMusicState(), at = useLocation().pathname, go = useNavigate(), sound = useSound(), t = s.queue[s.index]?.track, show = !!t && !at.startsWith('/live') && at !== '/music/now';
  useEffect(() => { document.documentElement.toggleAttribute('data-music', show); return () => document.documentElement.removeAttribute('data-music'); }, [show]);
  if (!show) return null; const open = (panel = '') => go('/music/now', { state: { panel } });
  return <section className="tune-bar" aria-label="Music player">
    <div className="tune-what"><button className="tune-open" onClick={() => open()} aria-label="Open the player" title="Open the player"><Art title={t.album} src={t.cover} square w={120} /></button><div className="grow" onClick={(e) => { if (!(e.target as HTMLElement).closest('a') || innerWidth <= 860) { e.preventDefault(); open(); } }}><Link className="cut" to={`/music/album/${t.albumId}`}><b>{t.title}</b></Link>{t.artistId ? <Link className="cut" to={`/music/artist/${t.artistId}`}><small>{t.artist}</small></Link> : <small className="cut">{t.artist}</small>}</div><Heart kind="track" x={t} /></div>
    <div className="tune-mid"><MusicKeys /><MusicScrub times /></div>
    <div className="tune-end"><button className="ctl" aria-label="Lyrics" title="Lyrics" onClick={() => open('lyrics')}><I n="lyrics" /></button><button className="ctl" aria-label="Queue" title="Queue" onClick={() => open('queue')}><I n="queue" /></button><Volume player={sound} /><button className="ctl" aria-label="Close the player" title="Close the player" onClick={() => m.clear()}><I n="close" /></button></div>
  </section>;
}
/** Goes on behind every page, also those without the bar. */
export function MusicLife() {
  const m = useMusic(), s = useMusicState(), at = useLocation().pathname; useMusicPanel(m);
  useEffect(() => { if (s.error) toast(s.error); }, [s.error]);
  useEffect(() => {
    if (/^\/(live|watch)/.test(at)) return;
    const k = (e: KeyboardEvent) => {
      const t = e.target as HTMLElement; if (!m.track || e.defaultPrevented || e.ctrlKey || e.metaKey || e.altKey || /INPUT|TEXTAREA|SELECT/.test(t.tagName) || document.querySelector('dialog[open], .pop')) return;
      if (e.key === ' ' && !/BUTTON|SUMMARY/.test(t.tagName)) { e.preventDefault(); m.toggle(); } else if (e.shiftKey && e.key === 'ArrowRight') { e.preventDefault(); m.next(); } else if (e.shiftKey && e.key === 'ArrowLeft') { e.preventDefault(); m.previous(); }
    };
    addEventListener('keydown', k); return () => removeEventListener('keydown', k);
  }, [m, at]);
  return null;
}
