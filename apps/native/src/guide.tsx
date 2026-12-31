import { memo, startTransition, useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState, type RefObject } from 'react';
import { FlatList, processColor, TVFocusGuideView, View } from 'react-native';
import { Gesture, GestureDetector } from 'react-native-gesture-handler';
import Animated, { cancelAnimation, useAnimatedReaction, useAnimatedStyle, useSharedValue, withDecay, withTiming, type SharedValue } from 'react-native-reanimated';
import { scheduleOnRN } from 'react-native-worklets';
import { around, day, GENRE, genreHex, midnight, nowS, span, tagOf, time, useGuide, useApi, type Channel, type Epg, type ShowRow } from '@mako/core';
import { steer, TvGuide, type GuideRef } from '../modules/caps';
import { Logo, PAD, st, STEPS, T, Tap, TV, useC } from './kit.tsx';

const HALF = 1800, STEP = 360, COL = TV ? 186 : 104, ROW = TV ? 50 : 58, PPM = TV ? 5.4 : 4.6, px = (s: number) => (s / 60) * PPM;
interface Common { epg: Epg; onPlay: (c: Channel) => void; onInfo: (c: Channel, p?: ShowRow) => void; onCell?: (c: Channel, p?: ShowRow) => void }
interface Props extends Common { /** Which choice of channels this is. Another one starts at what plays. */ choice: string; list: Channel[]; horizon: number; current: string; favorites: Set<string>; recorded: Set<string>; autoFocus?: boolean; /** Says whether the remote is somewhere else than on what plays now. */ away?: RefObject<() => boolean> }

const ints = new Map<string, number>(), int = (c: string) => { let n = ints.get(c); if (n === undefined) ints.set(c, n = Number(processColor(c))); return n; };
/** Android TV draws the guide itself (`GuideView.kt`), so it can be moved through as fast as somebody presses. This only gives it what to draw. */
const Native = memo(function Native({ list, choice, horizon, epg, current, favorites, recorded, onPlay, onInfo, onCell, autoFocus, away }: Props) {
  const View = TvGuide!, C = useC(), api = useApi(), ref = useRef<GuideRef>(null), [base, setBase] = useState(api.base), at = useRef<{ ch: string; p?: ShowRow }>({ ch: '' }), latest = useRef({ list, epg, onPlay, onInfo, onCell }); latest.current = { list, epg, onPlay, onInfo, onCell };
  useEffect(() => { setBase(api.base); return api.onMove(() => setBase(api.base)); }, [api]);
  if (away) away.current = () => { const { ch, p } = at.current, n = nowS(); return !!ch && (ch === current ? !!p && (p[1] > n || p[2] <= n) : list.some((c) => c.id === current)); };
  const on = useMemo(() => {
    const find = (ch: string, start?: number): [Channel, ShowRow | undefined] | null => { const c = latest.current.list.find((x) => x.id === ch); return c ? [c, start === undefined ? undefined : latest.current.epg.at(c.guide, start)] : null; };
    return {
      need: (e: { nativeEvent: { blocks: Record<string, number[]> } }) => { for (const [b, guides] of Object.entries(e.nativeEvent.blocks)) void latest.current.epg.block(Number(b), guides).then((r) => ref.current?.put(Number(b), guides, JSON.stringify(r))).catch(() => {}); },
      spot: (e: { nativeEvent: { ch: string; start?: number } }) => { const x = find(e.nativeEvent.ch, e.nativeEvent.start); if (!x) return; at.current = { ch: x[0].id, p: x[1] }; latest.current.onCell?.(...x); },
      play: (e: { nativeEvent: { ch: string } }) => { const x = find(e.nativeEvent.ch); if (x) latest.current.onPlay(x[0]); },
      info: (e: { nativeEvent: { ch: string; start?: number } }) => { const x = find(e.nativeEvent.ch, e.nativeEvent.start); if (x) latest.current.onInfo(...x); },
    };
  }, []);
  const channels = useMemo(() => JSON.stringify(list.map((c) => [c.id, String(c.num), c.name, c.quality, c.genre, c.guide, c.logo ? 1 : 0])), [list]), hearts = useMemo(() => [...favorites], [favorites]), red = useMemo(() => [...recorded], [recorded]);
  const colours = useMemo(() => [C.lift, C.raise, C.main, C.onMain, C.text, C.soft, C.live, C.onLive, C.glass].map(int), [C]), genres = useMemo(() => (C.style.guide ? Object.fromEntries(Object.keys(GENRE).map((g) => [g, int(genreHex(g)!)])) : null), [C.style.guide]), logos = useMemo(() => ({ address: api.logo('{}'), headers: api.headers }), [api, base]);
  return <View ref={ref} style={{ flex: 1 }} choice={choice} current={current} favorites={hearts} recorded={red} horizon={horizon} colours={colours} genres={genres} corners={C.r(1)} logos={logos} channels={channels} aim={!!autoFocus} onNeed={on.need} onSpot={on.spot} onPlay={on.play} onInfo={on.info} />;
});
/** The same guide as on the web: rows are channels, time runs sideways, what is on now is lighter, white is what you are watching. Whoever wants it gets a colour for each kind of programme. */
const Drawn = memo(function Drawn({ list, horizon, epg, current, favorites, recorded, onPlay, onInfo, onCell, autoFocus, away }: Props) {
  const C = useC(), [now, setNow] = useState(nowS), [vw, setVw] = useState(TV ? 700 : 280), [page, setPage] = useState(0), [anchor, setAnchor] = useState(0), x = useSharedValue(0), from0 = useSharedValue(0), goal = useRef(0);
  useEffect(() => { const t = setInterval(() => setNow(nowS()), 20_000); return () => clearInterval(t); }, []);
  const t0 = Math.floor(now / HALF) * HALF, t1 = Math.max(t0 + 12 * 3600, Math.min(horizon, t0 + 7 * 86400)), max = useSharedValue(1e6); useEffect(() => { max.value = Math.max(0, px(t1 - t0) - vw); }, [t0, t1, vw]);
  const from = t0 + (Math.max(0, page * STEP - STEP) / PPM) * 60, to = Math.min(t1, t0 + ((page * STEP + vw + STEP * (TV ? 1.5 : 2)) / PPM) * 60);
  const settle = useCallback((v: number) => setAnchor(v), []), turn = useCallback((p: number, v: number) => { if (TV) return startTransition(() => setPage(p)); setPage(p); setAnchor(v); }, []);
  useAnimatedReaction(() => Math.floor(x.value / STEP), (p, old) => { if (p !== old) scheduleOnRN(turn, p, x.value); });
  const pan = useMemo(() => Gesture.Pan().enabled(!TV).activeOffsetX([-10, 10]).failOffsetY([-12, 12]).onBegin(() => { cancelAnimation(x); }).onStart(() => { from0.value = x.value; }).onUpdate((e) => { x.value = Math.min(max.value, Math.max(0, from0.value - e.translationX)); }).onEnd((e) => { x.value = withDecay({ velocity: -e.velocityX, clamp: [0, max.value] }, () => { scheduleOnRN(settle, x.value); }); }), []);
  const slide = useAnimatedStyle(() => ({ transform: [{ translateX: -x.value }] }));
  /** Keeps what the remote is on inside the visible part of the timeline. */
  const follow = useCallback((left: number, width: number) => { const at = goal.current, to = left < at ? left : left + Math.min(width, 170) > at + vw ? Math.max(0, left - vw * 0.3) : at; if (to !== at) { goal.current = to; x.value = withTiming(to, { duration: 170 }); /* Titles line up with where the slide ends. That can wait for the next press, if there is one. */ startTransition(() => setAnchor(to)); } }, [vw]);
  // Up and down stay in the same time column. Android aims for the middle of a cell, which for a long show or an empty row can be hours away.
  const col = useRef({ ch: '', t: 0, keep: false, at: 0, a: 0, b: 0 });
  if (away) away.current = () => { const o = col.current, n = nowS(); return !!o.ch && (o.ch === current ? o.a > n || o.b <= n : list.some((c) => c.id === current)); };
  /** Called when the remote lands on a cell: null after moving sideways, undefined after moving up or down, or the time whose cell should have been chosen. */
  const land = useCallback((ch: string, a: number, b: number, t: number, others: boolean) => {
    const o = { ...col.current, a, b }, quick = Date.now() - o.at < 130; o.at = Date.now();
    if (!o.ch || (o.ch === ch && !o.keep)) { col.current = { ...o, ch, t: Math.max(a, Math.min(t, b - 1)) }; return null; }
    const wrong = !quick && !o.keep && others && !(a <= o.t && b > o.t); col.current = { ...o, ch, keep: wrong }; return wrong ? o.t : undefined;
  }, []);
  // In a browser each press of up or down is one channel, at the same time of day. Going by what lies nearest skips rows that are still being drawn.
  const grip = useRef(''), reach = useRef(new Map<string, (t: number) => Node | undefined>()), step = useRef<(w: string) => boolean>(() => false);
  step.current = (w) => { if (!grip.current || (w !== 'up' && w !== 'down')) return false; const i = list.findIndex((c) => c.id === grip.current), next = i < 0 ? undefined : list[i + (w === 'up' ? -1 : 1)]; if (!next) return w === 'down' && i >= 0; reach.current.get(next.id)?.(col.current.t)?.requestTVFocus?.(); return true; };
  useEffect(() => { const s = steer as { by: ((w: string) => boolean) | null } | null; if (!s) return; const mine = (w: string) => step.current(w); s.by = mine; return () => { if (s.by === mine) s.by = null; }; }, []);
  const holds = useCallback((ch: string) => (col.current.ch === ch ? col.current.t : null), []);
  // Rows ask for what they are missing; the requests of one frame travel together, with those for the rows that come next. The first one sets the time: waiting for a quiet moment would mean that nothing arrives while somebody moves.
  const need = useRef(new Map<number, Set<number>>()), timer = useRef<ReturnType<typeof setTimeout>>(undefined); useEffect(() => () => clearTimeout(timer.current), []);
  const rows = useRef(list); rows.current = list;
  const want = useCallback((g: number, blocks: number[]) => { for (const b of blocks) { if (!need.current.has(b)) need.current.set(b, new Set()); need.current.get(b)!.add(g); } timer.current ??= setTimeout(() => {
    timer.current = undefined; for (const s of need.current.values()) { const l = rows.current, at = l.flatMap((c, i) => (s.has(c.guide) ? i : [])); if (at.length && at[at.length - 1] - at[0] < 80) for (const x of around(l, at[0], at[at.length - 1])) s.add(x); }
    epg.need(need.current); need.current = new Map();
  }, 40); }, [epg]);
  const ticks = []; for (let t = Math.ceil(from / HALF) * HALF; t < to; t += HALF) /* The red clock hides the half hour it would cover. */ if (Math.abs(px(t - t0) + 38 - Math.max(36, px(now - t0))) > 68) ticks.push(t);
  const flat = useRef<FlatList<Channel>>(null), first = Math.max(0, list.findIndex((c) => c.id === current)), target = list[first]?.id;
  // Coming back from full screen, perhaps on another channel: its row has to be on screen before it can take the remote.
  useEffect(() => { if (!TV || !autoFocus) return; col.current.ch = ''; goal.current = 0; x.value = 0; setAnchor(0); if (list.length) flat.current?.scrollToOffset({ offset: Math.max(0, first - 1) * ROW, animated: false }); }, [autoFocus]);
  const shown = t0 + (anchor / PPM) * 60, label = Math.round((midnight(shown + 600) - midnight(now)) / 86400) ? day(shown + 600).replace(/^(\w{3})\w*day/, '$1') : 'Today';
  const marks = useMemo(() => [page, anchor, now, current, favorites, recorded], [page, anchor, now, current, favorites, recorded]);
  return <TVFocusGuideView trapFocusLeft trapFocusRight style={{ flex: 1, paddingLeft: PAD, overflow: 'hidden' }} onLayout={(e) => setVw(e.nativeEvent.layout.width - PAD - COL)}>
    <View style={{ height: 28, flexDirection: 'row' }}><Tap focusable={!TV} disabled={TV} hitSlop={6} onPress={() => { x.value = withTiming(0, { duration: 260 }); setAnchor(0); }} style={{ width: COL, justifyContent: 'center' }}><T w={600} s={13}>{label}{anchor > 60 && !TV ? '  ‹ Now' : ''}</T></Tap>
      <View style={{ flex: 1, overflow: 'hidden' }}><Animated.View style={slide}>{ticks.map((t) => <T key={t} w={600} s={12.5} soft style={{ position: 'absolute', top: 6, left: px(t - t0) + 10 }}>{time(t)}</T>)}</Animated.View></View></View>
    <GestureDetector gesture={pan}><View style={{ flex: 1 }}>
      <FlatList {...STEPS} nativeID={TV ? 'list' : undefined} scrollAnimationEnabled={false} snapToInterval={TV ? ROW : undefined} ref={flat} data={list} keyExtractor={(c) => c.id} extraData={marks} getItemLayout={(_, i) => ({ length: ROW, offset: ROW * i, index: i })} initialScrollIndex={first > 2 ? first - 1 : 0} initialNumToRender={8} maxToRenderPerBatch={TV ? 6 : 8} updateCellsBatchingPeriod={TV ? 16 : 50} windowSize={5} showsVerticalScrollIndicator={false} contentContainerStyle={{ paddingBottom: TV ? 24 : 12 }}
        renderItem={({ item: c }) => <Line c={c} on={c.id === current} fav={favorites.has(c.id)} recorded={recorded} epg={epg} from={from} to={to} t0={t0} now={now} anchor={anchor} slide={slide} want={want} follow={follow} land={land} holds={holds} grip={grip} reach={reach} onPlay={onPlay} onInfo={onInfo} onCell={onCell} focus={!!autoFocus && TV && c.id === target} vw={vw} />} />
      <View pointerEvents="none" style={{ position: 'absolute', left: COL, right: 0, top: 0, bottom: 0, overflow: 'hidden' }}><Animated.View style={[slide, { height: '100%' }]}><View style={{ position: 'absolute', left: px(now - t0), top: 0, bottom: 0, width: 2, opacity: 0.55, backgroundColor: C.live }} /></Animated.View></View>
    </View></GestureDetector>
    <View pointerEvents="none" style={{ position: 'absolute', left: PAD + COL, right: 0, top: 2, height: 24, overflow: 'hidden' }}><Animated.View style={slide}><View style={{ position: 'absolute', left: px(now - t0) < 34 ? 0 : px(now - t0) - 34, height: 23, borderRadius: C.pill, paddingHorizontal: 9, justifyContent: 'center', backgroundColor: C.live }}><T w={700} s={12.5} c={C.onLive}>{time(Math.floor(now / 60) * 60)}</T></View></Animated.View></View>
  </TVFocusGuideView>;
});
interface LineProps extends Common { c: Channel; on: boolean; fav: boolean; recorded: Set<string>; from: number; to: number; t0: number; now: number; anchor: number; vw: number; slide: object; want: (g: number, b: number[]) => void; follow: (l: number, w: number) => void; land: (ch: string, a: number, b: number, t: number, others: boolean) => number | null | undefined; focus: boolean; /** The time the remote is at, when it is on this channel */ holds: (ch: string) => number | null; /** The channel the remote is on */ grip: RefObject<string>; /** Finds what is on a channel at a time, for the rows that are drawn */ reach: RefObject<Map<string, (t: number) => Node | undefined>> }
type Node = { requestTVFocus?: () => void } | null;
interface Slot { key: string; a: number; b: number; p?: ShowRow; left: number; width: number }
type Did = (what: 'focus' | 'blur' | 'press' | 'hold', key: string, node?: Node) => void;
const Line = memo(function Line({ c, on, fav, recorded, epg, from, to, t0, now, anchor, slide, want, follow, land, onPlay, onInfo, onCell, focus, holds, grip, reach }: LineProps) {
  const C = useC(), version = useGuide(epg, c.guide), { list, missing } = c.guide ? epg.range(c.guide, from, to) : { list: [], missing: [] };
  useEffect(() => { if (missing.length) want(c.guide, missing); }, [missing.length, from, c.guide, version]);
  const cells: Slot[] = []; let cur = from; const add = (key: string, a: number, b: number, p?: ShowRow) => { cells.push({ key, a, b, p, left: px(a - t0), width: px(b - a) - 3 }); };
  for (const p of list) { const a = Math.max(p[1], cur), b = p[2]; if (b <= a) continue; if (a - cur >= 240) add(`g${Math.round(cur)}`, cur, a); add(String(p[0]), a, b, p); cur = b; }
  if (to - cur >= 240) add(`g${Math.round(cur)}`, cur, to);
  const lit = useRef(''); // The cells are only drawn again when they look different, so what they do is kept in one place.
  const taps = useRef<Record<string, Node>>({}), latest = useRef<Did>(() => {}), did = useCallback<Did>((w, k, n) => latest.current(w, k, n), []), hold = useCallback((k: string, n: Node) => { if (n) taps.current[k] = n; else delete taps.current[k]; }, []);
  latest.current = (what, key) => {
    if (what === 'blur') { if (lit.current === key) { lit.current = ''; if (grip.current === c.id) grip.current = ''; } return; }
    const x = cells.find((o) => o.key === key); if (!x) return; const { a, b, p } = x;
    if (what === 'hold') return onInfo(c, p); if (what === 'press') return p && !(p[1] <= now && p[2] > now) ? onInfo(c, p) : onPlay(c);
    const t = land(c.id, a, b, now, cells.length > 1);
    if (t != null) { const other = cells.find((o) => o.a <= t && o.b > t), tap = other && taps.current[other.key]; if (tap) { tap.requestTVFocus?.(); return; } }
    lit.current = key; grip.current = c.id; if (t === null) follow(x.left, x.width); onCell?.(c, p);
  };
  const mine = useRef<(t: number) => Node | undefined>(() => undefined); mine.current = (t) => { const x = cells.find((o) => o.a <= t && o.b > t && o.width >= 3) ?? cells.find((o) => o.b > t && o.width >= 3) ?? cells[0]; return x && taps.current[x.key]; };
  useEffect(() => { const m = reach.current, f = (t: number) => mine.current(t); m.set(c.id, f); return () => { if (m.get(c.id) === f) m.delete(c.id); }; }, [c.id]);
  // What stands for shows that are on their way goes when they arrive. The remote goes on to the one in its place, not to somewhere else on the page.
  const old = useRef<Slot[]>([]); useLayoutEffect(() => { const was = old.current.find((o) => o.key === lit.current); old.current = cells; if (!TV || !was || cells.some((o) => o.key === was.key)) return; const t = holds(c.id); if (t === null) return; mine.current(t)?.requestTVFocus?.(); });
  return <View collapsable={false} scrollSnapAlign="center" style={{ height: ROW, flexDirection: 'row' }}>
    <Tap focusable={!TV} disabled={TV} onPress={() => onPlay(c)} onLongPress={() => onInfo(c)} accessibilityLabel={`${c.name}, channel ${c.num}`} style={[st.row, { width: COL, gap: 9, paddingRight: 8 }]}>{TV && <View><Logo id={c.id} name={c.name} has={c.logo} w={50} />{on && <View pointerEvents="none" style={{ position: 'absolute', left: 0, top: 0, right: 0, bottom: 0, borderRadius: C.r(7), borderWidth: 2, borderColor: C.main }} />}</View>}<View style={{ flex: 1 }}><T w={600} s={12.5} numberOfLines={2}>{c.name}</T><T soft s={11.5}>{c.num}{c.quality ? ` ${c.quality}` : ''}{fav ? <T s={11.5} c={C.live}> ♥</T> : null}</T></View></Tap>
    <View style={{ flex: 1, overflow: 'hidden' }}><Animated.View style={[{ height: ROW }, slide]}>{cells.map(({ key, a, b, p, left, width }) => {
      if (width < 3) return null; const airing = !!p && p[1] <= now && p[2] > now;
      return <Cell key={key} id={key} p={p} left={left} width={width} tuck={left < anchor ? Math.max(0, Math.min(anchor - left, width - 44)) : 0} airing={airing} white={on && airing} rec={!!p && recorded.has(`${c.id}:${p[1]}`)} when={!p ? '' : airing ? `${span(p[2] - now)} left` : time(p[1])} none={p || missing.length ? '' : c.guide ? 'Nothing listed' : 'No schedule'} genre={c.genre} name={c.name} first={focus && a <= now && b > now && (!!p || !missing.length)} did={did} hold={hold} />;
    })}</Animated.View></View>
  </View>;
}, (a, b) => a.c === b.c && a.on === b.on && a.fav === b.fav && a.recorded === b.recorded && a.from === b.from && a.to === b.to && a.t0 === b.t0 && a.now === b.now && a.anchor === b.anchor && a.focus === b.focus && a.follow === b.follow && a.onPlay === b.onPlay && a.onInfo === b.onInfo && a.onCell === b.onCell);
/** One programme. Everything it shows comes in as plain values, so the ticking of the clock and the sliding of the times leave most of them alone. */
const Cell = memo(function Cell({ id, p, left, width, tuck, airing, white, rec, when, none, genre, name, first, did, hold }: { id: string; p?: ShowRow; left: number; width: number; /** How far the title has to move to stay in sight */ tuck: number; airing: boolean; white: boolean; rec: boolean; when: string; /** What it says without a programme */ none: string; genre: string; name: string; first: boolean; did: Did; hold: (id: string, n: Node) => void }) {
  const C = useC(), tag = p && width > 92 ? tagOf(p) : '', back = white ? C.main : !p ? null : C.style.guide ? genreHex(p[5] || genre) ?? C.lift : airing ? C.lift : C.raise;
  return <Tap ref={useCallback((n: Node) => hold(id, n), [id, hold])} first={first} ring="in" inner={white ? C.onMain : undefined} accessibilityLabel={p ? `${p[3]}, ${tagOf(p) ? `${tagOf(p)}, ` : ''}${time(p[1])}, ${name}` : `${name}, nothing listed`} onFocus={() => did('focus', id)} onBlur={() => did('blur', id)} onPress={() => did('press', id)} onLongPress={() => did('hold', id)} style={{ position: 'absolute', left, width, top: 1.5, bottom: 1.5, borderRadius: C.r(7), overflow: 'hidden', justifyContent: 'center', paddingLeft: 10 + tuck, paddingRight: 8, backgroundColor: back ?? '#ffffff09' }}>
    {width > 34 && (p ? <><View style={[st.row, { gap: 5 }]}>{rec && <View style={{ width: 7, height: 7, borderRadius: 9, backgroundColor: C.live }} />}<T w={airing ? 700 : 600} s={13.5} numberOfLines={1} c={white ? C.onMain : C.text} style={{ flexShrink: 1 }}>{p[3]}</T></View><View style={[st.row, { gap: 6 }]}>{!!tag && <View style={{ borderRadius: C.r(4), paddingHorizontal: 4.5, height: 14, justifyContent: 'center', backgroundColor: tag === 'Live' ? C.live : white ? '#00000024' : '#ffffff24' }}><T w={700} s={9.5} c={tag === 'Live' ? C.onLive : white ? C.onMain : C.text} style={{ lineHeight: 13, letterSpacing: 0.3 }}>{tag.toUpperCase()}</T></View>}<T s={12} numberOfLines={1} c={white ? C.lift : '#ffffffc4'} style={{ flexShrink: 1 }}>{when}{p[4] && width > 190 ? ` · ${p[4]}` : ''}</T></View></> : none ? <T s={12.5} soft numberOfLines={1}>{none}</T> : null)}
  </Tap>;
});
export const Guide = TvGuide ? Native : Drawn;
export type { SharedValue };
