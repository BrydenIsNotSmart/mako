import { useCallback, useEffect, useState } from 'react';
import { ScrollView, TVFocusGuideView, View } from 'react-native';
import { router, useFocusEffect, useLocalSearchParams } from 'expo-router';
import { bytes, date, episodeCode, facts, hueOf, quality, seasonName, span, useAct, useTitle, type Episode, type Title } from '@mako/core';
import { Cast, Poster, POSTER, Rail, Stage } from '../../cards.tsx';
import { TvPicker, useOnTv } from '../../remote.tsx';
import { Art, attempt, Bar, Btn, Chip, Failed, Icon, Line, Middle, PAD, Sheet, st, STEPS, T, Tap, Tint, TV, useC } from '../../kit.tsx';

export default function Page() {
  const id = Number(useLocalSearchParams<{ id: string }>().id), q = useTitle(id), t = q.data, act = useAct();
  useFocusEffect(useCallback(() => { void act.fresh('title'); }, []));
  return <Tint hue={t ? t.hue ?? hueOf(t.title) : null}>{t ? <About key={id} t={t} /> : q.error ? <Failed error={q.error} retry={() => void q.refetch()} /> : <Middle busy />}</Tint>;
}
function About({ t }: { t: Title }) {
  const C = useC(), act = useAct(), tv = useOnTv(), [far, setFar] = useState(false), [long, setLong] = useState(false);
  const movie = t.kind === 'movie', file = t.files[0], next = t.next, at = movie ? t.position ?? 0 : 0, len = file?.duration ?? (t.runtime ?? 0) * 60;
  const play = movie ? `/watch/movie/${t.id}` : next ? `/watch/episode/${next.id}` : t.episodes?.[0] ? `/watch/episode/${t.episodes[0].id}` : null, seasons = [...new Set(t.episodes?.map((e) => e.season) ?? [])], [season, setSeason] = useState(next?.season ?? seasons[0]), eps = t.episodes?.filter((e) => e.season === season) ?? [];
  const send = (x: (typeof tv.tvs)[number]) => tv.open(x, movie ? { kind: 'movie', id: t.id } : { kind: 'episode', id: (next ?? t.episodes![0]).id });
  return <Stage backdrop={t.backdrop} over={<TvPicker open={far} onClose={() => setFar(false)} pick={send} />} head={<>
        <T w={800} s={TV ? 42 : 36}>{t.title}</T>
        <T w={500} s={14.5} soft style={{ marginTop: 8 }}>{[...facts(t), t.rating ? `${t.rating.toFixed(1)} out of 10` : ''].filter(Boolean).join('   ')}</T>
        {!!t.tagline && <T w={600} style={{ marginTop: 12 }}>{t.tagline}</T>}
        {!!t.overview && (TV ? <T soft numberOfLines={5} style={{ marginTop: 10 }}>{t.overview}</T> : <Tap onPress={() => setLong(!long)} accessibilityLabel={t.overview}><T soft numberOfLines={long ? undefined : 5} style={{ marginTop: 10 }}>{t.overview}</T></Tap>)}
        {at > 0 && <View style={[st.row, { gap: 12, marginTop: 16 }]}><Bar at={at / len} style={{ width: 130 }} /><T w={500} s={14} soft>{span(len - at)} left</T></View>}
        <TVFocusGuideView autoFocus style={[st.row, { gap: 9, marginTop: 18, flexWrap: 'wrap' }]}>
          {play && <Btn main first icon="play" label={movie ? (at > 0 ? 'Resume' : 'Play') : next ? `${next.progress ? 'Resume' : 'Play'} ${episodeCode(next)}` : 'Watch again'} onPress={() => router.push(play as '/')} />}
          {at > 0 && <Btn icon="replay" label="Start over" onPress={() => router.push(`${play}?from=0` as '/')} />}
          {play && tv.tvs.length > 0 && <Btn icon="tv" label="Play on TV" onPress={() => (tv.tvs.length === 1 ? send(tv.tvs[0]) : setFar(true))} />}
          <Btn icon="heart" on={t.listed} label={t.listed ? 'In my list' : 'My list'} onPress={() => attempt(act.listed(t.id, !t.listed))} />
          <Btn icon="check" on={false} accessibilityLabel={t.watched ? 'Mark as not watched' : 'Mark as watched'} onPress={() => attempt(act.watched(movie ? 'movie' : 'show', t.id, !t.watched), t.watched ? 'Marked as not watched' : 'Marked as watched')} style={t.watched ? { backgroundColor: C.glassUp } : undefined} />
          {t.find && <Btn icon="plus" label="More seasons" onPress={() => router.push(`/found/show/${t.find}`)} />}
        </TVFocusGuideView>
        {movie && file && <T soft s={13} style={{ marginTop: 14 }}>{[...quality(file), bytes(file.size)].join(' · ')}</T>}
      </>}>
      {eps.length > 0 && <View style={{ marginTop: 26 }}>
        {/* A focus guide with nothing in it swallows the press, so one season is only a heading. */}
        {seasons.length > 1 ? <TVFocusGuideView autoFocus scrollSnapOffset={28} style={[st.row, { paddingHorizontal: PAD - 3, marginBottom: 6 }]}><ScrollView {...STEPS} horizontal showsHorizontalScrollIndicator={false} contentContainerStyle={{ gap: 3, padding: 3 }}>{seasons.map((n) => <Chip key={n} label={seasonName(n)} on={n === season} onPress={() => setSeason(n)} />)}</ScrollView></TVFocusGuideView> : <T w={700} s={18.5} style={{ paddingHorizontal: PAD, marginBottom: 6 }}>{seasonName(season)}</T>}
        {eps.map((e) => <Row key={e.id} e={e} title={t.title} next={e.id === next?.id} />)}
      </View>}
      <Cast people={t.people} />
      {t.similar.length > 0 && <Rail title={movie ? 'More like this' : 'Similar shows'} data={t.similar} width={POSTER} id={(c) => c.id} render={(c) => <Poster c={c} />} />}
  </Stage>;
}
function Row({ e, title, next }: { e: Episode; title: string; next: boolean }) {
  const C = useC(), act = useAct(), tv = useOnTv(), [menu, setMenu] = useState(false), w = TV ? 176 : 132, open = () => router.push(`/watch/episode/${e.id}`);
  return <><Tap scrollSnapAlign="center" onPress={open} onLongPress={() => setMenu(true)} lit={{ backgroundColor: C.glassUp }} accessibilityLabel={`${episodeCode(e)}, ${e.name}`} style={[st.row, { gap: TV ? 20 : 14, padding: 8, marginHorizontal: PAD - 8, borderRadius: C.r(14), backgroundColor: next ? '#ffffff0d' : 'transparent' }]}>
    <Art title={title} src={e.still} wide width={w}>{e.watched && <View style={[st.badge, { backgroundColor: '#0d1424d8' }]}><Icon n="check" size={14} /></View>}{e.progress ? <Bar at={e.progress} style={st.under} /> : null}</Art>
    <View style={{ flex: 1 }}><T w={600} s={15.5} numberOfLines={2}><T w={500} s={15.5} soft>{e.number}  </T>{e.name}</T><T soft s={13} style={{ marginTop: 2 }}>{[e.runtime ? span(e.runtime * 60) : '', e.aired ? date(e.aired) : ''].filter(Boolean).join(' · ')}</T>{TV && !!e.overview && <T soft s={13.5} numberOfLines={2} style={{ marginTop: 4, maxWidth: 560 }}>{e.overview}</T>}</View>
  </Tap><Sheet open={menu} title={`${episodeCode(e)} · ${e.name}`} onClose={() => setMenu(false)}>{!!e.overview && <T soft style={{ paddingHorizontal: 12, paddingBottom: 8 }}>{e.overview}</T>}<Line icon="play" label={e.progress ? 'Resume' : 'Play'} onPress={() => { setMenu(false); open(); }} />{tv.tvs.map((x) => <Line key={x.id} icon="tv" label={`Play on ${x.name}`} onPress={() => { setMenu(false); tv.open(x, { kind: 'episode', id: e.id }); }} />)}<Line icon="check" label={e.watched ? 'Mark as not watched' : 'Mark as watched'} onPress={() => { setMenu(false); attempt(act.watched('episode', e.id, !e.watched)); }} /></Sheet></>;
}
