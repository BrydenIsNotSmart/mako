import { useCallback, useEffect, useRef, useState, type ComponentRef } from 'react';
import { FlatList, ScrollView, TVFocusGuideView, View } from 'react-native';
import { router, useFocusEffect, useLocalSearchParams } from 'expo-router';
import { plural, query, useApi, useMe, useMusic, useMusicAct, useMusicFront, useMusicLists, useMusicPages, useShelf, type Album, type Artist, type MusicBrowse, type MusicFront, type MusicPage, type Track } from '@mako/core';
import { toBrowse, useFilterRow } from '../../back.ts';
import { BoneGrid, Header, Rail, Ring, useGrid } from '../../cards.tsx';
import { attempt, Bone, BoneRail, BoneRows, Bones, Btn, Chip, Failed, Group, Icon, Line, Middle, PAD, Sheet, st, STEPS, T, Tap, toast, TV, useC } from '../../kit.tsx';
import { Naming } from '../../menu.tsx';
import { AlbumCard, ArtistCard, GenreTile, ListCard, MusicRail, SONG, SongRow, SQUARE, toNow, usePlay, useSongs } from '../../music.tsx';
import { prefs } from '../../store.ts';
import type { IconName } from '@mako/core';

const TABS = [['', 'For you'], ['albums', 'Albums'], ['artists', 'Artists'], ['tracks', 'Songs'], ['lists', 'Playlists'], ['genres', 'Genres']] as const;
type Tab = (typeof TABS)[number][0]; type What = 'albums' | 'artists' | 'tracks';
const SORTS: Record<What, [string, string][]> = { albums: [['title', 'By name'], ['artist', 'By artist'], ['added', 'Newest first'], ['year', 'By year'], ['played', 'Most played']], artists: [['title', 'By name'], ['added', 'Newest first'], ['played', 'Most played']], tracks: [['title', 'By name'], ['artist', 'By artist'], ['album', 'By album'], ['added', 'Newest first'], ['played', 'Most played'], ['duration', 'Shortest first']] };

/** `in` is the library it shows, for those who keep theirs separate, and another one starts over. */
export default function Page() { const id = Number(useLocalSearchParams<{ in?: string }>().in) || 0; return <Music key={id} id={id} />; }
function Music({ id }: { id: number }) {
  const me = useMe().data!, { library, name } = useShelf('music', id), front = useMusicFront(library), act = useMusicAct(), play = usePlay(), asked = useLocalSearchParams<{ tab?: Tab }>().tab, [tab, setTab] = useState<Tab>(asked ?? ''), chip = useFilterRow(), [menu, setMenu] = useState(false), [sorts, setSorts] = useState<Record<What, string>>(() => ({ albums: prefs.get('music.sort.albums', 'title'), artists: prefs.get('music.sort.artists', 'title'), tracks: prefs.get('music.sort.tracks', 'title') })), [liked, setLiked] = useState(false), [decade, setDecade] = useState<number>(), [genre, setGenre] = useState(''), [top, setTop] = useState<MusicPage<unknown>>();
  const row = useRef<ComponentRef<typeof ScrollView>>(null), spots = useRef<Partial<Record<Tab, number>>>({});
  // On a phone not all of them fit, so the chosen one comes to where its neighbors show too.
  useEffect(() => { if (!TV) row.current?.scrollTo({ x: Math.max(0, (spots.current[tab] ?? 0) - 90), animated: true }); }, [tab]);
  useFocusEffect(useCallback(() => { void act.fresh('front', 'lists'); }, []));
  if (front.error && !front.data) return <Failed error={front.error} retry={() => void front.refetch()} />;
  const f = front.data, what: What | null = tab === 'albums' || tab === 'artists' || tab === 'tracks' ? tab : null, narrow = liked || !!decade || !!genre, clear = () => { setLiked(false); setDecade(undefined); setGenre(''); }, want: MusicBrowse = { sort: what ? sorts[what] : undefined, genre: genre || undefined, liked: liked || undefined, decade, library: library || undefined };
  if (f && !f.counts.tracks) return <View style={{ flex: 1 }}><Header title={name} back={toBrowse} /><Middle title="No music yet" text={me.admin ? 'Add the folder where your music is kept in the web app, and it will appear here.' : 'The owner of this server has not added any.'} /></View>;
  return <View style={{ flex: 1 }}><Header title={name} back={toBrowse} />
    <TVFocusGuideView autoFocus trapFocusLeft trapFocusRight style={[st.row, { paddingLeft: TV ? PAD : PAD - 3, paddingRight: PAD, paddingBottom: 6, gap: 8, minHeight: TV ? undefined : 50 }]}>
      {TV && <T w={800} s={24} style={{ marginRight: 10 }}>{name}</T>}
      <ScrollView ref={row} {...STEPS} horizontal showsHorizontalScrollIndicator={false} style={{ flex: 1 }} contentContainerStyle={{ gap: 3, padding: 3 }}>{TABS.map(([k, n]) => <View key={k} onLayout={(e) => { spots.current[k] = e.nativeEvent.layout.x; }}><Chip {...chip(k === tab)} label={n} on={k === tab} onPress={() => { setTab(k); clear(); }} /></View>)}</ScrollView>
      {what ? <Btn {...chip()} icon="filter" accessibilityLabel="Sort and filter" on={narrow} onPress={() => setMenu(true)} /> : tab === '' && <Btn {...chip()} icon="shuffle" label={TV ? 'Shuffle all' : undefined} accessibilityLabel="Shuffle all" onPress={() => play(library ? `all@${library}` : 'all', { shuffle: true })} />}
    </TVFocusGuideView>
    {!f ? <Bones><BoneRail w={SQUARE} h={SQUARE} /><BoneRail w={SQUARE} h={SQUARE} /><Bone w={0} h={0} /></Bones> : tab === '' ? <ForYou f={f} open={setTab} lib={library} /> : what === 'tracks' ? <Songs key="tracks" want={want} learn={setTop} none={() => clear()} /> : what ? <Tiles key={what} what={what} want={want} learn={setTop} none={() => clear()} /> : tab === 'lists' ? <Lists /> : <Genres f={f} lib={library} />}
    {what && <Sheet open={menu} title="Sort and filter" onClose={() => setMenu(false)}>{SORTS[what].map(([v, n]) => <Line key={v} first={sorts[what] === v} on={sorts[what] === v} label={n} onPress={() => { prefs.set(`music.sort.${what}`, v); setSorts({ ...sorts, [what]: v }); setMenu(false); }} />)}
      <Group title="Show" /><Line on={liked} label="Only what I like" onPress={() => setLiked(!liked)} />
      {!!top?.decades?.length && <><Group title="From the" /><Wraps>{top.decades.map((d) => <Chip key={d} label={`${d}s`} on={d === decade} onPress={() => setDecade(d === decade ? undefined : d)} />)}</Wraps></>}
      {!!top?.genres?.length && <><Group title="Genre" /><Wraps>{top.genres.slice(0, 30).map((g) => <Chip key={g} label={g} on={g === genre} onPress={() => setGenre(g === genre ? '' : g)} />)}</Wraps></>}
      {narrow && <Line icon="close" label="Clear these filters" onPress={() => { clear(); setMenu(false); }} />}</Sheet>}
  </View>;
}
const Wraps = ({ children }: { children: React.ReactNode }) => <TVFocusGuideView autoFocus style={{ flexDirection: 'row', flexWrap: 'wrap', gap: 4, rowGap: TV ? 4 : 10, paddingHorizontal: 8, paddingVertical: 4 }}>{children}</TVFocusGuideView>;

function ForYou({ f, open, lib }: { f: MusicFront; lib: number; open: (t: Tab) => void }) {
  const w = TV ? 190 : 170;
  return <ScrollView {...STEPS} showsVerticalScrollIndicator={false} contentContainerStyle={{ paddingBottom: TV ? 60 : 30 }}>
    {f.rows.map((r) => <MusicRail key={r.id} r={r} more={r.id === 'new' ? () => open('albums') : r.id === 'artists' ? () => open('artists') : r.id === 'top' ? () => router.push('/music/songs/top') : undefined} />)}
    {f.genres.length > 1 && <Rail title="Genres" more={() => open('genres')} data={f.genres.slice(0, 20)} width={w} high={w / 2} id={(g) => g.name} render={(g) => <GenreTile g={g} width={w} lib={lib} />} />}
    <T soft s={13} style={{ paddingHorizontal: PAD, marginTop: 22 }}>{[plural(f.counts.artists, 'artist'), plural(f.counts.albums, 'album'), plural(f.counts.tracks, 'song')].join(' · ')}</T>
  </ScrollView>;
}
const Nothing = ({ liked, clear }: { liked?: boolean; clear: () => void }) => <Middle title="Nothing matches" text={liked ? 'Press the heart on what you like, and it is kept here.' : 'Try fewer filters.'}><Btn label="Clear filters" onPress={clear} /></Middle>;
export function Tiles({ what, want, learn, none, head }: { what: 'albums' | 'artists'; want: MusicBrowse; learn?: (p: MusicPage<unknown> | undefined) => void; none: () => void; head?: React.ReactElement }) {
  const q = useMusicPages<Album | Artist>(what, want), { gap, cols, w } = useGrid(); useLearn(q.top, learn);
  if (q.error && !q.top) return <Failed error={q.error} retry={() => void q.refetch()} />;
  if (!q.top) return <BoneGrid />;
  if (!q.items.length) return <Nothing liked={want.liked} clear={none} />;
  return <FlatList {...STEPS} snapToItemPadding={10} key={cols} data={q.items} numColumns={cols} keyExtractor={(c) => String(c.id)} ListHeaderComponent={head} columnWrapperStyle={{ gap, paddingHorizontal: PAD }} contentContainerStyle={{ paddingTop: TV ? 13 : 10, paddingBottom: 40, gap: 18 }} renderItem={({ item }) => ('title' in item ? <AlbumCard a={item} width={w} /> : <ArtistCard a={item} width={w} />)} onEndReached={() => { if (q.hasNextPage && !q.isFetchingNextPage) void q.fetchNextPage(); }} onEndReachedThreshold={1.5} initialNumToRender={TV ? 21 : 15} windowSize={7} showsVerticalScrollIndicator={false} />;
}
/** The filters come with the first part of a list. */
function useLearn(top: MusicPage<unknown> | undefined, learn?: (p: MusicPage<unknown> | undefined) => void) { const [had, set] = useState(top); if (had !== top) set(top); useFocusEffect(useCallback(() => { learn?.(top); }, [top])); }
function Songs({ want, learn, none }: { want: MusicBrowse; learn: (p: MusicPage<unknown> | undefined) => void; none: () => void }) {
  const api = useApi(), m = useMusic(), q = useMusicPages<Track>('tracks', want); useLearn(q.top, learn);
  // What comes after it in the list plays after it, also when that part is not here yet.
  const s = useSongs((t) => { const a = Math.max(0, q.items.indexOf(t) - 50); attempt(api.get<MusicPage<Track>>(`/music/tracks${query({ ...want, offset: a, limit: 500 })}`).then((p) => { const at = p.items.findIndex((x) => x.id === t.id); m.playList(at < 0 ? [t] : p.items, { at: Math.max(0, at), title: 'Songs', from: 'songs' }); if (TV) toNow(); })); });
  if (q.error && !q.top) return <Failed error={q.error} retry={() => void q.refetch()} />;
  if (!q.top) return <BoneRows w={48} />;
  if (!q.items.length) return <Nothing liked={want.liked} clear={none} />;
  return <FlatList {...STEPS} data={q.items} extraData={s.air} keyExtractor={(t) => String(t.id)} getItemLayout={(_, i) => ({ length: SONG, offset: SONG * i, index: i })} contentContainerStyle={{ paddingHorizontal: PAD - 8, paddingBottom: 40 }} renderItem={({ item }) => <SongRow t={item} cover album on={s.on(item)} play={s.play} />} onEndReached={() => { if (q.hasNextPage && !q.isFetchingNextPage) void q.fetchNextPage(); }} onEndReachedThreshold={1.5} initialNumToRender={14} windowSize={9} showsVerticalScrollIndicator={false} />;
}
function Lists() {
  const q = useMusicLists(), act = useMusicAct(), { gap, cols, w } = useGrid(), [make, setMake] = useState(false), d = q.data;
  if (q.error && !d) return <Failed error={q.error} retry={() => void q.refetch()} />;
  if (!d) return <BoneGrid />;
  const mine = d.lists.filter((l) => l.mine), rest = d.lists.filter((l) => !l.mine), wrap = { flexDirection: 'row', flexWrap: 'wrap', gap, rowGap: 18, paddingHorizontal: PAD, paddingTop: 10 } as const;
  return <ScrollView {...STEPS} showsVerticalScrollIndicator={false} contentContainerStyle={{ paddingBottom: 40 }}>
    <View style={wrap}><Auto icon="plus" name="New playlist" note="Yours, or shared" width={w} go={() => setMake(true)} /><Auto icon="heart" name="Songs you like" note={d.liked ? plural(d.liked, 'song') : 'Press the heart'} hue={12} width={w} go={() => router.push('/music/songs/liked')} />
      {d.heard > 0 && <><Auto icon="chart" name="Most played" note="What you play the most" hue={150} width={w} go={() => router.push('/music/songs/top')} /><Auto icon="history" name="Played recently" note="In the order you heard it" hue={264} width={w} go={() => router.push('/music/songs/recent')} /></>}
      {mine.map((l) => <ListCard key={l.id} l={l} width={w} />)}</View>
    {rest.length > 0 && <View style={{ marginTop: 26 }}><T w={700} s={TV ? 16 : 18.5} style={{ paddingHorizontal: PAD }}>Shared with you</T><View style={wrap}>{rest.map((l) => <ListCard key={l.id} l={l} width={w} />)}</View></View>}
    {make && <Sheet title="New playlist" onClose={() => setMake(false)}><Naming yes="Create" run={async (name) => { const id = await act.makeList(name); setMake(false); toast('Open the menu of any song or album to add it'); router.push(`/music/list/${id}`); }} /></Sheet>}
  </ScrollView>;
}
function Auto({ icon, name, note, hue, width, go }: { icon: IconName; name: string; note: string; hue?: number; width: number; go: () => void }) { const C = useC(); return <Tap scrollSnapAlign="center" onPress={go} grow={1.05} accessibilityLabel={name} style={{ width }}>{(f) => <><Ring on={f}><View style={{ width, height: width, borderRadius: C.r(10), backgroundColor: hue === undefined ? C.glass : AUTO_INK[hue], alignItems: 'center', justifyContent: 'center' }}><Icon n={icon} size={width * 0.32} color="#fff" /></View></Ring><T w={600} s={TV ? 13 : 14} numberOfLines={1} style={{ marginTop: 8 }}>{name}</T><T soft s={12.5} numberOfLines={1}>{note}</T></>}</Tap>; }
const AUTO_INK: Record<number, string> = { 12: '#a8425a', 150: '#2f7f5b', 264: '#4663b8' };
function Genres({ f, lib }: { f: MusicFront; lib: number }) { const { cols } = useGrid(), n = TV ? 5 : Math.max(2, Math.floor(cols / 1.6)), [w, setW] = useState(0), gap = 12; return <ScrollView {...STEPS} showsVerticalScrollIndicator={false} contentContainerStyle={{ paddingBottom: 40, paddingHorizontal: PAD, paddingTop: 10 }}><View onLayout={(e) => setW(Math.floor((e.nativeEvent.layout.width - gap * (n - 1)) / n))} style={{ flexDirection: 'row', flexWrap: 'wrap', gap }}>{w > 0 && f.genres.map((g) => <GenreTile key={g.name} g={g} width={w} lib={lib} />)}</View></ScrollView>; }
