import { useEffect, useRef, useState, useSyncExternalStore } from 'react';
import { ScrollView, useWindowDimensions, View } from 'react-native';
import { router, useIsFocused, useLocalSearchParams } from 'expo-router';
import { useSafeAreaInsets } from 'react-native-safe-area-context';
import { clock, Epg, time, tvAt, useApi, useLineup, useTick, useTv, type IconName, type TvKey, type TvOrder, type TvPlay } from '@mako/core';
import { Art, Btn, Icon, Input, Line, Logo, Middle, PAD, Sheet, st, T, Tap, toast, useC } from '../kit.tsx';
import { Slide, TvPicker, useMyTvs } from '../remote.tsx';
import { prefs } from '../store.ts';

type Send = (o: TvOrder) => void;
export default function Remote() {
  const { tv: asked } = useLocalSearchParams<{ tv?: string }>(), tvs = useMyTvs(), [picked, setPicked] = useState<number | null>(asked ? Number(asked) : null), id = picked ?? tvs[0]?.id ?? null, { tv, send: post } = useTv(id, useIsFocused()), safe = useSafeAreaInsets(), { height } = useWindowDimensions(), [sheet, setSheet] = useState<'tv' | 'subs' | 'audio' | 'type' | null>(null);
  const send: Send = (o) => void post(o).catch((e: Error) => toast(e.message)), play = tv?.on ? tv.state?.play : null, can = tv?.state?.can, small = height < 720;
  return <View style={{ flex: 1, paddingTop: safe.top + 6 }}>
    <View style={[st.row, { paddingHorizontal: PAD, height: 48, gap: 12 }]}><Tap onPress={() => (router.canGoBack() ? router.back() : router.replace('/'))} hitSlop={10} accessibilityLabel="Back"><Icon n="left" size={26} /></Tap>
      <Tap onPress={() => setSheet('tv')} accessibilityLabel={`${tv?.name ?? 'No TV'}. Choose another TV`} style={[st.row, { flex: 1, justifyContent: 'center', gap: 8, height: 44 }]}><Icon n="tv" size={19} /><T w={700} s={17} numberOfLines={1} style={{ flexShrink: 1 }}>{tv?.name ?? 'Choose a TV'}</T><Icon n="down" size={16} /></Tap>
      <View style={{ width: 26 }} /></View>
    {!tv ? <Middle busy={id !== null} title={id === null ? 'No TV is on' : undefined} text={id === null ? 'Open Mako on a TV that is signed in to your account. It shows up here by itself.' : undefined} />
      : !tv.on ? <Middle title={`${tv.name} is not listening`} text="Open Mako on the TV and this turns back into its remote."><Btn label="Choose another TV" onPress={() => setSheet('tv')} /></Middle>
        : <ScrollView contentContainerStyle={{ flexGrow: 1, paddingHorizontal: PAD + 6, paddingBottom: safe.bottom + 16, justifyContent: 'space-between', gap: small ? 10 : 18, maxWidth: 520, width: '100%', alignSelf: 'center' }} showsVerticalScrollIndicator={false}>
          {play ? <Playing key={`${play.kind}${play.id}`} play={play} at={tv.at} send={send} small={small} open={setSheet} /> : <View style={{ alignItems: 'center', gap: 6, paddingVertical: small ? 10 : 34 }}><T w={700} s={20}>Nothing is playing</T><T soft center style={{ maxWidth: 300 }}>Pick something here and choose “Play on TV”, or move around on the TV with the arrows below.</T></View>}
          {can?.keys && <Pad send={send} volume={can.volume} channels={play?.kind === 'channel'} type={() => setSheet('type')} size={small ? 190 : 222} />}
        </ScrollView>}
    <TvPicker open={sheet === 'tv'} title="Control" onClose={() => setSheet(null)} pick={(t) => { prefs.set('tv', t.id); setPicked(t.id); }} />
    <Sheet open={sheet === 'subs'} title="Subtitles" onClose={() => setSheet(null)}><Line label="Off" on={!play?.subtitle} onPress={() => { setSheet(null); send({ do: 'sub', id: null }); }} />{play?.subs.map(([v, n]) => <Line key={v} label={n} on={play.subtitle === v} onPress={() => { setSheet(null); send({ do: 'sub', id: v }); }} />)}</Sheet>
    <Sheet open={sheet === 'audio'} title="Audio" onClose={() => setSheet(null)}>{play?.audio.map(([v, n]) => <Line key={v} label={n} on={(play.audioIndex ?? 0) === v} onPress={() => { setSheet(null); send({ do: 'audio', id: v }); }} />)}</Sheet>
    <Sheet open={sheet === 'type'} title="Search on the TV" onClose={() => setSheet(null)}><Type send={send} done={() => setSheet(null)} /></Sheet>
  </View>;
}
function Type({ send, done }: { send: Send; done: () => void }) {
  const [t, set] = useState(''), first = useRef(true);
  useEffect(() => { if (first.current) { first.current = false; return; } const x = setTimeout(() => send({ do: 'search', text: t }), 250); return () => clearTimeout(x); }, [t]);
  return <View style={{ paddingHorizontal: 12, paddingBottom: 12, gap: 12 }}><Input value={t} onChangeText={set} autoFocus placeholder="Movies, shows, people" accessibilityLabel="Search on the TV" returnKeyType="done" autoCorrect={false} onSubmitEditing={done} /><T soft s={13.5}>What you type shows up on the TV. Then choose with the arrows.</T></View>;
}
/** What the guide says was on at that moment. */
function useShow(play: TvPlay, at: number | undefined) {
  const api = useApi(), live = play.kind === 'channel', ch = useLineup(live).lineup?.byId.get(play.id), [epg] = useState(() => new Epg(api)); useSyncExternalStore(epg.subscribe, epg.snapshot);
  useEffect(() => { if (ch?.guide && at) void epg.load(ch.guide, at, at + 60); }, [ch?.guide, Math.floor((at ?? 0) / 1800)]);
  return ch?.guide && at ? epg.at(ch.guide, at) : undefined;
}
function Playing({ play, at, send, small, open }: { play: TvPlay; at: number; send: Send; small: boolean; open: (s: 'subs' | 'audio') => void }) {
  useTick(1000); const C = useC(), { width } = useWindowDimensions(), [flip, setFlip] = useState<string | null>(null), [jump, setJump] = useState<{ to: number; when: number } | null>(null), here = tvAt({ at }, play), live = here.live, chan = play.kind === 'channel', show = useShow(play, live?.at);
  // Buttons answer at once. What the TV says next is the truth again.
  useEffect(() => { setFlip(null); setJump(null); }, [at]); useEffect(() => { if (!flip && !jump) return; const t = setTimeout(() => { setFlip(null); setJump(null); }, 4000); return () => clearTimeout(t); }, [flip, jump]);
  const status = flip ?? play.status, playing = status === 'playing' || status === 'loading', pos = jump?.to ?? here.position, w = Math.min(width - PAD * 2 - 12, small ? 210 : 300), late = !!live && live.behind >= 6;
  const from = live ? Math.min(live.from, show?.[1] ?? live.from) : 0, end = live ? Math.max(live.edge + 60, show?.[2] ?? 0) : 1, share = (t: number) => (t - from) / (end - from);
  const skip = (by: number) => { if (!live) setJump({ to: Math.max(0, Math.min(play.duration, pos + by)), when: Date.now() }); send({ do: 'skip', by }); };
  const under = play.status === 'error' ? play.error : chan ? (show ? `${play.title} · ${time(show[1])} to ${time(show[2])}` : '') : play.sub;
  const round = (n: IconName, label: string, go: () => void, off = false) => <Tap onPress={go} disabled={off} hitSlop={8} accessibilityLabel={label} style={{ width: 52, height: 52, borderRadius: C.pill, alignItems: 'center', justifyContent: 'center', opacity: off ? 0.35 : 1 }}><Icon n={n} size={30} /></Tap>;
  return <View style={{ gap: small ? 6 : 10 }}>
    <View style={{ alignItems: 'center' }}>{chan ? <View style={{ width: w, height: w * 0.5, alignItems: 'center', justifyContent: 'center' }}><Logo id={play.id} name={play.title} has w={w * 0.55} /></View> : <Art title={play.title} src={play.art} wide width={w} radius={14} />}</View>
    <View style={{ alignItems: 'center', gap: 2 }}><T w={800} s={small ? 19 : 22} center numberOfLines={2}>{(chan && show?.[3]) || play.title || 'Starting'}</T>{!!under && <T soft s={14.5} center numberOfLines={2}>{under}</T>}</View>
    {live ? <View><Slide label="Position on the channel" at={share(live.at)} to={share(live.edge)} go={(x) => send({ do: 'seek', to: from + x * (end - from) })} text={(x) => time(Math.floor(from + x * (end - from)))} /><View style={[st.row, { justifyContent: 'space-between' }]}><T s={13} soft>{time(Math.floor(from))}</T><T w={600} s={13} c={late ? C.soft : C.live}>{late ? `${clock(live.behind)} behind live` : 'Live'}</T><T s={13} soft>{time(Math.floor(end))}</T></View></View>
      : play.duration > 0 && <View><Slide label="Position" at={pos / play.duration} go={(x) => { const to = x * play.duration; setJump({ to, when: Date.now() }); send({ do: 'seek', to }); }} text={(x) => clock(x * play.duration)} /><View style={[st.row, { justifyContent: 'space-between' }]}><T s={13} soft>{clock(pos)}</T><T s={13} soft>{clock(play.duration)}</T></View></View>}
    <View style={[st.row, { justifyContent: 'space-between' }]}>
      {round('stop', 'Stop', () => send({ do: 'stop' }))}{round('back10', 'Back 10 seconds', () => skip(-10))}
      <Tap onPress={() => { setFlip(playing ? 'paused' : 'playing'); send({ do: play.status === 'error' || play.status === 'ended' ? 'toggle' : playing ? 'pause' : 'play' }); }} accessibilityLabel={playing ? 'Pause' : 'Play'} style={{ width: 68, height: 68, borderRadius: C.pill, backgroundColor: C.main, alignItems: 'center', justifyContent: 'center' }}><Icon n={playing ? 'pause' : 'play'} size={32} color={C.onMain} /></Tap>
      {round('forward30', 'Forward 30 seconds', () => skip(30), !!live && !late)}{live ? round('next', 'Go to live', () => send({ do: 'live' }), !late) : round('next', 'Next episode', () => send({ do: 'next' }), !play.next)}
    </View>
    {(play.subs.length > 0 || play.audio.length > 1) && <View style={[st.row, { justifyContent: 'center', gap: 6 }]}>{play.subs.length > 0 && <Btn quiet icon="captions" label="Subtitles" onPress={() => open('subs')} />}{play.audio.length > 1 && <Btn quiet icon="volume" label="Audio" onPress={() => open('audio')} />}</View>}
  </View>;
}
/** The arrows, with everything else a remote has around them. Holding an arrow keeps going. */
function Pad({ send, volume, channels, type, size }: { send: Send; volume: boolean; channels: boolean; type: () => void; size: number }) {
  const C = useC(), held = useRef<ReturnType<typeof setInterval>>(undefined), stop = () => clearInterval(held.current); useEffect(() => stop, []);
  const hold = (o: TvOrder, ms: number) => ({ onPress: () => send(o), onLongPress: () => { stop(); send(o); held.current = setInterval(() => send(o), ms); }, onPressOut: stop, delayLongPress: 350 });
  const arrow = (k: TvKey, n: IconName, label: string, style: object) => <Tap key={k} {...hold({ do: 'key', key: k }, 170)} accessibilityLabel={label} style={[{ position: 'absolute', alignItems: 'center', justifyContent: 'center' }, style]}><Icon n={n} size={26} /></Tap>;
  const third = size * 0.31, mid = size - third * 2;
  const rocker = (a: [IconName, string, TvOrder], word: IconName, b: [IconName, string, TvOrder], tap?: () => void) => <View style={{ width: 54, height: size * 0.82, borderRadius: 27, backgroundColor: C.glass, justifyContent: 'space-between', overflow: 'hidden' }}>{[a, null, b].map((x, i) => (x ? <Tap key={i} {...hold(x[2], 260)} accessibilityLabel={x[1]} style={{ height: size * 0.3, alignItems: 'center', justifyContent: 'center' }}><Icon n={x[0]} size={24} /></Tap> : <Tap key={i} disabled={!tap} onPress={tap} accessibilityLabel="Mute" style={{ alignItems: 'center', justifyContent: 'center', height: 34 }}><Icon n={word} size={18} color={C.soft} /></Tap>))}</View>;
  return <View style={{ gap: 14 }}>
    <View style={[st.row, { justifyContent: 'space-between' }]}>
      {volume ? rocker(['plus', 'Volume up', { do: 'volume', by: 1 }], 'volume', ['minus', 'Volume down', { do: 'volume', by: -1 }], () => send({ do: 'mute' })) : <View style={{ width: 54 }} />}
      <View style={{ width: size, height: size, borderRadius: size / 2, backgroundColor: C.glass, overflow: 'hidden' }}>
        {arrow('up', 'up', 'Up', { left: third, right: third, top: 0, height: third })}{arrow('down', 'down', 'Down', { left: third, right: third, bottom: 0, height: third })}{arrow('left', 'left', 'Left', { top: third, bottom: third, left: 0, width: third })}{arrow('right', 'right', 'Right', { top: third, bottom: third, right: 0, width: third })}
        <Tap onPress={() => send({ do: 'key', key: 'ok' })} accessibilityLabel="OK" style={{ position: 'absolute', left: third, top: third, width: mid, height: mid, borderRadius: mid, backgroundColor: C.glassUp, alignItems: 'center', justifyContent: 'center' }}><T w={700} s={17}>OK</T></Tap>
      </View>
      {channels ? rocker(['up', 'Channel up', { do: 'zap', by: 1 }], 'guide', ['down', 'Channel down', { do: 'zap', by: -1 }]) : <View style={{ width: 54 }} />}
    </View>
    <View style={[st.row, { gap: 10 }]}><Btn icon="left" label="Back" style={{ flex: 1 }} onPress={() => send({ do: 'key', key: 'back' })} /><Btn icon="home" label="Home" style={{ flex: 1 }} onPress={() => send({ do: 'key', key: 'home' })} /><Btn icon="search" label="Search" style={{ flex: 1 }} onPress={type} /></View>
  </View>;
}
