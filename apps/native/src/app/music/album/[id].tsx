import { useState } from 'react';
import { View } from 'react-native';
import { router, useLocalSearchParams } from 'expo-router';
import { useSafeAreaInsets } from 'react-native-safe-area-context';
import { discs, plural, soundOf, span, useAlbum, type Track } from '@mako/core';
import { Rail } from '../../../cards.tsx';
import { Art, Btn, Failed, PAD, T, Tint, Title, TV } from '../../../kit.tsx';
import { AlbumCard, Heart, openMusic, SQUARE, usePlay } from '../../../music.tsx';
import { ListBones, Named, SongPage, Start, Top, type Row } from '../../../songs.tsx';

const KINDS = { album: 'Album', ep: 'EP', single: 'Single', live: 'Live album', compilation: 'Compilation', '': 'Album' };
export default function Page() {
  const q = useAlbum(Number(useLocalSearchParams<{ id: string }>().id)), a = q.data, play = usePlay(), safe = useSafeAreaInsets(), [memo, setMemo] = useState<{ of: Track[]; rows: Row[] } | null>(null);
  if (!a) return q.error ? <Failed error={q.error} retry={() => void q.refetch()} /> : <View style={{ flex: 1, paddingTop: safe.top + (TV ? 34 : 6) }}><Title name="" /><ListBones /></View>;
  const from = `album:${a.id}`, parts = discs(a.tracks), sound = [...new Set(a.tracks.map(soundOf))]; let rows = memo?.rows; if (!rows || memo?.of !== a.tracks) { rows = parts.length > 1 ? parts.flatMap((p): Row[] => [{ part: `Disc ${p.disc}` }, ...p.tracks]) : a.tracks; setMemo({ of: a.tracks, rows }); }
  return <Tint hue={a.hue}><SongPage key={a.id} rows={rows} glow={a.cover} numbers cover={false} artist={(t) => t.artist !== a.artist} start={(t) => play(from, { at: t.id, title: a.title })}
    head={<Top art={(n) => <Art title={a.title} src={a.cover} square width={n} radius={12} />} kicker={KINDS[a.kind]} name={a.title} line={<><Named name={a.artist} go={() => router.push(`/music/artist/${a.artistId}`)} /><T soft s={14} style={{ marginTop: 3 }}>{[a.year, plural(a.tracks.length, 'song'), span(a.duration)].filter(Boolean).join(' · ')}</T></>}>
      <Start from={from} title={a.title} shuffle={a.tracks.length > 1}><Heart kind="album" x={a} /><Btn icon="more" accessibilityLabel="More" onPress={() => openMusic({ kind: 'album', a })} /></Start></Top>}
    foot={<View><T soft s={13} style={{ paddingHorizontal: PAD, paddingTop: 16 }}>{[a.genres.join(', '), a.label, sound.length === 1 ? sound[0] : `${plural(sound.length, 'kind')} of file`].filter(Boolean).join(' · ')}</T>{a.more.length > 0 && <Rail title={`More by ${a.artist}`} data={a.more} width={SQUARE} high={SQUARE} id={(x) => x.id} render={(x) => <AlbumCard a={x} by={false} />} />}</View>} /></Tint>;
}
