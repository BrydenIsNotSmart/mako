import { useEffect, useState } from 'react';
import { ScrollView, View } from 'react-native';
import { router, useLocalSearchParams } from 'expo-router';
import { useSafeAreaInsets } from 'react-native-safe-area-context';
import { awayOf, day, episodeCode, isMusic, nowS, time, useFind, useMe, useSearch } from '@mako/core';
import { Poster, POSTER, Rail } from '../cards.tsx';
import { FindRail } from '../discover.tsx';
import { AlbumCard, ArtistCard, ROUND, SongRow, SQUARE, useHasMusic, usePlay, useSongs } from '../music.tsx';
import { Art, Icon, Input, Logo, PAD, Spin, st, STEPS, T, Tap, TV, useC } from '../kit.tsx';

export default function Search() {
  const { q: asked } = useLocalSearchParams<{ q?: string }>(), [q, setQ] = useState(asked ?? ''), r = useSearch(q), d = q.trim() ? r.data : undefined, me = useMe().data!, f = useFind(q, me.discover), away = q.trim().length > 1 ? awayOf(f.data, 20) : [], groups = [['Not on this server', away.filter((x) => !isMusic(x.kind))], ['Artists not on this server', away.filter((x) => x.kind === 'artist')], ['Albums not on this server', away.filter((x) => x.kind === 'album')]] as const, tunes = useHasMusic(), tune = tunes ? d?.music : null, play = usePlay(), songs = useSongs((t) => play(`radio-track:${t.id}`, { at: t.id, title: t.title })), safe = useSafeAreaInsets(), C = useC(), live = (id: string) => router.dismissTo({ pathname: '/live', params: { ch: id } });
  useEffect(() => { if (asked !== undefined) setQ(asked); }, [asked]); // typed on a phone
  const row = (key: string, art: React.ReactNode, name: string, more: string, go: () => void) => <Tap key={key} scrollSnapAlign="center" onPress={go} lit={{ backgroundColor: C.glassUp }} style={[st.row, { gap: 14, padding: 8, marginHorizontal: PAD - 8, borderRadius: C.r(14) }]}>{art}<View style={{ flex: 1 }}><T w={600} numberOfLines={1}>{name}</T><T soft s={13} numberOfLines={1}>{more}</T></View></Tap>;
  const head = (t: string) => <T w={700} s={17} style={{ paddingHorizontal: PAD, marginTop: 18, marginBottom: 4 }}>{t}</T>;
  return <View style={{ flex: 1, paddingTop: safe.top + (TV ? 24 : 8) }}>
    <View style={[st.row, { paddingHorizontal: PAD, gap: 12 }]}>{!TV && <Tap onPress={() => router.back()} hitSlop={10} accessibilityLabel="Back"><Icon n="left" size={26} /></Tap>}<View style={{ flex: 1 }}><Input autoFocus={asked === undefined} value={q} onChangeText={setQ} placeholder={me.hasLive ? (tunes ? 'Movies, shows, music, channels' : 'Movies, shows, channels, what is on') : tunes ? 'Movies, shows, artists, songs' : 'Movies, shows, people'} accessibilityLabel="Search" returnKeyType="search" autoCorrect={false} style={TV ? { height: 52, fontSize: 19 } : undefined} /></View>{(r.isFetching || f.isFetching) && <Spin size="small" />}</View>
    <ScrollView {...STEPS} keyboardShouldPersistTaps="handled" keyboardDismissMode="on-drag" contentContainerStyle={{ paddingBottom: safe.bottom + 40 }}>
      {d && <>{d.titles.length > 0 && <Rail title="Movies and shows" data={d.titles} width={POSTER} id={(c) => c.id} render={(c) => <Poster c={c} />} />}
        {groups.map(([name, items]) => items.length > 0 && <FindRail key={name} title={name} items={items} />)}
        {tune && tune.artists.length > 0 && <Rail title="Artists" data={tune.artists} width={ROUND} high={ROUND} id={(a) => a.id} render={(a) => <ArtistCard a={a} />} />}
        {tune && tune.albums.length > 0 && <Rail title="Albums" data={tune.albums} width={SQUARE} high={SQUARE} id={(a) => a.id} render={(a) => <AlbumCard a={a} />} />}
        {tune && tune.tracks.length > 0 && <>{head('Songs')}<View style={{ paddingHorizontal: PAD - 8 }}>{tune.tracks.slice(0, 8).map((t) => <SongRow key={t.id} t={t} cover album on={songs.on(t)} play={songs.play} />)}</View></>}
        {d.channels.length > 0 && <>{head('Channels')}{d.channels.map((c) => row(c.id, <Logo id={c.id} name={c.name} has={c.logo} />, c.name, `Channel ${c.num}`, () => live(c.id)))}</>}
        {d.programmes.length > 0 && <>{head('On TV')}{d.programmes.map((p) => row(`${p.id}${p.channelId}`, <Logo id={p.channelId} name={p.channel} has={p.logo} />, p.title, `${p.start <= nowS() ? 'On now' : `${day(p.start)}, ${time(p.start)}`} · ${p.channel}`, () => live(p.channelId)))}</>}
        {d.episodes.length > 0 && <>{head('Episodes')}{d.episodes.map((e) => row(String(e.id), <Art title={e.show} src={e.still} wide width={92} />, e.name, `${e.show} · ${episodeCode(e)}`, () => router.push(`/watch/episode/${e.id}`)))}</>}
        {!r.isFetching && !f.isFetching && !away.length && !d.titles.length && !d.channels.length && !d.programmes.length && !d.episodes.length && !(tune && tune.artists.length + tune.albums.length + tune.tracks.length) && <T soft center style={{ marginTop: 40 }}>Nothing matches “{q.trim()}”.</T>}</>}
    </ScrollView>
  </View>;
}
