import { createContext, useCallback, useContext, useEffect, useRef, useState, type ReactNode } from 'react';
import { Animated, FlatList, PanResponder, TVFocusGuideView, View, type ViewProps } from 'react-native';
import { router, useFocusEffect, useLocalSearchParams } from 'expo-router';
import { useSafeAreaInsets } from 'react-native-safe-area-context';
import { hueOf, nextLine, span, useAct, usePlaylist, type PlaylistPage, type QueueItem } from '@mako/core';
import { Art, attempt, Bar, BoneRows, Btn, Failed, Icon, Line, Middle, PAD, Sheet, st, STEPS, T, Tap, Tint, Title, TV, useC } from '../../kit.tsx';
import { Mosaic, Naming, Sure, told, useShuffle } from '../../menu.tsx';

const ART = TV ? 128 : 112, ROW = ART * 0.5625 + 16;
export default function Page() {
  const id = Number(useLocalSearchParams<{ id: string }>().id), q = usePlaylist(id), act = useAct(), safe = useSafeAreaInsets();
  useFocusEffect(useCallback(() => { void act.fresh('playlist'); }, []));
  if (q.data) return <Tint hue={hueOf(q.data.name)}><Whole key={id} p={q.data} /></Tint>;
  return q.error ? <Failed error={q.error} retry={() => void q.refetch()} /> : <View style={{ flex: 1, paddingTop: safe.top + (TV ? 28 : 6) }}><Title name="" /><BoneRows /></View>;
}
/** The row that is being dragged lies over the others. */
const Held = createContext<number | null>(null);
const Cell = ({ item, index, style, ...p }: ViewProps & { item: QueueItem; index: number }) => { const held = useContext(Held); return <View {...p} style={[style, held === item.entry && { zIndex: 2 }]} />; };
type Node = { requestTVFocus?: () => void };

function Whole({ p }: { p: PlaylistPage }) {
  const C = useC(), act = useAct(), mix = useShuffle(), safe = useSafeAreaInsets(), [sheet, setSheet] = useState<'more' | 'name' | 'drop' | null>(null), [open, setOpen] = useState<QueueItem | null>(null), [list, setList] = useState(p.items), [drag, setDrag] = useState<{ from: number; to: number } | null>(null), rows = useRef(new Map<number, Node>());
  useEffect(() => { setList(p.items); }, [p.items]);
  const n = p.next, begun = list.some((x) => x.watched || x.progress), art = [...new Set(p.items.flatMap((x) => x.poster ?? []))], at = open ? list.findIndex((x) => x.entry === open.entry) : -1, sorts = p.mine && list.length > 1, play = (x: QueueItem) => router.push(`/watch/${x.kind}/${x.id}?queue=p${p.id}` as '/');
  const move = (from: number, to: number) => { if (from === to || !list[to]) return; const l = [...list]; l.splice(to, 0, ...l.splice(from, 1)); setList(l); attempt(act.orderList(p.id, l.map((x) => x.entry))); };
  // Moving a row takes the remote away from it, so it gets it back when the menu closes.
  const shut = (id = open?.entry) => { setOpen(null); if (TV && id !== undefined) setTimeout(() => rows.current.get(id)?.requestTVFocus?.(), 120); };
  const head = <View collapsable={false} scrollSnapAlign="start" style={{ paddingHorizontal: PAD, paddingBottom: 14, flexDirection: 'row', gap: TV ? 24 : 16, alignItems: 'center', flexWrap: 'wrap' }}>
    <Mosaic art={art} size={TV ? 148 : 112} radius={14} />
    <View style={{ flex: 1 }}><T w={600} s={13} soft>{p.mine ? (p.shared ? 'Shared with everyone here' : 'Playlist') : `Playlist by ${p.by}`}</T><T w={800} s={TV ? 34 : 27} numberOfLines={2} style={{ marginTop: 3 }}>{p.name}</T><T w={500} s={14} soft style={{ marginTop: 5 }}>{told(p)}</T>{TV && acts()}</View>
    {!TV && <View style={{ width: '100%' }}>{acts()}</View>}
  </View>;
  function acts() { return <TVFocusGuideView autoFocus style={[st.row, { gap: 9, marginTop: TV ? 16 : 0, flexWrap: 'wrap' }]}>
    {n && <Btn main first icon="play" label={begun && n.entry !== list[0]?.entry ? 'Carry on' : 'Play'} onPress={() => play(n)} />}
    {list.length > 1 && <Btn icon="shuffle" label="Shuffle" onPress={() => mix(`p${p.id}`)} />}
    {list.length > 1 && begun && <Btn icon="replay" label="From the start" onPress={() => mix(`p${p.id}`, true)} />}
    {p.mine && <Btn first={!n} icon="more" accessibilityLabel="More" onPress={() => setSheet('more')} />}
  </TVFocusGuideView>; }
  return <View style={{ flex: 1, paddingTop: safe.top + (TV ? 28 : 6) }}>{!TV && <Title name="" />}
    <Held.Provider value={drag ? list[drag.from]?.entry ?? null : null}><FlatList {...STEPS} snapToItemPadding={24} data={list} scrollEnabled={!drag} extraData={drag} CellRendererComponent={TV ? undefined : Cell} keyExtractor={(x) => String(x.entry)} ListHeaderComponent={head} showsVerticalScrollIndicator={false} contentContainerStyle={{ flexGrow: 1, paddingBottom: safe.bottom + 40 }} initialNumToRender={10} windowSize={9}
      ListEmptyComponent={<Middle title="Nothing in it yet" text={p.mine ? `Hold ${TV ? 'OK' : 'your finger'} on any movie, show or episode and choose Add to a playlist.` : 'Whoever made it has not added anything, or nothing you may watch.'} />}
      renderItem={({ item: x, index: i }) => <Slot drag={drag} i={i} grip={sorts && !TV ? { len: list.length, set: setDrag, drop: move } : undefined}>{(grip) => <Tap ref={(r: Node | null) => { if (r) rows.current.set(x.entry, r); else rows.current.delete(x.entry); }} scrollSnapAlign="center" onPress={() => play(x)} onLongPress={() => setOpen(x)} lit={{ backgroundColor: C.glassUp }} accessibilityLabel={`${x.title}${x.kind === 'episode' ? `, ${nextLine(x)}` : ''}`} style={[st.row, { height: ROW, gap: 14, padding: 8, marginHorizontal: PAD - 8, borderRadius: C.r(14), backgroundColor: drag?.from === i ? C.lift : 'transparent' }]}>
        {grip}<Art title={x.title} src={x.kind === 'movie' ? x.backdrop : x.still} wide width={ART}>{x.watched && <View style={[st.badge, { backgroundColor: '#0d1424d8' }]}><Icon n="check" size={14} /></View>}{x.progress ? <Bar at={x.progress} style={st.under} /> : null}</Art>
        <View style={{ flex: 1 }}><T w={600} s={15.5} numberOfLines={1}>{x.title}</T><T soft s={13} numberOfLines={TV ? 1 : 2} style={{ marginTop: 2 }}>{[x.kind === 'movie' ? x.year : nextLine({ ...x, title: undefined }), x.runtime ? span(x.runtime * 60) : ''].filter(Boolean).join(' · ')}</T></View>
        {!TV && <Tap onPress={() => setOpen(x)} accessibilityLabel={`Options for ${x.name || x.title}`} style={{ width: 44, height: 44, marginRight: -6, alignItems: 'center', justifyContent: 'center' }}><Icon n="more" color={C.soft} /></Tap>}</Tap>}</Slot>} /></Held.Provider>
    {open && <Sheet title={open.kind === 'movie' ? open.title : nextLine({ ...open, title: undefined })} onClose={() => shut()}><Line first icon="play" label={open.progress ? 'Resume' : 'Play'} onPress={() => { setOpen(null); play(open); }} /><Line icon={open.kind === 'movie' ? 'film' : 'shows'} label={open.kind === 'movie' ? 'Details' : 'Go to the show'} onPress={() => { setOpen(null); router.push(`/title/${open.titleId}`); }} />
      {/* On a TV both stay: a line that went away at the end of the list would hand the remote to Play. */}
      {sorts && (TV || at > 0) && <Line icon="up" label="Move up" hint={at ? `Number ${at + 1} of ${list.length}` : 'It is the first one'} onPress={() => move(at, at - 1)} />}{sorts && (TV || at < list.length - 1) && <Line icon="down" label="Move down" hint={at === list.length - 1 ? 'It is the last one' : at && !TV ? undefined : `Number ${at + 1} of ${list.length}`} onPress={() => move(at, at + 1)} />}
      {p.mine && <Line icon="trash" label="Remove from this playlist" onPress={() => { shut((list[at + 1] ?? list[at - 1])?.entry); attempt(act.takeOut(p.id, open.entry), 'Removed'); }} />}</Sheet>}
    <Sheet open={sheet === 'more'} title={p.name} onClose={() => setSheet(null)}><Line first icon="pencil" label="Rename" onPress={() => setSheet('name')} /><Line icon={p.shared ? 'lock' : 'people'} label={p.shared ? 'Keep it to myself' : 'Share with everyone here'} hint={p.shared ? 'Everyone on this server sees it now' : 'They can play it, but not change it'} onPress={() => { setSheet(null); attempt(act.editList(p.id, { shared: !p.shared }), p.shared ? 'Only you see it now' : 'Everyone on this server sees it now'); }} /><Line icon="trash" label="Delete" onPress={() => setSheet('drop')} /></Sheet>
    {sheet === 'name' && <Sheet title="Rename playlist" onClose={() => setSheet(null)}><Naming start={p.name} yes="Save" run={async (name) => { await act.editList(p.id, { name }); setSheet(null); }} /></Sheet>}
    {sheet === 'drop' && <Sure title={`Delete ${p.name}?`} text="Only the playlist goes away. Everything in it stays on the server." yes="Delete" onClose={() => setSheet(null)} run={() => attempt(act.dropList(p.id).then(() => (router.canGoBack() ? router.back() : router.replace('/playlists'))), 'Playlist deleted')} />}
  </View>;
}
interface Grip { len: number; set: (d: { from: number; to: number } | null) => void; drop: (from: number, to: number) => void }
/** One place in the list. While a row is dragged it follows the finger, and the others make room. */
function Slot({ drag, i, grip, children }: { drag: { from: number; to: number } | null; i: number; grip?: Grip; children: (grip: ReactNode) => ReactNode }) {
  const C = useC(), [y] = useState(() => new Animated.Value(0)), now = useRef({ i, grip }), to = useRef(i), by = !drag || drag.from === i ? 0 : i > drag.from && i <= drag.to ? -ROW : i < drag.from && i >= drag.to ? ROW : 0; now.current = { i, grip };
  useEffect(() => { if (drag?.from === i) return; if (drag) Animated.timing(y, { toValue: by, duration: 130, useNativeDriver: true }).start(); else { y.stopAnimation(); y.setValue(0); } }, [by, !drag]);
  const [pan] = useState(() => PanResponder.create({ onStartShouldSetPanResponder: () => true, onMoveShouldSetPanResponder: () => true, onPanResponderTerminationRequest: () => false,
    onPanResponderGrant: () => { const n = now.current; to.current = n.i; n.grip?.set({ from: n.i, to: n.i }); },
    onPanResponderMove: (_, g) => { const n = now.current; if (!n.grip) return; const dy = Math.max(-n.i * ROW, Math.min((n.grip.len - 1 - n.i) * ROW, g.dy)), t = n.i + Math.round(dy / ROW); y.setValue(dy); if (t !== to.current) { to.current = t; n.grip.set({ from: n.i, to: t }); } },
    onPanResponderRelease: () => { const n = now.current; n.grip?.drop(n.i, to.current); n.grip?.set(null); }, onPanResponderTerminate: () => now.current.grip?.set(null) }));
  return <Animated.View style={{ transform: [{ translateY: y }] }}>{children(grip && <View {...pan.panHandlers} accessibilityLabel="Drag to move" style={{ width: 34, height: 44, marginLeft: -6, marginRight: -8, alignItems: 'center', justifyContent: 'center' }}><Icon n="grip" color={C.soft} /></View>)}</Animated.View>;
}
