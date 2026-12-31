import { useEffect, useRef, useState, useSyncExternalStore } from 'react';
import { AppState, Image, PanResponder, Pressable, ScrollView, StyleSheet, TVFocusGuideView, useTVEventHandler, useWindowDimensions, View, type GestureResponderEvent, type StyleProp, type ViewStyle } from 'react-native';
import * as Orientation from 'expo-screen-orientation';
import { VideoView } from 'expo-video';
import { audioLabel, clock, moment, nextLine, nowS, previewIndex, QUALITIES, RATES, SLEEPS, stepAir, stepTo, time, useApi, useDetails, usePlayback, usePlaybackOf, type Air, type Playback, type PlaySession, type Together, type useTogether } from '@mako/core';
import type { Player } from './engine.ts';
import { Art, attempt, Btn, Group, Icon, Late, Line, Sheet, Spin, T, Tap, TV, toast, useC } from './kit.tsx';
import { prefs } from './store.ts';
export { Captions, Subtitles } from './words.tsx';

/** Whether the picture fills the whole screen, with its edges cut off, instead of having black bars. Remembered. */
const fills = { on: undefined as boolean | undefined, heard: new Set<() => void>() };
export function useFill() {
  const on = useSyncExternalStore((f) => { fills.heard.add(f); return () => { fills.heard.delete(f); }; }, () => (fills.on ??= prefs.get('fill', false)));
  return [on, (to: boolean) => { if (to === on) return; fills.on = to; prefs.set('fill', to); for (const f of fills.heard) f(); }] as const;
}
/** What fingers do on the picture. A tap shows or hides the controls. Two taps on the left or right go back or on, and each one after that goes further. Pulling two fingers apart fills the screen, and together shows the whole picture again. */
export function Touch({ player, wake }: { player: Player; wake: { awake: boolean; poke: () => void; rest: () => void } }) {
  const p = player.playback, { width } = useWindowDimensions(), [, fill] = useFill(), last = useRef({ at: 0, side: 0, sum: 0 }), wait = useRef<ReturnType<typeof setTimeout>>(undefined), gone = useRef<ReturnType<typeof setTimeout>>(undefined), apart = useRef(0), [leap, setLeap] = useState(0);
  useEffect(() => () => { clearTimeout(wait.current); clearTimeout(gone.current); }, []);
  const tap = (x: number) => {
    p.stir(); const l = last.current, side = x < width * 0.35 ? -1 : x > width * 0.65 ? 1 : 0, quick = side !== 0 && side === l.side && Date.now() - l.at < (l.sum ? 700 : 300), show = () => { if (wake.awake) wake.rest(); else wake.poke(); };
    clearTimeout(wait.current);
    if (quick) { const by = side * 10; p.skip(by); const sum = l.sum + by; last.current = { at: Date.now(), side, sum }; setLeap(sum); clearTimeout(gone.current); gone.current = setTimeout(() => setLeap(0), 700); return; }
    last.current = { at: Date.now(), side, sum: 0 }; if (side) wait.current = setTimeout(show, 260); else show();
  };
  const spread = (e: GestureResponderEvent) => { const [a, b] = e.nativeEvent.touches; return a && b ? Math.hypot(a.pageX - b.pageX, a.pageY - b.pageY) : 0; };
  const pinch = (e: GestureResponderEvent) => { const d = spread(e); if (!d) return; if (!apart.current) { apart.current = d; return; } const by = d / apart.current; if (by > 1.2 || by < 0.83) { apart.current = d; fill(by > 1); } };
  return <><Pressable style={StyleSheet.absoluteFill} accessibilityLabel="Show or hide controls" onTouchStart={() => { apart.current = 0; }} onTouchMove={pinch} onPress={(e) => { if (!apart.current) tap(e.nativeEvent.pageX); }} />
    {leap !== 0 && <View pointerEvents="none" style={{ position: 'absolute', top: 0, bottom: 0, [leap < 0 ? 'left' : 'right']: 0, width: '30%', alignItems: 'center', justifyContent: 'center' }}><View style={{ borderRadius: 99, backgroundColor: '#0a0f1ccc', paddingHorizontal: 18, paddingVertical: 10 }}><T w={700} s={17}>{leap < 0 ? `Back ${-leap} s` : `Forward ${leap} s`}</T></View></View>}</>;
}
export function Screen({ player, style, pip, fill }: { player: Player; style?: StyleProp<ViewStyle>; pip?: boolean; /** No black bars */ fill?: boolean }) {
  const e = player.engine, [covered, set] = useState(e.covered); useEffect(() => { e.onCover = () => set(e.covered); e.onCover(); return () => { e.onCover = undefined; }; }, [e]);
  return <><VideoView player={player.engine.player} nativeControls={false} contentFit={fill ? 'cover' : 'contain'} allowsPictureInPicture={pip} startsPictureInPictureAutomatically={pip} focusable={false} style={[StyleSheet.absoluteFill, style]} />{covered && <View pointerEvents="none" style={[StyleSheet.absoluteFill, { backgroundColor: '#000' }]} />}</>;
}
export function State({ player, first, plain, children }: { player: Player; first?: boolean; /** Only says what is wrong */ plain?: boolean; children?: React.ReactNode }) {
  const s = usePlayback(player.playback);
  // Two different views, never one that turns into the other: React Native leaves out views that draw nothing, and the app closed when this one changed from left out to drawn.
  if (s.status === 'error') return <View key="error" collapsable={false} pointerEvents="box-none" style={[StyleSheet.absoluteFill, { alignItems: 'center', justifyContent: 'center', gap: 14, padding: 20 }]}><T w={700} s={17} center>{s.error}</T>{!plain && <View style={{ flexDirection: 'row', gap: 9 }}><Btn main first={first} label="Try again" onPress={() => player.playback.toggle()} />{children}</View>}</View>;
  return s.status === 'loading' || s.seeking !== null ? <View key="wait" collapsable={false} pointerEvents="none" style={[StyleSheet.absoluteFill, { alignItems: 'center', justifyContent: 'center' }]}><Late key={s.seeking === null ? 'l' : 's'}><Spin /></Late></View> : null;
}
/** Whether the stream's details lie over the picture. Remembered. */
export function useStreamDetails() { const [on, set] = useState(() => prefs.get('details', false)); return [on, () => { prefs.set('details', !on); set(!on); }] as const; }
/** Labels and values over the picture. On a TV the remote never stops here: it stays with the controls, and the option that opened this closes it. */
export function StreamDetails({ player, onClose, top, left, right }: { player: Player; onClose: () => void; top: number; left: number; right: number }) {
  const C = useC(), g = useDetails(player.playback, true), { width, height } = useWindowDimensions(), room = width - left - right, s = TV ? 12 : 12.5;
  if (!g.length) return null;
  // A channel has the most to tell, and its name and timeline need their place on a TV.
  const n = room <= 560 ? 1 : TV && room > 800 && g.some((x) => x.title === 'Channel') ? 3 : 2, w = n === 1 ? room : Math.min(n === 3 ? 864 : 640, room);
  const tall = (x: typeof g) => x.reduce((n, y) => n + y.rows.length + 2, 0), cols: (typeof g)[] = Array.from({ length: n }, () => []); for (const x of g) cols.reduce((a, b) => (tall(b) < tall(a) ? b : a)).push(x);
  const col = (l: typeof g, i: number) => <View key={i} style={{ flex: 1, gap: 9 }}>{l.map((x) => <View key={x.title}><T w={700} s={s} style={{ marginBottom: 2 }}>{x.title}</T>{x.rows.map((r, i) => <View key={r.label + i} style={{ flexDirection: 'row', justifyContent: 'space-between', gap: 12, paddingVertical: TV ? 0 : 1 }}><T s={s} soft>{r.label}</T><View style={{ flexShrink: 1, flexDirection: 'row', alignItems: 'center', justifyContent: 'flex-end', gap: 5 }}>{r.bad && <Icon n="warn" size={s} color={C.warn} />}<T s={s} style={{ flexShrink: 1, textAlign: 'right' }}>{r.value}</T></View></View>)}</View>)}</View>;
  const body = <View style={{ flexDirection: 'row', gap: 26 }}>{cols.map(col)}</View>;
  return <View pointerEvents={TV ? 'none' : 'auto'} style={{ position: 'absolute', top, left, width: w, maxHeight: height - top - (TV ? 150 : 20), borderRadius: C.r(14), backgroundColor: '#0a0f1ce0', paddingHorizontal: 15, paddingVertical: 11, overflow: 'hidden' }}>
    {TV ? body : <><View style={{ flexDirection: 'row', alignItems: 'center', justifyContent: 'space-between', marginBottom: 5 }}><T w={700} s={15}>Stream details</T><Tap onPress={onClose} hitSlop={12} accessibilityLabel="Close stream details"><Icon n="close" size={20} /></Tap></View><ScrollView>{body}</ScrollView></>}
  </View>;
}
export function Options({ player, open, onClose, details, group, leave }: { player: Player; open: boolean; onClose: () => void; /** Left out for what plays without a server: there is only the one file, and nothing to tell about a stream */ details?: readonly [boolean, () => void]; group?: ReturnType<typeof useTogether>; leave?: () => void }) {
  const p = player.playback, s = usePlayback(p), x = s.session, how = x?.mode === 'direct' ? 'Playing the original file' : x?.mode === 'remux' ? 'Playing the original video' : 'Converted for this device', [nap, setNap] = useState(false), [napped, setNapped] = useState(false), [fill, setFill] = useFill(), shut = () => { onClose(); setNap(false); setNapped(false); };
  const left = typeof s.sleep === 'number' ? Math.max(1, Math.round(s.sleep / 60000 - nowS() / 60)) : 0;
  if (nap) return <Sheet open={open} title="Sleep timer" onClose={shut} back={() => { setNap(false); setNapped(true); }}><Line first={s.sleep === null} label="Off" on={s.sleep === null} onPress={() => { shut(); p.setSleep(null); }} />
    {SLEEPS.map((m) => <Line key={m} label={`In ${m} minutes`} onPress={() => { shut(); p.setSleep(m); toast(`Turns itself off in ${m} minutes`); }} />)}{!x?.live && <Line first={s.sleep === 'end'} label="When this ends" on={s.sleep === 'end'} onPress={() => { shut(); p.setSleep('end'); toast('Stops when this is over'); }} />}</Sheet>;
  return <Sheet open={open} title="Playback" onClose={shut}>
    {x && x.audio.length > 1 && <><Group title="Audio" />{x.audio.map((a) => <Line key={a.index} label={audioLabel(a)} on={a.index === (x.audioIndex ?? 0)} onPress={() => { shut(); p.setAudio(a.index); }} />)}</>}
    {details && <><Group title="Quality" />{QUALITIES.filter((q) => !q.value || !x?.height || q.value < x.height || q.value === s.quality).map((q) => <Line key={q.value} label={q.label + (!q.value && x?.height ? ` (${x.height}p)` : '')} hint={!q.value ? how : undefined} on={s.quality === q.value} onPress={() => { shut(); p.setQuality(q.value); }} />)}</>}
    {!x?.live && !p.party && <><Group title="Speed" />{RATES.map((r) => <Line key={r} label={r === 1 ? 'Normal' : `${r}×`} on={s.rate === r} onPress={() => { shut(); p.setRate(r); }} />)}</>}
    {group && <><Group title="Watch together · SyncPlay" />{group.party ? <Line icon="close" label="Carry on alone" hint={group.people.length > 1 ? `Now with ${group.people.join(', ')}` : 'Nobody else yet. Others can join from their Home page.'} onPress={() => { shut(); leave?.(); }} /> : <Line icon="people" label="Start SyncPlay" hint="Others join from their Home page and see the same moment" onPress={() => { shut(); attempt(group.begin(), 'Others can now join from their Home page'); }} />}</>}
    <Group title="More" /><Line first={napped} icon="moon" label="Sleep timer" hint={s.sleep === 'end' ? 'Stops when this is over' : left ? `${left} min left` : 'Off'} onPress={() => setNap(true)} />
    <Line icon="full" label="Fill the screen" hint="No black bars. The edges of the picture are cut off." on={fill} onPress={() => { shut(); setFill(!fill); }} />
    {details && <Line icon="chart" label="Stream details" hint="Codecs, buffer and dropped frames, over the picture" on={details[0]} onPress={() => { shut(); details[1](); }} />}
  </Sheet>;
}
/** Remote keys. Android reports a press when the key is let go, and a held key once as "longRight" and again on release, so holding repeats here. */
export function useRemote(run: (key: string, times: number) => void) {
  const f = useRef(run), held = useRef<ReturnType<typeof setInterval>>(undefined), stop = () => clearInterval(held.current); f.current = run;
  useEffect(() => stop, []);
  const [on] = useState(() => (e: { eventType: string; eventKeyAction?: number }) => {
    const long = /^long(Left|Right|Up|Down|Rewind|FastForward|ChannelUp|ChannelDown)$/.exec(e.eventType); stop();
    if (!long) { if (e.eventKeyAction !== 0 && !e.eventType.startsWith('long')) f.current(e.eventType, 0); return; }
    if (e.eventKeyAction === 1) return; const key = long[1][0].toLowerCase() + long[1].slice(1); let n = 0; f.current(key, 0); held.current = setInterval(() => f.current(key, ++n), 320);
  });
  useTVEventHandler(on);
}
/** How far an arrow moves through a video. Holding it goes faster and faster. */
export const stride = (key: string, times: number) => (key === 'left' || key === 'rewind' ? -10 : 30) * (times > 18 ? 12 : times > 10 ? 6 : times > 4 ? 3 : 1);
/** Looking around on the bar with a remote, while the video waits: OK goes there and Back returns. Steps go from picture to picture, so it lands on
 * what was shown. In a group the video goes on, and only this person looks around. On a channel these are its moments, and Infinity is live. */
export function useLooking(p: Playback, party = false) {
  const s = usePlayback(p), [look, set] = useState<number | null>(null), at = useRef<number | null>(null), was = useRef({ on: false, live: false, from: 0, since: 0, hopped: 0 }), put = (t: number | null) => { at.current = t; set(t); };
  // Something else moved it, like a phone, or something else plays.
  useEffect(() => { if (at.current !== null && s.status === 'playing' && !party && Date.now() - was.current.since > 1500) put(null); }, [s.status]);
  useEffect(() => { if (at.current !== null) put(null); }, [s.item]);
  return {
    look, stop: () => put(null),
    /** Says when there is nothing more in that direction. */
    by(k: string, n: number): 'oldest' | 'live' | undefined {
      const { session: x, status, seeking, position, behind, from, edge, duration } = p.state; if (!x || status === 'error') return;
      const back = k === 'left' || k === 'rewind', far = (k === 'rewind' || k === 'fastForward' ? 3 : 1) * (n > 18 ? 12 : n > 10 ? 6 : n > 4 ? 3 : 1), here = at.current ?? seeking ?? position, late = behind >= 6;
      if (x.live) { if (back && here <= from + 3) return 'oldest'; if (!back && at.current === null && !late) return 'live'; if (!back && at.current !== null && at.current >= edge - 3) return; }
      if (at.current === null) { was.current = { ...was.current, on: status === 'playing' || status === 'loading', live: !!x.live && !late, from: here, since: Date.now() }; if (was.current.on && !party) p.pause(); }
      put(x.live ? stepAir(at.current ?? (late ? here : null), back ? -far : far, from, edge, x.previews?.every) : stepTo(x.previews, here, back ? -far : far, duration));
    },
    go() { const t = at.current; if (t === null) return; put(null); p.goTo(t); },
    /** The play button. The system resumes the video for it by itself, so this only moves it. */
    slip() { const t = at.current; if (t === null) return; put(null); if (p.state.session?.live) setTimeout(() => p.seek(t), 200); else p.seek(t); },
    away() {
      if (at.current === null) return; put(null); if (party) return;
      // Android also gives the rewind keys to the player itself, which moves the waiting video a few seconds.
      const { on, live, from } = was.current, moved = Math.abs(p.state.position - from) > 1.5;
      if (on && live && p.state.behind >= 6) p.goLive(); else if (on && moved) p.goTo(from); else if (on) p.play(); else if (moved) p.seek(from);
    },
    /** Out of the video, one press is one jump, and so are the presses right after it. */
    hop(n: number, hidden: boolean) { if (at.current !== null || n > 0 || (!hidden && Date.now() - was.current.hopped > 1500)) return false; was.current.hopped = Date.now(); return true; },
  };
}
export function useAwake(hold: boolean, ms: number) {
  const [awake, set] = useState(true), t = useRef<ReturnType<typeof setTimeout>>(undefined), poke = () => { set(true); clearTimeout(t.current); if (!hold) t.current = setTimeout(() => set(false), ms); };
  useEffect(() => { if (hold) { clearTimeout(t.current); set(true); } else poke(); return () => clearTimeout(t.current); }, [hold]);
  return { awake: awake || hold, poke, rest: () => { clearTimeout(t.current); set(false); } };
}
/** Where somebody is, or where they look on the bar. */
export function Now({ player, look }: { player: Player; look?: number | null }) { const at = usePlaybackOf(player.playback, (s) => Math.floor(s.position)); return <T w={600} s={14}>{clock(look ?? at)}</T>; }
/** What comes next, in the corner. `auto` counts down to it. */
export function UpNext({ player, next, auto, go, stay, ended }: { player: Player; next: NonNullable<PlaySession['next']>; auto: boolean; go: () => void; stay: () => void; ended: boolean }) {
  const C = useC(), p = player.playback, left = usePlaybackOf(p, () => (auto ? Math.floor(p.upNext ?? 0) : 0)); return <View style={{ width: 290, borderRadius: C.r(16), padding: 12, gap: 9, backgroundColor: C.raise }}><T w={600} s={13.5} soft>{left > 0 ? `Next${next.kind ? '' : ' episode'} in ${clock(left)}` : next.kind ? 'Next' : 'Next episode'}</T><Art title={next.name} src={next.still} wide width={266} /><T w={600} s={14.5} numberOfLines={1}>{nextLine(next)}</T><View style={{ flexDirection: 'row', gap: 8 }}><Btn main first icon="play" label="Play now" onPress={go} /><Btn label={ended ? 'Close' : 'Not yet'} onPress={stay} /></View></View>;
}
/** The timeline of a video. */
/** The little picture above the bar. A finger is faster than pictures load, so the last one stays until the next is there. */
function Shot({ uri, width, height, bottom, left }: { uri: string; width: number; height: number; bottom: number; left: number }) {
  const C = useC(), [two, setTwo] = useState([uri, '']), [top, setTop] = useState(-1), [bad, setBad] = useState(''), busy = useRef(true), now = useRef(uri); now.current = uri;
  const next = (l: string[], shown: number) => {
    const want = now.current, i = shown === 0 ? 1 : 0; busy.current = false; if (l[shown] === want || !want) return;
    if (l[i] === want) { setTop(i); return; }
    busy.current = true; setTwo(l.map((x, k) => (k === i ? want : x)));
  };
  const lost = (i: number) => { const l = two.map((x, k) => (k === i ? '' : x)); setBad(two[i]); setTwo(l); if (two[i] === now.current) busy.current = false; else next(l, top); };
  useEffect(() => { if (!busy.current) next(two, top); }, [uri]);
  return <View pointerEvents="none" style={{ position: 'absolute', bottom, left, padding: 3, borderRadius: C.r(10), backgroundColor: '#000000e6', opacity: top < 0 || bad === uri ? 0 : 1 }}><View style={{ width, height }}>
    {two.map((u, i) => !!u && <Image key={i} source={{ uri: u }} fadeDuration={0} onLoad={() => { setTop(i); next(two, i); }} onError={() => lost(i)} style={{ position: 'absolute', width, height, borderRadius: C.r(7), opacity: i === top ? 1 : 0 }} />)}
  </View></View>;
}
/** Drawn again once a second, or sooner when the bar is a hair longer by then. */
export function Track({ player, focus, hold, first, spot = null, go }: { player: Player; focus: (f: boolean) => void; hold: (h: boolean) => void; first: boolean; /** Where somebody with a remote is looking */ spot?: number | null; go?: () => void }) {
  const p = player.playback, s = usePlayback(p), C = useC(), [f, setF] = useState(false), [drag, setDrag] = useState<number | null>(null), w = useRef(1), start = useRef(0), len = s.duration || 1, at = drag ?? spot ?? s.position, pct = (t: number) => `${Math.min(100, Math.max(0, (t / len) * 100))}%` as const;
  usePlaybackOf(p, (x) => [Math.floor(x.position), Math.floor((x.position / len) * 1000), Math.floor((x.buffered / len) * 200)]); const live = useRef({ p, len: 1 }); live.current = { p, len };
  const [pan] = useState(() => PanResponder.create({ onStartShouldSetPanResponder: () => !TV, onMoveShouldSetPanResponder: () => !TV, onPanResponderTerminationRequest: () => false, onPanResponderGrant: (e) => { start.current = e.nativeEvent.locationX; hold(true); setDrag((start.current / w.current) * live.current.len); }, onPanResponderMove: (_, g) => setDrag(Math.max(0, Math.min(1, (start.current + g.dx) / w.current)) * live.current.len), onPanResponderRelease: (_, g) => { live.current.p.seek(Math.max(0, Math.min(1, (start.current + g.dx) / w.current)) * live.current.len); setDrag(null); hold(false); }, onPanResponderTerminate: () => { setDrag(null); hold(false); } }));
  const h = f || drag !== null ? 8 : 5, api = useApi(), shots = s.session?.previews, look = drag ?? spot ?? (TV ? s.seeking : null);
  const shot = shots && look !== null ? api.url(`${shots.url}${previewIndex(shots, look)}.jpg`) : null, sw = TV ? 240 : 200;
  return <View {...pan.panHandlers} style={{ flex: 1 }} onLayout={(e) => { w.current = e.nativeEvent.layout.width; }}><TVFocusGuideView trapFocusLeft trapFocusRight><Tap first={first} focusable={TV} accessibilityRole="adjustable" accessibilityLabel="Position" accessibilityValue={{ text: `${clock(at)} of ${clock(len)}` }} pointerEvents={TV ? 'auto' : 'none'} onFocus={() => { setF(true); focus(true); }} onBlur={() => { setF(false); focus(false); }} onPress={() => (go ? go() : p.toggle())} style={{ height: TV ? 28 : 40, justifyContent: 'center' }}>
    <View style={{ height: h, borderRadius: 9, backgroundColor: '#ffffff40', overflow: 'hidden' }}><View style={{ position: 'absolute', height: h, width: pct(s.buffered), backgroundColor: '#ffffff40' }} /><View style={{ position: 'absolute', height: h, width: pct(at), backgroundColor: C.main }} /></View>
    <View style={{ position: 'absolute', left: pct(at), marginLeft: f ? -10 : -7, width: f ? 20 : 14, height: f ? 20 : 14, borderRadius: 99, backgroundColor: '#fff' }} />
    {shot && <Shot uri={shot} width={sw} height={(sw * shots!.height) / shots!.width} bottom={drag !== null ? 72 : 34} left={Math.max(0, Math.min(w.current - sw - 6, (look! / len) * w.current - sw / 2 - 3))} />}
    {spot !== null && drag === null && <View style={{ position: 'absolute', bottom: 42, left: Math.max(0, Math.min(w.current - sw - 6, (spot / len) * w.current - sw / 2 - 3)), width: sw + 6, alignItems: 'center' }}><View style={{ backgroundColor: '#0a0f1ce6', borderRadius: 99, paddingHorizontal: 12, paddingVertical: 3 }}><T w={700} s={14}>{clock(spot)}</T></View></View>}
    {drag !== null && <View style={{ position: 'absolute', bottom: 36, left: pct(at), marginLeft: -40, width: 80, alignItems: 'center' }}><View style={{ backgroundColor: C.main, borderRadius: C.r(7), paddingHorizontal: 9, paddingVertical: 3 }}><T w={700} s={14} c={C.onMain}>{clock(drag)}</T></View></View>}
  </Tap></TVFocusGuideView></View>;
}
/** A live channel's timeline: what aired, how much of it is still here, where live is and where you are. Phones can drag it; on a TV the arrow keys move along it. */
export function AirTrack({ player, air, hold, lit, looking }: { player: Player; air: Air; hold: (h: boolean) => void; lit?: boolean; /** `air` is where somebody with a remote looks, not where they are */ looking?: boolean }) {
  const p = player.playback, C = useC(), [drag, setDrag] = useState<number | null>(null), w = useRef(1), x0 = useRef(0), now = useRef({ p, air }); now.current = { p, air };
  const len = air.end - air.start, pct = (t: number) => Math.min(100, Math.max(0, ((t - air.start) / len) * 100)), at = drag ?? air.position, wide = (a: number, b: number) => `${Math.max(0, pct(b) - pct(a))}%` as const, left = (t: number) => `${pct(t)}%` as const;
  const [pan] = useState(() => { const spot = (x: number) => { const a = now.current.air; return Math.min(a.edge, Math.max(a.from, a.start + Math.min(1, Math.max(0, x / w.current)) * (a.end - a.start))); }; return PanResponder.create({ onStartShouldSetPanResponder: () => !TV, onMoveShouldSetPanResponder: () => !TV, onPanResponderTerminationRequest: () => false, onPanResponderGrant: (e) => { x0.current = e.nativeEvent.locationX; hold(true); setDrag(spot(x0.current)); }, onPanResponderMove: (_, g) => setDrag(spot(x0.current + g.dx)), onPanResponderRelease: (_, g) => { const { p } = now.current; p.seek(p.moment(spot(x0.current + g.dx))); setDrag(null); hold(false); }, onPanResponderTerminate: () => { setDrag(null); hold(false); } }); });
  const h = lit ? 9 : TV ? 7 : 6, dot = lit ? 22 : 16, seek = drag !== null || !!looking, show = seek ? air.shows.find((s) => at >= s[1] && at < s[2])?.[3] : undefined, late = air.edge - at >= 6;
  const api = useApi(), shots = p.state.session?.previews, shot = seek && late && shots ? api.url(`${shots.url}${previewIndex(shots, p.moment(at))}.jpg`) : null, sw = TV ? 240 : 190, mid = (pct(at) / 100) * w.current, wall = (n: number) => Math.max(0, Math.min(w.current - n, mid - n / 2)), label = !seek ? time(at) : late ? moment(at) : 'Live';
  return <View style={{ flexDirection: 'row', alignItems: 'center', gap: 13 }}><T w={600} s={13} soft>{time(air.start)}</T>
    <View {...pan.panHandlers} onLayout={(e) => { w.current = e.nativeEvent.layout.width; }} accessibilityRole="adjustable" accessibilityLabel="Position on the channel" accessibilityValue={{ text: late ? `${time(at)}, ${clock(air.edge - at)} behind live` : 'Live' }} style={{ flex: 1, height: TV ? 26 : 40, justifyContent: 'center' }}>
      <View pointerEvents="none" style={{ height: h, borderRadius: 9, backgroundColor: '#ffffff2b', overflow: 'hidden' }}><View style={{ position: 'absolute', height: h, left: left(air.from), width: wide(air.from, air.edge), backgroundColor: '#ffffff55' }} /><View style={{ position: 'absolute', height: h, left: left(air.from), width: wide(air.from, at), backgroundColor: C.main }} />{air.shows.filter((s) => s[1] > air.start && s[1] < air.end).map((s) => <View key={s[0]} style={{ position: 'absolute', left: left(s[1]), width: 3, height: h, backgroundColor: C.bg }} />)}</View>
      <View pointerEvents="none" style={{ position: 'absolute', left: left(air.edge), marginLeft: -1.5, width: 3, height: 17, borderRadius: 3, backgroundColor: C.live }} />
      <View pointerEvents="none" style={{ position: 'absolute', left: left(at), marginLeft: -dot / 2, width: dot, height: dot, borderRadius: 99, backgroundColor: '#fff' }} />
      {shot && <Shot uri={shot} width={sw} height={(sw * shots!.height) / shots!.width} bottom={TV ? 56 : 68} left={wall(sw + 6)} />}
      {(air.behind > 0 || seek) && <View pointerEvents="none" style={{ position: 'absolute', ...(seek ? { left: wall(300), width: 300, alignItems: mid < 150 ? 'flex-start' : mid > w.current - 150 ? 'flex-end' : 'center' } : { left: left(at), marginLeft: -90, width: 180, alignItems: 'center' }), bottom: TV ? 26 : 36 }}><View style={{ backgroundColor: C.main, borderRadius: C.r(7), paddingHorizontal: 9, paddingVertical: 2 }}><T w={700} s={13} c={C.onMain} numberOfLines={1}>{show ? `${show} · ` : ''}{label}</T></View></View>}
    </View><T w={600} s={13} soft>{time(air.end)}</T></View>;
}
/** Turns a phone sideways while `on`, and back to how it was held afterwards: simply unlocking can leave it sideways. */
export function useSideways(on: boolean) {
  useEffect(() => {
    if (TV || !on) return; sideways++;
    const before = (upright ??= Orientation.getOrientationAsync().catch(() => Orientation.Orientation.PORTRAIT_UP)), quiet = () => {};
    void before.then(() => (sideways ? Orientation.lockAsync(Orientation.OrientationLock.LANDSCAPE) : undefined)).catch(quiet);
    // The next episode has its own player, which is there before this one is gone. The phone stays as it is then.
    return () => { sideways--; setTimeout(() => { if (sideways || !upright) return; upright = null; void before.then(async (o) => { const wide = o === Orientation.Orientation.LANDSCAPE_LEFT || o === Orientation.Orientation.LANDSCAPE_RIGHT; if (!wide) { await Orientation.lockAsync(Orientation.OrientationLock.PORTRAIT_UP); await new Promise((r) => setTimeout(r, 600)); } if (!sideways) await Orientation.unlockAsync(); }).catch(quiet); }, 120); };
  }, [on]);
}
/** How many players want the phone sideways, and how it was held before the first of them. */
let sideways = 0, upright: Promise<Orientation.Orientation> | null = null;
/** Leaving the app pauses. Coming back carries on, on a live channel as far as its buffer allows, and in a group where the others are by then. */
export function useBackground(player: Player, party?: Together | null) {
  const group = useRef(party); group.current = party;
  useEffect(() => { const s = AppState.addEventListener('change', (x) => { const p = player.playback, g = group.current; if (x === 'background') { if (g) g.asleep(true); else p.pause(); } else if (x === 'active') { if (g) g.asleep(false); else if (p.state.session?.live) p.play(); } }); return () => s.remove(); }, [player]);
}
