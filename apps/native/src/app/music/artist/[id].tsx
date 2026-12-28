import { useState } from 'react';
import { ScrollView, View } from 'react-native';
import { router, useLocalSearchParams } from 'expo-router';
import { useSafeAreaInsets } from 'react-native-safe-area-context';
import { plural, span, useArtist, type Album } from '@mako/core';
import { BonePage, Rail } from '../../../cards.tsx';
import { Btn, Failed, PAD, st, STEPS, T, Tap, Tint, Title, TV, useC } from '../../../kit.tsx';
import { AlbumCard, ArtistCard, Face, Heart, openMusic, ROUND, SongRow, SQUARE, usePlay, useSongs } from '../../../music.tsx';
import { Glow, Ground, Start } from '../../../songs.tsx';

const SHELVES: [string, Album['kind'][]][] = [['Albums', ['album', '']], ['Singles and EPs', ['single', 'ep']], ['Live albums', ['live']], ['Compilations', ['compilation']]];
export default function Page() {
  const C = useC(), q = useArtist(Number(useLocalSearchParams<{ id: string }>().id)), a = q.data, play = usePlay(), safe = useSafeAreaInsets(), [all, setAll] = useState(false), [long, setLong] = useState(false), s = useSongs((t) => play(`popular:${a!.id}`, { at: t.id, title: a!.name }));
  if (!a) return q.error ? <Failed error={q.error} retry={() => void q.refetch()} /> : <BonePage />;
  const size = TV ? 168 : 116, shelf = (name: string, l: Album[], by: boolean) => l.length > 0 && <Rail key={name} title={name} data={l} width={SQUARE} high={SQUARE} id={(x) => x.id} render={(x) => <AlbumCard a={x} by={by} />} />;
  const start = <Start from={`artist:${a.id}`} title={a.name}><Btn icon="radio" label={TV ? 'Mix' : undefined} accessibilityLabel="Start a mix" onPress={() => play(`radio-artist:${a.id}`)} /><Heart kind="artist" x={a} />{!!a.find && <Btn icon="plus" label={TV ? 'More albums' : undefined} accessibilityLabel="More albums" onPress={() => router.push(`/found/artist/${a.find}`)} />}<Btn icon="more" accessibilityLabel="More" onPress={() => openMusic({ kind: 'artist', a })} /></Start>;
  return <Tint hue={a.hue}><Ground><Glow src={a.image} /><View style={{ flex: 1, paddingTop: safe.top + (TV ? 34 : 6) }}>{!TV && <Title name="" />}<ScrollView {...STEPS} showsVerticalScrollIndicator={false} contentContainerStyle={{ paddingBottom: safe.bottom + 40 }}>
    <View collapsable={false} scrollSnapAlign="start" style={{ paddingHorizontal: PAD }}><View style={[st.row, { gap: TV ? 26 : 16 }]}><Face a={a} size={size} /><View style={{ flex: 1 }}><T w={800} s={TV ? 36 : 28} numberOfLines={3}>{a.name}</T><T soft s={14} style={{ marginTop: 5 }}>{[plural(a.albums, 'album'), plural(a.songs, 'song'), span(a.duration)].join(' · ')}</T>{TV && !!a.bio && <T soft s={14} numberOfLines={2} style={{ marginTop: 7, maxWidth: 620 }}>{a.bio}</T>}{TV && start}</View></View>
      {!TV && start}{!TV && !!a.bio && <Tap onPress={() => setLong(!long)} accessibilityLabel={long ? 'Show less' : 'Read more'} style={{ marginTop: 16 }}><T soft s={14.5} numberOfLines={long ? undefined : 3}>{a.bio}</T>{a.bio.length > 150 && <T w={600} s={14} style={{ marginTop: 4 }}>{long ? 'Show less' : 'Read more'}</T>}</Tap>}</View>
    {a.popular.length > 0 && <View style={{ marginTop: 24 }}><View style={[st.row, { paddingHorizontal: PAD, gap: 12, marginBottom: 6 }]}><T w={700} s={TV ? 16 : 18.5}>Popular</T>{!TV && a.popular.length > 5 && <Tap hitSlop={10} onPress={() => setAll(!all)}><T w={600} s={14} c={C.soft}>{all ? 'Show fewer' : 'Show more'}</T></Tap>}</View><View style={{ paddingHorizontal: PAD - 8 }}>{(all ? a.popular : a.popular.slice(0, 5)).map((t) => <SongRow key={t.id} t={t} cover artist={t.artist !== a.name || TV} album on={s.on(t)} play={s.play} />)}</View></View>}
    {SHELVES.map(([name, kinds]) => shelf(name, a.discography.filter((x) => kinds.includes(x.kind)), false))}
    {shelf('Appears on', a.appears, true)}
    {a.similar.length > 0 && <Rail title="Others like this" data={a.similar} width={ROUND} high={ROUND} id={(x) => x.id} render={(x) => <ArtistCard a={x} />} />}
  </ScrollView></View></Ground></Tint>;
}
