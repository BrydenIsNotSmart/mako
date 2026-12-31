import { memo, useDeferredValue, useRef, useState } from 'react';
import { ScrollView, TVFocusGuideView, useWindowDimensions, View } from 'react-native';
import { useSafeAreaInsets } from 'react-native-safe-area-context';
import { findTeams, useAct, useLeagues, useTeams, type Team } from '@mako/core';
import { TeamLogo } from '../games.tsx';
import { attempt, Chip, Failed, Icon, Input, Middle, PAD, STEPS, T, Tap, Title, TV, useC } from '../kit.tsx';

/** Which teams somebody follows. Their games come first on the On now page. */
export default function Teams() {
  const q = useLeagues(), [league, setLeague] = useState(''), [text, setText] = useState(''), typed = useDeferredValue(text), at = league || q.data?.leagues[0]?.id || '', t = useTeams(at), act = useAct(), safe = useSafeAreaInsets(), { width } = useWindowDimensions();
  // The large leagues have hundreds of teams, and choosing one only changes that one.
  const now = useRef(act); now.current = act; const [follow] = useState(() => (x: Team, on: boolean) => attempt(now.current.follow(x, on)));
  if (q.error && !q.data) return <Failed error={q.error} retry={() => void q.refetch()} />; if (!q.data) return <Middle busy />;
  const mine = q.data.teams, gap = 10, cols = TV ? 7 : Math.max(3, Math.floor((width - PAD * 2 + gap) / (118 + gap))), w = Math.floor((width - PAD * 2 - gap * (cols - 1)) / cols), list = findTeams(t.data ?? [], typed);
  const grid = (l: (Team & { soon?: boolean })[]) => <View style={{ flexDirection: 'row', flexWrap: 'wrap', gap, paddingHorizontal: PAD }}>{l.map((x) => <Tile key={x.id} x={x} on={mine.some((m) => m.id === x.id)} soon={x.soon} w={w} follow={follow} />)}</View>;
  return <View style={{ flex: 1, paddingTop: safe.top + (TV ? 22 : 6) }}><Title name="Your teams" />
    <TVFocusGuideView autoFocus trapFocusLeft trapFocusRight><ScrollView {...STEPS} horizontal showsHorizontalScrollIndicator={false} contentContainerStyle={{ paddingHorizontal: PAD, gap: 4, paddingVertical: 4 }}>{mine.length > 0 && <Chip label="Following" on={at === 'mine'} onPress={() => setLeague('mine')} />}{q.data.leagues.map((l) => <Chip key={l.id} first={l.id === at} label={l.name} on={l.id === at} onPress={() => { setLeague(l.id); setText(''); }} />)}</ScrollView></TVFocusGuideView>
    {!TV && at !== 'mine' && <View style={{ paddingHorizontal: PAD, paddingVertical: 8 }}><Input placeholder="Find a team" accessibilityLabel="Find a team" autoCorrect={false} value={text} onChangeText={setText} /></View>}
    <ScrollView key={at} {...STEPS} keyboardShouldPersistTaps="handled" contentContainerStyle={{ flexGrow: 1, paddingTop: 8, paddingBottom: safe.bottom + 30 }}>{at === 'mine' ? mine.length ? grid(mine) : <Middle title="No teams yet" text="Pick a league, then the teams you follow." /> : !at ? <Middle title="No leagues" text="Scores are turned off on this server." /> : t.error ? <Failed error={t.error} retry={() => void t.refetch()} /> : !t.data ? <Middle busy /> : list.length ? grid(list) : <Middle text="No team here matches." />}</ScrollView>
  </View>;
}
const Tile = memo(function Tile({ x, on, soon, w, follow }: { x: Team; on: boolean; soon?: boolean; w: number; follow: (x: Team, on: boolean) => void }) {
  const C = useC();
  return <Tap ring scrollSnapAlign="center" onPress={() => follow(x, !on)} accessibilityLabel={x.name} accessibilityState={{ selected: on }} style={{ width: w, minHeight: TV ? 112 : 122, padding: 9, gap: 7, alignItems: 'center', justifyContent: 'center', borderRadius: C.r(12), backgroundColor: `#${x.color || '666666'}40`, borderWidth: 2, borderColor: on ? C.main : 'transparent' }}>
    <TeamLogo t={x} size={TV ? 46 : 50} /><T w={600} s={TV ? 12 : 12.5} center numberOfLines={2}>{x.name}</T>{soon && <T soft s={11.5}>In the guide</T>}{on && <View style={{ position: 'absolute', right: 6, top: 6, width: 20, height: 20, borderRadius: 99, backgroundColor: C.main, alignItems: 'center', justifyContent: 'center' }}><Icon n="check" size={13} color={C.onMain} /></View>}</Tap>;
});
