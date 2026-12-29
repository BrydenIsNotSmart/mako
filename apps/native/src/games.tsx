import { useState } from 'react';
import { View } from 'react-native';
import { LinearGradient } from 'expo-linear-gradient';
import { day, gameName, gameTint, gameWhen, initials, nowS, time, useAct, useMe, type Game, type GamePlace, type Player, type Team } from '@mako/core';
import { RecordSheet } from './dvr.tsx';
import { attempt, Group, Halo, Icon, Line, Logo, Pic, Sheet, st, T, Tap, TV, useC } from './kit.tsx';

export const GAME = TV ? 232 : 262, GAME_H = TV ? 138 : 152;
/** A logo, or the first letters for a team that has none here. */
export function TeamLogo({ t, size }: { t: Team; size: number }) { const [bad, set] = useState(false); return t.logo && !bad ? <Pic src={t.logo} w={size > 40 ? 200 : 96} contentFit="contain" style={{ width: size, height: size }} onError={() => set(true)} /> : <View style={{ width: size, height: size, borderRadius: 99, backgroundColor: '#ffffff22', alignItems: 'center', justifyContent: 'center' }}><T w={700} s={size * 0.34} maxFontSizeMultiplier={1}>{t.abbr || initials(t.name)}</T></View>; }
export function GameWhen({ g }: { g: Game }) { const C = useC(); return <View style={[st.row, { gap: 6 }]}>{g.state === 'live' && <View style={{ width: 7, height: 7, borderRadius: 9, backgroundColor: C.live }} />}<T w={600} s={12.5} numberOfLines={1} c={g.state === 'over' ? '#ffffffb8' : undefined}>{gameWhen(g)}</T></View>; }
const Row = ({ t, g }: { t: Player; g: Game }) => <View style={[st.row, { gap: 10, opacity: g.state === 'over' && !t.won && (g.home.won || g.away.won) ? 0.62 : 1 }]}><TeamLogo t={t} size={TV ? 26 : 30} />
  <View style={[st.row, { flex: 1, gap: 6 }]}>{t.rank > 0 && <T w={600} s={12} c="#ffffffc0">{t.rank}</T>}<T w={600} s={TV ? 14.5 : 16} numberOfLines={1} style={{ flexShrink: 1 }}>{t.short}</T>{t.mine && <Icon n="heart" size={13} />}</View>{t.score !== null && <T w={700} s={TV ? 17 : 19} numberOfLines={1}>{t.score}</T>}</View>;
export function GameTile({ g, league, width = GAME, first, open }: { g: Game; league: string; width?: number; first?: boolean; open: (g: Game, more?: boolean) => void }) {
  const C = useC(), r = C.r(14), label = g.note || league;
  return <Tap first={first} scrollSnapAlign="center" grow={1.04} onPress={() => open(g)} onLongPress={() => open(g, true)} accessibilityLabel={`${gameName(g)}, ${gameWhen(g)}, ${g.on.map((o) => o.name).join(', ')}`} style={{ width, height: GAME_H }}>{(f) => <><LinearGradient colors={gameTint(g)} start={{ x: 0, y: 0.3 }} end={{ x: 1, y: 0.7 }} style={{ flex: 1, borderRadius: r, paddingHorizontal: 13, paddingVertical: TV ? 10 : 11, justifyContent: 'space-between' }}>
    <View style={[st.row, { gap: 10, justifyContent: 'space-between' }]}>{!!label && <T s={12.5} numberOfLines={1} c="#ffffffc8" style={{ flexShrink: 1 }}>{label}</T>}<GameWhen g={g} /></View><Row t={g.away} g={g} /><Row t={g.home} g={g} />
    <View style={[st.row, { gap: 9, borderTopWidth: 1, borderTopColor: '#ffffff1c', paddingTop: TV ? 7 : 8 }]}>{g.on[0] && <><Logo id={g.on[0].id} name={g.on[0].name} has={g.on[0].logo} w={32} /><T s={12.5} numberOfLines={1} c="#ffffffc8" style={{ flex: 1 }}>{g.on[0].name}</T></>}{g.on.length > 1 && <T w={600} s={12} c="#ffffffc8">+{g.on.length - 1}</T>}</View></LinearGradient>{f && <Halo r={r} />}</>}</Tap>;
}
/** The channels of a game, and its teams to follow. */
export function GameSheet({ g, league, scores, recorded, watch, onClose }: { g: Game; league: string; scores: boolean; recorded: Set<string>; watch: (id: string) => void; onClose: () => void }) {
  const [rec, setRec] = useState<GamePlace | null>(null), act = useAct(), me = useMe().data, C = useC(), n = nowS(), on = g.on.filter((o) => o.start <= n), can = me?.record !== false ? g.on.filter((o) => o.stop > n) : [];
  if (rec) return <RecordSheet channel={{ id: rec.id, name: rec.name }} programme={{ id: rec.programme, start: rec.start, title: rec.title, movie: false, knows: false }} onClose={onClose} />;
  const side = (t: Player) => <View style={{ flex: 1, alignItems: 'center', gap: 8 }}><TeamLogo t={t} size={54} /><T w={600} s={14} center numberOfLines={2}>{t.rank > 0 ? `${t.rank} ` : ''}{t.short}</T></View>;
  const many = g.on.length > 1, when = (o: GamePlace) => [`Channel ${o.num}`, o.start > n ? `${day(o.start)}, ${time(o.start)}` : `until ${time(o.stop)}`, o.note].filter(Boolean).join(' · ');
  return <Sheet title={[league, g.note].filter(Boolean).join(' · ')} onClose={onClose}>
    <LinearGradient colors={gameTint(g)} start={{ x: 0, y: 0.3 }} end={{ x: 1, y: 0.7 }} style={[st.row, { borderRadius: C.r(14), paddingVertical: 16, paddingHorizontal: 8, marginBottom: 8, marginHorizontal: 4 }]}>{side(g.away)}<View style={{ alignItems: 'center', gap: 5, maxWidth: 130 }}>{g.away.score !== null && g.home.score !== null && <T w={800} s={24}>{g.away.score} – {g.home.score}</T>}<GameWhen g={g} /></View>{side(g.home)}</LinearGradient>
    {on.map((o, i) => <Line key={o.id} first={!i} icon="play" label={`Watch ${o.name}`} hint={when(o)} onPress={() => { onClose(); watch(o.id); }} />)}
    {many && on.length > 0 && can.length > 0 && <Group title="Record" />}
    {can.map((o, i) => recorded.has(`${o.id}:${o.start}`) ? <Line key={`r${o.id}`} first={!on.length && !i} icon="record" label={`Recording ${o.name}`} hint={when(o)} on onPress={onClose} /> : <Line key={`r${o.id}`} first={!on.length && !i} icon="record" label={many ? `Record ${o.name}` : 'Record'} hint={on.includes(o) ? undefined : when(o)} onPress={() => setRec(o)} />)}
    {scores && (g.away.id || g.home.id) ? <><Group title="Your teams" />{[g.away, g.home].filter((t) => t.id).map((t) => <Line key={t.id} icon="heart" label={t.mine ? `Stop following ${t.short}` : `Follow ${t.short}`} onPress={() => attempt(act.follow(t, !t.mine))} />)}</> : null}
  </Sheet>;
}
