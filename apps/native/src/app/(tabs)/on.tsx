import { memo, useCallback, useEffect, useMemo, useState } from 'react';
import { ScrollView, TVFocusGuideView, useWindowDimensions, View } from 'react-native';
import { router, useFocusEffect, useLocalSearchParams } from 'expo-router';
import { useSafeAreaInsets } from 'react-native-safe-area-context';
import { airingLine, airingRow, nowS, onSections, onViews, useLineup, useMe, useOnPage, useRecordings, useTick, type Airing, type Game, type OnSection } from '@mako/core';
import { Rail, useGrid } from '../../cards.tsx';
import { GAME, GAME_H, GameSheet, GameTile } from '../../games.tsx';
import { Bar, Btn, Chip, Failed, Icon, Logo, Middle, PAD, Pic, st, STEPS, T, Tap, TV, useC, Art, Ring } from '../../kit.tsx';
import { LiveTabs } from '../../livetabs.tsx';
import { Showing } from './live.tsx';

const TILE = TV ? 168 : 172;
/** What is on right now: games with their teams, then movies and shows by kind. */
export default function OnNow() {
  const [here, setHere] = useState(true); useFocusEffect(useCallback(() => { setHere(true); return () => setHere(false); }, []));
  const me = useMe().data, q = useOnPage(here), l = useLineup(!!me?.hasLive), recs = useRecordings().data, safe = useSafeAreaInsets(), C = useC(), { show: asked } = useLocalSearchParams<{ show?: string }>(), [picked, setView] = useState(asked ?? ''), [game, setGame] = useState<string | null>(null), [about, setAbout] = useState<Airing | null>(null); useTick(30_000);
  const recorded = useMemo(() => new Set(recs?.recordings.filter((r) => r.state !== 'failed').map((r) => `${r.channelId}:${r.start}`)), [recs]);
  const top = { flex: 1, paddingTop: TV ? 0 : safe.top };
  if (!q.data) return <View style={top}><LiveTabs now="on" />{q.error ? <Failed error={q.error} retry={() => void q.refetch()} /> : <Middle busy />}</View>;
  const d = q.data, views = onViews(d), view = views.some((v) => v.id === picked) ? picked : '', list = onSections(d, view), sport = !view || view === 'sports', league = (g: Game) => d.leagues.find((x) => x.id === g.league)?.name ?? '';
  const watch = (id: string) => router.navigate({ pathname: '/live', params: { ch: id } }), open = (g: Game, more?: boolean) => { if (!more && g.state !== 'over' && g.on.length === 1 && g.on[0].start <= nowS()) watch(g.on[0].id); else setGame(g.id); };
  const g = d.games.find((x) => x.id === game), ch = about && l.lineup?.byId.get(about.id), teams = () => router.push('/teams');
  return <View style={top}><LiveTabs now="on" />
    <TVFocusGuideView autoFocus trapFocusLeft trapFocusRight style={[st.row, { paddingRight: PAD - (TV ? 18 : 12), paddingBottom: 4 }]}><ScrollView {...STEPS} horizontal showsHorizontalScrollIndicator={false} style={{ flex: 1 }} contentContainerStyle={{ paddingLeft: PAD, gap: 3 }}>{views.map((v) => <Chip key={v.id} label={v.name} on={v.id === view} onPress={() => setView(v.id)} />)}</ScrollView>
      {d.scores && sport && <Btn quiet icon="heart" label={TV ? (d.teams.length ? 'Your teams' : 'Choose teams') : undefined} accessibilityLabel={d.teams.length ? 'Your teams' : 'Choose teams'} onPress={teams} style={{ height: 34 }} />}</TVFocusGuideView>
    <ScrollView key={view} {...STEPS} showsVerticalScrollIndicator={false} contentContainerStyle={{ flexGrow: 1, paddingBottom: safe.bottom + (TV ? 60 : 30) }}>
      {sport && d.scores && !d.teams.length && d.games.length > 0 && !TV && <Tap onPress={teams} style={[st.row, { marginHorizontal: PAD, marginTop: 10, padding: 14, gap: 13, borderRadius: C.r(14), backgroundColor: C.glass }]}><Icon n="heart" color={C.soft} /><View style={{ flex: 1 }}><T w={600} s={15}>Follow your teams</T><T soft s={13}>Their games come first here, up to a week ahead.</T></View><Icon n="right" color={C.soft} /></Tap>}
      {sport && d.scores && d.teams.length > 0 && !list.some((x) => x.id === 'mine') && <T soft s={14} style={{ paddingHorizontal: PAD, marginTop: 14 }}>None of your teams are on your channels in the next week.</T>}
      {!list.length && <Middle title="Nothing to show" text="The guide has nothing for right now. The channels themselves may still be on." />}
      {list.map((x) => <Section key={x.id} x={x} grid={view === 'sports' ? x.id !== 'mine' : !!view} league={league} open={open} watch={watch} more={setAbout} all={setView} />)}
    </ScrollView>
    {g && <GameSheet g={g} league={league(g)} scores={d.scores} recorded={recorded} watch={watch} onClose={() => setGame(null)} />}
    {about && ch && <Showing c={ch} p={airingRow(about)} whole={false} favorite={l.favorites.includes(ch.id)} recorded={recorded.has(`${ch.id}:${about.start}`)} onClose={() => setAbout(null)} watch={() => { setAbout(null); watch(ch.id); }} />}
  </View>;
}
function Section({ x, grid, league, open, watch, more, all }: { x: OnSection; grid: boolean; league: (g: Game) => string; open: (g: Game, more?: boolean) => void; watch: (id: string) => void; more: (a: Airing) => void; all: (view: string) => void }) {
  const { width } = useWindowDimensions(), posters = useGrid(), room = width - PAD * 2, fit = (want: number) => { const n = Math.max(1, Math.floor((room + 14) / (want + 14))); return Math.floor((room - 14 * (n - 1)) / n); }, see = x.more ? () => all(x.more!) : undefined;
  // Everything of one kind can be a lot of pictures, so the first ones come at once and the rest right after.
  const [n, more_] = useState(24); useEffect(() => { if (!grid) return; const t = setTimeout(() => more_(999), 400); return () => clearTimeout(t); }, [grid]);
  const head = <T w={700} s={TV ? 16 : 18.5} style={{ paddingHorizontal: PAD, marginBottom: TV ? 10 : 12 }}>{x.title}</T>, box = { flexDirection: 'row' as const, flexWrap: 'wrap' as const, gap: 14, paddingHorizontal: PAD };
  if (x.kind === 'games') { const w = fit(TV ? GAME : 160); return grid ? <View style={{ marginTop: TV ? 18 : 24 }}>{head}<View style={[box, { rowGap: TV ? 18 : 22 }]}>{x.items.map((g) => <GameTile key={g.id} g={g} league={x.id === g.league ? '' : league(g)} width={w} open={open} />)}</View></View> : <Rail title={x.title} data={x.items} width={GAME} high={GAME_H} id={(g) => g.id} more={see} render={(g) => <GameTile g={g} league={league(g)} open={open} />} />; }
  const w = grid ? (x.posters ? posters.w : fit(TV ? 164 : 150)) : x.posters ? (TV ? 112 : 118) : TILE, id = (a: Airing) => `${a.id}.${a.programme}`, tile = (a: Airing) => <AiringTile key={id(a)} a={a} poster={x.posters} width={w} watch={watch} more={more} />;
  return grid ? <View style={{ marginTop: TV ? 18 : 24 }}>{head}<View style={[box, { rowGap: 18 }]}>{x.items.slice(0, n).map(tile)}</View></View> : <Rail title={x.title} data={x.items} width={w} high={x.posters ? w * 1.5 : w * 0.75} id={id} more={see} render={tile} />;
}
const AiringTile = memo(function AiringTile({ a, poster, width, watch, more }: { a: Airing; poster: boolean; width: number; watch: (id: string) => void; more: (a: Airing) => void }) {
  const C = useC(), at = (nowS() - a.start) / (a.stop - a.start);
  return <Tap scrollSnapAlign="center" grow={1.05} onPress={() => watch(a.id)} onLongPress={() => more(a)} accessibilityLabel={`${a.title}, ${airingLine(a)}`} style={{ width }}><Ring>{poster ? <Art title={a.title} src={a.art} width={width}><Bar at={at} style={st.under} /></Art> : <View style={{ width, height: width * 0.75, borderRadius: C.r(10), overflow: 'hidden', backgroundColor: C.raise, alignItems: 'center', justifyContent: 'center' }}><Logo id={a.id} name={a.name} has={a.logo} w={width * 0.45} />{a.art && <Pic src={a.art} w={400} contentFit="cover" style={{ position: 'absolute', left: 0, top: 0, right: 0, bottom: 0 }} />}<Bar at={at} style={st.under} /></View>}</Ring>
    <T w={600} s={TV ? 13 : 14} numberOfLines={1} style={{ marginTop: 8 }}>{a.title}</T><T soft s={12.5} numberOfLines={1}>{airingLine(a)}</T></Tap>;
});
