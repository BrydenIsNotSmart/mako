import { Fragment } from 'react';
import { ScrollView, View } from 'react-native';
import { router } from 'expo-router';
import { useSafeAreaInsets } from 'react-native-safe-area-context';
import { comingGroups, useComing, type Card } from '@mako/core';
import { BoneGrid, Poster, useGrid } from '../cards.tsx';
import { Art, Failed, Middle, PAD, Ring, STEPS, T, Tap, Title, TV } from '../kit.tsx';

/** What airs next of the shows here, and the films that are on their way in collections. */
export default function ComingUp() {
  const q = useComing(), safe = useSafeAreaInsets(), { gap, w } = useGrid(); let n = 0;
  if (q.error && !q.data) return <Failed error={q.error} retry={() => void q.refetch()} />;
  return <View style={{ flex: 1, paddingTop: safe.top + (TV ? 28 : 10) }}><Title name="Coming up" />
    {!q.data ? <BoneGrid /> : !q.data.length ? <Middle title="Nothing announced" text="Once a new episode of a show here, or the next film of a collection, has a date, you will find it on this page." />
      : <ScrollView {...STEPS} snapToItemPadding={TV ? 48 : undefined} /* Room for the heading above the first ones. */ showsVerticalScrollIndicator={false} contentContainerStyle={{ paddingHorizontal: PAD, paddingBottom: safe.bottom + 40 }}>{comingGroups(q.data).map(([name, l]) => <Fragment key={name}><T w={700} s={TV ? 16 : 18.5} style={{ marginTop: 14, marginBottom: 12 }}>{name}</T>
        <View style={{ flexDirection: 'row', flexWrap: 'wrap', gap, rowGap: 18 }}>{l.map((x) => { const first = TV && n++ === 0;
          // A film that is not here yet has no page of its own.
          return x.id ? <Poster key={`t${x.id}`} c={{ ...(x as Card), left: 0 }} width={w} first={first} /> : <Tap key={`f${x.tmdb}`} first={first} scrollSnapAlign="start" grow={1.06} accessibilityLabel={`${x.title}, ${x.note}`} onPress={() => x.tmdb && router.push(`/found/movie/${x.tmdb}` as '/')} style={{ width: w }}><Ring><Art title={x.title} src={x.poster} width={w} /></Ring><T w={600} s={TV ? 13 : 14} numberOfLines={1} style={{ marginTop: 8 }}>{x.title}</T><T soft s={12.5} numberOfLines={1}>{x.note}</T></Tap>; })}</View></Fragment>)}</ScrollView>}
  </View>;
}
