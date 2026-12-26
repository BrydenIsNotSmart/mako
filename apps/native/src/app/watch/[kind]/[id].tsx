import { useEffect, useRef, useState } from 'react';
import { BackHandler, Image, PanResponder, Pressable, StyleSheet, TVFocusGuideView, useWindowDimensions, View } from 'react-native';
import { router, useLocalSearchParams } from 'expo-router';
import { useKeepAwake } from 'expo-keep-awake';
import { LinearGradient } from 'expo-linear-gradient';
import { NavigationBar } from 'expo-navigation-bar';
import { StatusBar } from 'expo-status-bar';
import { useSafeAreaInsets } from 'react-native-safe-area-context';
import { clock, episodeCode, previewIndex, SKIP_NAMES, useAct, useApi, usePlayback, useTogether, type PlayKind } from '@mako/core';
import { createPlayer, type Player } from '../../../engine.ts';
import { Art, Big, Btn, Icon, st, T, Tap, toast, TV, useC } from '../../../kit.tsx';
import { onStage } from '../../../link.tsx';
import { Captions, Options, Screen, State, StreamDetails, stride, Subtitles, useAwake, useBackground, useRemote, useSideways, useStreamDetails } from '../../../player.tsx';
import { prefs } from '../../../store.ts';

export default function Watch() {
  const { kind, id, from, with: code } = useLocalSearchParams<{ kind: PlayKind; id: string; from?: string; with?: string }>(), api = useApi(), act = useAct(), [player] = useState(() => createPlayer(api)), p = player.playback, s = usePlayback(p), x = s.session, { height } = useWindowDimensions(), safe = useSafeAreaInsets(), details = useStreamDetails();
  const [menu, setMenu] = useState<'subs' | 'options' | null>(null), [stay, setStay] = useState(false), [scrub, setScrub] = useState(false), wake = useAwake(!!menu || scrub || s.status === 'paused' && (TV || !details[0]) || s.status === 'ended' || s.status === 'error', TV ? 4500 : 3500);
  const open = () => { void p.open({ kind, id: Number(id) }, from === undefined ? undefined : Number(from)); }, here = useRef({ kind, id }); here.current = { kind, id };
  const group = useTogether(p, code, {
    go: (k, i) => { if (k !== here.current.kind || String(i) !== here.current.id) router.setParams({ kind: k, id: String(i) }); },
    enter: (c) => router.setParams({ with: c }), gone: (text) => { toast(text); if (!p.state.item) open(); router.setParams({ with: undefined }); },
  });
  useKeepAwake(); useBackground(player, group.party);
  useEffect(() => () => { player.engine.release(); }, []);
  // In a group, what plays and from where comes from the group.
  useEffect(() => { setStay(false); if (!code) open(); void act.fresh('home', 'title', 'titles'); }, [kind, id]);
  useEffect(() => () => { void p.close().then(() => act.fresh('home', 'title', 'titles', 'recordings')); }, []);
  useSideways(true);
  const next = x?.next, left = p.upNext, offer = !!next && left !== null && !stay, playNext = () => { if (!next) return; if (group.party) group.party.open('episode', next.id); else router.replace(`/watch/episode/${next.id}`); }, auto = prefs.get('autoplay', true), marker = p.marker, skip = marker && !(marker.kind === 'credits' && offer) ? marker : null;
  p.next = next ? playNext : null;
  useEffect(() => { if (s.status === 'ended' && offer && auto) playNext(); else if (s.status === 'ended' && !offer) router.back(); }, [s.status]);
  useEffect(() => { const b = BackHandler.addEventListener('hardwareBackPress', () => { if (TV && wake.awake && s.status === 'playing' && !offer) { wake.rest(); return true; } return false; }); return () => b.remove(); });
  const forward = useRef(playNext); forward.current = playNext;
  useEffect(() => onStage({ playback: p, stop: () => router.back(), next: () => forward.current() }), []);
  const hidden = !wake.awake && !offer && !skip, [onBar, setOnBar] = useState(false);
  useRemote((k, n) => {
    if (!TV || menu) return;
    if (['playPause', 'play', 'pause'].includes(k)) wake.poke(); // the system's media session does the rest
    else if (k === 'fastForward' || k === 'rewind') { p.skip(stride(k, n)); wake.poke(); } else if (k === 'next') playNext();
    else if (['left', 'right'].includes(k) && (hidden || onBar)) { p.skip(stride(k, n)); wake.poke(); }
    else if (['up', 'down', 'left', 'right'].includes(k)) wake.poke();
  });
  const playing = s.status === 'playing' || s.status === 'loading';
  return <View style={{ flex: 1, backgroundColor: '#000' }}>
    <StatusBar hidden />{!TV && <NavigationBar hidden />}
    <Screen player={player} pip={!TV} /><Captions player={player} raised={wake.awake} size={Math.max(17, Math.min(30, height * (TV ? 0.045 : 0.052)))} />
    {TV ? hidden && <Tap first style={StyleSheet.absoluteFill} accessibilityLabel="Show controls" onPress={() => { p.toggle(); wake.poke(); }} /> : <Pressable style={StyleSheet.absoluteFill} accessibilityLabel="Show or hide controls" onPress={() => (wake.awake ? wake.rest() : wake.poke())} />}
    <State player={player} first={TV}><Btn label="Go back" onPress={() => router.back()} /></State>
    {wake.awake && s.status !== 'error' && <View pointerEvents="box-none" style={StyleSheet.absoluteFill}>
      <LinearGradient pointerEvents="none" colors={['#0a0f1ccc', '#0a0f1c00']} style={{ position: 'absolute', top: 0, left: 0, right: 0, height: 120 }} /><LinearGradient pointerEvents="none" colors={['#0a0f1c00', '#0a0f1ce6']} style={{ position: 'absolute', bottom: 0, left: 0, right: 0, height: 190 }} />
      <View style={[st.row, { position: 'absolute', top: TV ? 28 : safe.top + 12, left: TV ? 48 : safe.left + 16, right: TV ? 48 : safe.right + 16, gap: 12 }]}>{!TV && <Tap onPress={() => router.back()} hitSlop={10} accessibilityLabel="Back"><Icon n="left" size={26} /></Tap>}<View style={{ flex: 1 }}><T w={700} s={TV ? 22 : 17} numberOfLines={1}>{x?.title}</T>{!!x?.subtitle && <T s={14} c="#dfe5f2" numberOfLines={1}>{x.subtitle}</T>}</View>{group.people.length > 1 && <View style={[st.row, { gap: 7, maxWidth: '40%' }]}><Icon n="people" size={18} /><T w={600} s={14} numberOfLines={1} style={{ flexShrink: 1 }}>{group.people.join(', ')}</T></View>}</View>
      {!TV && s.status !== 'loading' && s.seeking === null && <View pointerEvents="box-none" style={[StyleSheet.absoluteFill, { flexDirection: 'row', alignItems: 'center', justifyContent: 'center', gap: 44 }]}><Big n="back10" label="Back 10 seconds" go={() => { p.skip(-10); wake.poke(); }} /><Big n={playing ? 'pause' : 'play'} label={playing ? 'Pause' : 'Play'} size={44} go={() => { p.toggle(); wake.poke(); }} /><Big n="forward30" label="Forward 30 seconds" go={() => { p.skip(30); wake.poke(); }} /></View>}
      <View style={{ position: 'absolute', bottom: TV ? 26 : safe.bottom + 10, left: TV ? 48 : safe.left + 18, right: TV ? 48 : safe.right + 18, gap: TV ? 12 : 4 }}>
        <View style={[st.row, { gap: 14 }]}><T w={600} s={14}>{clock(s.position)}</T><Track first={!offer && !skip} player={player} focus={setOnBar} hold={setScrub} /><T w={600} s={14} soft>{clock(s.duration)}</T></View>
        <TVFocusGuideView autoFocus style={[st.row, { gap: 8 }]}>
          {TV && <><Btn icon={playing ? 'pause' : 'play'} accessibilityLabel={playing ? 'Pause' : 'Play'} onPress={() => p.toggle()} onFocus={wake.poke} style={{ width: 44 }} /></>}<View style={{ flex: 1 }} />
          {next && <Btn quiet={!TV} icon="next" label="Next" onPress={playNext} onFocus={wake.poke} />}{!!x?.subs.length && <Btn quiet={!TV} icon="captions" label="Subtitles" on={!!s.subtitle} onPress={() => setMenu('subs')} onFocus={wake.poke} />}<Btn quiet={!TV} icon="sliders" label="Options" onPress={() => setMenu('options')} onFocus={wake.poke} />
        </TVFocusGuideView>
      </View>
    </View>}
    {!!group.line && <View pointerEvents="none" style={{ position: 'absolute', top: TV ? 92 : safe.top + 62, left: 0, right: 0, alignItems: 'center' }}><View style={{ borderRadius: 99, paddingHorizontal: 16, paddingVertical: 7, backgroundColor: '#0a0f1ce0' }}><T w={600} s={TV ? 16 : 14.5} numberOfLines={1}>{group.line}</T></View></View>}
    {/* A phone has no room for both. */}
    {details[0] && (TV || !wake.awake) && <StreamDetails player={player} onClose={details[1]} top={TV ? 84 : safe.top + 64} left={TV ? 48 : safe.left + 16} right={TV ? 48 : safe.right + 16} />}
    {skip && !offer && <Btn key={`${skip.kind}${skip.start}`} first main big label={SKIP_NAMES[skip.kind]} onPress={() => p.seek(skip.end)} style={{ position: 'absolute', right: TV ? 48 : safe.right + 20, bottom: wake.awake ? 130 : 40 }} />}
    {offer && next && <View style={{ position: 'absolute', right: TV ? 48 : safe.right + 20, bottom: wake.awake ? 124 : 32 }}><UpNext next={next} left={auto ? left! : 0} go={playNext} stay={() => setStay(true)} ended={s.status === 'ended'} /></View>}
    <Subtitles player={player} open={menu === 'subs'} onClose={() => { setMenu(null); wake.poke(); }} /><Options player={player} group={kind === 'movie' || kind === 'episode' ? group : undefined} leave={() => router.setParams({ with: undefined })} details={[details[0], () => { details[1](); if (!TV) setTimeout(wake.rest, 80); }]} open={menu === 'options'} onClose={() => { setMenu(null); wake.poke(); }} />
  </View>;
}
function UpNext({ next, left, go, stay, ended }: { next: { name: string; season: number; number: number; still: string }; left: number; go: () => void; stay: () => void; ended: boolean }) {
  const C = useC(); return <View style={{ width: 290, borderRadius: C.r(16), padding: 12, gap: 9, backgroundColor: C.raise }}><T w={600} s={13.5} soft>{left > 0 ? `Next episode in ${clock(left)}` : 'Next episode'}</T><Art title={next.name} src={next.still} wide width={266} /><T w={600} s={14.5} numberOfLines={1}>{episodeCode(next)} · {next.name}</T><View style={{ flexDirection: 'row', gap: 8 }}><Btn main first icon="play" label="Play now" onPress={go} /><Btn label={ended ? 'Close' : 'Not yet'} onPress={stay} /></View></View>;
}
function Track({ player, focus, hold, first }: { player: Player; focus: (f: boolean) => void; hold: (h: boolean) => void; first: boolean }) {
  const p = player.playback, s = usePlayback(p), C = useC(), [f, setF] = useState(false), [drag, setDrag] = useState<number | null>(null), w = useRef(1), start = useRef(0), len = s.duration || 1, at = drag ?? s.position, pct = (t: number) => `${Math.min(100, Math.max(0, (t / len) * 100))}%` as const;
  const live = useRef({ p, len: 1 }); live.current = { p, len };
  const [pan] = useState(() => PanResponder.create({ onStartShouldSetPanResponder: () => !TV, onMoveShouldSetPanResponder: () => !TV, onPanResponderTerminationRequest: () => false, onPanResponderGrant: (e) => { start.current = e.nativeEvent.locationX; hold(true); setDrag((start.current / w.current) * live.current.len); }, onPanResponderMove: (_, g) => setDrag(Math.max(0, Math.min(1, (start.current + g.dx) / w.current)) * live.current.len), onPanResponderRelease: (_, g) => { live.current.p.seek(Math.max(0, Math.min(1, (start.current + g.dx) / w.current)) * live.current.len); setDrag(null); hold(false); }, onPanResponderTerminate: () => { setDrag(null); hold(false); } }));
  const h = f || drag !== null ? 8 : 5, api = useApi(), shots = s.session?.previews, look = drag ?? (TV ? s.seeking : null);
  const shot = shots && look !== null ? api.url(`${shots.url}${previewIndex(shots, look)}.jpg`) : null, sw = TV ? 240 : 200;
  return <View {...pan.panHandlers} style={{ flex: 1 }} onLayout={(e) => { w.current = e.nativeEvent.layout.width; }}><TVFocusGuideView trapFocusLeft trapFocusRight><Tap first={first} focusable={TV} accessibilityRole="adjustable" accessibilityLabel="Position" accessibilityValue={{ text: `${clock(at)} of ${clock(len)}` }} pointerEvents={TV ? 'auto' : 'none'} onFocus={() => { setF(true); focus(true); }} onBlur={() => { setF(false); focus(false); }} onPress={() => p.toggle()} style={{ height: TV ? 28 : 40, justifyContent: 'center' }}>
    <View style={{ height: h, borderRadius: 9, backgroundColor: '#ffffff40', overflow: 'hidden' }}><View style={{ position: 'absolute', height: h, width: pct(s.buffered), backgroundColor: '#ffffff40' }} /><View style={{ position: 'absolute', height: h, width: pct(at), backgroundColor: C.main }} /></View>
    <View style={{ position: 'absolute', left: pct(at), marginLeft: f ? -10 : -7, width: f ? 20 : 14, height: f ? 20 : 14, borderRadius: 99, backgroundColor: '#fff' }} />
    {shot && <View pointerEvents="none" style={{ position: 'absolute', bottom: drag !== null ? 72 : 34, left: Math.max(0, Math.min(w.current - sw - 6, (look! / len) * w.current - sw / 2 - 3)), padding: 3, borderRadius: C.r(10), backgroundColor: '#000000e6' }}><Image source={{ uri: shot }} fadeDuration={0} style={{ width: sw, height: (sw * shots!.height) / shots!.width, borderRadius: C.r(7) }} /></View>}
    {drag !== null && <View style={{ position: 'absolute', bottom: 36, left: pct(at), marginLeft: -40, width: 80, alignItems: 'center' }}><View style={{ backgroundColor: C.main, borderRadius: C.r(7), paddingHorizontal: 9, paddingVertical: 3 }}><T w={700} s={14} c={C.onMain}>{clock(drag)}</T></View></View>}
  </Tap></TVFocusGuideView></View>;
}
