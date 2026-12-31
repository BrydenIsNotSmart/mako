import { useState } from 'react';
import { ScrollView, TVFocusGuideView, View } from 'react-native';
import { episodeDay, nextLine, seasonName, span, usePlaybackOf, useTitle, type Playback, type PlaySession } from '@mako/core';
import { Art, Bar, Btn, Chip, Icon, Late, Sheet, Spin, st, STEPS, T, Tap, useC } from './kit.tsx';

/** All episodes of the show that plays, without leaving the player. */
export function Episodes({ show, now, open, onClose, play }: { show: number; now: number; open: boolean; onClose: () => void; play: (id: number) => void }) {
  const C = useC(), t = useTitle(show, open).data, all = t?.episodes ?? [], here = all.find((e) => e.id === now), seasons = [...new Set(all.map((e) => e.season))], [picked, pick] = useState<number | null>(null), season = picked ?? here?.season ?? seasons[0], [aim, setAim] = useState<number>();
  return <Sheet open={open} wide aim={picked === null || picked === here?.season ? aim : 0} title={t?.title ?? 'Episodes'} onClose={() => { onClose(); pick(null); }}>
    {!t ? <View style={{ height: 160, alignItems: 'center', justifyContent: 'center' }}><Late><Spin /></Late></View> : <>
      {seasons.length > 1 && <TVFocusGuideView autoFocus><ScrollView {...STEPS} horizontal showsHorizontalScrollIndicator={false} contentContainerStyle={{ gap: 3, padding: 3, paddingBottom: 8 }}>{seasons.map((n) => <Chip key={n} label={seasonName(n)} on={n === season} onPress={() => pick(n)} />)}</ScrollView></TVFocusGuideView>}
      {all.filter((e) => e.season === season).map((e) => { const on = e.id === now, dated = !!episodeDay(e);
        return <View key={e.id} onLayout={on ? (l) => setAim(Math.max(0, l.nativeEvent.layout.y - 90)) : undefined}><Tap first={on} scrollSnapAlign="center" lit={{ backgroundColor: C.main }} onPress={() => { onClose(); pick(null); if (!on) play(e.id); }} accessibilityLabel={`Episode ${e.number}, ${e.name}${on ? ', playing now' : ''}`} style={[st.row, { gap: 13, padding: 7, borderRadius: C.r(12), backgroundColor: on ? '#ffffff12' : 'transparent' }]}>{(f) => <>
          <Art title={e.name} src={e.still} wide width={112}>{e.watched && !on && <View style={[st.badge, { backgroundColor: '#0d1424d8' }]}><Icon n="check" size={13} /></View>}{e.progress ? <Bar at={e.progress} style={st.under} /> : null}</Art>
          <View style={{ flex: 1 }}><T w={600} s={14.5} numberOfLines={2} c={f ? C.onMain : C.text}>{dated ? e.name : `${e.number}. ${e.name}`}</T><T s={12.5} c={f ? C.lift : C.soft}>{on ? 'Playing now' : e.runtime ? span(e.runtime * 60) : ''}</T></View></>}</Tap></View>; })}</>}
  </Sheet>;
}
/** After hours of episodes that began by themselves: whether anybody is still there. */
export function Still({ p, next, go, stop }: { p: Playback; next: NonNullable<PlaySession['next']>; go: () => void; stop: () => void }) {
  const title = usePlaybackOf(p, (s) => s.session?.title);
  return <View accessibilityViewIsModal style={{ position: 'absolute', left: 0, right: 0, top: 0, bottom: 0, alignItems: 'center', justifyContent: 'center', gap: 10, padding: 24, backgroundColor: '#0a0f1cd9' }}><T w={800} s={30} center>Are you still watching?</T><T soft s={16} center numberOfLines={2}>{title}: {nextLine(next)}</T>
    <TVFocusGuideView autoFocus trapFocusUp trapFocusDown trapFocusLeft trapFocusRight style={{ flexDirection: 'row', gap: 10, marginTop: 14 }}><Btn main first big icon="play" label="Keep watching" onPress={go} /><Btn big label="I am done" onPress={stop} /></TVFocusGuideView></View>;
}
