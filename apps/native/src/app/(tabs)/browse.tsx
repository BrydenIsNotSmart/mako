import { useCallback, useRef } from 'react';
import { ScrollView, useWindowDimensions, View } from 'react-native';
import { router, useFocusEffect } from 'expo-router';
import { HUE, hex, shelfLine, useApart, useComing, useMe, useShelves, type Shelf } from '@mako/core';
import { up } from '../../back.ts';
import { Header } from '../../cards.tsx';
import { useMayKeep } from '../../downloads.tsx';
import { useKept } from '../../kept.ts';
import { attempt, Bone, Bones, Btn, Failed, Icon, Middle, PAD, Pic, STEPS, T, Tap, TV, useC, Ring } from '../../kit.tsx';
import { useHasMusic } from '../../music.tsx';

type Node = View & { requestTVFocus?: () => void };
const ICONS = { movie: 'film', show: 'shows', mixed: 'folder', music: 'music' } as const, PATHS = { movie: '/movies', show: '/shows', mixed: '/mixed', music: '/music' } as const;
const GAP = TV ? 16 : 12, HIGH = TV ? 140 : 128;
/** Every library in one place. */
export default function Browse() {
  const me = useMe().data!, q = useShelves(), split = useApart(), soon = useComing(), tunes = useHasMusic(), kept = useKept(), keeps = useMayKeep(), able = me.findsSubs !== undefined, { width } = useWindowDimensions(), nodes = useRef<Record<string, Node | null>>({}), last = useRef(''), { refetch } = q;
  // Coming back out of a library, the remote is on its tile again.
  useFocusEffect(useCallback(() => { if (me.apart !== undefined) void refetch(); if (!TV || !up.enter) return; up.enter = false; setTimeout(() => nodes.current[last.current]?.requestTVFocus?.(), 60); }, []));
  if (q.error && !q.data) return <Failed error={q.error} retry={() => void q.refetch()} />;
  const items = q.data?.items.filter((s) => s.kind !== 'music' || tunes), cols = TV ? 3 : Math.max(1, Math.floor((width - PAD * 2 + GAP) / 330)), w = Math.floor((width - PAD * 2 - GAP * (cols - 1)) / cols), id = (s: Shelf) => `${s.kind}${s.library}`;
  const open = (s: Shelf) => { last.current = id(s); up.enter = TV; router.navigate({ pathname: PATHS[s.kind], params: { in: String(s.library) } }); };
  if (items && !items.length) return <View style={{ flex: 1 }}><Header title="Browse" /><Middle title="No libraries yet" text={me.admin ? 'Add a folder of movies, shows or music in the web app, and it will appear here.' : 'The owner of this server has not added any that you can open.'} /></View>;
  return <View style={{ flex: 1 }}><Header title="Browse" />
    <ScrollView {...STEPS} showsVerticalScrollIndicator={false} contentContainerStyle={{ paddingHorizontal: PAD, paddingTop: TV ? 12 : 4, paddingBottom: 40 }}>
      {!items ? <Bones style={{ flexDirection: 'row', flexWrap: 'wrap', gap: GAP }}>{[0, 1, 2].map((i) => <Bone key={i} w={w} h={HIGH} r={14} />)}</Bones>
        : <View style={{ flexDirection: 'row', flexWrap: 'wrap', gap: GAP }}>{items.map((s) => <Tile key={id(s)} s={s} width={w} take={(n) => { nodes.current[id(s)] = n; }} go={() => open(s)} />)}</View>}
      {items && <View style={{ flexDirection: 'row', flexWrap: 'wrap', gap: 9, marginTop: 20 }}><Btn icon="heart" label="My list" onPress={() => router.push('/list')} />
        {able && <Btn icon="queue" label="Playlists" onPress={() => router.push('/playlists')} />}
        {!!soon.data?.length && <Btn icon="calendar" label="Coming up" onPress={() => router.push('/coming')} />}
        {(keeps || kept.length > 0) && !TV && <Btn icon="save" label="Downloads" onPress={() => router.push('/downloads')} />}
        {q.data!.several && <Btn quiet label={split.apart ? 'Combine libraries' : 'Keep libraries separate'} onPress={() => attempt(split.set(!split.apart))} />}</View>}
    </ScrollView></View>;
}
function Tile({ s, width, take, go }: { s: Shelf; width: number; take: (n: Node | null) => void; go: () => void }) {
  const C = useC(), square = s.kind === 'music', w = square ? 98 : 88, h = square ? 98 : 132, step = TV ? 24 : square ? 28 : 30, art = s.art.slice(0, 3), line = shelfLine(s);
  return <Tap ref={take} scrollSnapAlign="center" grow={1.03} onPress={go} accessibilityLabel={[s.name, line].filter(Boolean).join(', ')} style={{ width }}><Ring><View style={{ height: HIGH, borderRadius: C.r(12), overflow: 'hidden', backgroundColor: hex(0.34, C.style.hue === -1 && s.hue === null ? 0 : 0.06, s.hue ?? C.style.hue ?? HUE), padding: 15 }}>
    {art.map((a, i) => <View key={a} style={{ position: 'absolute', zIndex: 3 - i, right: 15 + (art.length - 1 - i) * step, top: 15 + i * 9, width: w, height: h, borderRadius: C.r(7), overflow: 'hidden', borderWidth: 1, borderColor: '#ffffff14', elevation: 6 - i, backgroundColor: C.raise }}><Pic src={a} w={320} style={{ flex: 1 }} contentFit="cover" /></View>)}
    <Icon n={ICONS[s.kind]} size={22} /><View style={{ flex: 1 }} /><View style={{ width: width - 30 - (art.length ? w + (art.length - 1) * step + 12 : 0) }}><T w={800} s={TV ? 18 : 20} numberOfLines={2}>{s.name}</T>{!!line && <T s={13.5} c="#ffffffc8" style={{ marginTop: 2 }}>{line}</T>}</View>
  </View></Ring></Tap>;
}
