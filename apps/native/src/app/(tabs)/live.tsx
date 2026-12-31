import { memo, useCallback, useEffect, useMemo, useRef, useState, type RefObject } from 'react';
import { BackHandler, Pressable, ScrollView, StyleSheet, TVFocusGuideView, useWindowDimensions, View } from 'react-native';
import { router, useFocusEffect, useLocalSearchParams, useNavigation } from 'expo-router';
import { useKeepAwake } from 'expo-keep-awake';
import { LinearGradient } from 'expo-linear-gradient';
import { NavigationBar } from 'expo-navigation-bar';
import { StatusBar } from 'expo-status-bar';
import { useQuery } from '@tanstack/react-query';
import { useSafeAreaInsets } from 'react-native-safe-area-context';
import { airing, clock, day, Epg, filterChannels, nowS, plural, span, time, useAct, useAir, useAirHue, useGuide, useWeakSignal, useApi, useDebounced, useLineup, useMe, usePlayback, useQuiet, useRecordings, useTick, useStartTogether, type Air as AirData, type Channel, type Filter, type Programme, type ShowRow, type Signal } from '@mako/core';
import { createPlayer, type Player } from '../../engine.ts';
import { Guide } from '../../guide.tsx';
import { TvGuide } from '../../../modules/caps';
import { RecordSheet } from '../../dvr.tsx';
import { RemindLine } from '../../ontv.tsx';
import { attempt, Bar, Big, Btn, Chip, Failed, Icon, lean, Leaning, Line, Logo, Middle, PAD, Sheet, st, STEPS, T, Tap, toast, TV, useC, useCalm } from '../../kit.tsx';
import { up, useFilterRow } from '../../back.ts';
import { onStage } from '../../link.tsx';
import { LIVE_TABS, LiveTabs } from '../../livetabs.tsx';
import { useOnTv } from '../../remote.tsx';
import { AirTrack, Captions, Options, Screen, State, StreamDetails, stride, useAwake, useBackground, useFill, useLooking, useRemote, useSideways, useStreamDetails } from '../../player.tsx';
import { prefs } from '../../store.ts';

export default function Live() { const l = useLineup(), safe = useSafeAreaInsets(); if (l.error) return <Failed error={l.error} retry={() => void l.refetch()} />; if (!l.lineup) return <Middle busy />; return l.lineup.channels.length ? <Leaning><View style={{ flex: 1, paddingTop: TV ? 0 : safe.top }}><Station lineup={l.lineup} favorites={l.favorites} /></View></Leaning> : <Middle title="No channels yet" text="The owner can connect live TV in the web app." />; }
const useProgramme = (id?: number) => { const api = useApi(); return useQuery({ queryKey: [api.key, 'programme', id], queryFn: () => api.get<Programme>(`/live/programmes/${id}`), enabled: !!id, staleTime: Infinity }).data; };
function Station({ lineup, favorites }: { lineup: NonNullable<ReturnType<typeof useLineup>['lineup']>; favorites: string[] }) {
  const C = useC(), api = useApi(), nav = useNavigation(), { ch: asked } = useLocalSearchParams<{ ch?: string }>(), recs = useRecordings().data, { width, height } = useWindowDimensions(), safe = useSafeAreaInsets(), details = useStreamDetails(), [fill] = useFill();
  const [player] = useState(() => createPlayer(api)), [epg] = useState(() => new Epg(api)), p = player.playback, s = usePlayback(p), [recents, setRecents] = useState<string[]>(() => prefs.get('recents', [])), [filter, setFilter] = useState<Filter>(() => prefs.get('filter', { type: 'all' })), here = useRef(false), [aim, setAim] = useState(TV), was = useRef(false), [digits, setDigits] = useState('');
  const [id, setId] = useState(() => [asked, ...recents, ...favorites].find((x) => x && lineup.byId.has(x)) ?? lineup.channels[0].id), ch = lineup.byId.get(id) ?? lineup.channels[0], [full, setFull] = useState(false), [options, setOptions] = useState(false), [info, setInfo] = useState<{ c: Channel; p?: ShowRow } | null>(null), spot = useRef<(x: Shown) => void>(() => {}), [held, setHeld] = useState(false), [onBar, setOnBar] = useState(false), [note, setNote] = useState(''), [scrub, setScrub] = useState(false), looking = useLooking(p), look = looking.look, wake = useAwake(options || scrub || look !== null || s.status === 'paused' && (TV || !details[0]), TV ? 6000 : 4500), air = useAir(p, epg, s.item?.id === ch.id ? ch.guide : 0, look), hue = useAirHue(epg, ch.guide, air);
  useEffect(() => { lean(hue); }, [hue]); useEffect(() => () => lean(null), []);
  const group = useStartTogether(p, (code) => router.push({ pathname: '/watch/[kind]/[id]', params: { kind: 'channel', id, with: code } }));
  useWeakSignal(p, toast); useBackground(player); useQuiet(s.status === 'playing' || s.status === 'loading', () => p.pause());
  /** The remote is on the controls. When it is not, up and down change the channel. */
  const using = TV && full && held && wake.awake && s.status !== 'error';
  useEffect(() => { if (!wake.awake) setHeld(false); }, [wake.awake]);
  useEffect(() => { if (!note) return; const t = setTimeout(() => setNote(''), 2500); return () => clearTimeout(t); }, [note]);
  const list = useMemo(() => filterChannels(lineup, filter, favorites, recents, false), [lineup, filter, favorites, filter.type === 'recent' ? recents : null]), favs = useMemo(() => new Set(favorites), [favorites]), recorded = useMemo(() => new Set(recs?.recordings.filter((r) => r.state !== 'failed').map((r) => `${r.channelId}:${r.start}`)), [recs]);
  /** Picking a channel on a TV goes straight to full screen. On a phone the first tap plays it above the guide. */
  const tune = (c: Channel, big = TV) => { if (big) setFull(true); if (c.id === p.state.item?.id && p.state.status !== 'error') { setFull(true); return; } setId(c.id); void p.open({ kind: 'channel', id: c.id }); setRecents((r) => { const n = [c.id, ...r.filter((x) => x !== c.id)].slice(0, 30); prefs.set('recents', n); return n; }); wake.poke(); };
  const latest = useRef(tune); latest.current = tune;
  const onPlay = useCallback((c: Channel) => latest.current(c), []), onInfo = useCallback((c: Channel, x?: ShowRow) => setInfo({ c, p: x }), []), calm = useCalm(), onCell = useCallback((c: Channel, x?: ShowRow) => { setAim(false); calm(() => spot.current({ c, p: x })); }, []);
  // On a TV, Back in the guide first goes to what is playing, then to the filters.
  const away = useRef(() => false), chip = useFilterRow(() => { if (!list.length || !away.current()) return false; setAim(true); return true; });
  // The stream runs only while this tab is on screen: providers often allow one at a time.
  // Coming here for another channel starts with that one: starting the old one first would take the only connection some providers allow.
  const askedNow = useRef(asked), lineupNow = useRef(lineup); askedNow.current = asked; lineupNow.current = lineup;
  useFocusEffect(useCallback(() => { here.current = true; if (TV) setAim(true);
    const hit = askedNow.current ? lineupNow.current.byId.get(askedNow.current) : undefined; if (hit && hit.id !== idNow.current) { setId(hit.id); idNow.current = hit.id; setRecents((r) => { const n = [hit.id, ...r.filter((x) => x !== hit.id)].slice(0, 30); prefs.set('recents', n); return n; }); }
    void p.open({ kind: 'channel', id: idNow.current }); const off = onStage({ playback: p, stop: () => router.dismissTo('/'), zap: (by) => zapNow.current(by > 0 ? -1 : 1) }); return () => { off(); here.current = false; setFull(false); void p.close(); }; }, []));
  const zapNow = useRef<(d: number) => void>(() => {}), idNow = useRef(id); idNow.current = id;
  // Asked for from Home or search. Forgotten once done, so the same channel can be asked for again.
  useEffect(() => { const c = asked && lineup.byId.get(asked); if (!c) return; if (c.id !== idNow.current) { if (here.current) tune(c); else { setId(c.id); idNow.current = c.id; } } if (TV) setFull(true); nav.setParams({ ch: undefined } as never); }, [asked]);
  useEffect(() => () => player.engine.release(), []);
  // The guide takes the remote back when full screen ends.
  useEffect(() => { if (!TV) return; if (full) { was.current = true; setAim(false); setHeld(true); return; } setHeld(false); if (!was.current) return; was.current = false; const t = setTimeout(() => setAim(true), 80); return () => clearTimeout(t); }, [full]);
  useKeepAwake();
  const zap = (d: number) => { const l = list.some((c) => c.id === id) ? list : lineup.channels, at = l.findIndex((c) => c.id === id); tune(l[(at + d + l.length) % l.length], false); };
  zapNow.current = zap;
  const says = (e?: 'oldest' | 'live') => { wake.poke(); setNote(e === 'oldest' ? 'This is as far back as it goes' : e === 'live' ? 'You are watching live' : ''); };
  const skip = (k: string, n: number) => { const by = stride(k, n), { from, position, seeking, behind } = p.state; wake.poke(); if (by < 0 && (seeking ?? position) <= from + 3) setNote('This is as far back as it goes'); else if (by > 0 && behind < 6) setNote('You are watching live'); else { setNote(''); p.skip(by); } };
  useEffect(() => { nav.setOptions({ tabBarStyle: full ? { display: 'none' } : undefined, sceneStyle: { backgroundColor: C.bg, paddingTop: TV && !full ? 62 : 0 } }); }, [full, C.bg]);
  useSideways(full);
  useEffect(() => { if (full) wake.poke(); }, [full]);
  // Back first puts the controls away, then returns to the guide.
  useEffect(() => { if (!full) return; const b = BackHandler.addEventListener('hardwareBackPress', () => { if (look !== null) { looking.away(); wake.poke(); } else if (using && s.status !== 'paused') wake.rest(); else setFull(false); return true; }); return () => b.remove(); }, [full, using, s.status, look]);
  useEffect(() => { if (!digits) return; const t = setTimeout(() => { const c = lineup.channels.find((x) => x.num === Number(digits)); setDigits(''); if (c) { tune(c); setFull(true); } }, 1600); return () => clearTimeout(t); }, [digits]);
  useRemote((k, n) => { if (!here.current || options || info) return; if (/^\d$/.test(k)) setDigits((d) => (d + k).slice(-4)); else if (k === 'channelUp') zap(-1); else if (k === 'channelDown') zap(1); else if (!full) return; else if (k === 'fastForward' || k === 'rewind') { setHeld(true); says(looking.by(k, n)); } else if (['playPause', 'play', 'pause'].includes(k)) { looking.slip(); wake.poke(); }
    else if ((k === 'left' || k === 'right') && (!using || onBar || look !== null)) { setHeld(true); if (looking.hop(n, !using)) skip(k, n); else says(looking.by(k, n)); } else if (look !== null && (k === 'up' || k === 'down')) { looking.away(); wake.poke(); } else if (using) wake.poke(); else if (k === 'up') zap(-1); else if (k === 'down') zap(1); });
  const wide = !TV && width > height, stage = TV ? 155 : wide ? Math.min(height * 0.45 - LIVE_TABS, 330) : (width * 9) / 16, box = full ? StyleSheet.absoluteFill : TV || wide ? { position: 'absolute' as const, left: PAD, top: LIVE_TABS, width: (stage * 16) / 9, height: stage } : { position: 'absolute' as const, left: 0, top: LIVE_TABS, width, height: stage };
  const choice = filter.type === 'group' ? `group:${filter.group}` : filter.type;
  return <View style={{ flex: 1 }}>
    {!full && <LiveTabs now="guide" chip={chip} />}
    {!full && <View style={{ height: stage + (TV ? 2 : 0), paddingLeft: TV || wide ? PAD + (stage * 16) / 9 + 24 : 0, paddingRight: PAD }}>{(TV || wide) && <Beside c={ch} epg={epg} show={spot} />}</View>}
    {!full && !TV && !wide && <Air c={ch} epg={epg} small favorite={favs.has(ch.id)} more={() => setInfo({ c: ch, p: epg.at(ch.guide, nowS()) })} />}
    <View style={[{ flex: 1 }, full && { display: 'none' }]}>
      <TVFocusGuideView autoFocus trapFocusLeft trapFocusRight style={[st.row, { paddingLeft: PAD - 3, paddingRight: PAD, paddingVertical: TV ? 5 : 8, gap: 8 }]}><Filters lineup={lineup} favorites={favorites.length > 0} recents={recents.length > 0} filter={filter} pick={setFilter} chip={chip} /></TVFocusGuideView>
      {list.length ? <Guide key={TvGuide ? 'guide' : choice} choice={choice} list={list} horizon={lineup.horizon} epg={epg} current={id} favorites={favs} recorded={recorded} onPlay={onPlay} onInfo={onInfo} onCell={TV ? onCell : undefined} autoFocus={aim} away={away} /> : <Middle text="Nothing here. Hold a channel in the guide to add it to your favorites." />}
    </View>
    <View style={[box, { backgroundColor: '#000', overflow: 'hidden' }]}>
      <Screen player={player} fill={full && fill} /><Captions player={player} raised={full && wake.awake} size={full ? 22 : 13} />
      {/* Under what State shows, or it would take the taps meant for "Try again". */}
      {!TV && <Pressable style={StyleSheet.absoluteFill} accessibilityLabel={full ? 'Show or hide controls' : 'Full screen'} onPress={() => (!full ? setFull(true) : wake.awake ? wake.rest() : wake.poke())} />}
      {/* Above the guide on a TV, a button would be in the way of the remote, and OK on the channel tries again as well. */}
      <State player={player} first={TV && full} plain={TV && !full}>{full && !TV && <Btn label="Go back" onPress={() => setFull(false)} />}</State>
      {full ? <>{TV && !using && s.status !== 'error' && <Tap first style={StyleSheet.absoluteFill} accessibilityLabel="Show controls" onPress={() => { setHeld(true); wake.poke(); }} />}
        <StatusBar hidden />{!TV && <NavigationBar hidden />}{wake.awake && s.status !== 'error' && <Banner c={ch} epg={epg} air={air} player={player} using={using} look={look !== null} go={looking.go} note={note} onBar={setOnBar} hold={setScrub} recorded={recorded} zap={zap} poke={wake.poke} options={() => setOptions(true)} exit={() => setFull(false)} safe={safe} />}</>
        : !TV && <View pointerEvents="none" style={{ position: 'absolute', right: 8, bottom: 8, width: 36, height: 36, borderRadius: C.pill, backgroundColor: '#0a0f1c88', alignItems: 'center', justifyContent: 'center' }}><Icon n="full" size={19} /></View>}
      {full && details[0] && (TV || !wake.awake) && <StreamDetails player={player} onClose={details[1]} top={TV ? 28 : safe.top + 58} left={TV ? 48 : safe.left + 16} right={TV ? 48 : safe.right + 16} />}
      {/* The picture itself cannot have round corners, so what is outside them is painted over it. */}
      {!full && (TV || wide) && <View pointerEvents="none" style={{ position: 'absolute', left: -20, top: -20, right: -20, bottom: -20, borderWidth: 20, borderColor: C.bg, borderRadius: C.r(14) + 20 }} />}
      {!full && !!air?.behind && <View style={{ position: 'absolute', left: 8, bottom: 8 }}><LiveTag behind={air.behind} go={() => p.goLive()} /></View>}
    </View>
    {!!digits && <View pointerEvents="none" style={{ position: 'absolute', right: 48, top: 24, backgroundColor: C.raise, borderRadius: C.r(14), paddingHorizontal: 20, paddingVertical: 12 }}><T w={800} s={34}>{digits}</T><T soft s={14}>{lineup.channels.find((x) => x.num === Number(digits))?.name ?? 'No such channel'}</T></View>}
    <Options player={player} group={s.session ? group : undefined} details={[details[0], () => { details[1](); if (!TV) setTimeout(wake.rest, 80); }]} open={options} onClose={() => setOptions(false)} />
    {info && <Showing {...info} replay={air && info.p && info.c.id === id && info.p[1] < air.edge && info.p[2] > air.from + 30 ? () => { const at = Math.max(info.p![1], air.from); setInfo(null); p.seek(p.moment(at)); setFull(true); } : undefined} whole={!!air && !!info.p && info.p[1] >= air.from} favorite={favs.has(info.c.id)} recorded={!!info.p && recorded.has(`${info.c.id}:${info.p[1]}`)} onClose={() => setInfo(null)} watch={() => { setInfo(null); tune(info.c); }} />}
  </View>;
}
/** These two stay out of the screen's own drawing, which happens every second while something plays. */
const Filters = memo(function Filters({ lineup, favorites, recents, filter, pick, chip }: { lineup: NonNullable<ReturnType<typeof useLineup>['lineup']>; favorites: boolean; recents: boolean; filter: Filter; pick: (f: Filter) => void; chip: ReturnType<typeof useFilterRow> }) {
  const chips: [Filter, string][] = [[{ type: 'all' }, 'All'], ...(favorites ? [[{ type: 'favorites' }, 'Favorites'] as [Filter, string]] : []), ...(recents ? [[{ type: 'recent' }, 'Recent'] as [Filter, string]] : []), ...(lineup.groups.length > 1 ? lineup.groups.map((g) => [{ type: 'group', group: g.name }, g.name] as [Filter, string]) : [])], isF = (f: Filter) => f.type === filter.type && (f.type !== 'group' || (filter.type === 'group' && filter.group === f.group));
  return <ScrollView {...STEPS} horizontal showsHorizontalScrollIndicator={false} style={{ flex: 1 }} contentContainerStyle={{ gap: 3, paddingHorizontal: 3 }}>{chips.map(([f, n]) => <Chip {...chip(isF(f))} key={f.type === 'group' ? `group:${n}` : f.type} label={n} on={isF(f)} onPress={() => { pick(f); prefs.set('filter', f); }} />)}</ScrollView>;
});
interface Shown { c: Channel; p?: ShowRow }
/** Next to the picture: the channel, or on a TV whatever the remote is on in the guide. */
const Beside = memo(function Beside({ c, epg, show }: { c: Channel; epg: Epg; show: RefObject<(x: Shown) => void> }) { const [x, set] = useState<Shown | null>(null); show.current = set; return <Air c={TV && x ? x.c : c} show={TV ? x?.p : undefined} epg={epg} />; });
/** Channel, programme and progress next to the picture. */
function Air({ c, show, epg, small, favorite, more }: { c: Channel; show?: ShowRow; epg: Epg; small?: boolean; favorite?: boolean; more?: () => void }) {
  useGuide(epg, c.guide); useTick(20_000); const act = useAct(), n = nowS(), p = show ?? epg.at(c.guide, n), full = useProgramme(useDebounced(small ? undefined : p?.[0], 250)), on = p && p[1] <= n && p[2] > n;
  useEffect(() => { void epg.load(c.guide, n, n + 6 * 3600); }, [c.id]);
  const line = p ? <View style={[st.row, { gap: 11 }]}><T w={500} s={13.5} soft>{on ? '' : `${day(p[1])}, `}{time(p[1])} to {time(p[2])}</T>{on && <><Bar at={(n - p[1]) / (p[2] - p[1])} style={small ? { flex: 1, maxWidth: 70 } : { width: 100 }} /><T w={500} s={13.5} soft>{span(p[2] - n)} left</T></>}</View> : <T s={13.5} soft>{c.guide ? 'Nothing is listed right now.' : 'This channel has no schedule.'}</T>;
  if (small) return <View style={[st.row, { paddingHorizontal: PAD, paddingTop: 12, gap: 10 }]}><View style={{ flex: 1, gap: 4 }}><T w={700} s={18} numberOfLines={1}>{p?.[3] ?? c.name}</T>{line}</View><Btn icon="heart" on={favorite} accessibilityLabel={favorite ? 'Remove from favorites' : 'Add to favorites'} onPress={() => attempt(act.favorite(c.id, !favorite))} /><Btn icon="more" accessibilityLabel="More" onPress={more} /></View>;
  return <View style={{ flex: 1, gap: TV ? 4 : 6 }}><View style={[st.row, { gap: 11 }]}><Logo id={c.id} name={c.name} has={c.logo} w={56} /><View><T w={600} s={14.5}>{c.name}</T><T soft s={12.5}>Channel {c.num}</T></View></View><T w={800} s={TV ? 26 : 27} numberOfLines={TV ? 1 : 2} style={{ marginTop: TV ? 2 : 4 }}>{p?.[3] ?? c.name}</T>{line}<T soft s={13.5} numberOfLines={TV ? 2 : 3}>{[p?.[4], full?.desc].filter(Boolean).join('. ')}</T></View>;
}
/** Says whether this is live, and is the way back when it is not. */
function LiveTag({ behind, go }: { behind: number; go?: () => void }) {
  const C = useC();
  if (behind && go) return <Btn label="Go to live" icon="next" onPress={go} />;
  return <View style={[st.row, { gap: 7, height: TV ? 38 : 42 }]}><View style={{ width: 8, height: 8, borderRadius: 9, backgroundColor: behind ? C.soft : C.live }} /><T w={600} s={14}>{behind ? `${clock(behind)} behind live` : 'Live'}</T></View>;
}
/** How well the antenna gets a channel. */
function SignalBars({ x }: { x: Signal }) {
  const C = useC(), on = x.bars === 1 ? C.live : x.bars === 2 ? C.warn : C.text;
  return <View accessible accessibilityLabel={`Antenna signal: ${x.word}`} style={[st.row, { gap: 7, height: TV ? 38 : 42 }]}><View style={{ flexDirection: 'row', alignItems: 'flex-end', gap: 2, height: 13 }}>{[4, 7, 10, 13].map((h, i) => <View key={h} style={{ width: 3.5, height: h, borderRadius: 2, backgroundColor: i < x.bars ? on : C.text, opacity: i < x.bars ? 1 : 0.28 }} />)}</View>{(TV || x.bars === 1) && <T w={600} s={14}>{x.word}</T>}</View>;
}
/** The one set of controls over a live channel. The arrow keys move along the timeline, OK pauses, and the buttons are one press down. */
function Banner({ c, epg, air, player, using, look, go, note, onBar, hold, recorded, zap, poke, options, exit, safe }: { c: Channel; epg: Epg; air: AirData | null; player: Player; using: boolean; /** Somebody looks around on the bar, and `air` is where */ look: boolean; go: () => void; note: string; onBar: (f: boolean) => void; hold: (h: boolean) => void; recorded: Set<string>; zap: (d: number) => void; poke: () => void; options: () => void; exit: () => void; safe: { left: number; right: number; bottom: number; top: number } }) {
  const p = player.playback, s = usePlayback(p), act = useAct(), me = useMe().data, show = air?.here ?? epg.at(c.guide, nowS()), side = TV ? 48 : 20, playing = s.status === 'playing' || s.status === 'loading', behind = air?.behind ?? 0, q = !TV, bar = useRef<{ requestTVFocus?: () => void }>(null);
  // These buttons go away once pressed, so the remote moves back to the timeline first.
  const then = (f: () => void) => () => { bar.current?.requestTVFocus?.(); f(); poke(); };
  const over = air?.restart != null && <Btn quiet={q} icon="replay" label="Start over" onPress={then(() => p.seek(p.moment(air.restart!)))} />, record = me?.record !== false && show && show[2] > nowS() && !recorded.has(`${c.id}:${show[1]}`) && <Btn quiet={q} icon="record" label="Record" onPress={then(() => attempt(act.record(c.id, show[0], false), `Recording ${show[3]}`))} />, more = <Btn quiet={q} icon="sliders" label={TV ? 'Options' : undefined} accessibilityLabel="Playback options" onPress={options} />;
  return <View pointerEvents="box-none" style={StyleSheet.absoluteFill}><LinearGradient pointerEvents="none" colors={['#0a0f1c00', '#0a0f1cf2']} style={{ position: 'absolute', left: 0, right: 0, bottom: 0, height: 270 }} />
    {q && <Tap onPress={exit} hitSlop={10} accessibilityLabel="Leave full screen" style={{ position: 'absolute', left: safe.left + 16, top: safe.top + 14 }}><Icon n="left" size={26} /></Tap>}
    {q && s.status !== 'loading' && s.seeking === null && <View pointerEvents="box-none" style={[StyleSheet.absoluteFill, { flexDirection: 'row', alignItems: 'center', justifyContent: 'center', gap: 44, bottom: 60 }]}><Big n="back10" label="Back 10 seconds" go={() => { p.skip(-10); poke(); }} /><Big n={playing ? 'pause' : 'play'} label={playing ? 'Pause' : 'Play'} size={44} go={() => { p.toggle(); poke(); }} /><Big n="forward30" label="Forward 30 seconds" dim={!behind} go={() => { p.skip(30); poke(); }} /></View>}
    <View style={{ position: 'absolute', left: safe.left + side, right: safe.right + side, bottom: TV ? 30 : safe.bottom + 10, gap: TV ? 12 : 4 }}>
      <View style={[st.row, { gap: 16, marginBottom: TV ? 16 : 0, opacity: look ? 0 : 1 }]}><Logo id={c.id} name={c.name} has={c.logo} w={TV ? 88 : 62} /><View style={{ flex: 1, gap: 2 }}><T w={600} s={14} soft numberOfLines={1}>{c.num}  {c.name}{show ? `  ·  ${time(show[1])} to ${time(show[2])}` : ''}</T><T w={800} s={TV ? 28 : 21} numberOfLines={1}>{show?.[3] ?? 'Live'}</T></View>
        {q && <><Btn quiet icon="up" accessibilityLabel="Previous channel" onPress={() => zap(-1)} /><Btn quiet icon="down" accessibilityLabel="Next channel" onPress={() => zap(1)} /></>}
        {note ? <T w={600} s={14}>{note}</T> : <>{TV && s.status === 'paused' && <T w={600} s={14}>Paused</T>}{s.signal && !behind && <SignalBars x={s.signal} />}{(TV || !behind) && <LiveTag behind={behind} />}</>}</View>
      {q ? air && <AirTrack player={player} air={air} hold={hold} /> : <TVFocusGuideView trapFocusLeft trapFocusRight><Tap ref={bar} first={using} accessibilityRole="adjustable" accessibilityLabel="Position on the channel" onFocus={() => onBar(true)} onBlur={() => onBar(false)} onPress={() => { if (look) go(); else p.toggle(); poke(); }}>{(f) => air ? <AirTrack player={player} air={air} hold={hold} lit={f} looking={look} /> : <View style={{ height: 26 }} />}</Tap></TVFocusGuideView>}
      {look ? <View style={{ height: 38, justifyContent: 'center' }}><T w={600} s={14} soft center>{note ? `${note}. ` : ''}{behind ? `${clock(behind)} behind live. OK plays from here.` : 'OK goes to live.'} Back returns to where you were.</T></View> : <TVFocusGuideView autoFocus trapFocusLeft trapFocusRight trapFocusDown style={[st.row, { gap: 8, opacity: q || using ? 1 : 0.5 }]}>{TV && <Btn icon={playing ? 'pause' : 'play'} accessibilityLabel={playing ? 'Pause' : 'Play'} onPress={() => { p.toggle(); poke(); }} style={{ width: 44 }} />}{behind > 0 && <LiveTag behind={behind} go={then(() => p.goLive())} />}{over}{q && behind > 0 && <T w={600} s={13.5} soft>{clock(behind)} behind live</T>}<View style={{ flex: 1 }} />{record}{more}</TVFocusGuideView>}
    </View></View>;
}
export function Showing({ c, p, replay, whole, favorite, recorded, onClose, watch }: { c: Channel; p?: ShowRow; replay?: () => void; whole: boolean; favorite: boolean; recorded: boolean; onClose: () => void; watch: () => void }) {
  const tv = useOnTv(), act = useAct(), full = useProgramme(p?.[0]), past = !p || p[2] < nowS(), me = useMe().data, [ask, setAsk] = useState(false), x = p && airing(p);
  if (ask && p) return <RecordSheet channel={c} programme={{ id: p[0], start: p[1], title: p[3], movie: p[9] === 1, knows: p[8] != null }} onClose={onClose} />;
  return <Sheet title={p?.[3] ?? c.name} onClose={onClose}><View style={{ paddingHorizontal: 12, paddingBottom: 10, gap: 8 }}><T soft s={14}>{p ? `${c.name} · ${day(p[1])}, ${time(p[1])} to ${time(p[2])}` : `Channel ${c.num}`}</T>{!!(x?.episode || x?.tag) && <T s={14} w={600}>{[x.episode, x.tag].filter(Boolean).join(' · ')}</T>}{(p?.[4] || full?.desc) && <T s={14.5} numberOfLines={7}>{[p?.[4], full?.desc].filter(Boolean).join('. ')}</T>}</View>
    {replay && <Line first icon="replay" label={whole ? 'Watch from the start' : 'Watch what is kept'} onPress={replay} />}<Line first={!replay} icon="play" label={`Watch ${c.name}`} onPress={watch} />{tv.tvs.map((t) => <Line key={t.id} icon="tv" label={`Watch on ${t.name}`} onPress={() => { onClose(); tv.open(t, { kind: 'channel', id: c.id }); }} />)}<Line icon="heart" label={favorite ? 'Remove from favorites' : 'Add to favorites'} onPress={() => { onClose(); attempt(act.favorite(c.id, !favorite)); }} />
    {!!p && <RemindLine channel={c.id} programme={p[0]} start={p[1]} title={p[3]} done={onClose} />}{!past && (recorded ? <Line icon="record" label="Already being recorded" hint="See it in the schedule" onPress={() => { onClose(); up.enter = TV; router.navigate('/recordings'); }} /> : me?.record !== false && <Line icon="record" label="Record" hint={p[9] === 1 ? undefined : 'This one or the series'} onPress={() => setAsk(true)} />)}</Sheet>;
}
