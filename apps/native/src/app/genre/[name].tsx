import { useMemo } from 'react';
import { FlatList, View } from 'react-native';
import { useLocalSearchParams } from 'expo-router';
import { useSafeAreaInsets } from 'react-native-safe-area-context';
import { plural, useTitles } from '@mako/core';
import { BoneGrid, GRID, Poster, useGrid } from '../../cards.tsx';
import { Failed, Middle, PAD, STEPS, T, Title, TV } from '../../kit.tsx';

/** Movies and shows of one genre together, the best first. */
export default function Genre() {
  const { name } = useLocalSearchParams<{ name: string }>(), r = useTitles({ kind: '', genre: name, sort: 'rating', unwatched: false }), safe = useSafeAreaInsets(), { gap, cols, w } = useGrid(), top = r.data?.pages[0], items = useMemo(() => { const seen = new Set<number>(); return r.data?.pages.flatMap((p) => p.items).filter((c) => !seen.has(c.id) && seen.add(c.id)) ?? []; }, [r.data]);
  if (r.error && !top) return <Failed error={r.error} retry={() => void r.refetch()} />;
  return <View style={{ flex: 1, paddingTop: safe.top + (TV ? 28 : 10) }}><Title name={name}>{top && <T soft s={14}>{plural(top.total, 'title')}</T>}</Title>
    {!top ? <BoneGrid /> : !items.length ? <Middle title="Nothing here" text="There is nothing of this kind on the server." /> : <FlatList {...STEPS} {...GRID} snapToItemPadding={10} key={cols} data={items} numColumns={cols} keyExtractor={(c) => String(c.id)} columnWrapperStyle={{ gap }} contentContainerStyle={{ paddingHorizontal: PAD, paddingTop: TV ? 13 : 10, paddingBottom: safe.bottom + 40, gap: 18 }} renderItem={({ item, index }) => <Poster c={item} width={w} first={TV && index === 0} />} onEndReached={() => { if (r.hasNextPage && !r.isFetchingNextPage) void r.fetchNextPage(); }} onEndReachedThreshold={1.5} initialNumToRender={TV ? 21 : 15} windowSize={TV ? 5 : 7} showsVerticalScrollIndicator={false} />}
  </View>;
}
