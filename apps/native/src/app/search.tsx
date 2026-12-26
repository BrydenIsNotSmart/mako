import { useEffect, useState } from 'react';
import { ScrollView, View } from 'react-native';
import { router, useLocalSearchParams } from 'expo-router';
import { useSafeAreaInsets } from 'react-native-safe-area-context';
import { day, episodeCode, nowS, time, useFind, useMe, useSearch } from '@mako/core';
import { Poster, POSTER, Rail } from '../cards.tsx';
import { FindPoster } from '../discover.tsx';
import { Art, Icon, Input, Logo, PAD, Spin, st, STEPS, T, Tap, TV, useC } from '../kit.tsx';

export default function Search() {
  const { q: asked } = useLocalSearchParams<{ q?: string }>(), [q, setQ] = useState(asked ?? ''), r = useSearch(q), d = q.trim() ? r.data : undefined, me = useMe().data!, f = useFind(q, me.discover), away = q.trim().length > 1 ? f.data?.filter((x) => x.state !== 'here') ?? [] : [], safe = useSafeAreaInsets(), C = useC(), live = (id: string) => router.dismissTo({ pathname: '/live', params: { ch: id } });
  useEffect(() => { if (asked !== undefined) setQ(asked); }, [asked]); // typed on a phone
  const row = (key: string, art: React.ReactNode, name: string, more: string, go: () => void) => <Tap key={key} scrollSnapAlign="center" onPress={go} lit={{ backgroundColor: C.glassUp }} style={[st.row, { gap: 14, padding: 8, marginHorizontal: PAD - 8, borderRadius: C.r(12) }]}>{art}<View style={{ flex: 1 }}><T w={600} numberOfLines={1}>{name}</T><T soft s={13} numberOfLines={1}>{more}</T></View></Tap>;
  const head = (t: string) => <T w={700} s={17} style={{ paddingHorizontal: PAD, marginTop: 18, marginBottom: 4 }}>{t}</T>;
  return <View style={{ flex: 1, paddingTop: safe.top + (TV ? 24 : 8) }}>
    <View style={[st.row, { paddingHorizontal: PAD, gap: 12 }]}>{!TV && <Tap onPress={() => router.back()} hitSlop={10} accessibilityLabel="Back"><Icon n="left" size={26} /></Tap>}<View style={{ flex: 1 }}><Input autoFocus={asked === undefined} value={q} onChangeText={setQ} placeholder={me.hasLive ? 'Movies, shows, channels, what is on' : 'Movies, shows, people'} accessibilityLabel="Search" returnKeyType="search" autoCorrect={false} style={TV ? { height: 52, fontSize: 19 } : undefined} /></View>{(r.isFetching || f.isFetching) && <Spin size="small" />}</View>
    <ScrollView {...STEPS} keyboardShouldPersistTaps="handled" keyboardDismissMode="on-drag" contentContainerStyle={{ paddingBottom: safe.bottom + 40 }}>
      {d && <>{d.titles.length > 0 && <Rail title="Movies and shows" data={d.titles} width={POSTER} id={(c) => c.id} render={(c) => <Poster c={c} />} />}
        {away.length > 0 && <Rail title="Not on this server" data={away} width={POSTER} id={(x) => x.kind + x.id} render={(x) => <FindPoster f={x} />} />}
        {d.channels.length > 0 && <>{head('Channels')}{d.channels.map((c) => row(c.id, <Logo id={c.id} name={c.name} has={c.logo} />, c.name, `Channel ${c.num}`, () => live(c.id)))}</>}
        {d.programmes.length > 0 && <>{head('On TV')}{d.programmes.map((p) => row(`${p.id}${p.channelId}`, <Logo id={p.channelId} name={p.channel} has={p.logo} />, p.title, `${p.start <= nowS() ? 'On now' : `${day(p.start)}, ${time(p.start)}`} · ${p.channel}`, () => live(p.channelId)))}</>}
        {d.episodes.length > 0 && <>{head('Episodes')}{d.episodes.map((e) => row(String(e.id), <Art title={e.show} src={e.still} wide width={92} />, e.name, `${e.show} · ${episodeCode(e)}`, () => router.push(`/watch/episode/${e.id}`)))}</>}
        {!r.isFetching && !f.isFetching && !away.length && !d.titles.length && !d.channels.length && !d.programmes.length && !d.episodes.length && <T soft center style={{ marginTop: 40 }}>Nothing matches “{q.trim()}”.</T>}</>}
    </ScrollView>
  </View>;
}
