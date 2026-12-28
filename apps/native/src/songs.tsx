import { useState, type ReactElement, type ReactNode } from 'react';
import { FlatList, StyleSheet, TVFocusGuideView, View } from 'react-native';

import { LinearGradient } from 'expo-linear-gradient';
import { useSafeAreaInsets } from 'react-native-safe-area-context';
import { useMusic, useOnAir, type Track } from '@mako/core';
import { cellOf, Held, Slot } from './drag.tsx';
import { BoneRows, Bones, Bone, Btn, Icon, PAD, Pic, st, STEPS, T, Tap, Title, TV, useC } from './kit.tsx';
import { SONG, SongRow, usePlay, useSongs } from './music.tsx';

/** The light of a cover behind the top of a page. */
export const Glow = ({ src }: { src: string | null }) => { const C = useC(); return src ? <View pointerEvents="none" style={{ position: 'absolute', left: 0, right: 0, top: 0, height: 460 }}><Pic src={src} w={320} blurRadius={50} style={[StyleSheet.absoluteFill, { opacity: 0.42 }]} /><LinearGradient colors={[`${C.bg}30`, `${C.bg}b0`, C.bg]} locations={[0, 0.6, 1]} style={StyleSheet.absoluteFill} /></View> : null; };
/** A page in the color of what is on it. */
export const Ground = ({ children }: { children: ReactNode }) => { const C = useC(); return <View style={{ flex: 1, backgroundColor: C.bg }}>{children}</View>; };
/** The large buttons. When it is on already, the first one pauses it. */
export function Start({ from, title, shuffle = true, children }: { from: string; title?: string; shuffle?: boolean; children?: ReactNode }) {
  const air = useOnAir(), m = useMusic(), play = usePlay(), mine = air?.from === from, on = mine && air.playing;
  return <TVFocusGuideView autoFocus style={[st.row, { gap: 9, marginTop: 16, flexWrap: 'wrap' }]}><Btn main first icon={on ? 'pause' : 'play'} label={on ? 'Pause' : 'Play'} onPress={() => (mine ? m.toggle() : play(from, { title }))} />{shuffle && <Btn icon="shuffle" label="Shuffle" onPress={() => play(from, { shuffle: true, title })} />}{children}</TVFocusGuideView>;
}
/** The top of an album or a playlist: its picture, its name and the buttons. */
export function Top({ art, kicker, name, line, children }: { art: (size: number) => ReactNode; kicker: string; name: string; line: ReactNode; children?: ReactNode }) {
  return <View collapsable={false} scrollSnapAlign="start" style={{ paddingHorizontal: PAD, paddingBottom: 14 }}><View style={{ flexDirection: 'row', gap: TV ? 26 : 16, alignItems: 'center' }}>{art(TV ? 172 : 128)}<View style={{ flex: 1 }}><T w={600} s={13} soft>{kicker}</T><T w={800} s={TV ? 34 : 25} numberOfLines={3} style={{ marginTop: 3 }}>{name}</T><View style={{ marginTop: 5 }}>{line}</View>{TV && children}</View></View>{!TV && children}</View>;
}
export const ListBones = () => <><Bones style={{ flexDirection: 'row', gap: 16, paddingHorizontal: PAD, paddingBottom: 26 }}><Bone w={TV ? 172 : 128} h={TV ? 172 : 128} r={10} /><View style={{ gap: 10, justifyContent: 'center' }}><Bone w={150} h={24} /><Bone w={110} h={13} /></View></Bones><BoneRows w={48} /></>;
export type Row = Track | { part: string };
const id = (r: Row) => ('part' in r ? -1 : r.entry ?? r.id), Cell = cellOf(id);
/** A page that is mostly songs. */
export function SongPage({ rows, glow, head, foot, none, start, numbers, cover = true, artist, order, out }: { rows: Row[]; glow?: string | null; head: ReactElement; foot?: ReactElement; none?: ReactElement; start: (t: Track) => void; numbers?: boolean; cover?: boolean; artist?: (t: Track) => boolean; /** Gets the songs in their new order */ order?: (l: Track[]) => void; out?: (t: Track) => void }) {
  const safe = useSafeAreaInsets(), s = useSongs(start), [drag, setDrag] = useState<{ from: number; to: number } | null>(null), [mine, setMine] = useState<{ of: Row[]; l: Row[] } | null>(null), list = mine?.of === rows ? mine.l : rows, held = drag ? list[drag.from] : null;
  const move = (from: number, to: number) => { if (from === to || !list[to]) return; const l = [...list]; l.splice(to, 0, ...l.splice(from, 1)); setMine({ of: rows, l }); order?.(l as Track[]); };
  return <Ground>{glow !== undefined && <Glow src={glow} />}<View style={{ flex: 1, paddingTop: safe.top + (TV ? 34 : 6) }}>{!TV && <Title name="" />}
    <Held.Provider value={held ? id(held) : null}><FlatList {...STEPS} snapToItemPadding={24} data={list} extraData={[s.air, drag]} scrollEnabled={!drag} CellRendererComponent={TV || !order ? undefined : Cell} keyExtractor={(r) => ('part' in r ? r.part : String(id(r)))} ListHeaderComponent={head} ListFooterComponent={foot} ListEmptyComponent={none} showsVerticalScrollIndicator={false} contentContainerStyle={{ flexGrow: 1, paddingBottom: safe.bottom + 40 }} initialNumToRender={12} windowSize={9}
      renderItem={({ item: r, index: i }) => { if ('part' in r) return <View style={[st.row, { gap: 9, paddingHorizontal: PAD, paddingTop: 16, paddingBottom: 6 }]}><Icon n="disc" size={17} /><T w={700} s={15}>{r.part}</T></View>;
        const row = (lead?: ReactNode) => <View style={{ paddingHorizontal: PAD - 8, backgroundColor: drag?.from === i ? '#ffffff1c' : undefined }}><SongRow t={r} n={numbers ? r.number || i + 1 : i + 1} cover={cover} album artist={artist?.(r)} on={s.on(r)} play={s.play} lead={lead} out={out && (() => out(r))} move={TV && order ? { up: i ? () => move(i, i - 1) : undefined, down: i < list.length - 1 ? () => move(i, i + 1) : undefined } : undefined} /></View>;
        return order && !TV ? <Slot high={SONG} drag={drag} i={i} grip={{ len: list.length, set: setDrag, drop: move }}>{row}</Slot> : row(); }} /></Held.Provider>
  </View></Ground>;
}
export const Named = ({ name, go }: { name: string; go?: () => void }) => { const C = useC(); return go ? <Tap onPress={go} hitSlop={6} lit={{ backgroundColor: C.main }} style={{ alignSelf: 'flex-start', borderRadius: C.r(6), marginHorizontal: -5, paddingHorizontal: 5 }}>{(f) => <T w={700} s={15} c={f ? C.onMain : C.text}>{name}</T>}</Tap> : <T w={700} s={15}>{name}</T>; };

