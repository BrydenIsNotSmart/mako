import { useEffect, useMemo, useRef, useState } from 'react';
import { PanResponder, View } from 'react-native';
import { router } from 'expo-router';
import { useApi, useTvs, type Tv, type TvOrder } from '@mako/core';
import { Art, attempt, Icon, Line, Logo, Sheet, st, T, Tap, toast, TV, useC } from './kit.tsx';
import { prefs } from './store.ts';

const showing = (t: Tv) => !!t.state?.play && t.state.play.status !== 'ended';
/** The TVs that are on, the one to control first: what was picked last, then one that plays something. */
export function useMyTvs(): Tv[] {
  const all = useTvs(TV ? false : 6000).data, last = prefs.get('tv', 0);
  return useMemo(() => (all ?? []).filter((t) => t.on).sort((a, b) => Number(showing(b)) - Number(showing(a)) || Number(b.mine) - Number(a.mine) || Number(b.id === last) - Number(a.id === last)), [all, last]);
}
/** Sends something to a TV and turns the phone into its remote. */
export function useOnTv() {
  const api = useApi(), tvs = useMyTvs();
  return { tvs, open(t: Tv, o: Omit<Extract<TvOrder, { do: 'open' }>, 'do'>) { prefs.set('tv', t.id); attempt(api.post(`/tvs/${t.id}`, { do: 'open', ...o }).then(() => { router.push({ pathname: '/remote', params: { tv: String(t.id) } }); })); } };
}
export const TvPicker = ({ open, onClose, pick, title = 'Play on' }: { open: boolean; onClose: () => void; pick: (t: Tv) => void; title?: string }) => { const tvs = useMyTvs(); return <Sheet open={open} title={title} onClose={onClose}>{tvs.map((t) => <Line key={t.id} icon="tv" label={t.name} hint={showing(t) ? `Playing ${t.state!.play!.title}` : t.mine ? undefined : `${t.user}’s`} onPress={() => { onClose(); pick(t); }} />)}{!tvs.length && <T soft style={{ paddingHorizontal: 12, paddingBottom: 12 }}>No TV has Mako open right now.</T>}</Sheet>; };

export const Thumb = ({ art, title, id, live, width }: { art: string | null; title: string; id: string; live: boolean; width: number }) => (live ? <Logo id={id} name={title} has w={width} /> : <Art title={title} src={art} wide width={width} radius={7} />);
/** Above the tabs while something plays on a TV. */
export function TvBar() {
  const api = useApi(), C = useC(), t = useMyTvs().find((x) => showing(x) && x.mine), p = t?.state?.play, [flip, setFlip] = useState<{ to: string; at: number } | null>(null);
  useEffect(() => { if (!flip) return; const x = setTimeout(() => setFlip(null), 7000); return () => clearTimeout(x); }, [flip]);
  if (!t || !p) return null;
  const status = flip?.to ?? p.status, playing = status === 'playing' || status === 'loading';
  return <View style={{ backgroundColor: C.deep, paddingHorizontal: 8, paddingTop: 8 }}><Tap onPress={() => router.push({ pathname: '/remote', params: { tv: String(t.id) } })} accessibilityLabel={`${p.title}, playing on ${t.name}. Open the remote`} style={[st.row, { backgroundColor: C.lift, borderRadius: C.r(12), padding: 8, gap: 12 }]}>
    <Thumb art={p.art} title={p.title} id={p.id} live={p.kind === 'channel'} width={64} />
    <View style={{ flex: 1 }}><T w={600} s={14.5} numberOfLines={1}>{p.title}</T><T soft s={12.5} numberOfLines={1}>On {t.name}</T></View>
    <Tap onPress={() => { setFlip({ to: playing ? 'paused' : 'playing', at: Date.now() }); void api.post(`/tvs/${t.id}`, { do: playing ? 'pause' : 'play' }).catch((e: Error) => { setFlip(null); toast(e.message); }); }} hitSlop={8} accessibilityLabel={playing ? 'Pause' : 'Play'} style={{ width: 44, height: 44, alignItems: 'center', justifyContent: 'center' }}><Icon n={playing ? 'pause' : 'play'} size={24} /></Tap>
  </Tap></View>;
}
/** A line to drag along. Everything is a share of its width, 0 to 1. */
export function Slide({ at, to = 1, go, label, text }: { at: number; to?: number; go: (x: number) => void; label: string; text: (x: number) => string }) {
  const C = useC(), [drag, setDrag] = useState<number | null>(null), w = useRef(1), x0 = useRef(0), now = useRef({ go, to }); now.current = { go, to };
  const [pan] = useState(() => { const spot = (x: number) => Math.min(now.current.to, Math.max(0, x / w.current)); return PanResponder.create({ onStartShouldSetPanResponder: () => true, onMoveShouldSetPanResponder: () => true, onPanResponderTerminationRequest: () => false, onPanResponderGrant: (e) => { x0.current = e.nativeEvent.locationX; setDrag(spot(x0.current)); }, onPanResponderMove: (_, g) => setDrag(spot(x0.current + g.dx)), onPanResponderRelease: (_, g) => { now.current.go(spot(x0.current + g.dx)); setTimeout(() => setDrag(null), 400); }, onPanResponderTerminate: () => setDrag(null) }); });
  const x = Math.min(1, Math.max(0, drag ?? at)), pc = (n: number) => `${n * 100}%` as const;
  return <View {...pan.panHandlers} onLayout={(e) => { w.current = e.nativeEvent.layout.width; }} accessibilityRole="adjustable" accessibilityLabel={label} accessibilityValue={{ text: text(x) }} style={{ height: 40, justifyContent: 'center' }}>
    <View pointerEvents="none" style={{ height: 6, borderRadius: 9, backgroundColor: '#ffffff2b', overflow: 'hidden' }}>{to < 1 && <View style={{ position: 'absolute', height: 6, width: pc(to), backgroundColor: '#ffffff44' }} />}<View style={{ height: 6, width: pc(x), backgroundColor: C.main }} /></View>
    <View pointerEvents="none" style={{ position: 'absolute', left: pc(x), marginLeft: -9, width: 18, height: 18, borderRadius: 99, backgroundColor: '#fff' }} />
    {drag !== null && <View pointerEvents="none" style={{ position: 'absolute', bottom: 38, left: pc(x), marginLeft: -50, width: 100, alignItems: 'center' }}><View style={{ backgroundColor: C.main, borderRadius: C.r(7), paddingHorizontal: 9, paddingVertical: 3 }}><T w={700} s={14} c={C.onMain}>{text(x)}</T></View></View>}
  </View>;
}
