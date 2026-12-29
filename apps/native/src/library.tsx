import { useMemo, useState } from 'react';
import { FlatList, ScrollView, TVFocusGuideView, View } from 'react-native';
import { router, useLocalSearchParams } from 'expo-router';
import { query, useApi, useMe, useShelf, useTitles, type Browse, type Kind, type Page } from '@mako/core';
import { toBrowse, useFilterRow } from './back.ts';
import { BoneGrid, GRID, Header, Poster, useGrid } from './cards.tsx';
import { attempt, Btn, Chip, Failed, Group, Line, Middle, PAD, Sheet, st, STEPS, T, toast, TV } from './kit.tsx';
import { prefs } from './store.ts';

const SORTS = [['title', 'By name'], ['added', 'Newest first'], ['year', 'By year'], ['rating', 'Best rated'], ['runtime', 'Shortest first'], ['random', 'Any order']] as const;
const SIZES = [['4k', '4K'], ['hd', 'HD'], ['sd', 'SD']] as const;
/** The page of a tab. `in` is the library it shows, for those who keep theirs separate, and another one starts over. */
export function LibraryTab({ kind }: { kind: Kind }) { const id = Number(useLocalSearchParams<{ in?: string }>().in) || 0; return <Library key={id} kind={kind} id={id} />; }
export function Library({ kind, id = 0 }: { kind: Kind | ''; id?: number }) {
  const shelf = useShelf(kind || 'movie', id), name = kind ? shelf.name : 'My list', me = useMe().data!, api = useApi(), able = me.findsSubs !== undefined;
  const [genre, setGenre] = useState(''), [sort, setSort] = useState(() => prefs.get(`sort.${kind}`, 'title')), [unwatched, setUnwatched] = useState(false), [decade, setDecade] = useState<number>(), [quality, setQuality] = useState<Browse['quality']>(''), [menu, setMenu] = useState(false), [busy, setBusy] = useState(false), chip = useFilterRow();
  const want = { kind, genre, sort, unwatched, decade, quality, list: !kind, library: shelf.library || undefined }, r = useTitles(want), items = useMemo(() => { const seen = new Set<number>(); return r.data?.pages.flatMap((p) => p.items).filter((c) => !seen.has(c.id) && seen.add(c.id)) ?? []; }, [r.data]), top = r.data?.pages[0], { gap, cols, w } = useGrid(), narrow = unwatched || !!decade || !!quality, clear = () => { setUnwatched(false); setDecade(undefined); setQuality(''); };
  /** One title out of everything that is shown now, for evenings when nobody can decide. */
  const surprise = () => { setBusy(true); attempt(api.get<Page>(`/titles${query({ ...want, sort: 'random', limit: 1 })}`).then((p) => { if (p.items[0]) router.push(`/title/${p.items[0].id}`); else toast('Nothing matches'); }).finally(() => setBusy(false))); };
  if (r.error && !top) return <Failed error={r.error} retry={() => void r.refetch()} />;
  const none = top && !items.length;
  return <View style={{ flex: 1 }}><Header title={name} back={kind ? toBrowse : undefined} />
    <TVFocusGuideView autoFocus trapFocusLeft trapFocusRight style={[st.row, { paddingLeft: TV ? PAD : PAD - 3, paddingRight: PAD, paddingBottom: 6, gap: 8 }]}>
      {TV && <T w={800} s={24} style={{ marginRight: 10 }}>{name}</T>}
      <ScrollView {...STEPS} horizontal showsHorizontalScrollIndicator={false} style={{ flex: 1 }} contentContainerStyle={{ gap: 3, padding: 3 }}><Chip {...chip(!genre)} label="All" on={!genre} onPress={() => setGenre('')} />{(items.length > 0 || genre || narrow) && top?.genres.map((g) => <Chip {...chip(g === genre)} key={g} label={g} on={g === genre} onPress={() => setGenre(g === genre ? '' : g)} />)}</ScrollView>
      {able && (top?.total ?? 0) > 1 && <Btn {...chip()} icon="shuffle" label={TV ? 'Surprise me' : undefined} accessibilityLabel="Surprise me" busy={busy} onPress={surprise} />}
      <Btn {...chip()} icon="filter" onPress={() => setMenu(true)} accessibilityLabel="Sort and filter" on={narrow} />
    </TVFocusGuideView>
    {!top ? <BoneGrid /> : none ? <Middle title={genre || narrow ? 'Nothing matches' : kind ? `No ${kind === 'movie' ? 'movies' : 'shows'} yet` : 'Your list is empty'} text={genre || narrow ? (unwatched && !genre && !decade && !quality ? 'You have watched everything here.' : 'Try fewer filters.') : kind ? (me.admin ? 'Add a folder in the web app and they will appear here.' : 'The owner of this server has not added any.') : 'Add a movie or show from its page, and it will be here on every device.'}>{(genre || narrow) && <Btn label="Clear filters" onPress={() => { setGenre(''); clear(); }} />}</Middle>
      : <FlatList {...STEPS} {...GRID} snapToItemPadding={10} key={cols} data={items} numColumns={cols} keyExtractor={(c) => String(c.id)} columnWrapperStyle={{ gap }} contentContainerStyle={{ paddingHorizontal: PAD, paddingTop: TV ? 13 : 10, paddingBottom: 40, gap: 18 }} renderItem={({ item, index }) => <Poster c={item} width={w} first={TV && !kind && index === 0} />} onEndReached={() => { if (r.hasNextPage && !r.isFetchingNextPage) void r.fetchNextPage(); }} onEndReachedThreshold={1.5} initialNumToRender={TV ? 21 : 15} windowSize={TV ? 5 : 7} showsVerticalScrollIndicator={false} />}
    <Sheet open={menu} title="Sort and filter" onClose={() => setMenu(false)}>{SORTS.filter(([v]) => (able || (v !== 'runtime' && v !== 'random')) && (v !== 'runtime' || kind === 'movie')).map(([v, n]) => <Line key={v} first={sort === v} label={n} on={sort === v} onPress={() => { setSort(v); if (v !== 'random') prefs.set(`sort.${kind}`, v); setMenu(false); }} />)}
      <Group title="Show" /><Line on={unwatched} label="Only not watched" onPress={() => setUnwatched(!unwatched)} />
      {!!top?.decades?.length && <><Group title="From the" /><Wraps>{top.decades.map((d) => <Chip key={d} label={`${d}s`} on={d === decade} onPress={() => setDecade(d === decade ? undefined : d)} />)}</Wraps></>}
      {able && kind === 'movie' && <><Group title="Picture" /><Wraps>{SIZES.map(([v, n]) => <Chip key={v} label={n} on={v === quality} onPress={() => setQuality(v === quality ? '' : v)} />)}</Wraps></>}
      {narrow && <Line icon="close" label="Clear these filters" onPress={() => { clear(); setMenu(false); }} />}</Sheet>
  </View>;
}
/** Chips over several lines. On a TV they are one stop on the way down, and left and right go through them. */
const Wraps = ({ children }: { children: React.ReactNode }) => <TVFocusGuideView autoFocus style={{ flexDirection: 'row', flexWrap: 'wrap', gap: 4, rowGap: TV ? 4 : 10, paddingHorizontal: 8, paddingVertical: 4 }}>{children}</TVFocusGuideView>;
