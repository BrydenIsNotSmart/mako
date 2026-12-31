import { memo, type ReactNode } from 'react';
import { FlatList, ScrollView, StyleSheet, TVFocusGuideView, useWindowDimensions, View } from 'react-native';
import { router } from 'expo-router';
import { LinearGradient } from 'expo-linear-gradient';
import { episodeCode, hueOf, nowS, span, useMe, type Card, type OnNow, type Person } from '@mako/core';
import { Art, Avatar, Bar, Bone, BoneRail, Bones, Brand, Ring, Icon, Logo, PAD, Pic, PosterMarks, st, STEPS, T, Tap, TV, useC } from './kit.tsx';
import { openMenu } from './menu.tsx';
import { useMyTvs } from './remote.tsx';
import { useSafeAreaInsets } from 'react-native-safe-area-context';
import { genreHex } from '@mako/core';

export const watchPath = (c: Card) => (c.kind === 'movie' ? `/watch/movie/${c.id}` : c.episode ? `/watch/episode/${c.episode.id}` : `/title/${c.id}`) as `/${string}`;
export const POSTER = TV ? 112 : 118, WIDE = TV ? 216 : 236;
export const Poster = memo(function Poster({ c, width = POSTER, onFocus, first, note }: { c: Card; width?: number; onFocus?: (c: Card) => void; first?: boolean; /** Under the title, instead of the year */ note?: string }) {
  const t = c.together;
  return <Tap scrollSnapAlign="start" first={first} onFocus={onFocus && (() => onFocus(c))} onPress={() => router.push(t ? { pathname: '/watch/[kind]/[id]', params: { kind: t.kind, id: String(t.id), with: t.code } } : `/title/${c.id}`)} onLongPress={t ? undefined : () => openMenu(c)} grow={1.06} accessibilityLabel={t ? `Watch ${c.title} with ${t.who.join(' and ')}` : `${c.title}${c.year ? `, ${c.year}` : ''}`} style={{ width }}><Ring><Art title={c.title} src={c.poster} width={width}><PosterMarks c={c} /></Art></Ring><T w={600} s={TV ? 13 : 14} numberOfLines={1} style={{ marginTop: 8 }}>{c.title}</T><T soft s={12.5} numberOfLines={1}>{t ? `With ${t.who.join(', ')}` : note ?? c.note ?? c.year ?? ''}</T></Tap>;
});
export const Going = memo(function Going({ c, onFocus, first }: { c: Card; onFocus?: (c: Card) => void; first?: boolean }) {
  const e = c.episode;
  return <Tap first={first} onFocus={onFocus && (() => onFocus(c))} onPress={() => router.push(watchPath(c))} onLongPress={() => openMenu(c, true)} grow={1.05} accessibilityLabel={`Continue ${c.title}`} style={{ width: WIDE }}><Ring><Art title={c.title} src={e?.still ?? c.backdrop} wide width={WIDE}>{c.progress ? <Bar at={c.progress} style={st.under} /> : null}</Art></Ring><T w={600} s={14} numberOfLines={1} style={{ marginTop: 8 }}>{c.title}</T><T soft s={12.5} numberOfLines={1}>{e ? `${episodeCode(e)} · ${e.name}` : c.runtime && c.progress ? `${span(c.runtime * 60 * (1 - c.progress))} left` : c.year}</T></Tap>;
});
export const Now = memo(function Now({ c, onFocus }: { c: OnNow; onFocus?: () => void }) {
  const p = c.programme, n = nowS();
  const C = useC(); return <Tap onFocus={onFocus} ring grow={1.04} onPress={() => router.navigate({ pathname: '/live', params: { ch: c.id } })} style={{ width: WIDE, padding: 12, gap: 8, borderRadius: C.r(12), backgroundColor: (C.style.guide && genreHex(c.genre)) || (C.style.guide ? C.lift : C.raise) }}><View style={[st.row, { gap: 9 }]}><Logo id={c.id} name={c.name} has={c.logo} w={44} /><T w={600} s={13} numberOfLines={1} style={{ flex: 1 }}>{c.name}</T></View><T w={700} s={15} numberOfLines={2} style={{ minHeight: 40 }}>{p?.title ?? 'Live'}</T>{p && <><T s={12.5} c="#ffffffcc">{span(p.stop - n)} left</T><Bar at={(n - p.start) / (p.stop - p.start)} /></>}</Tap>;
});
/** A sideways row. On a TV the focused card slides to the left edge and the row remembers where you were. */
export function Rail<X>({ title, data, width, render, id, more, high = width * (width > 150 ? 0.5625 : 1.5) }: { title: string; data: X[]; width: number; render: (x: X, i: number) => ReactNode; id: (x: X) => string | number; more?: () => void; /** How tall the last card, See all, is */ high?: number }) {
  const step = width + 14, C = useC();
  return <TVFocusGuideView autoFocus trapFocusLeft trapFocusRight scrollSnapAlign="center" style={{ marginTop: TV ? 7 : 24 }}>
    <View style={[st.row, { paddingHorizontal: PAD, gap: 12 }]}><T w={700} s={TV ? 16 : 18.5}>{title}</T>{more && !TV && <Tap onPress={more} hitSlop={10}><T w={600} s={14} c={C.soft}>See all</T></Tap>}</View>
    <FlatList {...STEPS} removeClippedSubviews /* The card on the left peeks in here, so the remote gets there anyway. */ snapToItemPadding={PAD} horizontal data={data} keyExtractor={(x) => String(id(x))} showsHorizontalScrollIndicator={false} contentContainerStyle={{ paddingHorizontal: PAD, gap: 14, paddingVertical: TV ? 13 : 10, paddingRight: TV ? 700 : PAD }} getItemLayout={(_, i) => ({ length: step, offset: PAD + step * i, index: i })} initialNumToRender={TV ? 9 : 5} maxToRenderPerBatch={TV ? 4 : 10} windowSize={7}
      renderItem={({ item, index }) => <View collapsable={false} scrollSnapAlign="start">{render(item, index)}</View>}
      ListFooterComponent={TV && more ? <Tap onPress={more} ring lit={{ backgroundColor: C.glassUp }} accessibilityLabel={`See all, ${title}`} style={{ width: 96, height: high, borderRadius: C.r(10), backgroundColor: C.glass, alignItems: 'center', justifyContent: 'center', gap: 6 }}><Icon n="right" size={22} /><T w={600} s={13}>See all</T></Tap> : undefined} />
  </TVFocusGuideView>;
}
export function Header({ title, back }: { title?: string; /** Leads back to where somebody came from */ back?: () => void }) {
  const safe = useSafeAreaInsets(), me = useMe().data!, tvs = useMyTvs(); if (TV) return null;
  return <View style={[st.row, { paddingTop: safe.top + 8, paddingBottom: 8, paddingHorizontal: PAD, gap: 14 }]}>{back && <Tap hitSlop={10} onPress={back} accessibilityLabel="Back"><Icon n="left" size={26} /></Tap>}{title ? <T w={800} s={28} numberOfLines={1} style={{ flex: 1 }}>{title}</T> : <><Brand /><View style={{ flex: 1 }} /></>}{tvs.length > 0 && <Tap hitSlop={10} onPress={() => router.push('/remote')} accessibilityLabel="TV remote"><Icon n="remote" size={24} /></Tap>}<Tap hitSlop={10} onPress={() => router.push('/search')} accessibilityLabel="Search"><Icon n="search" size={24} /></Tap><Tap hitSlop={5} onPress={() => router.push('/you')} accessibilityLabel={`${me.name}, account`}><Avatar name={me.name} hue={me.hue} face={me.face} /></Tap></View>;
}
/** The top of Home and Discover on a TV: what the remote is on. The title stays put, whatever arrives below it, and the rows start right under this. */
export const CROWN = 144;
/** Its picture, darker along the edges and behind the tabs, so everything on it can be read. */
export const CrownArt = memo(function CrownArt({ src }: { src: string | null }) {
  const C = useC();
  return <View style={{ position: 'absolute', right: 0, top: -62, width: 640, height: 360 }}>{src && <Pic src={src} w={1280} style={StyleSheet.absoluteFill} transition={350} contentPosition="top" />}
    <LinearGradient colors={[C.bg, `${C.bg}c4`, `${C.bg}00`]} start={{ x: 0, y: 0 }} end={{ x: 0.86, y: 0 }} style={StyleSheet.absoluteFill} /><LinearGradient colors={[`${C.bg}00`, C.bg]} start={{ x: 0, y: 0.35 }} end={{ x: 0, y: 0.94 }} style={StyleSheet.absoluteFill} /><LinearGradient colors={[`${C.bg}d8`, `${C.bg}90`, `${C.bg}00`]} style={{ position: 'absolute', left: 0, right: 0, top: 0, height: 120 }} /></View>;
});
export const Crown = ({ title, line, text }: { title: string; line: string; text?: string | null }) => <View style={{ position: 'absolute', left: PAD, top: 0, width: 520, height: CROWN - 8, justifyContent: 'flex-end' }}>
  <T w={800} s={title.length > 26 ? 26 : 36} numberOfLines={2}>{title}</T><T w={500} s={14} soft style={{ marginTop: 6 }} numberOfLines={1}>{line}</T><View style={{ height: 46, paddingTop: 7 }}><T soft s={14} numberOfLines={2}>{text}</T></View></View>;
/** The page of one movie or show: its picture behind the top, everything else over it. */
export function Stage({ backdrop, head, children, over }: { backdrop: string | null; head: ReactNode; children: ReactNode; over?: ReactNode }) {
  const C = useC(), safe = useSafeAreaInsets(), { width, height } = useWindowDimensions(), wide = TV || width > height, art = wide ? { width: Math.min(width * 0.72, height * 1.6), height: Math.min(width * 0.405, height * 0.9) } : { width, height: width * 0.72 };
  return <View style={{ flex: 1, backgroundColor: C.bg }}>
    <ScrollView {...STEPS} showsVerticalScrollIndicator={false} contentContainerStyle={{ paddingBottom: safe.bottom + 40 }}>
      <View style={{ position: 'absolute', top: 0, right: 0, ...art }}>{backdrop && <Pic src={backdrop} w={1280} style={StyleSheet.absoluteFill} contentPosition="top" transition={400} />}<LinearGradient colors={[`${C.bg}00`, C.bg]} start={{ x: 0, y: 0.45 }} end={{ x: 0, y: 1 }} style={StyleSheet.absoluteFill} />{wide && <LinearGradient colors={[C.bg, `${C.bg}d9`, `${C.bg}00`]} locations={[0, 0.45, 1]} start={{ x: 0, y: 0 }} end={{ x: 0.72, y: 0 }} style={StyleSheet.absoluteFill} />}</View>
      <View collapsable={false} scrollSnapAlign="start" style={{ paddingTop: wide ? (TV ? 84 : safe.top + 60) : art.height - 34, paddingHorizontal: PAD, paddingBottom: TV ? 8 : 0, maxWidth: wide ? 600 : undefined }}>{head}</View>
      {children}
    </ScrollView>
    {over}
    {!TV && <Tap onPress={() => (router.canGoBack() ? router.back() : router.replace('/'))} hitSlop={10} accessibilityLabel="Back" style={{ position: 'absolute', left: 12, top: safe.top + 8, width: 42, height: 42, borderRadius: C.pill, backgroundColor: C.shade, alignItems: 'center', justifyContent: 'center' }}><Icon n="left" size={22} /></Tap>}
  </View>;
}
/** Actors and makers. With `open` each leads to what else they are in. Without it a TV leaves them out, because the remote could only stop there for nothing. */
export const Cast = ({ people, open }: { people: Person[]; open?: boolean }) => {
  const C = useC(); if (!people.length || (TV && !open)) return null;
  return <Rail title={open ? 'Cast and crew' : 'Cast'} data={people} width={86} id={(p) => p.name + p.role} render={(p) => <Tap disabled={!open} onPress={() => router.push({ pathname: '/person/[name]', params: { name: p.name } })} grow={1.06} accessibilityLabel={p.role ? `${p.name}, ${p.role}` : p.name} style={{ width: 86, alignItems: 'center' }}><Ring r={99}>{p.image ? <Pic src={p.image} w={200} contentPosition="top" style={{ width: 86, height: 86, borderRadius: 99, backgroundColor: C.raise }} /> : <Avatar name={p.name} hue={hueOf(p.name)} size={86} />}</Ring><T w={600} s={13} center numberOfLines={2} style={{ marginTop: 7 }}>{p.name}</T><T soft s={12} center numberOfLines={1}>{p.role}</T></Tap>} />;
};
/** For a long list on a TV: its rows are drawn in small portions, so the remote never waits for a large one, and it stays in the list until the next row is there. */
export const GRID = TV ? { nativeID: 'list', maxToRenderPerBatch: 2, updateCellsBatchingPeriod: 16 } : {};
/** How many posters fit next to each other, and how wide each is. */
export function useGrid() { const { width } = useWindowDimensions(), gap = 14, cols = TV ? 7 : Math.max(3, Math.floor((width - PAD * 2 + gap) / (POSTER + gap))); return { gap, cols, w: Math.floor((width - PAD * 2 - gap * (cols - 1)) / cols) }; }
export function BoneGrid() { const { gap, cols, w } = useGrid(); return <Bones style={{ flexDirection: 'row', flexWrap: 'wrap', gap, rowGap: 18, paddingHorizontal: PAD, paddingTop: TV ? 13 : 10 }}>{Array.from({ length: cols * (TV ? 2 : 4) }, (_, i) => <View key={i}><Bone w={w} h={w * 1.5} r={10} /><Bone w={w * 0.75} h={12} style={{ marginTop: 10 }} /><Bone w={w * 0.35} h={10} style={{ marginTop: 7 }} /></View>)}</Bones>; }
export function BonePage() {
  const safe = useSafeAreaInsets(), { width, height } = useWindowDimensions(), wide = TV || width > height;
  return <Bones style={{ paddingTop: wide ? (TV ? 84 : safe.top + 60) : width * 0.72 - 34 }}><View style={{ paddingHorizontal: PAD, gap: 13 }}><Bone w={TV ? 340 : 230} h={36} r={9} /><Bone w={190} h={14} /><View style={{ gap: 8, marginTop: 4 }}><Bone w={wide ? 520 : '100%'} h={13} /><Bone w={wide ? 490 : '94%'} h={13} /><Bone w={wide ? 300 : '60%'} h={13} /></View><View style={{ flexDirection: 'row', gap: 9, marginTop: 6 }}><Bone w={118} h={TV ? 38 : 44} r={99} /><Bone w={104} h={TV ? 38 : 44} r={99} /></View></View><BoneRail w={WIDE} h={WIDE * 0.5625} /></Bones>;
}
