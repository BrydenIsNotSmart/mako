import { useCallback, useRef, useState, type RefObject } from 'react';
import { FlatList, RefreshControl, ScrollView, TVFocusGuideView, useWindowDimensions, View } from 'react-native';
import { router, useFocusEffect } from 'expo-router';
import { discoverKinds, findKind, findWord, isMusic, useAct, useDebounced, useDiscover, useMe, useRequests, type Discover, type DiscoverKind, type Find, type Request } from '@mako/core';
import { Crown, CROWN, CrownArt, Header, Rail, WIDE } from '../../cards.tsx';
import { Asked, FindRail, FindWide, RequestSheet } from '../../discover.tsx';
import { Btn, Chip, Failed, Middle, PAD, STEPS, TV, useC, useCalm } from '../../kit.tsx';

const list = (row: string) => router.push(`/more/${encodeURIComponent(row)}`), key = (f: Find) => f.kind + f.id;
type Part = { id: string; title: string } & ({ type: 'chips' } | { type: 'asked'; items: Request[] } | { type: 'finds'; row: Discover['rows'][number]; wide: boolean });
export default function Screen() {
  const [kind, setKind] = useState<DiscoverKind | ''>(''), d = useDiscover(kind), r = useRequests(), me = useMe().data!, act = useAct(), { width } = useWindowDimensions(), [open, setOpen] = useState<Request | null>(null), [busy, setBusy] = useState(false), show = useRef<(f: Find) => void>(() => {}), calm = useCalm(), step = useCallback((f: Find) => calm(() => show.current(f)), []);
  useFocusEffect(useCallback(() => { void act.fresh('requests', 'me'); }, []));
  const going = r.data?.items.filter((x) => x.state === 'waiting' || x.state === 'approved') ?? [], big = TV ? WIDE : Math.min(330, width * 0.78), first = d.data?.rows[0]?.items[0];
  if (d.error && !d.data) return <><Header title="Discover" /><Failed error={d.error} retry={() => void d.refetch()} /></>;
  if (!d.data) return <><Header title="Discover" /><Middle busy /></>;
  const [top, ...rest] = d.data.rows, part = (row: Discover['rows'][number], wide: boolean): Part => ({ type: 'finds', id: `${kind}${row.id}`, title: row.title, row, wide });
  const parts: Part[] = [{ type: 'chips', id: 'chips', title: '' }, ...(top ? [part(top, !isMusic(top.items[0]?.kind))] : []), ...(going.length ? [{ type: 'asked' as const, id: 'asked', title: me.admin ? 'On the way' : 'Your requests', items: going }] : []), ...rest.map((x) => part(x, false))];
  return <View style={{ flex: 1 }}>
    {TV && first && <Spot key={kind} first={first} show={show} />}
    <Header title="Discover" />
    <FlatList {...STEPS} data={parts} removeClippedSubviews={false} keyExtractor={(p) => p.id} style={TV ? { marginTop: CROWN } : undefined} showsVerticalScrollIndicator={false} contentContainerStyle={{ paddingBottom: TV ? 260 : 30 }} initialNumToRender={4} maxToRenderPerBatch={TV ? 2 : 10} windowSize={7}
      refreshControl={TV ? undefined : <RefreshControl tintColor="#fff" refreshing={busy} onRefresh={() => { setBusy(true); void act.fresh('discover', 'requests').finally(() => setBusy(false)); }} />}
      renderItem={({ item: p }) => <View collapsable={false} scrollSnapAlign="start">
        {p.type === 'chips' ? <><TVFocusGuideView autoFocus style={{ flexDirection: 'row', alignItems: 'center', paddingHorizontal: PAD - 3, gap: 4, paddingVertical: 3 }}>{discoverKinds(d.data.kinds).map(([k, n]) => <Chip key={k} label={n} on={k === kind} onPress={() => setKind(k)} />)}<View style={{ flex: 1 }} /><Btn icon="list" label="Requests" onPress={() => router.push('/requests')} style={{ height: 34 }} /></TVFocusGuideView>
          {d.data.genres.length > 0 && <TVFocusGuideView autoFocus style={{ marginTop: 6 }}><ScrollView {...STEPS} horizontal showsHorizontalScrollIndicator={false} contentContainerStyle={{ gap: 3, paddingHorizontal: PAD - 3 }}>{d.data.genres.map((g) => <Chip key={g.row} label={g.name} on={false} onPress={() => list(g.row)} />)}</ScrollView></TVFocusGuideView>}</>
          : p.type === 'asked' ? <Rail title={p.title} data={p.items} width={260} high={87} id={(x) => x.id} more={() => router.push('/requests')} render={(x) => <Asked r={x} width={260} onPress={() => setOpen(x)} />} />
            : p.wide ? <Rail title={p.title} data={p.row.items} width={big} id={key} more={p.row.more ? () => list(p.row.id) : undefined} render={(f) => <FindWide f={f} width={big} onFocus={step} />} /> : <FindRail title={p.title} items={p.row.items} more={p.row.more ? () => list(p.row.id) : undefined} onFocus={step} />}
      </View>} />
    {!d.data.rows.length && <Middle title="Nothing to discover" text="There is nothing suitable for this account right now." />}
    <RequestSheet r={open} onClose={() => setOpen(null)} />
  </View>;
}
/** The TV top: whatever the remote is on. Only this changes with each press. */
function Spot({ first, show }: { first: Find; show: RefObject<(f: Find) => void> }) {
  const [f, set] = useState(first); show.current = set;
  const C = useC(), slow = useDebounced(f, 160);
  return <><CrownArt src={slow.backdrop ?? (isMusic(slow.kind) ? slow.poster : null)} />
    <Crown title={f.title} line={[findKind(f), f.kind === 'album' ? f.artist : f.year, f.genres.slice(0, 2).join(', '), f.rating ? `${f.rating.toFixed(1)} out of 10` : '', findWord(f)].filter(Boolean).join('   ')} text={f.overview} /></>;
}
