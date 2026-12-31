import { useEffect, useRef, useState, useSyncExternalStore } from 'react';
import { useNavigate } from 'react-router';
import { nowS, usePlayback, usePlaybackOf, useMe, useQuiet, useReminded, useTick, type Channel, type Epg } from '@mako/core';
import type { Player } from './engine.ts';
import { useNowPlaying } from './platform.tsx';
import { Middle, Screen } from './player.tsx';
import { I, Logo, prefs, toast, useMuted } from './ui.tsx';

/* Live TV goes on in a corner while somebody looks around. The page of Live TV hands its player over when it closes, and takes it back when it opens. */
interface Small { player: Player; ch: Channel; epg: Epg }
let small: Small | null = null, corners = 0; const ears = new Set<() => void>(), tell = () => ears.forEach((f) => f());
/** Where a video waits between two pages. One that leaves the page altogether stops. */
const lot = () => { let d = document.getElementById('lot'); if (!d) { d = document.createElement('div'); d.id = 'lot'; d.hidden = true; document.body.append(d); } return d; };
/** Whether it goes on in the corner. If not, whoever asks has to close it. */
export function keepOn(s: Small): boolean {
  const { status } = s.player.playback.state;
  if (!corners || !s.player.engine.floats || !prefs.get('mini', true) || !s.player.playback.wants || (status !== 'playing' && status !== 'loading')) return false;
  if (small && small.player !== s.player) void small.player.playback.close();
  lot().append(s.player.engine.view); small = s; tell(); return true;
}
/** The one in the corner, for the page of Live TV. It stays there until `taken`. */
export const inCorner = () => small;
export const taken = () => { if (small) { small = null; tell(); } };
export const shut = () => { const s = small; taken(); void s?.player.playback.close(); };

export function MiniPlayer() {
  const s = useSyncExternalStore((f) => { ears.add(f); return () => { ears.delete(f); }; }, () => small);
  useEffect(() => { corners++; return () => { corners--; if (!corners) shut(); }; }, []);
  return s && <Corner key={s.ch.id} s={s} />;
}
function Corner({ s: { player, ch, epg } }: { s: Small }) {
  const go = useNavigate(), p = player.playback, { status, session } = usePlayback(p), held = usePlaybackOf(p, () => player.engine.paused), { muted } = useMuted(player), on = epg.at(ch.guide, nowS()), playing = status === 'playing' || (status === 'loading' && !held);
  useSyncExternalStore(epg.subscribe, epg.snapshot); useTick(30_000); const hour = Math.floor(nowS() / 3600);
  useEffect(() => { void epg.load(ch.guide, nowS(), nowS() + 3 * 3600); }, [hour]);
  // It was moved here from another page, which some browsers take for a reason to pause.
  useEffect(() => { if (player.engine.paused && p.wants) player.engine.play(); }, []);
  useQuiet(playing, shut); useNowPlaying(player, session, { title: on?.[3] ?? ch.name, sub: ch.name });
  const open = () => go('/live');
  return <section className="mini" aria-label={`Playing ${ch.name}`}>
    <div className="mini-pic"><Screen player={player} onClick={open} /><Middle player={player} /><div className="mini-keys"><button className="ctl" onClick={open} aria-label="Back to Live TV" title="Back to Live TV"><I n="expand" /></button><button className="ctl go" onClick={() => p.toggle()} aria-label={playing ? 'Pause' : 'Play'}><I n={playing ? 'pause' : 'play'} /></button><button className="ctl" onClick={() => player.engine.toggleMute()} aria-label={muted ? 'Sound on' : 'Sound off'}><I n={muted ? 'mute' : 'volume'} /></button></div></div>
    <div className="mini-what"><button className="grow" onClick={open}><Logo id={ch.id} name={ch.name} has={ch.logo} /><span className="grow"><b className="cut">{on?.[3] ?? ch.name}</b><small className="cut">{ch.name}</small></span></button><button className="icon-btn" onClick={shut} aria-label="Close" title="Close"><I n="close" /></button></div>
  </section>;
}

/** Speaks up when a programme somebody asked about begins. TVs hear it from the server. */
export function Reminders() {
  const go = useNavigate(); useReminded(!!useMe().data?.hasLive, (text, ch) => toast(text, { label: 'Watch', run: () => go(`/live?ch=${encodeURIComponent(ch)}`) }));
  return null;
}
