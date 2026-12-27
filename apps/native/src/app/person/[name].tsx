import { useState } from 'react';
import { ScrollView, useWindowDimensions, View } from 'react-native';
import { useLocalSearchParams } from 'expo-router';
import { useSafeAreaInsets } from 'react-native-safe-area-context';
import { date, hueOf, plural, useMe, usePerson, type PersonPage } from '@mako/core';
import { BoneGrid, Poster, POSTER, Rail, useGrid } from '../../cards.tsx';
import { FindPoster } from '../../discover.tsx';
import { Avatar, Failed, PAD, Pic, STEPS, T, Tap, Tint, Title, TV, useC } from '../../kit.tsx';

export default function Person() {
  const { name } = useLocalSearchParams<{ name: string }>(), q = usePerson(name), safe = useSafeAreaInsets();
  return <Tint hue={hueOf(name)}>{q.error && !q.data ? <Failed error={q.error} retry={() => void q.refetch()} /> : <View style={{ flex: 1, paddingTop: safe.top + (TV ? 0 : 6) }}>{!TV && <Title name="" />}{q.data ? <Whole key={name} p={q.data} /> : <View style={{ paddingTop: TV ? 60 : 0 }}><BoneGrid /></View>}</View>}</Tint>;
}
const WORK: Record<string, string> = { Acting: 'Actor', Directing: 'Director', Writing: 'Writer', Production: 'Producer', Sound: 'Composer', Camera: 'Cinematographer', Editing: 'Editor' };
/** Whole years between two days. */
const years = (from: string, to: string | null) => { const a = new Date(`${from}T12:00`), b = to ? new Date(`${to}T12:00`) : new Date(), n = b.getFullYear() - a.getFullYear() - (b.getMonth() < a.getMonth() || (b.getMonth() === a.getMonth() && b.getDate() < a.getDate()) ? 1 : 0); return Number.isFinite(n) ? n : null; };
function Whole({ p }: { p: PersonPage }) {
  const C = useC(), me = useMe().data!, safe = useSafeAreaInsets(), { gap, w } = useGrid(), { width } = useWindowDimensions(), [all, setAll] = useState(false), age = p.born ? years(p.born, p.died) : null, size = TV ? 150 : 104;
  const born = p.born && `Born ${date(p.born)}${age !== null && !p.died ? `, ${age} years old` : ''}`, died = p.died && `Died ${date(p.died)}${age !== null ? `, aged ${age}` : ''}`, bio = <T soft numberOfLines={TV ? 5 : all ? undefined : 5} style={{ marginTop: 12 }}>{p.bio}</T>;
  return <ScrollView {...STEPS} showsVerticalScrollIndicator={false} contentContainerStyle={{ paddingTop: TV ? 36 : 0, paddingBottom: safe.bottom + 40 }}>
    <View style={{ paddingHorizontal: PAD }}><View style={{ flexDirection: 'row', alignItems: 'center', gap: TV ? 26 : 16 }}>{p.image ? <Pic src={p.image} w={400} contentPosition="top" style={{ width: size, height: size, borderRadius: 99, backgroundColor: C.raise }} /> : <View style={{ borderRadius: 99, overflow: 'hidden' }}><Avatar name={p.name} hue={hueOf(p.name)} size={size > 90 ? 90 : size} /></View>}
      <View style={{ flex: 1 }}>{!!p.work && <T w={600} s={13.5} soft>{WORK[p.work] ?? p.work}</T>}<T w={800} s={TV ? 34 : 28} style={{ marginTop: 2 }}>{p.name}</T>{[born, died, p.place].filter(Boolean).map((x) => <T key={x} soft s={13.5} style={{ marginTop: 3 }}>{x}</T>)}{TV && !!p.bio && <View style={{ maxWidth: 640 }}>{bio}</View>}</View></View>
      {!TV && !!p.bio && <Tap onPress={() => setAll(!all)} accessibilityLabel={p.bio} style={{ maxWidth: Math.min(width, 700) }}>{bio}</Tap>}</View>
    <View style={{ flexDirection: 'row', alignItems: 'baseline', gap: 10, paddingHorizontal: PAD, marginTop: TV ? 20 : 26, marginBottom: 12 }}><T w={700} s={TV ? 16 : 18.5}>In your library</T><T soft s={13}>{plural(p.here.length, 'title')}</T></View>
    <View style={{ flexDirection: 'row', flexWrap: 'wrap', gap, rowGap: 18, paddingHorizontal: PAD }}>{p.here.map((c, i) => <Poster key={c.id} c={c} width={w} note={c.role || undefined} first={TV && !i} />)}</View>
    {me.discover && p.away.length > 0 && <Rail title="Also known for" data={p.away} width={POSTER} id={(f) => f.kind + f.id} render={(f) => <FindPoster f={f} />} />}
  </ScrollView>;
}
