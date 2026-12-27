import { useMemo, useState } from 'react';
import { FlatList, ScrollView, TVFocusGuideView, useWindowDimensions, View } from 'react-native';
import { useMe, useTitles, type Kind } from '@mako/core';
import { useFilterRow } from './back.ts';
import { Header, Poster, POSTER } from './cards.tsx';
import { Btn, Chip, Failed, Group, Icon, Line, Middle, PAD, Sheet, st, STEPS, T, TV } from './kit.tsx';
import { prefs } from './store.ts';

const SORTS = [['title', 'By name'], ['added', 'Newest first'], ['year', 'By year'], ['rating', 'Best rated']] as const;
export function Library({ kind }: { kind: Kind | '' }) {
  const name = kind === 'movie' ? 'Movies' : kind === 'show' ? 'TV shows' : 'My list', me = useMe().data!, { width } = useWindowDimensions();
  const [genre, setGenre] = useState(''), [sort, setSort] = useState(() => prefs.get(`sort.${kind}`, 'title')), [unwatched, setUnwatched] = useState(false), [menu, setMenu] = useState(false), chip = useFilterRow();
  const r = useTitles({ kind, genre, sort, unwatched, list: !kind }), items = useMemo(() => r.data?.pages.flatMap((p) => p.items) ?? [], [r.data]), top = r.data?.pages[0];
  const gap = 14, cols = TV ? 7 : Math.max(3, Math.floor((width - PAD * 2 + gap) / (POSTER + gap))), w = Math.floor((width - PAD * 2 - gap * (cols - 1)) / cols);
  if (r.error && !top) return <Failed error={r.error} retry={() => void r.refetch()} />;
  const none = top && !items.length;
  return <View style={{ flex: 1 }}><Header title={name} />
    <TVFocusGuideView autoFocus trapFocusLeft trapFocusRight style={[st.row, { paddingLeft: TV ? PAD : PAD - 3, paddingRight: PAD, paddingBottom: 6, gap: 8 }]}>
      {TV && <T w={800} s={24} style={{ marginRight: 10 }}>{name}</T>}
      <ScrollView {...STEPS} horizontal showsHorizontalScrollIndicator={false} style={{ flex: 1 }} contentContainerStyle={{ gap: 3, padding: 3 }}><Chip {...chip(!genre)} label="All" on={!genre} onPress={() => setGenre('')} />{(items.length > 0 || genre || unwatched) && top?.genres.map((g) => <Chip {...chip(g === genre)} key={g} label={g} on={g === genre} onPress={() => setGenre(g === genre ? '' : g)} />)}</ScrollView>
      <Btn {...chip()} icon="sliders" onPress={() => setMenu(true)} accessibilityLabel="Sort and filter" on={unwatched} style={{ width: 38, height: 38, minWidth: 38 }} />
    </TVFocusGuideView>
    {!top ? <Middle busy /> : none ? <Middle title={genre || unwatched ? 'Nothing matches' : kind ? `No ${kind === 'movie' ? 'movies' : 'shows'} yet` : 'Your list is empty'} text={genre || unwatched ? undefined : kind ? (me.admin ? 'Add a folder in the web app and they will appear here.' : 'The owner of this server has not added any.') : 'Add a movie or show from its page, and it will be here on every device.'}>{(genre || unwatched) && <Btn label="Clear filters" onPress={() => { setGenre(''); setUnwatched(false); }} />}</Middle>
      : <FlatList {...STEPS} snapToItemPadding={10} key={cols} data={items} numColumns={cols} keyExtractor={(c) => String(c.id)} columnWrapperStyle={{ gap }} contentContainerStyle={{ paddingHorizontal: PAD, paddingTop: 10, paddingBottom: 40, gap: 18 }} renderItem={({ item, index }) => <Poster c={item} width={w} first={TV && !kind && index === 0} />} onEndReached={() => { if (r.hasNextPage && !r.isFetchingNextPage) void r.fetchNextPage(); }} onEndReachedThreshold={1.5} initialNumToRender={TV ? 21 : 15} windowSize={7} showsVerticalScrollIndicator={false} />}
    <Sheet open={menu} title="Sort and filter" onClose={() => setMenu(false)}>{SORTS.map(([v, n]) => <Line key={v} label={n} on={sort === v} onPress={() => { setSort(v); prefs.set(`sort.${kind}`, v); setMenu(false); }} />)}<Group title="Show" /><Line label="Everything" on={!unwatched} onPress={() => { setUnwatched(false); setMenu(false); }} /><Line label="Only unwatched" on={unwatched} onPress={() => { setUnwatched(true); setMenu(false); }} /></Sheet>
  </View>;
}
