import { useCallback, useMemo } from 'react';
import { FlatList, View } from 'react-native';
import { router, useFocusEffect } from 'expo-router';
import { useSafeAreaInsets } from 'react-native-safe-area-context';
import { day, midnight, span, time, useAct, useSeen, type Seen } from '@mako/core';
import { Art, Bar, BoneRows, Btn, Failed, Logo, Middle, PAD, st, STEPS, T, Tap, Title, TV, useC } from '../kit.tsx';

/** What this person watched, newest first, by day. */
export default function History() {
  const q = useSeen(), act = useAct(), C = useC(), safe = useSafeAreaInsets(), w = TV ? 46 : 48;
  useFocusEffect(useCallback(() => { void act.fresh('seen'); }, []));
  const rows = useMemo(() => { const out: (Seen & { head?: number })[] = []; let last = 0; for (const s of q.data?.pages.flatMap((p) => p.items) ?? []) { const d = midnight(s.ended); out.push(d === last ? s : { ...s, head: s.ended }); last = d; } return out; }, [q.data]);
  if (q.error && !q.data) return <Failed error={q.error} retry={() => void q.refetch()} />;
  const go = (s: Seen) => { if (s.titleId) router.push(`/title/${s.titleId}`); else if (s.kind === 'channel') router.dismissTo({ pathname: '/live', params: { ch: s.item } }); else router.dismissTo({ pathname: '/recordings', params: { tab: 'recordings' } }); };
  return <View style={{ flex: 1, paddingTop: safe.top + (TV ? 28 : 6) }}><Title name="History" />
    {!q.data ? <BoneRows w={w} /> : <FlatList {...STEPS} snapToItemPadding={24} data={rows} keyExtractor={(s) => String(s.id)} showsVerticalScrollIndicator={false} contentContainerStyle={{ flexGrow: 1, paddingBottom: safe.bottom + 30 }} initialNumToRender={12} windowSize={9} onEndReached={() => { if (q.hasNextPage && !q.isFetchingNextPage) void q.fetchNextPage(); }} onEndReachedThreshold={1.5}
      ListEmptyComponent={<Middle title="Nothing here yet" text="What you watch is kept here for you: movies, episodes, channels and recordings."><Btn main first label="Find something" onPress={() => router.dismissTo('/')} /></Middle>} ListFooterComponent={rows.length ? <T soft s={13} style={{ paddingHorizontal: PAD, paddingTop: 20 }}>Only you and the owner of this server can see this.</T> : undefined}
      renderItem={({ item: s, index: i }) => <View>{s.head && <T w={700} s={TV ? 16 : 17} style={{ paddingHorizontal: PAD, marginTop: i ? 20 : 6, marginBottom: 4 }}>{day(s.head)}</T>}
        <Tap first={TV && !i} scrollSnapAlign="center" onPress={() => go(s)} lit={{ backgroundColor: C.glassUp }} style={[st.row, { gap: 14, padding: 8, marginHorizontal: PAD - 8, borderRadius: C.r(14) }]}>{s.kind === 'channel' ? <Logo id={s.item} name={s.title} has w={w} /> : <Art title={s.title} src={s.art} width={w} radius={6} />}
          <View style={{ flex: 1 }}><T w={600} s={15.5} numberOfLines={1}>{s.title}</T><T soft s={13} numberOfLines={1}>{[s.sub, s.kind === 'channel' ? 'Live TV' : s.kind === 'recording' ? 'Recording' : ''].filter(Boolean).join(' · ') || 'Movie'}</T>{s.kind !== 'channel' && s.duration > 0 && s.secs / s.duration < 0.9 && <Bar at={s.secs / s.duration} style={{ marginTop: 7, maxWidth: 180 }} />}</View>
          <View style={{ alignItems: 'flex-end' }}><T w={600} s={13.5}>{span(s.secs)}</T><T soft s={12.5}>{TV ? `${time(s.ended)} · ${s.device}` : time(s.ended)}</T></View></Tap></View>} />}
  </View>;
}
