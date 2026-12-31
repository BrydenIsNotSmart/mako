import { useEffect, useMemo, useRef, useState, type ComponentRef } from 'react';
import { ActivityIndicator, FlatList, ScrollView, StyleSheet, TVFocusGuideView, useWindowDimensions, View } from 'react-native';
import { router } from 'expo-router';
import { LinearGradient } from 'expo-linear-gradient';
import { useSafeAreaInsets } from 'react-native-safe-area-context';
import { clock, lineAt, plural, SLEEPS, SOUND_QUALITIES, soundOf, span, useLyrics, useMusic, useMusicSecond, useMusicState, type Lyrics, type Queued, type Track } from '@mako/core';
import { cellOf, Held, Slot } from '../../drag.tsx';
import { Art, Btn, Chip, Icon, Late, Line, Middle, PAD, Pic, Sheet, Spin, st, STEPS, T, Tap, Tint, toast, TV, useC } from '../../kit.tsx';
import { Heart, openMusic, putSongs, SONG, SongRow, whereFrom } from '../../music.tsx';
import { useRemote } from '../../player.tsx';
import { Slide } from '../../remote.tsx';

type Panel = '' | 'queue' | 'lyrics';
export default function Now() {
  const m = useMusic(), s = useMusicState(), t = s.queue[s.index]?.track, safe = useSafeAreaInsets(), { width, height } = useWindowDimensions(), wide = TV || width > height && width > 560, [panel, setPanel] = useState<Panel>(TV ? 'queue' : ''), [sheet, setSheet] = useState<'sleep' | 'sound' | null>(null);
  const close = () => (router.canGoBack() ? router.back() : router.replace('/music'));
  useEffect(() => { if (t) return; const x = setTimeout(close, 400); return () => clearTimeout(x); }, [!t]);
  if (!t) return <Middle busy />;
  const from = whereFrom(s.from), art = wide ? Math.min(height - (TV ? 322 : 150 + safe.top + safe.bottom), width * 0.38) : Math.min(width - 48, height - 400 - safe.top - safe.bottom), pick = (p: Panel) => setPanel(panel === p ? '' : p), side = wide ? panel || 'queue' : panel;
  const names = <View style={[st.row, { gap: 6 }]}><View style={{ flex: 1 }}><T w={800} s={TV ? 26 : 23} numberOfLines={1}>{t.title}</T><T w={500} s={15} soft numberOfLines={1} style={{ marginTop: 3 }}>{t.artist}{t.album ? ` · ${t.album}` : ''}</T></View>{!TV && <><Tap onPress={() => putSongs({ from: `track:${t.id}`, ids: [t.id], name: t.title })} accessibilityLabel="Add to a playlist" style={{ width: 40, height: 40, alignItems: 'center', justifyContent: 'center' }}><Icon n="plus" size={24} color="#ffffffcc" /></Tap><Heart kind="track" x={t} size={24} /></>}</View>;
  const cover = (n: number) => <View style={{ alignSelf: TV ? 'flex-start' : 'center', borderRadius: 14, shadowColor: '#000', elevation: 14 }}><Art key={t.albumId} title={t.album} src={t.cover} square width={n} radius={14} /></View>;
  const view = side === 'lyrics' ? <Words key={t.id} t={t} /> : <Queue />;
  const tabs = <View style={[st.row, { gap: 4, paddingBottom: 6 }]}>{([['queue', 'Up next'], ['lyrics', 'Lyrics']] as const).map(([k, n]) => <Chip key={k} label={n} on={side === k} onPress={() => setPanel(k)} />)}</View>;
  return <Tint hue={t.hue}><View style={{ flex: 1 }}><Back src={t.cover} />
    <View style={{ flex: 1, paddingTop: safe.top + (TV ? 30 : 6), paddingBottom: safe.bottom + (TV ? 26 : 10), paddingLeft: safe.left, paddingRight: safe.right }}>
      {!TV && <View style={[st.row, { height: 48, paddingHorizontal: 12 }]}><Tap onPress={close} hitSlop={6} accessibilityLabel="Close" style={HIT}><Icon n="down" size={26} /></Tap><Tap disabled={!from} onPress={() => from && router.replace(from as '/')} style={{ flex: 1, alignItems: 'center' }}>{!!s.title && <><T s={12} soft>Playing from</T><T w={600} s={14} numberOfLines={1}>{s.title}</T></>}</Tap><Tap onPress={() => openMusic({ kind: 'track', t, from: 'now' })} hitSlop={6} accessibilityLabel={`Options for ${t.title}`} style={HIT}><Icon n="more" size={24} /></Tap></View>}
      {wide ? <View style={{ flex: 1, flexDirection: 'row', gap: TV ? 44 : 28, paddingHorizontal: PAD }}>
        <View style={{ width: Math.max(art, TV ? 430 : 300), justifyContent: 'center', gap: TV ? 12 : 6 }}><View style={TV ? undefined : { alignItems: 'center' }}>{cover(Math.max(90, art))}</View>{TV && !!s.title && <T s={13} soft numberOfLines={1} style={{ marginBottom: -8 }}>Playing from {s.title}</T>}{names}<Where /><Keys t={t} />{!TV && <Foot panel={panel} pick={pick} open={setSheet} />}{TV && <TVFocusGuideView autoFocus style={[st.row, { gap: 8 }]}><Heart kind="track" x={t} /><Btn icon="plus" accessibilityLabel="Add to a playlist" onPress={() => putSongs({ from: `track:${t.id}`, ids: [t.id], name: t.title })} /><Btn icon="moon" on={s.sleep !== null} accessibilityLabel="Sleep timer" onPress={() => setSheet('sleep')} /><Btn icon="sliders" accessibilityLabel="Sound" onPress={() => setSheet('sound')} /><Btn icon="more" accessibilityLabel="More" onPress={() => openMusic({ kind: 'track', t, from: 'now' })} /></TVFocusGuideView>}</View>
        <View style={{ flex: 1 }}>{tabs}{view}</View>
      </View> : <View style={{ flex: 1 }}>
        {panel ? <View style={{ flex: 1, paddingHorizontal: 16, paddingTop: 4 }}>{tabs}{view}</View> : <View style={{ flex: 1, alignItems: 'center', justifyContent: 'center' }}>{cover(Math.max(120, art))}</View>}
        <View style={{ paddingHorizontal: 24, gap: 4, paddingTop: 12 }}>{names}<Where /><Keys t={t} /><Foot panel={panel} pick={pick} open={setSheet} /></View>
      </View>}
    </View>
    <Sleep open={sheet === 'sleep'} onClose={() => setSheet(null)} /><Sound t={t} open={sheet === 'sound'} onClose={() => setSheet(null)} />
  </View></Tint>;
}
const HIT = { width: 44, height: 44, alignItems: 'center', justifyContent: 'center' } as const;
/** The cover, blurred, over the whole page. */
const Back = ({ src }: { src: string | null }) => { const C = useC(); return <View pointerEvents="none" style={[StyleSheet.absoluteFill, { backgroundColor: C.bg }]}>{src && <Pic src={src} w={320} blurRadius={70} transition={600} style={[StyleSheet.absoluteFill, { opacity: 0.5 }]} />}<LinearGradient colors={[`${C.bg}66`, `${C.bg}a6`, `${C.bg}e0`]} style={StyleSheet.absoluteFill} /></View>; };
function Foot({ panel, pick, open }: { panel: Panel; pick: (p: Panel) => void; open: (s: 'sleep' | 'sound') => void }) {
  const C = useC(), asleep = useMusicState().sleep !== null, one = (n: 'lyrics' | 'queue' | 'moon' | 'sliders', label: string, on: boolean, go: () => void) => <Tap key={n} onPress={go} accessibilityLabel={label} accessibilityState={{ selected: on }} style={[HIT, { borderRadius: C.pill, backgroundColor: on ? C.glassUp : 'transparent' }]}><Icon n={n} size={22} color={on ? C.text : C.soft} /></Tap>;
  return <View style={[st.row, { justifyContent: 'space-between', paddingTop: 2 }]}>{one('lyrics', 'Lyrics', panel === 'lyrics', () => pick('lyrics'))}{one('moon', 'Sleep timer', asleep, () => open('sleep'))}{one('sliders', 'Sound', false, () => open('sound'))}{one('queue', 'Queue', panel === 'queue', () => pick('queue'))}</View>;
}
/** Where the song is. Fingers drag it; a remote moves it with left and right. */
function Where() {
  const C = useC(), m = useMusic(), second = useMusicSecond(), len = m.duration || 1, [f, setF] = useState(false), lit = useRef(false), [to, setTo] = useState<number | null>(null), aim = useRef<number | null>(null), wait = useRef<ReturnType<typeof setTimeout>>(undefined), at = to ?? second;
  // Presses add up, and the music moves once they stop.
  useRemote((k, n) => {
    if (!TV || !lit.current || k !== 'left' && k !== 'right') return;
    aim.current = Math.max(0, Math.min(len - 0.5, (aim.current ?? m.position) + (k === 'left' ? -10 : 10) * (n > 8 ? 3 : 1))); setTo(aim.current); clearTimeout(wait.current); wait.current = setTimeout(() => { m.seek(aim.current!); aim.current = null; setTo(null); }, 400);
  });
  const song = m.track?.id; useEffect(() => () => { clearTimeout(wait.current); aim.current = null; setTo(null); }, [song]);
  if (!TV) return <View><Slide at={at / len} go={(x) => m.seek(x * len)} label="Position in the song" text={(x) => clock(x * len)} /><View style={[st.row, { justifyContent: 'space-between', marginTop: -8 }]}><T soft s={12.5}>{clock(at)}</T><T soft s={12.5}>{clock(len)}</T></View></View>;
  return <TVFocusGuideView trapFocusLeft trapFocusRight style={[st.row, { gap: 12 }]}><T w={600} s={13} style={{ minWidth: 36 }}>{clock(at)}</T><Tap onFocus={() => { lit.current = true; setF(true); }} onBlur={() => { lit.current = false; setF(false); }} onPress={() => m.toggle()} accessibilityRole="adjustable" accessibilityLabel="Position in the song" accessibilityValue={{ text: clock(at) }} style={{ flex: 1, height: 26, justifyContent: 'center' }}><View style={{ height: f ? 7 : 5, borderRadius: 9, backgroundColor: '#ffffff2b' }}><View style={{ height: '100%', borderRadius: 9, width: `${Math.min(100, (at / len) * 100)}%`, backgroundColor: C.main }} />{f && <View style={{ position: 'absolute', left: `${Math.min(100, (at / len) * 100)}%`, marginLeft: -9, top: -5.5, width: 18, height: 18, borderRadius: 99, backgroundColor: '#fff' }} />}</View></Tap><T w={600} s={13} soft>{clock(len)}</T></TVFocusGuideView>;
}
function Keys({ t }: { t: Track }) {
  const C = useC(), m = useMusic(), s = useMusicState(), on = s.status === 'playing' || s.status === 'loading', big = TV ? 50 : 66;
  const key = (n: 'shuffle' | 'previous' | 'next' | 'repeat' | 'repeat1', label: string, go: () => void, lit?: boolean) => <Tap onPress={go} accessibilityLabel={label} accessibilityState={{ selected: lit }} lit={{ backgroundColor: C.main }} style={{ width: TV ? 44 : 52, height: TV ? 44 : 52, borderRadius: 99, alignItems: 'center', justifyContent: 'center' }}>{(f) => <><Icon n={n} size={n === 'previous' || n === 'next' ? (TV ? 24 : 30) : 22} color={f ? C.onMain : lit === false ? C.soft : C.text} />{lit && <View style={{ position: 'absolute', bottom: TV ? 4 : 7, width: 5, height: 5, borderRadius: 9, backgroundColor: f ? C.onMain : C.main }} />}</>}</Tap>;
  return <TVFocusGuideView autoFocus style={[st.row, { justifyContent: 'space-between' }, TV && { justifyContent: 'flex-start', gap: 12 }]}>
    {key('shuffle', s.shuffle ? 'Back to the usual order' : 'Shuffle', () => m.setShuffle(!s.shuffle), s.shuffle)}{key('previous', 'Previous song', () => m.previous())}
    <Tap key="play" first onPress={() => m.toggle()} ring accessibilityLabel={on ? `Pause ${t.title}` : `Play ${t.title}`} style={{ width: big, height: big, borderRadius: 999, backgroundColor: C.main, alignItems: 'center', justifyContent: 'center' }}><Icon n={on ? 'pause' : 'play'} size={big * 0.46} color={C.onMain} />{s.status === 'loading' && <Late ms={600}><ActivityIndicator size={big - 8} color={C.live} style={StyleSheet.absoluteFill} /></Late>}</Tap>
    {key('next', 'Next song', () => m.next())}{key(s.repeat === 'one' ? 'repeat1' : 'repeat', s.repeat === 'one' ? 'Repeating this song' : s.repeat === 'all' ? 'Repeating everything' : 'Repeat', () => m.cycleRepeat(), s.repeat !== 'off')}
  </TVFocusGuideView>;
}
const Cell = cellOf((q: Queued) => q.uid);
function Queue() {
  const C = useC(), m = useMusic(), s = useMusicState(), next = useMemo(() => s.queue.slice(s.index + 1, s.index + 201), [s.queue, s.index]), first = s.index + 1, rest = s.queue.length - first - next.length, [drag, setDrag] = useState<{ from: number; to: number } | null>(null), added = next.findIndex((q) => q.added), at = (q: Queued) => m.state.queue.findIndex((x) => x.uid === q.uid);
  const drop = (from: number, to: number) => m.move(first + from, first + to);
  return <Held.Provider value={drag ? next[drag.from]?.uid ?? null : null}><FlatList {...STEPS} style={{ flex: 1 }} data={next} extraData={drag} scrollEnabled={!drag} CellRendererComponent={TV ? undefined : Cell} keyExtractor={(q) => String(q.uid)} showsVerticalScrollIndicator={false} contentContainerStyle={{ paddingHorizontal: 8, paddingBottom: 20 }} initialNumToRender={10} windowSize={7}
    renderItem={({ item: q, index: i }) => { const out = () => m.remove(at(q)), row = (lead?: React.ReactNode) => <SongRow t={q.track} cover flush on="" lead={lead} play={() => m.jump(at(q))} menu={() => openMusic({ kind: 'track', t: q.track, from: 'queue', out, move: TV ? { up: i ? () => drop(i, i - 1) : undefined, down: i < next.length - 1 ? () => drop(i, i + 1) : undefined } : undefined })} end={TV ? <T soft s={13}>{clock(q.track.duration)}</T> : <Tap onPress={out} accessibilityLabel={`Remove ${q.track.title}`} style={{ width: 40, height: 44, marginRight: -6, alignItems: 'center', justifyContent: 'center' }}><Icon n="close" size={18} color={C.soft} /></Tap>} />;
      return <View style={{ borderRadius: C.r(10), backgroundColor: drag?.from === i ? C.lift : undefined }}>{i === added && !drag && <T soft s={12.5} style={{ paddingTop: 12, paddingBottom: 4 }}>Music like it</T>}{TV ? row() : <Slot high={SONG} drag={drag} i={i} grip={{ len: next.length, set: setDrag, drop }}>{row}</Slot>}</View>; }}
    ListEmptyComponent={<T soft style={{ paddingVertical: 18 }}>{s.more ? 'This is the last song. Mako goes on with music like it.' : 'This is the last song.'}</T>}
    ListFooterComponent={<View style={{ marginHorizontal: -12, paddingTop: 8 }}>{rest > 0 && <T soft s={13} style={{ paddingHorizontal: 12, paddingBottom: 8 }}>And {plural(rest, 'more song')}</T>}<Line icon="repeat" on={s.more} label="Keep the music going" hint="When the queue ends, songs like the last one follow" onPress={() => m.setMore(!s.more)} />{next.length > 0 && <Line icon="close" label="Clear what is next" onPress={() => m.clearNext()} />}</View>} /></Held.Provider>;
}
function useLine(l: Lyrics | undefined) { const m = useMusic(), [at, set] = useState(-1); useEffect(() => { const f = () => set(l ? lineAt(l, m.position) : -1); f(); return m.onClock(f); }, [m, l]); return at; }
function Words({ t }: { t: Track }) {
  const C = useC(), q = useLyrics(t.id), l = q.data, m = useMusic(), at = useLine(l), page = useRef<ComponentRef<typeof ScrollView>>(null), tops = useRef<number[]>([]), high = useRef(300), free = useRef(0), size = TV ? 22 : 21;
  // It follows the song, unless somebody scrolls by themselves.
  useEffect(() => { if (at >= 0 && Date.now() - free.current > 4000) page.current?.scrollTo({ y: Math.max(0, (tops.current[at] ?? 0) - high.current * 0.36), animated: true }); }, [at]);
  if (!l && !q.error) return <View style={{ paddingTop: 40, alignItems: 'center' }}><Late><Spin /></Late></View>;
  if (!l?.lines.length) return <T soft style={{ paddingVertical: 18, paddingHorizontal: 8 }}>There are no lyrics for this song.</T>;
  return <ScrollView {...STEPS} ref={page} onLayout={(e) => { high.current = e.nativeEvent.layout.height; }} onScrollBeginDrag={() => { free.current = Date.now(); }} onScrollEndDrag={() => { free.current = Date.now(); }} showsVerticalScrollIndicator={false} contentContainerStyle={{ paddingHorizontal: 8, paddingTop: 6, paddingBottom: 120 }}>
    {l.lines.map((x, i) => <View key={i} onLayout={(e) => { tops.current[i] = e.nativeEvent.layout.y; }}>{l.synced ? <Tap onPress={() => { free.current = 0; m.seek(x.at ?? 0); }} lit={{ backgroundColor: C.glassUp }} style={{ paddingVertical: 6, paddingHorizontal: 8, marginHorizontal: -8, borderRadius: C.r(8) }}><T w={700} s={size} c={i === at ? C.text : i < at ? '#ffffff70' : '#ffffff8c'}>{x.text || '♪'}</T></Tap> : <T w={500} s={17} style={{ paddingVertical: 3 }}>{x.text || ' '}</T>}</View>)}
    <T soft s={12.5} style={{ marginTop: 22 }}>Lyrics from {l.from}</T>
  </ScrollView>;
}
function Sleep({ open, onClose }: { open: boolean; onClose: () => void }) {
  const m = useMusic(), s = useMusicState(), left = typeof s.sleep === 'number' ? Math.max(1, Math.round((s.sleep - Date.now()) / 60_000)) : 0, set = (x: number | 'song' | null) => { onClose(); m.setSleep(x); if (typeof x === 'number') toast(`The music stops in ${x} min`); };
  return <Sheet open={open} title={left ? `Stops in ${left} min` : 'Stop the music'} onClose={onClose}>{SLEEPS.map((x, i) => <Line key={x} first={!i} icon="moon" label={`In ${span(x * 60)}`} onPress={() => set(x)} />)}<Line icon="music" label="After this song" on={s.sleep === 'song'} onPress={() => set('song')} />{s.sleep !== null && <Line icon="close" label="Turn the timer off" onPress={() => set(null)} />}</Sheet>;
}
function Sound({ t, open, onClose }: { t: Track; open: boolean; onClose: () => void }) {
  const m = useMusic(), [, again] = useState(0), on = (f: () => void) => () => { f(); again((n) => n + 1); };
  return <Sheet open={open} title="Sound" onClose={onClose}><T soft s={14} style={{ paddingHorizontal: 12, paddingBottom: 8 }}>{soundOf(t)}</T>{SOUND_QUALITIES.map(([k, n]) => <Line key={k} first={m.quality === k} on={m.quality === k} label={n} hint={k ? undefined : 'As it is on the server'} onPress={on(() => m.setQuality(k))} />)}<Line icon="volume" on={m.level} label="Same loudness for all songs" onPress={on(() => m.setLevel(!m.level))} /></Sheet>;
}
