import { memo, type ReactNode } from 'react';
import { FlatList, TVFocusGuideView, View } from 'react-native';
import { router } from 'expo-router';
import { episodeCode, nowS, span, useMe, type Card, type OnNow } from '@mako/core';
import { Art, Avatar, Bar, Brand, Halo, Icon, Logo, PAD, PosterMarks, st, STEPS, T, Tap, TV, useC } from './kit.tsx';
import { useMyTvs } from './remote.tsx';
import { useSafeAreaInsets } from 'react-native-safe-area-context';
import { genreHex } from '@mako/core';

export const watchPath = (c: Card) => (c.kind === 'movie' ? `/watch/movie/${c.id}` : c.episode ? `/watch/episode/${c.episode.id}` : `/title/${c.id}`) as `/${string}`;
export const POSTER = TV ? 112 : 118, WIDE = TV ? 216 : 236;
export const Poster = memo(function Poster({ c, width = POSTER, onFocus, first }: { c: Card; width?: number; onFocus?: () => void; first?: boolean }) {
  return <Tap scrollSnapAlign="start" first={first} onFocus={onFocus} onPress={() => router.push(`/title/${c.id}`)} grow={1.06} accessibilityLabel={`${c.title}${c.year ? `, ${c.year}` : ''}`} style={{ width }}>{(f) => <><Ring on={f}><Art title={c.title} src={c.poster} width={width}><PosterMarks c={c} /></Art></Ring><T w={600} s={TV ? 13 : 14} numberOfLines={1} style={{ marginTop: 8 }}>{c.title}</T><T soft s={12.5}>{c.year ?? ''}</T></>}</Tap>;
});
export const Ring = ({ on, children }: { on: boolean; children: ReactNode }) => <View>{children}{on && <Halo />}</View>;
export const Going = memo(function Going({ c, onFocus, first }: { c: Card; onFocus?: () => void; first?: boolean }) {
  const e = c.episode;
  return <Tap first={first} onFocus={onFocus} onPress={() => router.push(watchPath(c))} onLongPress={() => router.push(`/title/${c.id}`)} grow={1.05} accessibilityLabel={`Continue ${c.title}`} style={{ width: WIDE }}>{(f) => <><Ring on={f}><Art title={c.title} src={e?.still ?? c.backdrop} wide width={WIDE}>{c.progress ? <Bar at={c.progress} style={st.under} /> : null}</Art></Ring><T w={600} s={14} numberOfLines={1} style={{ marginTop: 8 }}>{c.title}</T><T soft s={12.5} numberOfLines={1}>{e ? `${episodeCode(e)} · ${e.name}` : c.runtime && c.progress ? `${span(c.runtime * 60 * (1 - c.progress))} left` : c.year}</T></>}</Tap>;
});
export const Now = memo(function Now({ c, onFocus }: { c: OnNow; onFocus?: () => void }) {
  const p = c.programme, n = nowS();
  return <Tap onFocus={onFocus} ring grow={1.04} onPress={() => router.navigate({ pathname: '/live', params: { ch: c.id } })} style={{ width: WIDE, padding: 12, gap: 8, borderRadius: 12, backgroundColor: genreHex(c.genre) }}><View style={[st.row, { gap: 9 }]}><Logo id={c.id} name={c.name} has={c.logo} w={44} /><T w={600} s={13} numberOfLines={1} style={{ flex: 1 }}>{c.name}</T></View><T w={700} s={15} numberOfLines={2} style={{ minHeight: 40 }}>{p?.title ?? 'Live'}</T>{p && <><T s={12.5} c="#ffffffcc">{span(p.stop - n)} left</T><Bar at={(n - p.start) / (p.stop - p.start)} /></>}</Tap>;
});
/** A sideways row. On a TV the focused card slides to the left edge and the row remembers where you were. */
export function Rail<X>({ title, data, width, render, id, more }: { title: string; data: X[]; width: number; render: (x: X, i: number) => ReactNode; id: (x: X) => string | number; more?: () => void }) {
  const step = width + 14, C = useC();
  return <TVFocusGuideView autoFocus trapFocusLeft trapFocusRight scrollSnapAlign="center" style={{ marginTop: TV ? 10 : 24 }}>
    <View style={[st.row, { paddingHorizontal: PAD, gap: 12 }]}><T w={700} s={TV ? 16 : 18.5}>{title}</T>{more && !TV && <Tap onPress={more} hitSlop={10}><T w={600} s={14} c={C.soft}>See all</T></Tap>}</View>
    <FlatList {...STEPS} snapToItemPadding={PAD} horizontal data={data} keyExtractor={(x) => String(id(x))} showsHorizontalScrollIndicator={false} contentContainerStyle={{ paddingHorizontal: PAD, gap: 14, paddingVertical: 10, paddingRight: TV ? 700 : PAD }} getItemLayout={(_, i) => ({ length: step, offset: PAD + step * i, index: i })} initialNumToRender={TV ? 9 : 5} windowSize={7}
      renderItem={({ item, index }) => <View collapsable={false} scrollSnapAlign="start">{render(item, index)}</View>} />
  </TVFocusGuideView>;
}
export function Header({ title }: { title?: string }) {
  const safe = useSafeAreaInsets(), me = useMe().data!, tvs = useMyTvs(); if (TV) return null;
  return <View style={[st.row, { paddingTop: safe.top + 8, paddingBottom: 8, paddingHorizontal: PAD, gap: 14 }]}>{title ? <T w={800} s={28}>{title}</T> : <Brand />}<View style={{ flex: 1 }} />{tvs.length > 0 && <Tap hitSlop={8} onPress={() => router.push('/remote')} accessibilityLabel="TV remote"><Icon n="remote" size={24} /></Tap>}<Tap hitSlop={8} onPress={() => router.push('/search')} accessibilityLabel="Search"><Icon n="search" size={24} /></Tap><Tap onPress={() => router.push('/you')} accessibilityLabel={`${me.name}, account`}><Avatar name={me.name} hue={me.hue} /></Tap></View>;
}
