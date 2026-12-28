import { useEffect, useRef, useState } from 'react';
import { BackHandler, Pressable, StyleSheet, TVFocusGuideView, useWindowDimensions, View } from 'react-native';
import { router, useLocalSearchParams } from 'expo-router';
import { useKeepAwake } from 'expo-keep-awake';
import { LinearGradient } from 'expo-linear-gradient';
import { NavigationBar } from 'expo-navigation-bar';
import { StatusBar } from 'expo-status-bar';
import { useSafeAreaInsets } from 'react-native-safe-area-context';
import { clock, SKIP_NAMES, stepTo, useAct, useApi, useMe, usePlayback, useQuiet, useTogether, type PlayKind } from '@mako/core';
import { createPlayer } from '../../../engine.ts';
import { Big, Btn, Icon, st, T, Tap, toast, TV } from '../../../kit.tsx';
import { onStage } from '../../../link.tsx';
import { Captions, Options, Screen, State, StreamDetails, stride, Subtitles, Track, UpNext, useAwake, useBackground, useRemote, useSideways, useStreamDetails } from '../../../player.tsx';
import { prefs } from '../../../store.ts';

export default function Watch() {
  const { kind, id, from, with: code, queue, seed } = useLocalSearchParams<{ kind: PlayKind; id: string; from?: string; with?: string; queue?: string; seed?: string }>(), api = useApi(), act = useAct(), [player] = useState(() => createPlayer(api)), p = player.playback, s = usePlayback(p), x = s.session, { height } = useWindowDimensions(), safe = useSafeAreaInsets(), details = useStreamDetails();
  const [menu, setMenu] = useState<'subs' | 'options' | null>(null), [stay, setStay] = useState(false), [scrub, setScrub] = useState(false), [look, setLook] = useState<number | null>(null), looking = useRef({ on: false, since: 0, hopped: 0 }), wake = useAwake(!!menu || scrub || look !== null || s.status === 'paused' && (TV || !details[0]) || s.status === 'ended' || s.status === 'error', TV ? 4500 : 3500);
  const open = () => { void p.open({ kind, id: kind === 'extra' ? id : Number(id), queue, seed: Number(seed) || undefined }, from === undefined ? undefined : Number(from)); }, here = useRef({ kind, id }); here.current = { kind, id };
  const group = useTogether(p, code, {
    go: (k, i) => { if (k !== here.current.kind || String(i) !== here.current.id) router.setParams({ kind: k, id: String(i) }); },
    enter: (c) => router.setParams({ with: c }), gone: (text) => { toast(text); if (!p.state.item) open(); router.setParams({ with: undefined }); },
  });
  useKeepAwake(); useBackground(player, group.party); useQuiet(s.status === 'playing' || s.status === 'loading', () => p.pause());
  useEffect(() => () => { player.engine.release(); }, []);
  // In a group, what plays and from where comes from the group.
  useEffect(() => { setStay(false); setLook(null); if (!code) open(); void act.fresh('home', 'title', 'titles'); }, [kind, id]);
  useEffect(() => () => { void p.close().then(() => act.fresh('home', 'title', 'titles', 'recordings', 'playlist', 'seen')); }, []);
  useSideways(true);
  const next = x?.next, left = p.upNext, offer = !!next && left !== null && !stay, finds = !!useMe().data?.findsSubs && (kind === 'movie' || kind === 'episode'), playNext = () => { if (!next) return; if (group.party) group.party.open(next.kind ?? 'episode', next.id); else router.replace(`/watch/${next.kind ?? 'episode'}/${next.id}${queue ? `?queue=${queue}${seed ? `&seed=${seed}` : ''}` : ''}`); }, auto = prefs.get('autoplay', true), marker = p.marker, skip = marker && !(marker.kind === 'credits' && offer) ? marker : null;
  p.next = next ? playNext : null;
  useEffect(() => { if (s.status === 'ended' && offer && auto) playNext(); else if (s.status === 'ended' && !offer) router.back(); }, [s.status]);
  useEffect(() => { const b = BackHandler.addEventListener('hardwareBackPress', () => { if (look !== null) { lookAway(); return true; } if (TV && wake.awake && s.status === 'playing' && !offer) { wake.rest(); return true; } return false; }); return () => b.remove(); });
  const forward = useRef(playNext); forward.current = playNext;
  useEffect(() => onStage({ playback: p, stop: () => router.back(), next: () => forward.current() }), []);
  const hidden = !wake.awake && !offer && !skip, [onBar, setOnBar] = useState(false);
  // On the bar a remote looks around while the video waits; OK goes there and Back returns. Steps go from picture to picture, so it lands on what was shown.
  const lookBy = (k: string, n: number) => {
    if (!x || s.status === 'error') return; const back = k === 'left' || k === 'rewind', far = (k === 'rewind' || k === 'fastForward' ? 3 : 1) * (n > 18 ? 12 : n > 10 ? 6 : n > 4 ? 3 : 1);
    if (look === null) { looking.current.on = s.status === 'playing' || s.status === 'loading'; looking.current.since = Date.now(); if (looking.current.on && !group.party) p.pause(); }
    setLook((l) => stepTo(x.previews, l ?? s.seeking ?? s.position, back ? -far : far, s.duration));
  };
  const lookGo = () => { if (look === null) return; setLook(null); p.goTo(look); }, lookAway = () => { setLook(null); if (looking.current.on && !group.party) p.play(); };
  // Something else moved it, like a phone.
  useEffect(() => { if (look !== null && s.status === 'playing' && !group.party && Date.now() - looking.current.since > 1500) setLook(null); }, [s.status]);
  useRemote((k, n) => {
    if (!TV || menu) return;
    if (['playPause', 'play', 'pause'].includes(k)) { if (look !== null) { setLook(null); p.seek(look); } wake.poke(); } // the system's media session does the rest
    else if (k === 'fastForward' || k === 'rewind') { lookBy(k, n); wake.poke(); } else if (k === 'next') playNext();
    else if (['left', 'right'].includes(k) && (hidden || onBar || look !== null)) {
      // Out of the video, one press is one jump, and so are the presses right after it.
      if (look === null && n < 1 && (hidden || Date.now() - looking.current.hopped < 1500)) { looking.current.hopped = Date.now(); p.skip(stride(k, n)); } else lookBy(k, n);
      wake.poke();
    } else if (['up', 'down', 'left', 'right'].includes(k)) { if (look !== null) lookAway(); if (hidden) setOnBar(true); wake.poke(); } // the bar comes up with the focus, but says so too late for a quick next press
  });
  const playing = s.status === 'playing' || s.status === 'loading';
  return <View style={{ flex: 1, backgroundColor: '#000' }}>
    <StatusBar hidden />{!TV && <NavigationBar hidden />}
    <Screen player={player} pip={!TV} /><Captions player={player} raised={wake.awake} size={Math.max(17, Math.min(30, height * (TV ? 0.045 : 0.052)))} />
    {TV ? hidden && <Tap first style={StyleSheet.absoluteFill} accessibilityLabel="Show controls" onPress={() => { if (look !== null) lookGo(); else p.toggle(); wake.poke(); }} /> : <Pressable style={StyleSheet.absoluteFill} accessibilityLabel="Show or hide controls" onPress={() => (wake.awake ? wake.rest() : wake.poke())} />}
    <State player={player} first={TV}><Btn label="Go back" onPress={() => router.back()} /></State>
    {wake.awake && s.status !== 'error' && <View pointerEvents="box-none" style={StyleSheet.absoluteFill}>
      <LinearGradient pointerEvents="none" colors={['#0a0f1ccc', '#0a0f1c00']} style={{ position: 'absolute', top: 0, left: 0, right: 0, height: 120 }} /><LinearGradient pointerEvents="none" colors={['#0a0f1c00', '#0a0f1ce6']} style={{ position: 'absolute', bottom: 0, left: 0, right: 0, height: 190 }} />
      <View style={[st.row, { position: 'absolute', top: TV ? 28 : safe.top + 12, left: TV ? 48 : safe.left + 16, right: TV ? 48 : safe.right + 16, gap: 12 }]}>{!TV && <Tap onPress={() => router.back()} hitSlop={10} accessibilityLabel="Back"><Icon n="left" size={26} /></Tap>}<View style={{ flex: 1 }}><T w={700} s={TV ? 22 : 17} numberOfLines={1}>{x?.title}</T>{!!x?.subtitle && <T s={14} c="#dfe5f2" numberOfLines={1}>{x.subtitle}</T>}</View>{group.people.length > 1 && <View style={[st.row, { gap: 7, maxWidth: '40%' }]}><Icon n="people" size={18} /><T w={600} s={14} numberOfLines={1} style={{ flexShrink: 1 }}>{group.people.join(', ')}</T></View>}</View>
      {!TV && s.status !== 'loading' && s.seeking === null && <View pointerEvents="box-none" style={[StyleSheet.absoluteFill, { flexDirection: 'row', alignItems: 'center', justifyContent: 'center', gap: 44 }]}><Big n="back10" label="Back 10 seconds" go={() => { p.skip(-10); wake.poke(); }} /><Big n={playing ? 'pause' : 'play'} label={playing ? 'Pause' : 'Play'} size={44} go={() => { p.toggle(); wake.poke(); }} /><Big n="forward30" label="Forward 30 seconds" go={() => { p.skip(30); wake.poke(); }} /></View>}
      <View style={{ position: 'absolute', bottom: TV ? 26 : safe.bottom + 10, left: TV ? 48 : safe.left + 18, right: TV ? 48 : safe.right + 18, gap: TV ? 12 : 4 }}>
        <View style={[st.row, { gap: 14 }]}><T w={600} s={14}>{clock(look ?? s.position)}</T><Track first={!offer && !skip} spot={look} go={look === null ? undefined : () => { lookGo(); wake.poke(); }} player={player} focus={setOnBar} hold={setScrub} /><T w={600} s={14} soft>{clock(s.duration)}</T></View>
        <TVFocusGuideView autoFocus style={[st.row, { gap: 8 }]}>
          {TV && <><Btn icon={playing ? 'pause' : 'play'} accessibilityLabel={playing ? 'Pause' : 'Play'} onPress={() => p.toggle()} onFocus={wake.poke} style={{ width: 44 }} /></>}<View style={{ flex: 1 }} />
          {next && <Btn quiet={!TV} icon="next" label="Next" onPress={playNext} onFocus={wake.poke} />}{!!x && (x.subs.length > 0 || finds) && <Btn quiet={!TV} icon="captions" label="Subtitles" on={!!s.subtitle} onPress={() => setMenu('subs')} onFocus={wake.poke} />}<Btn quiet={!TV} icon="sliders" label="Options" onPress={() => setMenu('options')} onFocus={wake.poke} />
        </TVFocusGuideView>
      </View>
    </View>}
    {!!group.line && <View pointerEvents="none" style={{ position: 'absolute', top: TV ? 92 : safe.top + 62, left: 0, right: 0, alignItems: 'center' }}><View style={{ borderRadius: 99, paddingHorizontal: 16, paddingVertical: 7, backgroundColor: '#0a0f1ce0' }}><T w={600} s={TV ? 16 : 14.5} numberOfLines={1}>{group.line}</T></View></View>}
    {/* A phone has no room for both. */}
    {details[0] && (TV || !wake.awake) && <StreamDetails player={player} onClose={details[1]} top={TV ? 84 : safe.top + 64} left={TV ? 48 : safe.left + 16} right={TV ? 48 : safe.right + 16} />}
    {skip && !offer && <Btn key={`${skip.kind}${skip.start}`} first main big label={SKIP_NAMES[skip.kind]} onPress={() => p.seek(skip.end)} style={{ position: 'absolute', right: TV ? 48 : safe.right + 20, bottom: wake.awake ? 130 : 40 }} />}
    {offer && next && <View style={{ position: 'absolute', right: TV ? 48 : safe.right + 20, bottom: wake.awake ? 124 : 32 }}><UpNext next={next} left={auto ? left! : 0} go={playNext} stay={() => setStay(true)} ended={s.status === 'ended'} /></View>}
    <Subtitles player={player} finds={finds} open={menu === 'subs'} onClose={() => { setMenu(null); wake.poke(); }} /><Options player={player} group={kind === 'movie' || kind === 'episode' ? group : undefined} leave={() => router.setParams({ with: undefined })} details={[details[0], () => { details[1](); if (!TV) setTimeout(wake.rest, 80); }]} open={menu === 'options'} onClose={() => { setMenu(null); wake.poke(); }} />
  </View>;
}
