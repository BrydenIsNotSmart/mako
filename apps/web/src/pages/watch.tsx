import { useEffect, useRef, useState, type MouseEvent } from 'react';
import { useLocation, useNavigate, useParams, useSearchParams } from 'react-router';
import { Epg, useAir, clock, episodeDay, facts, nextLine, RATES, savedVersion, seasonName, SKIP_NAMES, span, useAct, useApi, useMe, usePlayback, usePlaybackOf, useQuiet, useTitle, useTogether, type Episode, type IconName, type PlayKind, type Title } from '@mako/core';
import { createPlayer, fullscreen, leaveFull, useFull, useLastWord, useNowPlaying } from '../platform.tsx';
import type { Player } from '../engine.ts';
import { AirBar, Captions, Middle, Screen, Scrubber, SettingsMenu, StreamDetails, SubtitleMenu, Times, TogetherMenu, typing, Unmute, useAwake, useFill, useStreamDetails, Volume } from '../player.tsx';
import { Art, Bar, Chips, I, prefs, toast, useTitleTag } from '../ui.tsx';

function Countdown({ player, what }: { player: Player; what: string }) { const p = player.playback, left = usePlaybackOf(p, () => Math.floor(p.upNext ?? 0)); return left > 0 && prefs.get('autoplay', true) ? `${what} in ${clock(left)}` : what; }
/** What a key or a click just did, for a moment in the middle of the picture. */
interface Flash { n: number; icon: IconName; text?: string; side?: 'back' | 'on' }
/** Every episode of the show, next to the picture. */
function Episodes({ t, now, open, onClose }: { t: Title; now: number; open: (e: Episode) => void; onClose: () => void }) {
  const all = t.episodes!, seasons = [...new Set(all.map((e) => e.season))], [s, setS] = useState(all.find((e) => e.id === now)?.season ?? seasons[0]), box = useRef<HTMLUListElement>(null);
  useEffect(() => { const l = box.current!; (l.querySelector('[aria-current]') as HTMLElement | null)?.scrollIntoView({ block: 'center' }); (l.querySelector<HTMLElement>('[aria-current]') ?? l.querySelector('button'))?.focus({ preventScroll: true }); }, [s]);
  return <aside className="side-list" aria-label="Episodes" onClick={(e) => e.stopPropagation()}><header><h2 className="cut">{t.title}</h2><button className="icon-btn" onClick={onClose} aria-label="Close" title="Close (E)"><I n="close" /></button></header>
    {seasons.length > 1 && <Chips label="Season">{seasons.map((n) => <button key={n} className="chip" aria-pressed={n === s} onClick={() => setS(n)}>{seasonName(n)}</button>)}</Chips>}
    <ul ref={box}>{all.filter((e) => e.season === s).map((e) => <li key={e.id}><button aria-current={e.id === now || undefined} onClick={() => open(e)}><Art title={e.name} src={e.still} wide w={300}>{e.watched && <span className="badge seen"><I n="check" /></span>}{e.progress ? <Bar at={e.progress} /> : null}</Art><span className="grow"><b>{!episodeDay(e) && `${e.number}. `}{e.name}</b><small>{e.id === now ? 'Playing now' : e.runtime ? span(e.runtime * 60) : ''}</small></span></button></li>)}</ul></aside>;
}
/** What this is, for whoever comes back from the kitchen. */
function Resting({ t, e, left }: { t: Title; e?: Episode; left: number }) {
  const api = useApi(), [bad, setBad] = useState(false), about = e?.overview || t.overview;
  return <div className="resting" aria-hidden="true"><small>Paused</small><h2 className="head">{t.logo && !bad ? <img className="title-logo" src={api.image(t.logo, 780)} alt={t.title} onError={() => setBad(true)} /> : t.title}</h2>
    {e ? <b>{[seasonName(e.season), !episodeDay(e) && `episode ${e.number}`, e.name].filter(Boolean).join(' · ')}</b> : <p className="facts">{facts(t).map((f) => <span key={f}>{f}</span>)}</p>}{about && <p className="clamp four">{about}</p>}{left > 60 && <p className="soft">{span(left)} left</p>}</div>;
}
export default function Watch() {
  const { kind, id } = useParams() as { kind: PlayKind; id: string }, [q] = useSearchParams(), api = useApi(), act = useAct(), go = useNavigate(), at = useLocation();
  const [player] = useState(() => createPlayer(api)), p = player.playback, { status, session: ses } = usePlayback(p), held = usePlaybackOf(p, () => player.engine.paused), marker = p.marker, box = useRef<HTMLDivElement>(null), full = useFull(), details = useStreamDetails(), fill = useFill(player);
  const [epg] = useState(() => new Epg(api)), air = useAir(p, epg, 0);
  const [menu, setMenu] = useState(false), [stay, setStay] = useState(false), [listed, setListed] = useState(false), [flash, setFlash] = useState<Flash | null>(null), [rest, setRest] = useState(false), waker = useAwake(menu || listed || (status !== 'playing' && !rest));
  const wake = { awake: waker.awake && !rest, poke: () => { p.stir(); setRest(false); waker.poke(); } }, show = (icon: IconName, text?: string, side?: Flash['side']) => setFlash((f) => ({ n: (f?.n ?? 0) + 1, icon, text, side }));
  const about = useTitle(ses?.titleId ?? 0, !!ses?.titleId && (kind === 'episode' || kind === 'movie')).data, episode = kind === 'episode' ? about?.episodes?.find((e) => e.id === Number(id)) : undefined, asking = usePlaybackOf(p, (x) => x.asking);
  useEffect(() => { if (!flash) return; const t = setTimeout(() => setFlash(null), 650); return () => clearTimeout(t); }, [flash]);
  // Paused for a while with nobody around: the controls make way for what this is.
  useEffect(() => { if (status !== 'paused' || menu || listed) { setRest(false); return; } if (rest) return; const t = setTimeout(() => setRest(true), 6000); return () => clearTimeout(t); }, [status, menu, listed, rest, waker.moves]);
  useQuiet(status === 'playing' || status === 'loading', () => p.pause()); useLastWord(player); useTitleTag(ses?.title);
  const me = useMe().data, queue = q.get('queue') ?? undefined, seed = Number(q.get('seed')) || undefined, along = queue ? `?queue=${queue}${seed ? `&seed=${seed}` : ''}` : '';
  const file = Number(q.get('file')) || (kind === 'movie' || kind === 'episode' ? savedVersion(prefs, me?.id, kind, Number(id)) : undefined);
  const open = () => { const from = q.get('from'); void p.open({ kind, id: kind === 'extra' || kind === 'channel' ? id : Number(id), file, queue, seed }, from === null ? undefined : Number(from)); }, here = useRef({ kind, id }); here.current = { kind, id };
  const code = q.get('with'), group = useTogether(p, code, {
    go: (k, i) => { if (k !== here.current.kind || String(i) !== here.current.id) go(`/watch/${k}/${i}?with=${code}`, { replace: true }); },
    enter: (c) => go(`/watch/${kind}/${id}?with=${c}`, { replace: true }), gone: (text) => { toast(text); if (!p.state.item) open(); go(`/watch/${here.current.kind}/${here.current.id}`, { replace: true }); },
  });
  // In a group, what plays and from where comes from the group.
  useEffect(() => { setStay(false); setListed(false); if (!code) open(); void act.fresh('home', 'title', 'titles'); }, [kind, id, file]);
  useEffect(() => () => { void p.close().then(() => act.fresh('home', 'title', 'titles', 'recordings')); }, []);
  const back = () => { leaveFull(); if (at.key !== 'default') go(-1); else go(ses?.titleId ? `/title/${ses.titleId}` : kind === 'recording' ? '/live/recordings' : '/', { replace: true }); };
  const jumpTo = (k: PlayKind, i: number, with_ = along) => { if (group.party) group.party.open(k, i); else go(`/watch/${k}/${i}${with_}`, { replace: true }); };
  const next = ses?.next, playNext = () => { if (next) jumpTo(next.kind ?? 'episode', next.id); }, episodes = kind === 'episode' && (about?.episodes?.length ?? 0) > 1;
  const press = () => { show(p.wants && status !== 'ended' ? 'pause' : 'play'); p.toggle(); }, skip = (by: number) => { show(by < 0 ? 'back10' : 'forward30', undefined, by < 0 ? 'back' : 'on'); p.skip(by); };
  const twice = (e: MouseEvent) => { if (matchMedia('(hover: hover)').matches) { fullscreen(box.current); return; } const r = box.current!.getBoundingClientRect(), at = (e.clientX - r.left) / r.width; if (at < 0.4) skip(-10); else if (at > 0.6) skip(30); };
  const offer = next && p.upNext !== null && !stay;
  p.next = next ? playNext : null;
  useEffect(() => { if (status === 'ended' && offer && prefs.get('autoplay', true)) p.carryOn(); }, [status]);
  useEffect(() => {
    const v = player.engine, louder = (by: number) => { v.setVolume(v.volume + by); show(v.volume ? 'volume' : 'mute', `${Math.round(v.volume * 100)}%`); };
    const faster = (d: number) => { if (p.party) return; const r = RATES[Math.min(RATES.length - 1, Math.max(0, RATES.indexOf(p.state.rate) + d))]; p.setRate(r); show('clock', `${r}×`); };
    const key = (e: KeyboardEvent) => {
      if (typing(e) && (e.key !== 'Escape' || document.querySelector('dialog[open]'))) return;
      const k = e.key.toLowerCase(), on = (e.target as HTMLElement).tagName === 'BUTTON';
      const run: Record<string, () => void> = { ' ': press, k: press, arrowleft: () => skip(-10), arrowright: () => skip(30), j: () => skip(-10), l: () => skip(30), arrowup: () => louder(0.05), arrowdown: () => louder(-0.05), m: () => { show(v.muted ? 'volume' : 'mute'); v.toggleMute(); }, e: () => { if (episodes) setListed(!listed); }, '<': () => faster(-1), '>': () => faster(1), f: () => fullscreen(box.current), n: () => playNext(), s: () => { if (marker) p.seek(marker.end); }, i: details[1], z: () => { toast(fill[0] ? 'The whole picture' : 'Fills the screen'); fill[1](); }, g: () => p.setDelay(p.state.delay - 0.2), h: () => p.setDelay(p.state.delay + 0.2), escape: listed ? () => setListed(false) : back, c: () => void p.setSubtitle(p.state.subtitle ? null : (p.state.session?.subs.find((x) => x.lang === prefs.get('subtitles', '')) ?? p.state.session?.subs[0])?.id ?? null) };
      if (/^\d$/.test(k) && p.state.duration) { e.preventDefault(); wake.poke(); p.seek((p.state.duration * Number(k)) / 10); return; }
      if (!run[k] || (on && (k === ' ' || k === 'enter')) || (listed && (k === 'arrowup' || k === 'arrowdown')) || (menu && k.startsWith('arrow'))) return;
      e.preventDefault(); wake.poke(); run[k]();
    };
    addEventListener('keydown', key); return () => removeEventListener('keydown', key);
  });
  useNowPlaying(player, ses, { next: next ? playNext : null });
  const playing = status === 'playing' || (status === 'loading' && !held);
  return <div ref={box} className={`watch ${wake.awake ? 'awake' : 'idle'}${rest ? ' rests' : ''}`} style={{ containerType: 'inline-size' }} onPointerMove={wake.poke} onPointerDown={wake.poke}>
    <Screen player={player} onClick={() => (matchMedia('(hover: hover)').matches ? (listed ? setListed(false) : press()) : undefined)} onDoubleClick={twice} />{about && <Resting t={about} e={episode} left={p.state.duration - p.state.position} />}
    {flash && <span key={flash.n} className={`flash ${flash.side ?? ''}`} aria-hidden="true"><I n={flash.icon} />{flash.text && <b>{flash.text}</b>}</span>}
    <Captions player={player} /><Middle player={player}><button className="btn" onClick={back}>Go back</button></Middle>
    <div className="wtop"><button className="ctl" onClick={back} aria-label="Back"><I n="left" /></button><div className="grow"><b className="cut">{ses?.title}</b><span className="cut">{ses?.subtitle}</span></div>{group.people.length > 1 && <span className="with cut"><I n="people" />{group.people.join(', ')}</span>}</div>{group.line && <p className="group-line" role="status">{group.line}</p>}
    <Unmute player={player} />{details[0] && <StreamDetails player={player} onClose={details[1]} />}
    {marker && !(marker.kind === 'credits' && offer) && <button className="btn main corner-card" style={{ height: 46 }} onClick={() => p.seek(marker.end)}>{SKIP_NAMES[marker.kind]}</button>}
    {asking && next && <div className="still" role="alertdialog" aria-label="Are you still watching?"><h2>Are you still watching?</h2><p>{ses?.title}: {nextLine(next)}</p><div className="acts"><button className="btn main" autoFocus onClick={() => { p.stir(); playNext(); }}><I n="play" />Keep watching</button><button className="btn" onClick={back}>I am done</button></div></div>}
    {offer && !asking && <div className="upnext corner-card"><p className="kicker"><Countdown player={player} what={next.kind ? 'Next' : 'Next episode'} /></p><Art title={next.name} src={next.still} wide /><b>{nextLine(next)}</b><div className="acts"><button className="btn main" onClick={playNext}><I n="play" />Play now</button><button className="btn" onClick={() => setStay(true)}>{status === 'ended' ? 'Close' : 'Keep watching'}</button></div></div>}
    <div className="wbot">{air ? <AirBar player={player} air={air} /> : <Scrubber player={player} on={wake.awake} />}
      <div className="ctl-row">
        <button className="ctl" onClick={() => p.toggle()} aria-label={playing ? 'Pause' : 'Play'} title={playing ? 'Pause (Space)' : 'Play (Space)'}><I n={status === 'ended' ? 'replay' : playing ? 'pause' : 'play'} /></button>
        <button className="ctl" onClick={() => skip(-10)} aria-label="Back 10 seconds" title="Back 10 seconds (←)"><I n="back10" /></button><button className="ctl" onClick={() => skip(30)} aria-label="Forward 30 seconds" title="Forward 30 seconds (→)"><I n="forward30" /></button>
        {next && <button className="ctl" onClick={playNext} aria-label={next.kind ? 'Next' : 'Next episode'} title={`${nextLine(next)} (N)`}><I n="next" /></button>}
        <Volume player={player} />{air ? <><button className={air.behind ? 'live-tag late' : 'live-tag'} onClick={() => p.goLive()} aria-label="Go live"><i />{air.behind ? 'Go to live' : 'Live'}</button>{!!air.behind && <span className="times wide">{clock(air.behind)} behind</span>}</> : <Times player={player} on={wake.awake} />}<span className="grow" />
        {kind !== 'extra' && <TogetherMenu group={group} onOpen={setMenu} leave={() => go(`/watch/${kind}/${id}`, { replace: true })} />}{episodes && <button className={listed ? 'ctl lit' : 'ctl'} onClick={() => setListed(!listed)} aria-expanded={listed} aria-label="Episodes" title="Episodes (E)"><I n="episodes" /></button>}<SubtitleMenu player={player} onOpen={setMenu} /><SettingsMenu player={player} onOpen={setMenu} details={details} fill={fill} />
        {player.engine.small && <button className="ctl wide" onClick={player.engine.small} aria-label="Picture in picture" title="Picture in picture"><I n="pip" /></button>}
        <button className="ctl" onClick={() => fullscreen(box.current)} aria-label={full ? 'Leave full screen' : 'Full screen'} title={full ? 'Leave full screen (F)' : 'Full screen (F)'}><I n={full ? 'small' : 'full'} /></button>
      </div></div>
    {listed && about?.episodes && <Episodes t={about} now={Number(id)} open={(e) => { setListed(false); if (e.id !== Number(id)) jumpTo('episode', e.id, ''); }} onClose={() => setListed(false)} />}
  </div>;
}
