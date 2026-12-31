import { memo, useCallback, useEffect, useRef, useState, type RefObject } from 'react';
import { Animated, FlatList, RefreshControl, StyleSheet, useWindowDimensions, View } from 'react-native';
import { router, useFocusEffect } from 'expo-router';
import { LinearGradient } from 'expo-linear-gradient';
import { albumLine, episodeCode, facts, span, useAct, useDebounced, useHome, useMe, useOnNow, useTitle, type Album, type Card, type MusicRow } from '@mako/core';
import { openMenu } from '../../menu.tsx';
import { Crown, CROWN, CrownArt, Going, Header, Now, Poster, POSTER, Rail, WIDE, watchPath } from '../../cards.tsx';
import { Art, Bar, Bone, BoneRail, Bones, Btn, Failed, Icon, Middle, PAD, Pic, st, STEPS, T, Tap, TV, useC, useCalm } from '../../kit.tsx';
import { MusicRail, useHasMusic } from '../../music.tsx';
import { UpdateCard } from '../../update.tsx';

export default function Home() {
  const home = useHome(), me = useMe().data!, tunes = useHasMusic(), now = useOnNow(me.hasLive && (me.live || me.admin)), act = useAct();
  useFocusEffect(useCallback(() => { void act.fresh('home'); }, []));
  if (home.error && !home.data) return <Failed error={home.error} retry={() => void home.refetch()} />;
  if (!home.data) return <HomeBones />;
  const h = tunes || !home.data.music ? home.data : { ...home.data, music: null };
  if (h.empty && !now.data?.length && !tunes) return <><Header /><Middle title={me.admin ? 'Your server is ready' : 'Nothing to watch yet'} text={me.admin ? 'Add a folder of movies or shows in the web app, and they will appear here.' : 'The owner of this server has not added anything yet.'} /></>;
  return TV ? <Couch h={h} now={now.data ?? []} /> : <Pocket h={h} now={now.data ?? []} refresh={() => act.fresh('home', 'now')} />;
}
/** The shape of Home while it is on its way. */
function HomeBones() {
  const { width } = useWindowDimensions(), w = width - PAD * 2;
  return <View style={{ flex: 1, overflow: 'hidden' }}><Header />{TV ? <Bones><View style={{ height: CROWN, paddingLeft: PAD, justifyContent: 'flex-end', paddingBottom: 30, gap: 12 }}><Bone w={320} h={34} r={9} /><Bone w={210} h={13} /></View><BoneRail w={WIDE} h={WIDE * 0.5625} /><BoneRail w={POSTER} h={POSTER * 1.5} /></Bones>
    : <Bones><View style={{ paddingHorizontal: PAD, gap: 12 }}><Bone w="100%" h={Math.min(w, 520) * 0.5625} r={14} /><Bone w={130} h={13} /><Bone w="64%" h={28} r={8} /><View style={[st.row, { gap: 9 }]}><Bone w={112} h={44} r={99} /><Bone w={96} h={44} r={99} /></View></View><BoneRail w={WIDE} h={WIDE * 0.5625} /><BoneRail w={POSTER} h={POSTER * 1.5} /></Bones>}</View>;
}
type Props = { h: NonNullable<ReturnType<typeof useHome>['data']>; now: NonNullable<ReturnType<typeof useOnNow>['data']> };
function Pocket({ h, now, refresh }: Props & { refresh: () => Promise<unknown> }) {
  const C = useC(), { width, height } = useWindowDimensions(), [busy, setBusy] = useState(false), wide = width > height && width > 700, first = h.continue[0], hero = first ?? h.hero[0], e = hero?.episode, w = wide ? width * 0.55 : width - PAD * 2, [y] = useState(() => new Animated.Value(0));
  return <View style={{ flex: 1 }}>
    {/* The light of the artwork. It moves with the page, and is all gone before it ends. */}
    {hero?.backdrop && <Animated.View pointerEvents="none" style={{ position: 'absolute', left: 0, right: 0, top: 0, height: 620, transform: [{ translateY: y.interpolate({ inputRange: [0, 620], outputRange: [0, -620], extrapolate: 'clamp' }) }] }}><Pic src={hero.backdrop} w={320} blurRadius={60} style={[StyleSheet.absoluteFill, { opacity: 0.45 }]} /><LinearGradient colors={[`${C.bg}00`, `${C.bg}59`, `${C.bg}b8`, `${C.bg}f0`, C.bg]} locations={[0, 0.35, 0.65, 0.87, 1]} style={StyleSheet.absoluteFill} /></Animated.View>}
    <Header />
    <Animated.ScrollView onScroll={Animated.event([{ nativeEvent: { contentOffset: { y } } }], { useNativeDriver: true })} scrollEventThrottle={16} showsVerticalScrollIndicator={false} contentContainerStyle={{ paddingBottom: 30 }} refreshControl={<RefreshControl tintColor="#fff" refreshing={busy} onRefresh={() => { setBusy(true); void refresh().finally(() => setBusy(false)); }} />}>
      {h.rows.find((r) => r.id === 'together')?.items.map((c) => c.together && <Tap key={c.together.code} accessibilityLabel={`Watch ${c.title} with ${c.together.who.join(' and ')}`} onPress={() => router.push({ pathname: '/watch/[kind]/[id]', params: { kind: c.together!.kind, id: String(c.together!.id), with: c.together!.code } })} style={[st.row, { gap: 11, marginHorizontal: PAD, marginBottom: 14, padding: 12, borderRadius: C.r(14), backgroundColor: C.raise }]}><Icon n="people" size={21} /><T w={600} s={14.5} numberOfLines={1} style={{ flex: 1 }}>{c.title} with {c.together.who.join(', ')}</T><T w={700} s={14.5} c={C.main}>Join</T></Tap>)}
      <UpdateCard />
      {hero && <View style={[{ paddingHorizontal: PAD, gap: 14 }, wide && { flexDirection: 'row', gap: 24 }]}>
        <Tap onPress={() => router.push(first ? watchPath(hero) : `/title/${hero.id}`)} onLongPress={() => openMenu(hero, !!first)} accessibilityLabel={hero.title}><Art title={hero.title} src={(e?.still?.startsWith('frame:') ? hero.backdrop ?? e.still : e?.still) ?? hero.backdrop} wide width={w} radius={14}>{first && hero.progress ? <Bar at={hero.progress} style={st.under} /> : null}</Art></Tap>
        <View style={{ flex: wide ? 1 : undefined }}><T w={600} s={14} soft>{first ? (hero.progress ? 'Continue watching' : 'Next episode') : 'Recently added'}</T><T w={800} s={30} style={{ marginTop: 4, marginBottom: 6 }}>{hero.title}</T><T w={500} s={14.5} soft>{e ? `${episodeCode(e)} · ${e.name}` : facts(hero).join('   ')}</T>
          <View style={[st.row, { gap: 9, marginTop: 14 }]}>{(hero.kind === 'movie' || e) && <Btn main icon="play" label={hero.progress ? 'Resume' : 'Play'} onPress={() => router.push(watchPath(hero))} />}<Btn label="Details" onPress={() => router.push(`/title/${hero.id}`)} /></View></View>
      </View>}
      {h.continue.length > 1 && <Rail title="Continue watching" data={h.continue.slice(1)} width={WIDE} id={(c) => c.id} render={(c) => <Going c={c} />} />}
      {now.length > 0 && <Rail title="On now" data={now} width={WIDE} id={(c) => c.id} render={(c) => <Now c={c} />} more={() => router.navigate('/live')} />}
      {h.rows.filter((r) => r.id !== 'together').map((r) => <Rail key={r.id} title={r.title} data={r.items} width={POSTER} id={(c) => c.id} render={(c) => <Poster c={c} />} more={r.id === 'list' ? () => router.push('/list') : /^(movies|shows|mixed)/.test(r.id) ? () => { const [k, id] = r.id.split(':'); router.navigate({ pathname: k === 'movies' ? '/movies' : k === 'mixed' ? '/mixed' : '/shows', params: { in: id ?? '0' } }); } : r.id === 'coming' ? () => router.push('/coming') : r.id.startsWith('genre:') ? () => router.push({ pathname: '/genre/[name]', params: { name: r.id.slice(6) } }) : undefined} />)}
      {tunesOf(h).map((r) => <MusicRail key={r.id} r={r} more={() => router.navigate({ pathname: '/music', params: { in: '0' } })} />)}
    </Animated.ScrollView>
  </View>;
}
const tunesOf = (h: Props['h']): (MusicRow & { kind: 'album' })[] => [{ id: 'again', title: 'Listen again', kind: 'album' as const, items: h.music?.again ?? [] }, { id: 'tunes', title: 'New music', kind: 'album' as const, items: h.music?.new ?? [] }].filter((r) => r.items.length > 0);
type Row = { id: string; title: string; kind: 'going' | 'now' | 'poster' | 'tunes'; items: never[] };
/** The TV home: whatever the remote is on fills the top of the screen, rows move underneath. */
function Couch({ h, now }: Props) {
  // Only the top of the screen changes with the remote. Kept out of here, or every poster would be drawn again on every press.
  const spot = useRef<(c: Card | Album) => void>(() => {}), calm = useCalm(), opening = h.continue[0] ?? h.hero[0] ?? h.rows[0]?.items[0] ?? h.music?.new[0];
  const asRow = (r: (typeof h.rows)[number]): Row => ({ id: r.id, title: r.title, kind: 'poster', items: r.items as never[] }), joins = h.rows.filter((r) => r.id === 'together'), rest = h.rows.filter((r) => r.id !== 'together');
  const rows: Row[] = [...joins.map(asRow), ...(h.continue.length ? [{ id: 'going', title: 'Continue watching', kind: 'going' as const, items: h.continue as never[] }] : []), ...rest.slice(0, 2).map(asRow), ...(now.length ? [{ id: 'now', title: 'On now', kind: 'now' as const, items: now as never[] }] : []), ...rest.slice(2).map(asRow), ...tunesOf(h).map((r): Row => ({ id: r.id, title: r.title, kind: 'tunes', items: r.items as never[] }))];
  const start = rows.findIndex((r) => r.kind !== 'now'), page = useRef<FlatList<Row>>(null), on = useRef(''), top = rows[0]?.id, step = useCallback((id: string, c: Card | Album) => { on.current = id; calm(() => spot.current(c)); }, []);
  // When the first row goes away, the remote is already on the next one, which was further down a moment ago.
  useEffect(() => { const t = setTimeout(() => { if (on.current === top) page.current?.scrollToOffset({ offset: 0 }); }, 200); return () => clearTimeout(t); }, [top]);
  return <View style={{ flex: 1 }}>
    {opening && <Spot first={opening} show={spot} />}
    <FlatList ref={page} {...STEPS} data={rows} removeClippedSubviews={false} keyExtractor={(r) => r.id} style={{ marginTop: CROWN }} showsVerticalScrollIndicator={false} contentContainerStyle={{ paddingBottom: 260 }} initialNumToRender={3} maxToRenderPerBatch={2} windowSize={7}
      renderItem={({ item: r, index }) => <Shelf r={r} first={index === start} step={step} />} />
  </View>;
}
/** One row. The list looks at all of them again whenever it draws a new one, and only that one has anything to do then. */
const Shelf = memo(function Shelf({ r, first, step }: { r: Row; first: boolean; step: (id: string, c: Card | Album) => void }) {
  const go = useCallback((c: Card | Album) => step(r.id, c), [r.id, step]);
  return <View collapsable={false} scrollSnapAlign="start">{r.kind === 'now' ? <Rail title={r.title} data={r.items as Props['now']} width={WIDE} id={(c) => c.id} render={(c) => <Now c={c} />} />
    : r.kind === 'tunes' ? <MusicRail r={{ id: r.id, title: r.title, kind: 'album', items: r.items }} onFocus={go} />
    : r.kind === 'going' ? <Rail title={r.title} data={r.items as Card[]} width={WIDE} id={(c) => c.id} render={(c, i) => <Going c={c} first={first && i === 0} onFocus={go} />} />
      : <Rail title={r.title} data={r.items as Card[]} width={POSTER} id={(c) => c.together?.code ?? c.id} render={(c, i) => <Poster c={c} first={first && i === 0} onFocus={go} />} />}</View>;
});
function Spot({ first, show }: { first: Card | Album; show: RefObject<(c: Card | Album) => void> }) {
  const [c, set] = useState<Card | Album>(first); show.current = set;
  return 'artist' in c ? <><CrownArt src={c.cover} /><Crown title={c.title} line={albumLine(c)} /></> : <Showing c={c} />;
}
function Showing({ c }: { c: Card }) {
  const C = useC(), slow = useDebounced(c, 160), more = useTitle(slow.id, slow.id > 0).data, e = c.episode, text = e?.overview || (more?.id === c.id ? more.overview : c.overview) || '';
  return <><CrownArt src={slow.backdrop} />
    <Crown title={c.title} line={c.together?.kind === 'channel' ? 'Live TV' : c.together?.kind === 'recording' ? 'Recording' : e ? `${episodeCode(e)} · ${e.name}${e.runtime ? ` · ${span(e.runtime * 60 * (1 - (c.progress ?? 0)))}${c.progress ? ' left' : ''}` : ''}` : facts(c).join('   ')} text={text} /></>;
}
