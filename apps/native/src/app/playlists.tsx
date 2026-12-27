import { useCallback, useEffect, useRef, useState } from 'react';
import { ScrollView, useWindowDimensions, View } from 'react-native';
import { router, useFocusEffect, useIsFocused } from 'expo-router';
import { useSafeAreaInsets } from 'react-native-safe-area-context';
import { useAct, usePlaylists, type Playlist } from '@mako/core';
import { BoneGrid, Ring } from '../cards.tsx';
import { Btn, Failed, Middle, PAD, Sheet, STEPS, T, Tap, Title, TV } from '../kit.tsx';
import { Mosaic, Naming, told } from '../menu.tsx';

export default function Playlists() {
  const q = usePlaylists(), act = useAct(), safe = useSafeAreaInsets(), [make, setMake] = useState(false), { width } = useWindowDimensions(), gap = 14, cols = TV ? 6 : Math.max(2, Math.floor((width - PAD * 2 + gap) / 200)), w = Math.floor((width - PAD * 2 - gap * (cols - 1)) / cols), d = q.data, here = useIsFocused(), tiles = useRef(new Map<number, { requestTVFocus?: () => void }>()), was = useRef(0);
  useFocusEffect(useCallback(() => { void act.fresh('playlists'); }, []));
  const mine = d?.filter((p) => p.mine) ?? [], rest = d?.filter((p) => !p.mine) ?? [], add = (first?: boolean) => <Btn first={first} icon="plus" label="New playlist" onPress={() => setMake(true)} />;
  // The one the remote was on can be deleted on its own page.
  useEffect(() => { if (!TV || !here || !d || !was.current || d.some((p) => p.id === was.current)) return; const t = setTimeout(() => tiles.current.get((mine[0] ?? rest[0])?.id ?? 0)?.requestTVFocus?.(), 150); return () => clearTimeout(t); }, [here, d]);
  if (q.error && !d) return <Failed error={q.error} retry={() => void q.refetch()} />;
  const grid = (l: Playlist[], start: boolean) => <View style={{ flexDirection: 'row', flexWrap: 'wrap', gap, rowGap: 20, paddingHorizontal: PAD, paddingTop: 10 }}>{l.map((p, i) => <Tap key={p.id} ref={(r) => { if (r) tiles.current.set(p.id, r); else tiles.current.delete(p.id); }} onFocus={() => { was.current = p.id; }} scrollSnapAlign="center" first={TV && start && !i} grow={1.05} onPress={() => router.push(`/playlist/${p.id}`)} accessibilityLabel={`${p.name}, ${told(p)}`} style={{ width: w }}>{(f) => <><Ring on={f}><Mosaic art={p.art} size={w} /></Ring><T w={600} s={TV ? 13 : 14.5} numberOfLines={1} style={{ marginTop: 8 }}>{p.name}</T><T soft s={12.5} numberOfLines={1}>{p.mine ? told(p) : `${p.by} · ${told(p)}`}</T></>}</Tap>)}</View>;
  return <View style={{ flex: 1, paddingTop: safe.top + (TV ? 28 : 6) }}>
    <Title name="Playlists">{mine.length > 0 && add()}</Title>
    {!d ? <BoneGrid /> : <ScrollView {...STEPS} showsVerticalScrollIndicator={false} contentContainerStyle={{ flexGrow: 1, paddingBottom: safe.bottom + 40 }}>
      {mine.length > 0 ? grid(mine, true) : <Middle title={rest.length ? 'You have no playlists yet' : 'No playlists yet'} text="Put movies and episodes together in any order: a movie marathon, the good episodes, something for the kids. They play one after the other.">{add(true)}</Middle>}
      {rest.length > 0 && <View style={{ marginTop: 28 }}><T w={700} s={TV ? 16 : 18.5} style={{ paddingHorizontal: PAD }}>Shared with you</T>{grid(rest, false)}</View>}
    </ScrollView>}
    {make && <Sheet title="New playlist" onClose={() => setMake(false)}><Naming yes="Create" run={async (name) => { const id = await act.makePlaylist(name); setMake(false); router.push(`/playlist/${id}`); }} /></Sheet>}
  </View>;
}
