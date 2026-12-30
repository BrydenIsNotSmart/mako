import { useState } from 'react';
import { View, type ViewStyle } from 'react-native';
import { day, gameLine, gameLost, gameName, gameWhen, initials, nowS, teamBack, teamMark, time, useAct, useMe, type Game, type GamePlace, type Player, type Team } from '@mako/core';
import { RecordSheet } from './dvr.tsx';
import { attempt, Group, Icon, Line, Pic, Ring, Sheet, st, T, Tap, TV, useC } from './kit.tsx';

export const GAME = TV ? 209 : 236, GAME_H = Math.round(GAME * 0.5625);
/** A logo, or the first letters for a team that has none here. */
export function TeamLogo({ t, size, bare }: { t: Team | Player; size: number; /** Letters without a circle around them */ bare?: boolean }) { const [bad, set] = useState(false), logo = teamMark(t); return logo && !bad ? <Pic src={logo} w={size > 40 ? 200 : 96} contentFit="contain" style={{ width: size, height: size }} onError={() => set(true)} /> : <View style={{ width: size, height: size, borderRadius: 99, backgroundColor: bare ? undefined : '#ffffff22', alignItems: 'center', justifyContent: 'center' }}><T w={bare ? 800 : 700} s={size * (bare ? 0.44 : 0.34)} numberOfLines={1} c="#ffffff" maxFontSizeMultiplier={1}>{t.abbr || initials(t.name)}</T></View>; }
export function GameWhen({ g, style }: { g: Game; style?: ViewStyle }) { const C = useC(), next = g.state === 'next'; return <View style={[st.row, { gap: 6, height: TV ? 21 : 24, paddingHorizontal: 8, borderRadius: C.r(6), backgroundColor: next ? '#e9ebf2' : '#0d111b' }, style]}>{g.state === 'live' && <View style={{ width: 7, height: 7, borderRadius: 9, backgroundColor: C.live }} />}<T w={600} s={TV ? 12 : 12.5} numberOfLines={1} c={next ? '#141826' : '#ffffff'} maxFontSizeMultiplier={1.2}>{gameWhen(g)}</T></View>; }
/** Two teams next to each other, each on its own colour. */
const Duel = ({ g, high, r, logo, when }: { g: Game; high: number; r: number; logo: number; when?: boolean }) => <View style={{ height: high, borderRadius: r, overflow: 'hidden', flexDirection: 'row' }}>{[g.away, g.home].map((t, i) => <View key={i} style={{ flex: 1, backgroundColor: teamBack(t), alignItems: 'center', justifyContent: 'center', paddingBottom: !when ? 0 : high < 110 ? high * 0.2 : high * 0.06 }}><TeamLogo t={t} size={logo} bare /></View>)}{when && <GameWhen g={g} style={{ position: 'absolute', left: 7, bottom: 7 }} />}</View>;
const Row = ({ t, g }: { t: Player; g: Game }) => { const C = useC(), c = gameLost(g, t) ? C.soft : undefined; return <View style={[st.row, { gap: 6, height: TV ? 18 : 21 }]}>{t.rank > 0 && <T soft w={600} s={12}>{t.rank}</T>}<T w={600} s={TV ? 13.5 : 14.5} c={c} numberOfLines={1} style={{ flexShrink: 1 }}>{t.short}</T>{t.mine && <Icon n="heart" size={12} />}<View style={{ flex: 1 }} />{t.score !== null && <T w={700} s={TV ? 14.5 : 15.5} c={c} numberOfLines={1}>{t.score}</T>}</View>; };
/** Two teams in their colours, and below them how it stands and where to see it. */
export function GameTile({ g, league, width = GAME, first, open }: { g: Game; league: string; width?: number; first?: boolean; open: (g: Game, more?: boolean) => void }) {
  const r = useC().r(12), high = Math.round(width * 0.5625);
  return <Tap first={first} scrollSnapAlign="center" grow={1.05} onPress={() => open(g)} onLongPress={() => open(g, true)} accessibilityLabel={`${gameName(g)}, ${gameWhen(g)}, ${g.on.map((o) => o.name).join(', ')}`} style={{ width }}><Ring r={r}><Duel g={g} high={high} r={r} logo={high * 0.5} when /></Ring>
    <View style={{ height: TV ? 7 : 9 }} /><Row t={g.away} g={g} /><Row t={g.home} g={g} /><T soft s={12.5} numberOfLines={1} style={{ marginTop: 1 }}>{gameLine(g, league)}</T></Tap>;
}
/** The channels of a game, and its teams to follow. */
export function GameSheet({ g, league, scores, recorded, watch, onClose }: { g: Game; league: string; scores: boolean; recorded: Set<string>; watch: (id: string) => void; onClose: () => void }) {
  const [rec, setRec] = useState<GamePlace | null>(null), act = useAct(), me = useMe().data, C = useC(), n = nowS(), on = g.on.filter((o) => o.start <= n), can = me?.record !== false ? g.on.filter((o) => o.stop > n) : [];
  if (rec) return <RecordSheet channel={{ id: rec.id, name: rec.name }} programme={{ id: rec.programme, start: rec.start, title: rec.title, movie: false, knows: false }} onClose={onClose} />;
  const side = (t: Player) => <T w={600} s={14.5} center numberOfLines={2} style={{ flex: 1 }}>{t.rank > 0 ? `${t.rank} ` : ''}{t.short}</T>;
  const many = g.on.length > 1, when = (o: GamePlace) => [`Channel ${o.num}`, o.start > n ? `${day(o.start)}, ${time(o.start)}` : `until ${time(o.stop)}`, o.note].filter(Boolean).join(' · ');
  return <Sheet title={[league, g.note].filter(Boolean).join(' · ')} onClose={onClose}>
    <View style={{ marginHorizontal: 4, marginBottom: 8 }}><Duel g={g} high={TV ? 96 : 116} r={C.r(12)} logo={TV ? 66 : 80} />
      <View style={[st.row, { gap: 8, paddingTop: 12, paddingBottom: 4 }]}>{side(g.away)}<View style={{ alignItems: 'center', gap: 6 }}>{g.away.score !== null && g.home.score !== null && <T w={800} s={24}>{g.away.score} – {g.home.score}</T>}<GameWhen g={g} /></View>{side(g.home)}</View></View>
    {on.map((o, i) => <Line key={o.id} first={!i} icon="play" label={`Watch ${o.name}`} hint={when(o)} onPress={() => { onClose(); watch(o.id); }} />)}
    {many && on.length > 0 && can.length > 0 && <Group title="Record" />}
    {can.map((o, i) => recorded.has(`${o.id}:${o.start}`) ? <Line key={`r${o.id}`} first={!on.length && !i} icon="record" label={`Recording ${o.name}`} hint={when(o)} on onPress={onClose} /> : <Line key={`r${o.id}`} first={!on.length && !i} icon="record" label={many ? `Record ${o.name}` : 'Record'} hint={on.includes(o) ? undefined : when(o)} onPress={() => setRec(o)} />)}
    {scores && (g.away.id || g.home.id) ? <><Group title="Your teams" />{[g.away, g.home].filter((t) => t.id).map((t) => <Line key={t.id} icon="heart" label={t.mine ? `Stop following ${t.short}` : `Follow ${t.short}`} onPress={() => attempt(act.follow(t, !t.mine))} />)}</> : null}
  </Sheet>;
}
