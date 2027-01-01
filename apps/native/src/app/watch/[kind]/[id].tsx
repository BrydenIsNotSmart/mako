import { useEffect, useRef, useState } from 'react';
import { BackHandler, StyleSheet, TVFocusGuideView, useWindowDimensions, View } from 'react-native';
import { router, useLocalSearchParams } from 'expo-router';
import { useKeepAwake } from 'expo-keep-awake';
import { LinearGradient } from 'expo-linear-gradient';
import { NavigationBar } from 'expo-navigation-bar';
import { StatusBar } from 'expo-status-bar';
import { useSafeAreaInsets } from 'react-native-safe-area-context';
import { Epg, useAir, clock, savedVersion, SKIP_NAMES, useAct, useApi, useMe, usePlayback, useQuiet, useTogether, type PlayKind } from '@mako/core';
import { createPlayer } from '../../../engine.ts';
import { Episodes, Still } from '../../../episodes.tsx';
import { Big, Btn, Icon, st, T, Tap, toast, TV } from '../../../kit.tsx';
import { onStage } from '../../../link.tsx';
import { AirTrack, Captions, Now, Options, Screen, State, StreamDetails, stride, Subtitles, Touch, Track, UpNext, useAwake, useBackground, useFill, useLooking, useRemote, useSideways, useStreamDetails } from '../../../player.tsx';
import { prefs } from '../../../store.ts';

export default function Watch() {
  const { kind, id, from, file: fileParam, with: code, queue, seed } = useLocalSearchParams<{ kind: PlayKind; id: string; from?: string; file?: string; with?: string; queue?: string; seed?: string }>(), api = useApi(), act = useAct(), me = useMe().data, [player] = useState(() => createPlayer(api)), p = player.playback, s = usePlayback(p), x = s.session, { height } = useWindowDimensions(), safe = useSafeAreaInsets(), details = useStreamDetails(), [fill] = useFill();
  const [menu, setMenu] = useState<'subs' | 'options' | 'episodes' | null>(null), [stay, setStay] = useState(false), [scrub, setScrub] = useState(false), together = useRef(false), looking = useLooking(p, together.current), look = looking.look, wake = useAwake(!!menu || scrub || look !== null || s.status === 'paused' && (TV || !details[0]) || s.status === 'ended' || s.status === 'error', TV ? 4500 : 3500);
  const [epg] = useState(() => new Epg(api)), air = useAir(p, epg, 0, look);
  const file = Number(fileParam) || (kind === 'movie' || kind === 'episode' ? savedVersion(prefs, me?.id, kind, Number(id)) : undefined);
  const open = () => { void p.open({ kind, id: kind === 'extra' || kind === 'channel' ? id : Number(id), file, queue, seed: Number(seed) || undefined }, from === undefined ? undefined : Number(from)); }, here = useRef({ kind, id }); here.current = { kind, id };
  const group = useTogether(p, code, {
    go: (k, i) => { if (k !== here.current.kind || String(i) !== here.current.id) router.setParams({ kind: k, id: String(i) }); },
    enter: (c) => router.setParams({ with: c }), gone: (text) => { toast(text); if (!p.state.item) open(); router.setParams({ with: undefined }); },
  });
  together.current = !!group.party; useKeepAwake(); useBackground(player, group.party); useQuiet(s.status === 'playing' || s.status === 'loading', () => p.pause());
  useEffect(() => () => { player.engine.release(); }, []);
  // In a group, what plays and from where comes from the group.
  useEffect(() => { setStay(false); looking.stop(); if (!code) open(); void act.fresh('home', 'title', 'titles'); }, [kind, id, file]);
  useEffect(() => () => { void p.close().then(() => act.fresh('home', 'title', 'titles', 'recordings', 'playlist', 'seen')); }, []);
  useSideways(true);
  const next = x?.next, offer = !!next && p.upNext !== null && !stay, finds = !!me?.findsSubs && (kind === 'movie' || kind === 'episode'), playNext = () => { if (!next) return; if (group.party) group.party.open(next.kind ?? 'episode', next.id); else router.replace(`/watch/${next.kind ?? 'episode'}/${next.id}${queue ? `?queue=${queue}${seed ? `&seed=${seed}` : ''}` : ''}`); }, auto = prefs.get('autoplay', true), marker = p.marker, skip = marker && !(marker.kind === 'credits' && offer) ? marker : null;
  p.next = next ? playNext : null; const show = kind === 'episode' && x?.titleId ? x.titleId : 0, playOne = (e: number) => { if (group.party) group.party.open('episode', e); else router.replace(`/watch/episode/${e}`); };
  useEffect(() => { if (s.status === 'ended' && offer && auto) p.carryOn(); else if (s.status === 'ended' && !offer) router.back(); }, [s.status]);
  useEffect(() => { const b = BackHandler.addEventListener('hardwareBackPress', () => { if (look !== null) { looking.away(); return true; } if (TV && wake.awake && s.status === 'playing' && !offer) { wake.rest(); return true; } return false; }); return () => b.remove(); });
  const forward = useRef(playNext); forward.current = playNext;
  useEffect(() => onStage({ playback: p, stop: () => router.back(), next: () => forward.current() }), []);
  const hidden = !wake.awake && !offer && !skip, [onBar, setOnBar] = useState(false);
  useRemote((k, n) => {
    if (!TV || menu || s.asking) return; p.stir();
    if (['playPause', 'play', 'pause'].includes(k)) { looking.slip(); wake.poke(); }
    else if (k === 'fastForward' || k === 'rewind') { looking.by(k, n); wake.poke(); } else if (k === 'next') playNext();
    else if (['left', 'right'].includes(k) && (hidden || onBar || look !== null)) {
      if (looking.hop(n, hidden)) p.skip(stride(k, n)); else looking.by(k, n);
      wake.poke();
    } else if (['up', 'down', 'left', 'right'].includes(k)) { looking.away(); if (hidden) setOnBar(true); wake.poke(); } // the bar comes up with the focus, but says so too late for a quick next press
  });
  const playing = s.status === 'playing' || s.status === 'loading';
  return <View style={{ flex: 1, backgroundColor: '#000' }}>
    <StatusBar hidden />{!TV && <NavigationBar hidden />}
    <Screen player={player} pip={!TV} fill={fill} /><Captions player={player} raised={wake.awake} size={Math.max(17, Math.min(30, height * (TV ? 0.045 : 0.052)))} />
    {TV ? hidden && <Tap first style={StyleSheet.absoluteFill} accessibilityLabel="Show controls" onPress={() => { if (look !== null) looking.go(); else p.toggle(); wake.poke(); }} /> : <Touch player={player} wake={wake} />}
    <State player={player} first={TV}><Btn label="Go back" onPress={() => router.back()} /></State>
    {wake.awake && s.status !== 'error' && !s.asking && <View pointerEvents="box-none" style={StyleSheet.absoluteFill}>
      <LinearGradient pointerEvents="none" colors={['#0a0f1ccc', '#0a0f1c00']} style={{ position: 'absolute', top: 0, left: 0, right: 0, height: 120 }} /><LinearGradient pointerEvents="none" colors={['#0a0f1c00', '#0a0f1ce6']} style={{ position: 'absolute', bottom: 0, left: 0, right: 0, height: 190 }} />
      <View style={[st.row, { position: 'absolute', top: TV ? 28 : safe.top + 12, left: TV ? 48 : safe.left + 16, right: TV ? 48 : safe.right + 16, gap: 12 }]}>{!TV && <Tap onPress={() => router.back()} hitSlop={10} accessibilityLabel="Back"><Icon n="left" size={26} /></Tap>}<View style={{ flex: 1 }}><T w={700} s={TV ? 22 : 17} numberOfLines={1}>{x?.title}</T>{!!x?.subtitle && <T s={14} c="#dfe5f2" numberOfLines={1}>{x.subtitle}</T>}</View>{group.people.length > 1 && <View style={[st.row, { gap: 7, maxWidth: '40%' }]}><Icon n="people" size={18} /><T w={600} s={14} numberOfLines={1} style={{ flexShrink: 1 }}>{group.people.join(', ')}</T></View>}</View>
      {!TV && s.status !== 'loading' && s.seeking === null && <View pointerEvents="box-none" style={[StyleSheet.absoluteFill, { flexDirection: 'row', alignItems: 'center', justifyContent: 'center', gap: 44 }]}><Big n="back10" label="Back 10 seconds" go={() => { p.skip(-10); wake.poke(); }} /><Big n={playing ? 'pause' : 'play'} label={playing ? 'Pause' : 'Play'} size={44} go={() => { p.toggle(); wake.poke(); }} /><Big n="forward30" label="Forward 30 seconds" go={() => { p.skip(30); wake.poke(); }} /></View>}
      <View style={{ position: 'absolute', bottom: TV ? 26 : safe.bottom + 10, left: TV ? 48 : safe.left + 18, right: TV ? 48 : safe.right + 18, gap: TV ? 12 : 4 }}>
        {air ? <View style={[st.row, { gap: 12 }]}>
          <View style={{ flex: 1 }}>{TV ? <Tap first accessibilityLabel="Position on the channel" onFocus={() => setOnBar(true)} onBlur={() => setOnBar(false)} onPress={() => look !== null ? looking.go() : p.toggle()}><AirTrack player={player} air={air} hold={setScrub} looking={look !== null} lit={onBar} /></Tap> : <AirTrack player={player} air={air} hold={setScrub} />}</View>
          <Btn quiet label={air.behind ? `${clock(air.behind)} behind live` : 'Live'} onPress={() => p.goLive()} />
        </View> : <View style={[st.row, { gap: 14 }]}><Now player={player} look={look} /><Track first={!offer && !skip} spot={look} go={look === null ? undefined : () => { looking.go(); wake.poke(); }} player={player} focus={setOnBar} hold={setScrub} /><T w={600} s={14} soft>{clock(s.duration)}</T></View>}
        <TVFocusGuideView autoFocus style={[st.row, { gap: 8 }]}>
          {TV && <><Btn icon={playing ? 'pause' : 'play'} accessibilityLabel={playing ? 'Pause' : 'Play'} onPress={() => p.toggle()} onFocus={wake.poke} style={{ width: 44 }} /></>}<View style={{ flex: 1 }} />
          {show && <Btn quiet={!TV} icon="episodes" label="Episodes" onPress={() => { p.stir(); setMenu('episodes'); }} onFocus={wake.poke} />}{next && <Btn quiet={!TV} icon="next" label="Next" onPress={playNext} onFocus={wake.poke} />}{!!x && (x.subs.length > 0 || finds) && <Btn quiet={!TV} icon="captions" label="Subtitles" on={!!s.subtitle} onPress={() => setMenu('subs')} onFocus={wake.poke} />}<Btn quiet={!TV} icon="sliders" label="Options" onPress={() => setMenu('options')} onFocus={wake.poke} />
        </TVFocusGuideView>
      </View>
    </View>}
    {!!group.line && <View pointerEvents="none" style={{ position: 'absolute', top: TV ? 92 : safe.top + 62, left: 0, right: 0, alignItems: 'center' }}><View style={{ borderRadius: 99, paddingHorizontal: 16, paddingVertical: 7, backgroundColor: '#0a0f1ce0' }}><T w={600} s={TV ? 16 : 14.5} numberOfLines={1}>{group.line}</T></View></View>}
    {/* A phone has no room for both. */}
    {details[0] && (TV || !wake.awake) && <StreamDetails player={player} onClose={details[1]} top={TV ? 84 : safe.top + 64} left={TV ? 48 : safe.left + 16} right={TV ? 48 : safe.right + 16} />}
    {skip && !offer && <Btn key={`${skip.kind}${skip.start}`} first main big label={SKIP_NAMES[skip.kind]} onPress={() => p.seek(skip.end)} style={{ position: 'absolute', right: TV ? 48 : safe.right + 20, bottom: wake.awake ? 130 : 40 }} />}
    {s.asking && next && <Still p={p} next={next} go={playNext} stop={() => router.back()} />}
    {offer && next && !s.asking && <View style={{ position: 'absolute', right: TV ? 48 : safe.right + 20, bottom: wake.awake ? 124 : 32 }}><UpNext player={player} next={next} auto={auto} go={playNext} stay={() => setStay(true)} ended={s.status === 'ended'} /></View>}
    {show > 0 && <Episodes show={show} now={Number(id)} open={menu === 'episodes'} onClose={() => { setMenu(null); wake.poke(); }} play={playOne} />}<Subtitles player={player} finds={finds} open={menu === 'subs'} onClose={() => { setMenu(null); wake.poke(); }} /><Options player={player} group={kind !== 'extra' ? group : undefined} leave={() => router.setParams({ with: undefined })} details={[details[0], () => { details[1](); if (!TV) setTimeout(wake.rest, 80); }]} open={menu === 'options'} onClose={() => { setMenu(null); wake.poke(); }} />
  </View>;
}
