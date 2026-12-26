import { useEffect, useRef, useState } from 'react';
import { useLocation, useNavigate, useParams, useSearchParams } from 'react-router';
import { clock, episodeCode, SKIP_NAMES, useAct, useApi, usePlayback, type PlayKind } from '@mako/core';
import { createPlayer } from '../engine.ts';
import { Captions, fullscreen, Middle, pip, Screen, Scrubber, SettingsMenu, StreamDetails, SubtitleMenu, typing, Unmute, useAwake, useFull, useLastWord, useStreamDetails, Volume } from '../player.tsx';
import { Art, I, prefs, useTitleTag } from '../ui.tsx';

export default function Watch() {
  const { kind, id } = useParams() as { kind: PlayKind; id: string }, [q] = useSearchParams(), api = useApi(), act = useAct(), go = useNavigate(), at = useLocation();
  const [player] = useState(() => createPlayer(api)), p = player.playback, s = usePlayback(p), ses = s.session, box = useRef<HTMLDivElement>(null), full = useFull(), details = useStreamDetails();
  const [menu, setMenu] = useState(false), [stay, setStay] = useState(false), wake = useAwake(menu || s.status !== 'playing');
  useLastWord(player); useTitleTag(ses?.title);
  useEffect(() => { setStay(false); const from = q.get('from'); void p.open({ kind, id: Number(id) }, from === null ? undefined : Number(from)); return () => { void p.close().then(() => act.fresh('home', 'title', 'titles', 'recordings')); }; }, [kind, id]);
  const back = () => { if (document.fullscreenElement) void document.exitFullscreen(); if (at.key !== 'default') go(-1); else go(ses?.titleId ? `/title/${ses.titleId}` : kind === 'recording' ? '/live/recordings' : '/', { replace: true }); };
  const next = ses?.next, playNext = () => next && go(`/watch/episode/${next.id}`, { replace: true });
  const marker = p.marker, left = p.upNext, offer = next && left !== null && !stay;
  p.next = next ? playNext : null;
  useEffect(() => { if (s.status === 'ended' && offer && prefs.get('autoplay', true)) playNext(); }, [s.status]);
  useEffect(() => {
    const v = player.engine.video, key = (e: KeyboardEvent) => {
      if (typing(e) && e.key !== 'Escape') return;
      const k = e.key.toLowerCase(), on = (e.target as HTMLElement).tagName === 'BUTTON';
      const run: Record<string, () => void> = { ' ': () => p.toggle(), k: () => p.toggle(), arrowleft: () => p.skip(-10), arrowright: () => p.skip(30), j: () => p.skip(-10), l: () => p.skip(30), arrowup: () => { v.volume = Math.min(1, v.volume + 0.05); }, arrowdown: () => { v.volume = Math.max(0, v.volume - 0.05); }, m: () => player.engine.toggleMute(), f: () => fullscreen(box.current), n: () => playNext(), s: () => { if (marker) p.seek(marker.end); }, i: details[1], escape: back, c: () => void p.setSubtitle(p.state.subtitle ? null : (p.state.session?.subs.find((x) => x.lang === prefs.get('subtitles', '')) ?? p.state.session?.subs[0])?.id ?? null) };
      if (!run[k] || (on && (k === ' ' || k === 'enter')) || (menu && k.startsWith('arrow'))) return;
      e.preventDefault(); wake.poke(); run[k]();
    };
    addEventListener('keydown', key); return () => removeEventListener('keydown', key);
  });
  useEffect(() => { if (!ses || !('mediaSession' in navigator)) return; const m = navigator.mediaSession; m.metadata = new MediaMetadata({ title: ses.title, artist: ses.subtitle }); m.setActionHandler('seekbackward', () => p.skip(-10)); m.setActionHandler('seekforward', () => p.skip(10)); m.setActionHandler('nexttrack', next ? playNext : null); return () => { m.metadata = null; for (const a of ['seekbackward', 'seekforward', 'nexttrack'] as const) m.setActionHandler(a, null); }; }, [ses]);
  const playing = s.status === 'playing' || (s.status === 'loading' && !player.engine.video.paused);
  return <div ref={box} className={`watch ${wake.awake ? 'awake' : 'idle'}`} style={{ containerType: 'inline-size' }} onPointerMove={wake.poke} onPointerDown={wake.poke}>
    <Screen player={player} onClick={() => (matchMedia('(hover: hover)').matches ? p.toggle() : undefined)} onDoubleClick={() => fullscreen(box.current)} />
    <Captions player={player} /><Middle player={player}><button className="btn" onClick={back}>Go back</button></Middle>
    <div className="wtop"><button className="ctl" onClick={back} aria-label="Back"><I n="left" /></button><div className="grow"><b className="cut">{ses?.title}</b><span className="cut">{ses?.subtitle}</span></div></div>
    <Unmute player={player} />{details[0] && <StreamDetails player={player} onClose={details[1]} />}
    {marker && !(marker.kind === 'credits' && offer) && <button className="btn main corner-card" style={{ height: 46 }} onClick={() => p.seek(marker.end)}>{SKIP_NAMES[marker.kind]}</button>}
    {offer && <div className="upnext corner-card"><p className="kicker">{left > 0 && prefs.get('autoplay', true) ? `Next episode in ${clock(left)}` : 'Next episode'}</p><Art title={next.name} src={next.still} wide /><b>{episodeCode(next)} · {next.name}</b><div className="acts"><button className="btn main" onClick={playNext}><I n="play" />Play now</button><button className="btn" onClick={() => setStay(true)}>{s.status === 'ended' ? 'Close' : 'Keep watching'}</button></div></div>}
    <div className="wbot"><Scrubber player={player} />
      <div className="ctl-row">
        <button className="ctl" onClick={() => p.toggle()} aria-label={playing ? 'Pause' : 'Play'} title={playing ? 'Pause (Space)' : 'Play (Space)'}><I n={s.status === 'ended' ? 'replay' : playing ? 'pause' : 'play'} /></button>
        <button className="ctl" onClick={() => p.skip(-10)} aria-label="Back 10 seconds" title="Back 10 seconds (←)"><I n="back10" /></button><button className="ctl" onClick={() => p.skip(30)} aria-label="Forward 30 seconds" title="Forward 30 seconds (→)"><I n="forward30" /></button>
        {next && <button className="ctl" onClick={playNext} aria-label="Next episode" title="Next episode (N)"><I n="next" /></button>}
        <Volume player={player} /><span className="times">{clock(s.position)} <span className="soft">/ {clock(s.duration)}</span></span><span className="grow" />
        <SubtitleMenu player={player} onOpen={setMenu} /><SettingsMenu player={player} onOpen={setMenu} details={details} />
        {document.pictureInPictureEnabled && <button className="ctl wide" onClick={() => pip(player.engine.video)} aria-label="Picture in picture" title="Picture in picture"><I n="pip" /></button>}
        <button className="ctl" onClick={() => fullscreen(box.current)} aria-label={full ? 'Leave full screen' : 'Full screen'} title="Full screen (F)"><I n="full" /></button>
      </div></div>
  </div>;
}
