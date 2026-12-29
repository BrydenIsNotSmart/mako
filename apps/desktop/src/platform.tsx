import './desktop.css';
import './title.tsx';
import { useEffect, useRef, useState, type ReactNode } from 'react';
import { Channel, invoke } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';
import { getCurrentWindow } from '@tauri-apps/api/window';
import { MusicPlayer, useApi, useMusicState, usePlayback, useSend, type Api, type PlaySession } from '@mako/core';
import type { Player } from '../../web/src/engine.ts';
import { Frame } from '../../web/src/pages/gate.tsx';
import { soundFormats, WebSound } from '../../web/src/sound.ts';
import { Field, I, Loading, prefs, Spinner, toast } from '../../web/src/ui.tsx';
import { have } from './engine.ts';
import { lay } from './hole.ts';
import { FORMATS, MpvSound } from './sound.ts';
import { playing } from './update.tsx';

export { createPlayer } from './engine.ts';
export { AppPage, UpdateNote } from './update.tsx';

export const who = { device: 'Computer', platform: 'desktop' };

/** The page plays the music until the app has said that there is mpv, which is before there is any. */
let music: MusicPlayer | null = null; const can = soundFormats();
export function createMusic(api: Api) { music = new MusicPlayer(api, can, prefs); music.deck = new WebSound(music); return music; }

/* ---------- Which server ---------- */

interface Start { where: 'connect' | 'lost' | 'in' | 'mpv' | 'layers'; name: string | null; device: string; player: boolean }
interface Found { base: string; id: string; name: string }
/** A server that was just chosen starts the whole page over, so nothing of the last one stays. */
const again = () => location.replace('/');

export function Door({ api, children }: { api: Api; children: ReactNode }) {
  const [s, set] = useState<Start | null>(null), go = () => { set(null); void invoke<Start>('start').then((x) => { api.device = x.device; if (x.player && !have.mpv) { have.mpv = true; lay(); can.splice(0, can.length, ...FORMATS); music!.deck = new MpvSound(music!); } set(x); }); };
  useEffect(go, []);
  useEffect(() => {
    const k = (e: KeyboardEvent) => { if (e.key === 'F11') { e.preventDefault(); fullscreen(); } else if (e.altKey && (e.key === 'ArrowLeft' || e.key === 'ArrowRight')) { e.preventDefault(); history.go(e.key === 'ArrowLeft' ? -1 : 1); } };
    const m = (e: MouseEvent) => { if (e.button === 3 || e.button === 4) { e.preventDefault(); history.go(e.button === 3 ? -1 : 1); } };
    // The usual menu offers to reload and to look at the page's code. Text fields keep theirs, for pasting.
    const c = (e: MouseEvent) => { if (!(e.target as HTMLElement).closest('input, textarea') && !getSelection()?.toString()) e.preventDefault(); };
    addEventListener('keydown', k); addEventListener('mouseup', m); addEventListener('contextmenu', c); return () => { removeEventListener('keydown', k); removeEventListener('mouseup', m); removeEventListener('contextmenu', c); };
  }, []);
  if (!s) return <Loading />;
  return s.where === 'in' ? <>{children}</> : s.where === 'lost' ? <Lost name={s.name ?? 'your server'} retry={go} /> : s.where === 'mpv' || s.where === 'layers' ? <Missing mpv={s.where === 'mpv'} /> : <Connect />;
}
function Missing({ mpv }: { mpv: boolean }) {
  if (!mpv) return <Frame><h1>Window effects are off</h1><p className="lead">Mako lays its buttons over the video, which needs desktop effects, also called compositing. Turn them on in your system's settings and open Mako again.</p></Frame>;
  return <Frame><h1>Mako needs mpv</h1><p className="lead">It plays the video. Install the package called mpv, or libmpv2 on Debian and Ubuntu, and open Mako again.</p></Frame>;
}
function Connect() {
  const [list, setList] = useState<Found[]>([]), [busy, setBusy] = useState(true), [text, setText] = useState(''), [run, setRun] = useState(0);
  useEffect(() => { let off = false; setBusy(true); setList([]); const found = new Channel<Found>(); found.onmessage = (f) => { if (!off) setList((l) => (l.some((x) => x.id === f.id) ? l : [...l, f])); }; void invoke('scan', { found }).finally(() => { if (!off) setBusy(false); }); return () => { off = true; }; }, [run]);
  const pick = async (base: string) => { if (!(await invoke<boolean>('connect', { base }))) throw new Error('That server stopped answering. Try again.'); again(); };
  const go = useSend(async () => { const f = await invoke<Found | null>('reach', { text }); if (!f) throw new Error('No Mako server answered there. Check the address and try again.'); await pick(f.base); }), choose = useSend(pick);
  return <Frame><h1>{list.length ? 'Choose your server' : busy ? 'Looking for your server' : 'Find your server'}</h1>
    <div className="servers">{list.map((f) => <button key={f.id} onClick={() => choose.send(f.base)}><I n="tv" /><span className="grow"><b className="cut">{f.name}</b><small>{f.base.replace(/^https?:\/\//, '')}</small></span><I n="right" /></button>)}
      {choose.error && <p className="err" role="alert">{choose.error}</p>}
      {busy ? <p className="looking"><Spinner s />Searching your home network</p> : !list.length && <><p className="lead">Nothing answered on this network. Is the server on, and is this computer on the same network?</p><button className="btn" style={{ justifyContent: 'center' }} onClick={() => setRun(run + 1)}><I n="refresh" />Search again</button></>}</div>
    <form onSubmit={(e) => { e.preventDefault(); go.send(); }}><Field label="Or enter the address" placeholder="192.168.1.20 or tv.example.com" value={text} onChange={(e) => setText(e.target.value)} spellCheck={false} autoCapitalize="none" autoComplete="off" />{go.error && <p className="err" role="alert">{go.error}</p>}<button className="btn main" disabled={go.busy || !text.trim()}>{go.busy ? 'Connecting' : 'Connect'}</button></form></Frame>;
}
function Lost({ name, retry }: { name: string; retry: () => void }) {
  useEffect(() => { const t = setTimeout(retry, 15_000); return () => clearTimeout(t); }, []);
  return <Frame><h1>{name} is not answering</h1><p className="lead">Is the server on, and is this computer connected? Mako keeps trying by itself.</p><div className="acts" style={{ justifyContent: 'center' }}><button className="btn main" onClick={retry}><I n="refresh" />Try now</button><Elsewhere /></div></Frame>;
}
export function Elsewhere(): ReactNode { return <button type="button" className="btn quiet" onClick={() => void invoke('forget').then(again)}>Use another server</button>; }

/* ---------- The window ---------- */

let full = false; const heard = new Set<() => void>(), win = getCurrentWindow();
const look = () => void win.isFullscreen().then((f) => { if (f !== full) { full = f; for (const x of heard) x(); } });
void win.onResized(look); look();
const setFull = (f: boolean) => void win.setFullscreen(f).then(look);
export const isFull = () => full;
export const leaveFull = () => { if (full) setFull(false); };
export const fullscreen = (_?: Element | null) => setFull(!full);
export function useFull() {
  const [f, set] = useState(full); useEffect(() => { const x = () => set(full); heard.add(x); x(); return () => { heard.delete(x); }; }, []);
  // As in a browser, Escape first leaves full screen.
  useEffect(() => { if (!f) return; const k = (e: KeyboardEvent) => { if (e.key === 'Escape' && !document.querySelector('dialog[open], .pop')) { e.preventDefault(); e.stopImmediatePropagation(); leaveFull(); } }; addEventListener('keydown', k, true); return () => removeEventListener('keydown', k, true); }, [f]);
  return f;
}
/** The window waits a moment before it goes, so that the server learns where this stopped. */
const open = new Set<Player>(); playing.now = () => open.size > 0 || music?.state.status === 'playing';
const save = (what: { url?: string; name: string; text: string }) => void invoke<string>('save', what).then((n) => toast(`Saved in Downloads as ${n}`), () => toast('The file could not be saved'));
export const saveText = (name: string, text: string) => save({ name, text });
// A window like this one cannot download links by itself.
addEventListener('click', (e) => { const a = (e.target as HTMLElement).closest?.('a[download]'); if (a) { e.preventDefault(); save({ url: a.getAttribute('href')!, name: '', text: '' }); } });
void listen('bye', () => void Promise.all([...[...open].map((p) => p.playback.close()), farewell()]).finally(() => void invoke('gone')));
/** The same for music. The queue stays on this computer. */
const farewell = async () => { const w = music?.lastWord(); if (w) await music!.tellLast(w); };
export function useLastWord(player: Player) { useEffect(() => { open.add(player); return () => { open.delete(player); }; }, [player]); }

export function useNowPlaying(player: Player, ses: PlaySession | null, o: { title?: string; sub?: string; next?: (() => void) | null; previous?: () => void }) {
  const p = player.playback, { status, seeking } = usePlayback(p), title = o.title ?? ses?.title ?? '', sub = o.sub ?? ses?.subtitle ?? '', latest = useRef(o); latest.current = o; useLastWord(player);
  useEffect(() => {
    if (!ses) { void invoke('on', { now: null }); return; }
    const tell = () => { const x = p.state; void invoke('on', { now: { title, sub, paused: x.status === 'paused' || x.status === 'ended', position: ses.live ? 0 : x.position, duration: ses.live ? 0 : x.duration } }); };
    tell(); const t = setInterval(tell, 5000); return () => clearInterval(t);
  }, [ses, title, sub, status, seeking]);
  useEffect(() => {
    const off = listen<[string, number]>('key', ({ payload: [what, by] }) => ({ play: () => p.play(), pause: () => p.pause(), toggle: () => p.toggle(), stop: () => p.pause(), skip: () => p.skip(by), seek: () => { if (!p.state.session?.live) p.seek(by); }, next: () => latest.current.next?.(), previous: () => (latest.current.previous ? latest.current.previous() : p.seek(0)) } as Record<string, () => void>)[what]?.());
    return () => { void off.then((f) => f()); void invoke('on', { now: null }); };
  }, [player]);
}

/** The media keys and the panel, for music. While there is a video on the page they are the video's. */
export function useMusicPanel(m: MusicPlayer) {
  const s = useMusicState(), api = useApi(), q = s.queue[s.index], id = q?.uid, on = s.status === 'playing' || s.status === 'loading', shown = useRef(false);
  useEffect(() => {
    if (!q) { if (shown.current && !open.size) void invoke('on', { now: null }); shown.current = false; return; } if (!on && !shown.current) return; const t = q.track;
    const tell = () => { if (open.size) return; shown.current = true; void invoke('on', { now: { title: t.title, sub: t.artist, album: t.album, art: t.cover ? api.image(t.cover, 780) : null, paused: !on, position: m.position, duration: t.duration } }); };
    tell(); if (!on) return; const k = setInterval(tell, 5000); return () => clearInterval(k);
  }, [id, on]);
  useEffect(() => {
    const off = listen<[string, number]>('key', ({ payload: [what, by] }) => { if (open.size || !m.track) return; if (what === 'skip') m.skip(by); else if (what === 'seek') m.seek(by); else if (what === 'play' || what === 'pause' || what === 'toggle' || what === 'next' || what === 'previous' || what === 'stop') m.order(what); });
    return () => { void off.then((f) => f()); };
  }, [m]);
}
