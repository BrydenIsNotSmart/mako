import { useEffect, useRef, useState } from 'react';
import { AppState, PanResponder, ScrollView, StyleSheet, useTVEventHandler, useWindowDimensions, View, type StyleProp, type ViewStyle } from 'react-native';
import * as Orientation from 'expo-screen-orientation';
import { VideoView } from 'expo-video';
import { audioLabel, clock, QUALITIES, RATES, subLabel, time, useDetails, usePlayback, type Air, type Together, type useTogether } from '@mako/core';
import type { Player } from './engine.ts';
import { attempt, Btn, Group, Icon, Late, Line, Sheet, Spin, T, Tap, TV, useC } from './kit.tsx';
import { prefs } from './store.ts';

export function Screen({ player, style, pip }: { player: Player; style?: StyleProp<ViewStyle>; pip?: boolean }) {
  const e = player.engine, [covered, set] = useState(e.covered); useEffect(() => { e.onCover = () => set(e.covered); e.onCover(); return () => { e.onCover = undefined; }; }, [e]);
  return <><VideoView player={player.engine.player} nativeControls={false} contentFit="contain" allowsPictureInPicture={pip} startsPictureInPictureAutomatically={pip} focusable={false} style={[StyleSheet.absoluteFill, style]} />{covered && <View pointerEvents="none" style={[StyleSheet.absoluteFill, { backgroundColor: '#000' }]} />}</>;
}
export function Captions({ player, raised, size = 20 }: { player: Player; raised: boolean; size?: number }) {
  usePlayback(player.playback);
  return <>{[false, true].map((top) => { const l = player.playback.captions.filter((c) => c.top === top); return l.length > 0 && <View key={String(top)} pointerEvents="none" style={[{ position: 'absolute', left: '7%', right: '7%', alignItems: 'center', gap: 3 }, top ? { top: raised ? 80 : 24 } : { bottom: raised ? 130 : 26 }]}>{l.flatMap((c) => c.lines.map((x, i) => <View key={`${c.start}${i}`} style={{ backgroundColor: '#0a0f1cc8', borderRadius: 5, paddingHorizontal: 9, paddingVertical: 1 }}><T w={600} s={size} center style={x.italic && { fontStyle: 'italic' }}>{x.text}</T></View>))}</View>; })}</>;
}
export function State({ player, first, children }: { player: Player; first?: boolean; children?: React.ReactNode }) {
  const s = usePlayback(player.playback);
  if (s.status === 'error') return <View style={[StyleSheet.absoluteFill, { alignItems: 'center', justifyContent: 'center', gap: 14, padding: 20 }]}><T w={700} s={17} center>{s.error}</T><View style={{ flexDirection: 'row', gap: 9 }}><Btn main first={first} label="Try again" onPress={() => player.playback.toggle()} />{children}</View></View>;
  return s.status === 'loading' || s.seeking !== null ? <View pointerEvents="none" style={[StyleSheet.absoluteFill, { alignItems: 'center', justifyContent: 'center' }]}><Late key={s.seeking === null ? 'l' : 's'}><Spin /></Late></View> : null;
}
export function Subtitles({ player, open, onClose }: { player: Player; open: boolean; onClose: () => void }) {
  const p = player.playback, s = usePlayback(p), pick = (id: string | null) => { onClose(); void p.setSubtitle(id); };
  return <Sheet open={open} title="Subtitles" onClose={onClose}><Line label="Off" on={!s.subtitle} first={!s.subtitle} onPress={() => pick(null)} />{s.session?.subs.map((x, i) => <Line key={x.id} label={subLabel(x, i)} on={s.subtitle === x.id} first={s.subtitle === x.id} onPress={() => pick(x.id)} />)}</Sheet>;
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
export function Options({ player, open, onClose, details, group, leave }: { player: Player; open: boolean; onClose: () => void; details: readonly [boolean, () => void]; group?: ReturnType<typeof useTogether>; leave?: () => void }) {
  const p = player.playback, s = usePlayback(p), x = s.session, how = x?.mode === 'direct' ? 'Playing the original file' : x?.mode === 'remux' ? 'Playing the original video' : 'Converted for this device';
  return <Sheet open={open} title="Playback" onClose={onClose}>
    {x && x.audio.length > 1 && <><Group title="Audio" />{x.audio.map((a) => <Line key={a.index} label={audioLabel(a)} on={a.index === (x.audioIndex ?? 0)} onPress={() => { onClose(); p.setAudio(a.index); }} />)}</>}
    <Group title="Quality" />{QUALITIES.filter((q) => !q.value || !x?.height || q.value < x.height || q.value === s.quality).map((q) => <Line key={q.value} label={q.label + (!q.value && x?.height ? ` (${x.height}p)` : '')} hint={!q.value ? how : undefined} on={s.quality === q.value} onPress={() => { onClose(); p.setQuality(q.value); }} />)}
    {!x?.live && !p.party && <><Group title="Speed" />{RATES.map((r) => <Line key={r} label={r === 1 ? 'Normal' : `${r}×`} on={s.rate === r} onPress={() => { onClose(); p.setRate(r); }} />)}</>}
    {group && <><Group title="Watch together" />{group.party ? <Line icon="close" label="Carry on alone" hint={group.people.length > 1 ? `Now with ${group.people.join(', ')}` : 'Nobody else yet. Others can join from their Home page.'} onPress={() => { onClose(); leave?.(); }} /> : <Line icon="people" label="Start watching together" hint="Others join from their Home page and see the same moment" onPress={() => { onClose(); attempt(group.begin(), 'Others can now join from their Home page'); }} />}</>}
    <Group title="More" /><Line label="Stream details" hint="Codecs, buffer and dropped frames, over the picture" on={details[0]} onPress={() => { onClose(); details[1](); }} />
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
export function useAwake(hold: boolean, ms: number) {
  const [awake, set] = useState(true), t = useRef<ReturnType<typeof setTimeout>>(undefined), poke = () => { set(true); clearTimeout(t.current); if (!hold) t.current = setTimeout(() => set(false), ms); };
  useEffect(() => { if (hold) { clearTimeout(t.current); set(true); } else poke(); return () => clearTimeout(t.current); }, [hold]);
  return { awake: awake || hold, poke, rest: () => { clearTimeout(t.current); set(false); } };
}
/** A live channel's timeline: what aired, how much of it is still here, where live is and where you are. Phones can drag it; on a TV the arrow keys move along it. */
export function AirTrack({ player, air, hold, lit }: { player: Player; air: Air; hold: (h: boolean) => void; lit?: boolean }) {
  const p = player.playback, C = useC(), [drag, setDrag] = useState<number | null>(null), w = useRef(1), x0 = useRef(0), now = useRef({ p, air }); now.current = { p, air };
  const len = air.end - air.start, pct = (t: number) => Math.min(100, Math.max(0, ((t - air.start) / len) * 100)), at = drag ?? air.position, wide = (a: number, b: number) => `${Math.max(0, pct(b) - pct(a))}%` as const, left = (t: number) => `${pct(t)}%` as const;
  const [pan] = useState(() => { const spot = (x: number) => { const a = now.current.air; return Math.min(a.edge, Math.max(a.from, a.start + Math.min(1, Math.max(0, x / w.current)) * (a.end - a.start))); }; return PanResponder.create({ onStartShouldSetPanResponder: () => !TV, onMoveShouldSetPanResponder: () => !TV, onPanResponderTerminationRequest: () => false, onPanResponderGrant: (e) => { x0.current = e.nativeEvent.locationX; hold(true); setDrag(spot(x0.current)); }, onPanResponderMove: (_, g) => setDrag(spot(x0.current + g.dx)), onPanResponderRelease: (_, g) => { const { p } = now.current; p.seek(p.moment(spot(x0.current + g.dx))); setDrag(null); hold(false); }, onPanResponderTerminate: () => { setDrag(null); hold(false); } }); });
  const h = lit ? 9 : TV ? 7 : 6, dot = lit ? 22 : 16, show = drag !== null ? air.shows.find((s) => drag >= s[1] && drag < s[2])?.[3] : undefined;
  return <View style={{ flexDirection: 'row', alignItems: 'center', gap: 13 }}><T w={600} s={13} soft>{time(air.start)}</T>
    <View {...pan.panHandlers} onLayout={(e) => { w.current = e.nativeEvent.layout.width; }} accessibilityRole="adjustable" accessibilityLabel="Position on the channel" accessibilityValue={{ text: air.behind ? `${time(at)}, ${clock(air.behind)} behind live` : 'Live' }} style={{ flex: 1, height: TV ? 26 : 40, justifyContent: 'center' }}>
      <View pointerEvents="none" style={{ height: h, borderRadius: 9, backgroundColor: '#ffffff2b', overflow: 'hidden' }}><View style={{ position: 'absolute', height: h, left: left(air.from), width: wide(air.from, air.edge), backgroundColor: '#ffffff55' }} /><View style={{ position: 'absolute', height: h, left: left(air.from), width: wide(air.from, at), backgroundColor: C.main }} />{air.shows.filter((s) => s[1] > air.start && s[1] < air.end).map((s) => <View key={s[0]} style={{ position: 'absolute', left: left(s[1]), width: 3, height: h, backgroundColor: C.bg }} />)}</View>
      <View pointerEvents="none" style={{ position: 'absolute', left: left(air.edge), marginLeft: -1.5, width: 3, height: 17, borderRadius: 3, backgroundColor: C.live }} />
      <View pointerEvents="none" style={{ position: 'absolute', left: left(at), marginLeft: -dot / 2, width: dot, height: dot, borderRadius: 99, backgroundColor: '#fff' }} />
      {(air.behind > 0 || drag !== null) && <View pointerEvents="none" style={{ position: 'absolute', left: left(at), marginLeft: -90, width: 180, alignItems: 'center', bottom: TV ? 26 : 36 }}><View style={{ backgroundColor: C.main, borderRadius: C.r(7), paddingHorizontal: 9, paddingVertical: 2 }}><T w={700} s={13} c={C.onMain} numberOfLines={1}>{show ? `${show} · ` : ''}{time(at)}</T></View></View>}
    </View><T w={600} s={13} soft>{time(air.end)}</T></View>;
}
/** Turns a phone sideways while `on`, and back to how it was held afterwards: simply unlocking can leave it sideways. */
export function useSideways(on: boolean) {
  useEffect(() => {
    if (TV || !on) return;
    const before = Orientation.getOrientationAsync().catch(() => Orientation.Orientation.PORTRAIT_UP), quiet = () => {};
    void before.then(() => Orientation.lockAsync(Orientation.OrientationLock.LANDSCAPE)).catch(quiet);
    return () => { void before.then(async (o) => { const wide = o === Orientation.Orientation.LANDSCAPE_LEFT || o === Orientation.Orientation.LANDSCAPE_RIGHT; if (!wide) { await Orientation.lockAsync(Orientation.OrientationLock.PORTRAIT_UP); await new Promise((r) => setTimeout(r, 600)); } await Orientation.unlockAsync(); }).catch(quiet); };
  }, [on]);
}
/** Leaving the app pauses. Coming back carries on, on a live channel as far as its buffer allows, and in a group where the others are by then. */
export function useBackground(player: Player, party?: Together | null) {
  const group = useRef(party); group.current = party;
  useEffect(() => { const s = AppState.addEventListener('change', (x) => { const p = player.playback, g = group.current; if (x === 'background') { if (g) g.asleep(true); else p.pause(); } else if (x === 'active') { if (g) g.asleep(false); else if (p.state.session?.live) p.play(); } }); return () => s.remove(); }, [player]);
}
