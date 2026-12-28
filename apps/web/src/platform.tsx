import { useEffect, useRef, useState, useSyncExternalStore, type ReactNode } from 'react';
import { MusicPlayer, useApi, type Api, type PlaySession } from '@mako/core';
import { createPlayer as make, type Player } from './engine.ts';
import { soundFormats, WebSound } from './sound.ts';
import { prefs } from './ui.tsx';

/* What a browser does its own way. The desktop app puts its own version of this file in its place (apps/desktop/src/platform.tsx). */

export const createPlayer = (api: Api) => make(api);
export function createMusic(api: Api) { const m = new MusicPlayer(api, soundFormats(), prefs); m.deck = new WebSound(m); return m; }

const browser = /Edg/.test(navigator.userAgent) ? 'Edge' : /Firefox/.test(navigator.userAgent) ? 'Firefox' : /Chrome/.test(navigator.userAgent) ? 'Chrome' : 'Safari';
const system = /Android/.test(navigator.userAgent) ? 'Android' : /iPhone|iPad/.test(navigator.userAgent) ? 'iOS' : /Mac/.test(navigator.userAgent) ? 'Mac' : /Windows/.test(navigator.userAgent) ? 'Windows' : 'Linux';
export const who = { device: `${browser} on ${system}`, platform: 'web' };

/** Stands before every page. A browser is already at its server. */
export function Door({ children }: { api: Api; children: ReactNode }) { return <>{children}</>; }
/** The way to a different server, for whoever is not signed in. */
export function Elsewhere(): ReactNode { return null; }

/** Newer versions of the app itself: a note about one, and a page in the settings. A browser always gets the server's own. */
export function UpdateNote(): ReactNode { return null; }
export const AppPage = null as null | (() => ReactNode);

export const isFull = () => !!document.fullscreenElement;
export const leaveFull = () => { if (isFull()) void document.exitFullscreen(); };
export const fullscreen = (el: Element | null) => void (isFull() ? document.exitFullscreen() : el?.requestFullscreen?.())?.catch(() => {});
export function useFull() { const [f, set] = useState(isFull); useEffect(() => { const x = () => set(isFull()); document.addEventListener('fullscreenchange', x); return () => document.removeEventListener('fullscreenchange', x); }, []); return f; }

export const saveText = (name: string, text: string) => { const a = Object.assign(document.createElement('a'), { href: URL.createObjectURL(new Blob([text], { type: 'text/plain' })), download: name }); a.click(); setTimeout(() => URL.revokeObjectURL(a.href), 1000); };

/** Tells the server where this stopped, even when the tab is closed mid-play. */
export function useLastWord(player: Player) { useEffect(() => { const f = () => { const { session: s, position } = player.playback.state; if (s && !s.live) navigator.sendBeacon(`/api/play/${s.id}`, new Blob([JSON.stringify({ position, paused: true, stats: player.playback.measured })], { type: 'application/json' })); }; addEventListener('pagehide', f); return () => removeEventListener('pagehide', f); }, [player]); }

/** The system's own media panel and the keyboard's media keys. `title` and `sub` are for a channel, whose session knows only its name. */
export function useNowPlaying(player: Player, ses: PlaySession | null, o: { title?: string; sub?: string; next?: (() => void) | null; previous?: () => void }) {
  const p = player.playback, title = o.title ?? ses?.title, sub = o.sub ?? ses?.subtitle, latest = useRef(o); latest.current = o;
  useEffect(() => {
    if (!ses || !('mediaSession' in navigator)) return; const m = navigator.mediaSession;
    m.metadata = new MediaMetadata({ title, artist: sub }); for (const a of ['play', 'pause', 'seekto'] as const) m.setActionHandler(a, null); m.playbackState = 'none'; m.setActionHandler('seekbackward', () => p.skip(-10)); m.setActionHandler('seekforward', () => p.skip(10)); m.setActionHandler('nexttrack', o.next ? () => latest.current.next?.() : null); m.setActionHandler('previoustrack', o.previous ? () => latest.current.previous?.() : null);
    return () => { m.metadata = null; for (const a of ['seekbackward', 'seekforward', 'nexttrack', 'previoustrack'] as const) m.setActionHandler(a, null); };
  }, [ses, title, sub, !!o.next, !!o.previous]);
}

/** The same for music. A video takes the panel over, and gives it back when music plays again. */
export function useMusicPanel(m: MusicPlayer) {
  const s = useSyncExternalStore(m.subscribe, m.snapshot), q = s.queue[s.index], on = s.status === 'playing', api = useApi();
  useEffect(() => {
    if (!('mediaSession' in navigator)) return; const p = navigator.mediaSession; if (!q) { p.metadata = null; return; } if (!on) return; const t = q.track;
    p.metadata = new MediaMetadata({ title: t.title, artist: t.artist, album: t.album, artwork: t.cover ? [{ src: new URL(api.image(t.cover, 780), location.href).href, sizes: '780x780' }] : [] });
    const place = () => { try { p.setPositionState({ duration: t.duration, position: Math.min(m.position, t.duration), playbackRate: 1 }); } catch { /* not everywhere */ } }; place(); const tick = setInterval(place, 5000);
    p.playbackState = 'playing'; const set = (a: MediaSessionAction, f: MediaSessionActionHandler) => { try { p.setActionHandler(a, f); } catch { /* not everywhere */ } };
    set('play', () => m.order('play')); set('pause', () => m.order('pause')); set('nexttrack', () => m.next()); set('previoustrack', () => m.previous()); set('seekto', (e) => { if (e.seekTime !== undefined) m.seek(e.seekTime); place(); });
    return () => { clearInterval(tick); p.playbackState = 'paused'; };
  }, [q?.uid, on]);
  useEffect(() => { const f = () => { const w = m.lastWord(); if (w) navigator.sendBeacon(`/api${w.path}`, new Blob([JSON.stringify(w.body)], { type: 'application/json' })); }; addEventListener('pagehide', f); return () => removeEventListener('pagehide', f); }, [m]);
}
