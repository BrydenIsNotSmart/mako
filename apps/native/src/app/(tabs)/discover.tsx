import { useCallback, useRef, useState, type RefObject } from 'react';
import { FlatList, RefreshControl, ScrollView, StyleSheet, TVFocusGuideView, useWindowDimensions, View } from 'react-native';
import { router, useFocusEffect } from 'expo-router';
import { LinearGradient } from 'expo-linear-gradient';
import { findWord, useAct, useDebounced, useDiscover, useMe, useRequests, type Discover, type Find, type Kind, type Request } from '@mako/core';
import { Header, POSTER, Rail, WIDE } from '../../cards.tsx';
import { Asked, FindPoster, FindWide, RequestSheet } from '../../discover.tsx';
import { Btn, Chip, Failed, Middle, PAD, Pic, STEPS, T, TV, useC } from '../../kit.tsx';

const KINDS: [Kind | '', string][] = [['', 'All'], ['movie', 'Movies'], ['show', 'TV shows']], list = (row: string) => router.push(`/more/${encodeURIComponent(row)}`), key = (f: Find) => f.kind + f.id;
type Part = { id: string; title: string } & ({ type: 'chips' } | { type: 'asked'; items: Request[] } | { type: 'finds'; row: Discover['rows'][number]; wide: boolean });
export default function Screen() {
  const [kind, setKind] = useState<Kind | ''>(''), d = useDiscover(kind), r = useRequests(), me = useMe().data!, act = useAct(), { width } = useWindowDimensions(), [open, setOpen] = useState<Request | null>(null), [busy, setBusy] = useState(false), show = useRef<(f: Find) => void>(() => {});
  useFocusEffect(useCallback(() => { void act.fresh('requests', 'me'); }, []));
  const going = r.data?.items.filter((x) => x.state === 'waiting' || x.state === 'approved') ?? [], big = TV ? WIDE : Math.min(330, width * 0.78), first = d.data?.rows[0]?.items[0];
  if (d.error && !d.data) return <><Header title="Discover" /><Failed error={d.error} retry={() => void d.refetch()} /></>;
  if (!d.data) return <><Header title="Discover" /><Middle busy /></>;
  const [top, ...rest] = d.data.rows, part = (row: Discover['rows'][number], wide: boolean): Part => ({ type: 'finds', id: `${kind}${row.id}`, title: row.title, row, wide });
  const parts: Part[] = [{ type: 'chips', id: 'chips', title: '' }, ...(top ? [part(top, true)] : []), ...(going.length ? [{ type: 'asked' as const, id: 'asked', title: me.admin ? 'On the way' : 'Your requests', items: going }] : []), ...rest.map((x) => part(x, false))];
  return <View style={{ flex: 1 }}>
    {TV && first && <Spot key={kind} first={first} show={show} />}
    <Header title="Discover" />
    <FlatList {...STEPS} data={parts} removeClippedSubviews={false} keyExtractor={(p) => p.id} style={TV ? { marginTop: 160 } : undefined} showsVerticalScrollIndicator={false} contentContainerStyle={{ paddingBottom: TV ? 260 : 30 }} initialNumToRender={4} windowSize={7}
      refreshControl={TV ? undefined : <RefreshControl tintColor="#fff" refreshing={busy} onRefresh={() => { setBusy(true); void act.fresh('discover', 'requests').finally(() => setBusy(false)); }} />}
      renderItem={({ item: p }) => <View collapsable={false} scrollSnapAlign="start">
        {p.type === 'chips' ? <><TVFocusGuideView autoFocus style={{ flexDirection: 'row', alignItems: 'center', paddingHorizontal: PAD - 3, gap: 4, paddingVertical: 3 }}>{KINDS.map(([k, n]) => <Chip key={k} label={n} on={k === kind} onPress={() => setKind(k)} />)}<View style={{ flex: 1 }} /><Btn icon="list" label="Requests" onPress={() => router.push('/requests')} style={{ height: 34 }} /></TVFocusGuideView>
          {d.data.genres.length > 0 && <TVFocusGuideView autoFocus style={{ marginTop: 6 }}><ScrollView {...STEPS} horizontal showsHorizontalScrollIndicator={false} contentContainerStyle={{ gap: 3, paddingHorizontal: PAD - 3 }}>{d.data.genres.map((g) => <Chip key={g.row} label={g.name} on={false} onPress={() => list(g.row)} />)}</ScrollView></TVFocusGuideView>}</>
          : p.type === 'asked' ? <Rail title={p.title} data={p.items} width={260} high={87} id={(x) => x.id} more={() => router.push('/requests')} render={(x) => <Asked r={x} width={260} onPress={() => setOpen(x)} />} />
            : <Rail title={p.title} data={p.row.items} width={p.wide ? big : POSTER} id={key} more={p.row.more ? () => list(p.row.id) : undefined} render={(f) => (p.wide ? <FindWide f={f} width={big} onFocus={() => show.current(f)} /> : <FindPoster f={f} onFocus={() => show.current(f)} />)} />}
      </View>} />
    {!d.data.rows.length && <Middle title="Nothing to discover" text="There is nothing suitable for this account right now." />}
    <RequestSheet r={open} onClose={() => setOpen(null)} />
  </View>;
}
/** The TV top: whatever the remote is on. Only this changes with each press. */
function Spot({ first, show }: { first: Find; show: RefObject<(f: Find) => void> }) {
  const [f, set] = useState(first); show.current = set;
  const C = useC(), slow = useDebounced(f, 160);
  return <><View style={{ position: 'absolute', right: 0, top: -62, width: 640, height: 360 }}>{slow.backdrop && <Pic src={slow.backdrop} w={1280} style={StyleSheet.absoluteFill} transition={350} contentPosition="top" />}
    <LinearGradient colors={[C.bg, `${C.bg}b0`, `${C.bg}00`]} start={{ x: 0, y: 0 }} end={{ x: 0.8, y: 0 }} style={StyleSheet.absoluteFill} /><LinearGradient colors={[`${C.bg}00`, C.bg]} start={{ x: 0, y: 0.35 }} end={{ x: 0, y: 0.94 }} style={StyleSheet.absoluteFill} /></View>
    <View style={{ position: 'absolute', left: PAD, top: 8, width: 500, height: 150 }}><T w={800} s={32} numberOfLines={2}>{f.title}</T><T w={500} s={14} soft style={{ marginTop: 6 }} numberOfLines={1}>{[f.kind === 'movie' ? 'Movie' : 'Show', f.year, f.genres.slice(0, 2).join(', '), f.rating ? `${f.rating.toFixed(1)} out of 10` : '', findWord(f)].filter(Boolean).join('   ')}</T><T soft s={14} numberOfLines={3} style={{ marginTop: 8 }}>{f.overview}</T></View></>;
}
