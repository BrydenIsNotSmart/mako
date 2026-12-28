import { useCallback, useState } from 'react';
import { View } from 'react-native';
import { router, useFocusEffect, useLocalSearchParams } from 'expo-router';
import { useSafeAreaInsets } from 'react-native-safe-area-context';
import { hueOf, plural, span, useMusicAct, useMusicList } from '@mako/core';
import { attempt, Btn, Failed, Line, Middle, Sheet, T, Tint, Title, TV } from '../../../kit.tsx';
import { Mosaic, Naming, Sure } from '../../../menu.tsx';
import { usePlay } from '../../../music.tsx';
import { ListBones, SongPage, Start, Top } from '../../../songs.tsx';

export default function Page() {
  const id = Number(useLocalSearchParams<{ id: string }>().id), q = useMusicList(id), l = q.data, act = useMusicAct(), play = usePlay(), safe = useSafeAreaInsets(), [sheet, setSheet] = useState<'more' | 'name' | 'drop' | null>(null);
  useFocusEffect(useCallback(() => { void act.fresh('list'); }, []));
  if (!l) return q.error ? <Failed error={q.error} retry={() => void q.refetch()} /> : <View style={{ flex: 1, paddingTop: safe.top + (TV ? 34 : 6) }}><Title name="" /><ListBones /></View>;
  const from = `playlist:${l.id}`, more = l.mine && <Btn icon="more" accessibilityLabel="More" first={!l.songs} onPress={() => setSheet('more')} />;
  return <Tint hue={hueOf(l.name)}><SongPage rows={l.tracks} glow={l.art[0] ?? null} start={(t) => play(from, { at: t.id, title: l.name })} order={l.mine && l.tracks.length > 1 ? (x) => attempt(act.orderList(l.id, x.map((t) => t.entry!))) : undefined} out={l.mine ? (t) => attempt(act.takeOut(l.id, t.entry!), 'Removed') : undefined}
    head={<Top art={(n) => <Mosaic art={l.art} icon="music" size={n} radius={12} />} kicker={l.mine ? (l.shared ? 'Shared with everyone here' : 'Playlist') : `Playlist by ${l.by}`} name={l.name} line={<T soft s={14}>{l.songs ? `${plural(l.songs, 'song')} · ${span(l.duration)}` : 'Empty'}</T>}>{l.songs > 0 ? <Start from={from} title={l.name} shuffle={l.songs > 1}>{more}</Start> : more && <View style={{ flexDirection: 'row', marginTop: 16 }}>{more}</View>}</Top>}
    none={<Middle title="Nothing in it yet" text={l.mine ? `Hold ${TV ? 'OK' : 'your finger'} on any song, album or artist and choose Add to a playlist.` : 'Whoever made it has not added anything, or nothing you may hear.'}>{l.mine && <Btn label="Browse music" onPress={() => router.navigate('/music')} />}</Middle>} />
    <Sheet open={sheet === 'more'} title={l.name} onClose={() => setSheet(null)}><Line first icon="pencil" label="Rename" onPress={() => setSheet('name')} /><Line icon={l.shared ? 'lock' : 'people'} label={l.shared ? 'Keep it to myself' : 'Share with everyone here'} hint={l.shared ? 'Everyone on this server sees it now' : 'They can play it, but not change it'} onPress={() => { setSheet(null); attempt(act.editList(l.id, { shared: !l.shared }), l.shared ? 'Only you see it now' : 'Everyone on this server sees it now'); }} /><Line icon="trash" label="Delete" onPress={() => setSheet('drop')} /></Sheet>
    {sheet === 'name' && <Sheet title="Rename playlist" onClose={() => setSheet(null)}><Naming start={l.name} yes="Save" run={async (name) => { await act.editList(l.id, { name }); setSheet(null); }} /></Sheet>}
    {sheet === 'drop' && <Sure title={`Delete ${l.name}?`} text="Only the playlist goes away. The songs stay on the server." yes="Delete" onClose={() => setSheet(null)} run={() => attempt(act.dropList(l.id).then(() => (router.canGoBack() ? router.back() : router.replace('/music'))), 'Playlist deleted')} />}
  </Tint>;
}
