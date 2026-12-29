import { useMemo } from 'react';
import { FlatList, useWindowDimensions, View } from 'react-native';
import { router, useLocalSearchParams } from 'expo-router';
import { useSafeAreaInsets } from 'react-native-safe-area-context';
import { useFindList } from '@mako/core';
import { GRID } from '../../cards.tsx';
import { FindPoster, findSize } from '../../discover.tsx';
import { Failed, Icon, Middle, PAD, st, STEPS, T, Tap, TV } from '../../kit.tsx';

export default function More() {
  const { row } = useLocalSearchParams<{ row: string }>(), r = useFindList(row), safe = useSafeAreaInsets(), { width } = useWindowDimensions(), gap = 14, kind = r.data?.pages[0].items[0]?.kind, cols = TV ? (kind === 'album' ? 6 : 7) : Math.max(kind === 'album' ? 2 : 3, Math.floor((width - PAD * 2 + gap) / (findSize(kind) + gap))), w = Math.floor((width - PAD * 2 - gap * (cols - 1)) / cols);
  const items = useMemo(() => { const seen = new Set<string>(); return r.data?.pages.flatMap((p) => p.items).filter((f) => { const k = f.kind + f.id; return !seen.has(k) && seen.add(k); }) ?? []; }, [r.data]);
  if (r.error && !r.data) return <Failed error={r.error} retry={() => void r.refetch()} />;
  if (!r.data) return <Middle busy />;
  const next = () => { if (r.hasNextPage && !r.isFetchingNextPage) void r.fetchNextPage(); };
  return <View style={{ flex: 1, paddingTop: safe.top + (TV ? 28 : 10) }}>
    <View style={[st.row, { paddingHorizontal: PAD, gap: 14, paddingBottom: 6 }]}>{!TV && <Tap onPress={() => router.back()} hitSlop={10} accessibilityLabel="Back"><Icon n="left" size={26} /></Tap>}<T w={800} s={TV ? 24 : 28}>{r.data.pages[0].title}</T></View>
    {items.length || r.hasNextPage ? <FlatList {...STEPS} {...GRID} snapToItemPadding={10} key={cols} data={items} numColumns={cols} keyExtractor={(f) => f.kind + f.id} columnWrapperStyle={{ gap }} contentContainerStyle={{ paddingHorizontal: PAD, paddingTop: TV ? 13 : 10, paddingBottom: safe.bottom + 40, gap: 18 }} renderItem={({ item, index }) => <FindPoster f={item} width={w} first={TV && index === 0} />} onEndReached={next} onEndReachedThreshold={1.5} initialNumToRender={21} windowSize={7} showsVerticalScrollIndicator={false} /> : <Middle title="Nothing here" text="Everything in this list is on the server already, or not for this account." />}
  </View>;
}
