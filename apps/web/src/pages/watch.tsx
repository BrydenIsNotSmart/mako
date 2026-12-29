import { useEffect, useRef, useState } from 'react';
import { useLocation, useNavigate, useParams, useSearchParams } from 'react-router';
import { clock, nextLine, SKIP_NAMES, useAct, useApi, usePlayback, usePlaybackOf, useQuiet, useTogether, type PlayKind } from '@mako/core';
import { createPlayer, fullscreen, leaveFull, useFull, useLastWord, useNowPlaying } from '../platform.tsx';
import type { Player } from '../engine.ts';
import { Captions, Middle, Screen, Scrubber, SettingsMenu, StreamDetails, SubtitleMenu, Times, TogetherMenu, typing, Unmute, useAwake, useStreamDetails, Volume } from '../player.tsx';
import { Art, I, prefs, toast, useTitleTag } from '../ui.tsx';

function Countdown({ player, what }: { player: Player; what: string }) { const p = player.playback, left = usePlaybackOf(p, () => Math.floor(p.upNext ?? 0)); return left > 0 && prefs.get('autoplay', true) ? `${what} in ${clock(left)}` : what; }
export default function Watch() {
  const { kind, id } = useParams() as { kind: PlayKind; id: string }, [q] = useSearchParams(), api = useApi(), act = useAct(), go = useNavigate(), at = useLocation();
  const [player] = useState(() => createPlayer(api)), p = player.playback, { status, session: ses } = usePlayback(p), held = usePlaybackOf(p, () => player.engine.paused), marker = p.marker, box = useRef<HTMLDivElement>(null), full = useFull(), details = useStreamDetails();
  const [menu, setMenu] = useState(false), [stay, setStay] = useState(false), wake = useAwake(menu || status !== 'playing');
  useQuiet(status === 'playing' || status === 'loading', () => p.pause()); useLastWord(player); useTitleTag(ses?.title);
  const queue = q.get('queue') ?? undefined, seed = Number(q.get('seed')) || undefined, along = queue ? `?queue=${queue}${seed ? `&seed=${seed}` : ''}` : '';
  const open = () => { const from = q.get('from'); void p.open({ kind, id: kind === 'extra' ? id : Number(id), queue, seed }, from === null ? undefined : Number(from)); }, here = useRef({ kind, id }); here.current = { kind, id };
  const code = q.get('with'), group = useTogether(p, code, {
    go: (k, i) => { if (k !== here.current.kind || String(i) !== here.current.id) go(`/watch/${k}/${i}?with=${code}`, { replace: true }); },
    enter: (c) => go(`/watch/${kind}/${id}?with=${c}`, { replace: true }), gone: (text) => { toast(text); if (!p.state.item) open(); go(`/watch/${here.current.kind}/${here.current.id}`, { replace: true }); },
  });
  // In a group, what plays and from where comes from the group.
  useEffect(() => { setStay(false); if (!code) open(); void act.fresh('home', 'title', 'titles'); }, [kind, id]);
  useEffect(() => () => { void p.close().then(() => act.fresh('home', 'title', 'titles', 'recordings')); }, []);
  const back = () => { leaveFull(); if (at.key !== 'default') go(-1); else go(ses?.titleId ? `/title/${ses.titleId}` : kind === 'recording' ? '/live/recordings' : '/', { replace: true }); };
  const next = ses?.next, playNext = () => { if (!next) return; if (group.party) group.party.open(next.kind ?? 'episode', next.id); else go(`/watch/${next.kind ?? 'episode'}/${next.id}${along}`, { replace: true }); };
  const offer = next && p.upNext !== null && !stay;
  p.next = next ? playNext : null;
  useEffect(() => { if (status === 'ended' && offer && prefs.get('autoplay', true)) playNext(); }, [status]);
  useEffect(() => {
    const v = player.engine, key = (e: KeyboardEvent) => {
      if (typing(e) && e.key !== 'Escape') return;
      const k = e.key.toLowerCase(), on = (e.target as HTMLElement).tagName === 'BUTTON';
      const run: Record<string, () => void> = { ' ': () => p.toggle(), k: () => p.toggle(), arrowleft: () => p.skip(-10), arrowright: () => p.skip(30), j: () => p.skip(-10), l: () => p.skip(30), arrowup: () => { v.setVolume(v.volume + 0.05); }, arrowdown: () => { v.setVolume(v.volume - 0.05); }, m: () => player.engine.toggleMute(), f: () => fullscreen(box.current), n: () => playNext(), s: () => { if (marker) p.seek(marker.end); }, i: details[1], g: () => p.setDelay(p.state.delay - 0.2), h: () => p.setDelay(p.state.delay + 0.2), escape: back, c: () => void p.setSubtitle(p.state.subtitle ? null : (p.state.session?.subs.find((x) => x.lang === prefs.get('subtitles', '')) ?? p.state.session?.subs[0])?.id ?? null) };
      if (!run[k] || (on && (k === ' ' || k === 'enter')) || (menu && k.startsWith('arrow'))) return;
      e.preventDefault(); wake.poke(); run[k]();
    };
    addEventListener('keydown', key); return () => removeEventListener('keydown', key);
  });
  useNowPlaying(player, ses, { next: next ? playNext : null });
  const playing = status === 'playing' || (status === 'loading' && !held);
  return <div ref={box} className={`watch ${wake.awake ? 'awake' : 'idle'}`} style={{ containerType: 'inline-size' }} onPointerMove={wake.poke} onPointerDown={wake.poke}>
    <Screen player={player} onClick={() => (matchMedia('(hover: hover)').matches ? p.toggle() : undefined)} onDoubleClick={() => fullscreen(box.current)} />
    <Captions player={player} /><Middle player={player}><button className="btn" onClick={back}>Go back</button></Middle>
    <div className="wtop"><button className="ctl" onClick={back} aria-label="Back"><I n="left" /></button><div className="grow"><b className="cut">{ses?.title}</b><span className="cut">{ses?.subtitle}</span></div>{group.people.length > 1 && <span className="with cut"><I n="people" />{group.people.join(', ')}</span>}</div>{group.line && <p className="group-line" role="status">{group.line}</p>}
    <Unmute player={player} />{details[0] && <StreamDetails player={player} onClose={details[1]} />}
    {marker && !(marker.kind === 'credits' && offer) && <button className="btn main corner-card" style={{ height: 46 }} onClick={() => p.seek(marker.end)}>{SKIP_NAMES[marker.kind]}</button>}
    {offer && <div className="upnext corner-card"><p className="kicker"><Countdown player={player} what={next.kind ? 'Next' : 'Next episode'} /></p><Art title={next.name} src={next.still} wide /><b>{nextLine(next)}</b><div className="acts"><button className="btn main" onClick={playNext}><I n="play" />Play now</button><button className="btn" onClick={() => setStay(true)}>{status === 'ended' ? 'Close' : 'Keep watching'}</button></div></div>}
    <div className="wbot"><Scrubber player={player} on={wake.awake} />
      <div className="ctl-row">
        <button className="ctl" onClick={() => p.toggle()} aria-label={playing ? 'Pause' : 'Play'} title={playing ? 'Pause (Space)' : 'Play (Space)'}><I n={status === 'ended' ? 'replay' : playing ? 'pause' : 'play'} /></button>
        <button className="ctl" onClick={() => p.skip(-10)} aria-label="Back 10 seconds" title="Back 10 seconds (←)"><I n="back10" /></button><button className="ctl" onClick={() => p.skip(30)} aria-label="Forward 30 seconds" title="Forward 30 seconds (→)"><I n="forward30" /></button>
        {next && <button className="ctl" onClick={playNext} aria-label={next.kind ? 'Next' : 'Next episode'} title={`${nextLine(next)} (N)`}><I n="next" /></button>}
        <Volume player={player} /><Times player={player} on={wake.awake} /><span className="grow" />
        {(kind === 'movie' || kind === 'episode') && <TogetherMenu group={group} onOpen={setMenu} leave={() => go(`/watch/${kind}/${id}`, { replace: true })} />}<SubtitleMenu player={player} onOpen={setMenu} /><SettingsMenu player={player} onOpen={setMenu} details={details} />
        {player.engine.small && <button className="ctl wide" onClick={player.engine.small} aria-label="Picture in picture" title="Picture in picture"><I n="pip" /></button>}
        <button className="ctl" onClick={() => fullscreen(box.current)} aria-label={full ? 'Leave full screen' : 'Full screen'} title={full ? 'Leave full screen (F)' : 'Full screen (F)'}><I n={full ? 'small' : 'full'} /></button>
      </div></div>
  </div>;
}
