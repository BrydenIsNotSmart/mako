import { useCallback, useRef, useState } from 'react';
import { FlatList, RefreshControl, ScrollView, StyleSheet, useWindowDimensions, View } from 'react-native';
import { router, useFocusEffect } from 'expo-router';
import { LinearGradient } from 'expo-linear-gradient';
import { episodeCode, facts, span, useAct, useDebounced, useHome, useMe, useOnNow, useTitle, type Card } from '@mako/core';
import { Going, Header, Now, Poster, POSTER, Rail, WIDE, watchPath } from '../../cards.tsx';
import { Art, Bar, Btn, Failed, Middle, PAD, Pic, st, T, Tap, TV, useC } from '../../kit.tsx';

export default function Home() {
  const home = useHome(), me = useMe().data!, now = useOnNow(me.hasLive && (me.live || me.admin)), act = useAct();
  useFocusEffect(useCallback(() => { void act.fresh('home'); }, []));
  if (home.error && !home.data) return <Failed error={home.error} retry={() => void home.refetch()} />;
  if (!home.data) return <Middle busy />;
  const h = home.data;
  if (h.empty && !now.data?.length) return <><Header /><Middle title={me.admin ? 'Your server is ready' : 'Nothing to watch yet'} text={me.admin ? 'Add a folder of movies or shows in the web app, and they will appear here.' : 'The owner of this server has not added anything yet.'} /></>;
  return TV ? <Couch h={h} now={now.data ?? []} /> : <Pocket h={h} now={now.data ?? []} refresh={() => act.fresh('home', 'now')} />;
}
type Props = { h: NonNullable<ReturnType<typeof useHome>['data']>; now: NonNullable<ReturnType<typeof useOnNow>['data']> };
function Pocket({ h, now, refresh }: Props & { refresh: () => Promise<unknown> }) {
  const { width, height } = useWindowDimensions(), [busy, setBusy] = useState(false), wide = width > height && width > 700, first = h.continue[0], hero = first ?? h.hero[0], e = hero?.episode, w = wide ? width * 0.55 : width - PAD * 2;
  return <View style={{ flex: 1 }}>
    {hero?.backdrop && <View style={{ position: 'absolute', left: 0, right: 0, top: 0, height: 460, opacity: 0.45 }}><Pic src={hero.backdrop} w={320} blurRadius={60} style={StyleSheet.absoluteFill} /><LinearGradient colors={['transparent', '#0f1626']} style={StyleSheet.absoluteFill} /></View>}
    <Header />
    <ScrollView showsVerticalScrollIndicator={false} contentContainerStyle={{ paddingBottom: 30 }} refreshControl={<RefreshControl tintColor="#fff" refreshing={busy} onRefresh={() => { setBusy(true); void refresh().finally(() => setBusy(false)); }} />}>
      {hero && <View style={[{ paddingHorizontal: PAD, gap: 14 }, wide && { flexDirection: 'row', gap: 24 }]}>
        <Tap onPress={() => router.push(first ? watchPath(hero) : `/title/${hero.id}`)} accessibilityLabel={hero.title}><Art title={hero.title} src={(e?.still?.startsWith('frame:') ? hero.backdrop ?? e.still : e?.still) ?? hero.backdrop} wide width={w} radius={14}>{first && hero.progress ? <Bar at={hero.progress} style={st.under} /> : null}</Art></Tap>
        <View style={{ flex: wide ? 1 : undefined }}><T w={600} s={14} soft>{first ? (hero.progress ? 'Continue watching' : 'Next episode') : 'Recently added'}</T><T w={800} s={30} style={{ marginTop: 4, marginBottom: 6 }}>{hero.title}</T><T w={500} s={14.5} soft>{e ? `${episodeCode(e)} · ${e.name}` : facts(hero).join('   ')}</T>
          <View style={[st.row, { gap: 9, marginTop: 14 }]}>{(hero.kind === 'movie' || e) && <Btn main icon="play" label={hero.progress ? 'Resume' : 'Play'} onPress={() => router.push(watchPath(hero))} />}<Btn label="Details" onPress={() => router.push(`/title/${hero.id}`)} /></View></View>
      </View>}
      {h.continue.length > 1 && <Rail title="Continue watching" data={h.continue.slice(1)} width={WIDE} id={(c) => c.id} render={(c) => <Going c={c} />} />}
      {now.length > 0 && <Rail title="On now" data={now} width={WIDE} id={(c) => c.id} render={(c) => <Now c={c} />} more={() => router.navigate('/live')} />}
      {h.rows.map((r) => <Rail key={r.id} title={r.title} data={r.items} width={POSTER} id={(c) => c.id} render={(c) => <Poster c={c} />} more={r.id === 'list' ? () => router.push('/list') : r.id === 'movies' ? () => router.navigate('/movies') : r.id === 'shows' ? () => router.navigate('/shows') : undefined} />)}
    </ScrollView>
  </View>;
}
/** The TV home: whatever the remote is on fills the top of the screen, rows move underneath. */
function Couch({ h, now }: Props) {
  const [spot, setSpot] = useState<Card | null>(h.continue[0] ?? h.hero[0] ?? h.rows[0]?.items[0] ?? null), list = useRef<FlatList<Row>>(null);
  type Row = { id: string; title: string; kind: 'going' | 'now' | 'poster'; items: never[] };
  const rows: Row[] = [...(h.continue.length ? [{ id: 'going', title: 'Continue watching', kind: 'going' as const, items: h.continue as never[] }] : []), ...h.rows.slice(0, 2).map((r) => ({ id: r.id, title: r.title, kind: 'poster' as const, items: r.items as never[] })), ...(now.length ? [{ id: 'now', title: 'On now', kind: 'now' as const, items: now as never[] }] : []), ...h.rows.slice(2).map((r) => ({ id: r.id, title: r.title, kind: 'poster' as const, items: r.items as never[] }))];
  const start = rows.findIndex((r) => r.kind !== 'now');
  return <View style={{ flex: 1 }}>
    {spot && <Spot c={spot} />}
    {/* Android would only scroll towards a row that is more than half a screen away, so this list never scrolls by itself. */}
    <FlatList ref={list} data={rows} scrollEnabled={false} removeClippedSubviews={false} keyExtractor={(r) => r.id} style={{ marginTop: 178 }} showsVerticalScrollIndicator={false} contentContainerStyle={{ paddingBottom: 260 }} initialNumToRender={3} windowSize={7} onScrollToIndexFailed={() => {}}
      renderItem={({ item: r, index }) => { const top = () => list.current?.scrollToIndex({ index, animated: true }); return r.kind === 'now' ? <Rail title={r.title} data={r.items as Props['now']} width={WIDE} id={(c) => c.id} onRow={top} render={(c, f) => <Now c={c} onFocus={f} />} />
        : r.kind === 'going' ? <Rail title={r.title} data={r.items as Card[]} width={WIDE} id={(c) => c.id} onRow={top} render={(c, f, i) => <Going c={c} first={index === start && i === 0} onFocus={() => { f?.(); setSpot(c); }} />} />
          : <Rail title={r.title} data={r.items as Card[]} width={POSTER} id={(c) => c.id} onRow={top} render={(c, f, i) => <Poster c={c} first={index === start && i === 0} onFocus={() => { f?.(); setSpot(c); }} />} />; }} />
  </View>;
}
function Spot({ c }: { c: Card }) {
  const C = useC(), slow = useDebounced(c, 160), more = useTitle(slow.id).data, e = c.episode, text = e?.overview || (more?.id === c.id ? more.overview : c.overview) || '';
  return <><View style={{ position: 'absolute', right: 0, top: -62, width: 640, height: 360 }}>{slow.backdrop && <Pic src={slow.backdrop} w={1280} style={StyleSheet.absoluteFill} transition={350} contentPosition="top" />}
      <LinearGradient colors={[C.bg, `${C.bg}b0`, `${C.bg}00`]} start={{ x: 0, y: 0 }} end={{ x: 0.8, y: 0 }} style={StyleSheet.absoluteFill} /><LinearGradient colors={[`${C.bg}00`, C.bg]} start={{ x: 0, y: 0.35 }} end={{ x: 0, y: 0.94 }} style={StyleSheet.absoluteFill} /></View>
    <View style={{ position: 'absolute', left: PAD, top: 8, width: 500, height: 168 }}><T w={800} s={34} numberOfLines={2}>{c.title}</T><T w={500} s={14} soft style={{ marginTop: 6 }} numberOfLines={1}>{e ? `${episodeCode(e)} · ${e.name}${e.runtime ? ` · ${span(e.runtime * 60 * (1 - (c.progress ?? 0)))}${c.progress ? ' left' : ''}` : ''}` : facts(c).join('   ')}</T><T soft s={14} numberOfLines={3} style={{ marginTop: 8 }}>{text}</T></View></>;
}
