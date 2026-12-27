import { useEffect, useMemo, useRef, useState, type ReactNode } from 'react';
import { BackHandler, FlatList, Pressable, StyleSheet, useWindowDimensions, View } from 'react-native';
import { useKeepAwake } from 'expo-keep-awake';
import { LinearGradient } from 'expo-linear-gradient';
import { NavigationBar } from 'expo-navigation-bar';
import { StatusBar } from 'expo-status-bar';
import { useSafeAreaInsets } from 'react-native-safe-area-context';
import { Api, ApiProvider, bytes, clock, plural, SKIP_NAMES, span, useMe, usePlayback, type MediaFile } from '@mako/core';
import { deviceCaps } from '../modules/caps';
import { createPlayer } from './engine.ts';
import { after, carryOn, drop, free, hold, keep, keptOf, lineOf, picture, ready, send, Shelf, useKept, type Kept, type Wish } from './kept.ts';
import { Art, Bar, Big, Btn, Icon, Line, Middle, PAD, Sheet, st, STEPS, T, Tap, toast, TV, useC } from './kit.tsx';
import { Sure } from './menu.tsx';
import { Captions, Options, Screen, State, Subtitles, Track, UpNext, useAwake, useBackground, useSideways } from './player.tsx';
import { prefs } from './store.ts';

/** Whether this person may keep videos here. A TV is never away from its server. */
export const useMayKeep = () => { const me = useMe().data; return !TV && me?.findsSubs !== undefined && !!(me.download || me.admin); };
const SIZES = [[0, 'Original', 'The file as it is'], [1080, '1080p', 'Good on any screen'], [720, '720p', 'Fine on phones and tablets'], [480, '480p', 'Smallest']] as const;
/** What makes a file hard to play here, as far as can be told. */
const odd = (f?: MediaFile) => { if (!f?.video) return false; const c = deviceCaps(); return !c.video.includes(f.video.codec) || (f.audio.length > 0 && !f.audio.some((a) => c.audio.includes(a.codec))); };
/** Asks how large a copy should be, and starts. */
export function DownloadSheet({ title, wishes, file, onClose }: { title: string; wishes: Wish[]; file?: MediaFile; onClose: () => void }) {
  const h = file?.video?.height, go = (q: number) => { onClose(); for (const w of wishes) keep(w, q); toast(wishes.length > 1 ? `${plural(wishes.length, 'episode')} will be on this phone` : q ? 'The server prepares it, then it downloads by itself' : 'Downloading'); };
  return <Sheet title={title} onClose={onClose}><T soft style={{ paddingHorizontal: 12, paddingBottom: 8 }}>Keeps {wishes.length > 1 ? 'them' : 'it'} on this phone, to watch without a connection.</T>
    {SIZES.filter(([q]) => !q || !h || q <= h + 80).map(([q, name, why]) => <Line key={q} icon={q ? 'phone' : 'film'} label={name} hint={q ? `${why}. The server makes it first.` : odd(file) ? `${why}${file ? `, ${bytes(file.size)}` : ''}. This phone may not be able to play it.` : `${why}${file ? `, ${bytes(file.size)}` : ''}.`} onPress={() => go(q)} />)}
    <T soft s={13} style={{ paddingHorizontal: 12, paddingTop: 8, paddingBottom: 6 }}>{bytes(free())} free on this phone.</T></Sheet>;
}
const how = (k: Kept) => (k.step === 'ready' ? [bytes(k.size), k.quality ? `${k.quality}p` : 'Original'].join(' · ') : k.step === 'failed' ? k.error : k.step === 'paused' ? `Paused${k.wifi ? ' until there is Wi-Fi' : ''}${k.size && k.got ? `, ${bytes(k.got)} of ${bytes(k.size)}` : ''}` : k.step === 'coming' ? (k.got ? `${bytes(k.got)} of ${bytes(k.size)}` : 'Waiting for its turn') : k.step === 'making' && k.d?.state === 'making' ? `The server is preparing it, ${Math.round(k.made * 100)}%` : 'Waiting for the server');
const at = (k: Kept) => (k.step === 'making' ? k.made : k.size ? k.got / k.size : 0);
/** The state of one download, in the button that started it. */
export function KeptButton({ wish, file }: { wish: Wish; file?: MediaFile }) {
  const k = keptOf(useKept(), wish.kind, wish.id), [open, setOpen] = useState(false), busy = k && k.step !== 'ready' && k.step !== 'failed';
  return <><Btn icon={k?.step === 'ready' ? 'check' : k?.step === 'failed' ? 'warn' : 'save'} label={k?.step === 'ready' ? 'On this phone' : busy ? (k.step === 'paused' ? 'Paused' : k.step === 'coming' && k.got ? `${Math.floor(at(k) * 100)}%` : 'Preparing') : undefined} accessibilityLabel={k ? `Download, ${how(k)}` : 'Download'} onPress={() => setOpen(true)} />
    {open && (k ? <KeptSheet k={k} onClose={() => setOpen(false)} /> : <DownloadSheet title={`Download ${wish.title}`} wishes={[wish]} file={file} onClose={() => setOpen(false)} />)}</>;
}
/** What can be done with one that is here or on its way. */
export function KeptSheet({ k, onClose, play, details }: { k: Kept; onClose: () => void; play?: () => void; details?: () => void }) {
  const then = (f: () => void) => () => { onClose(); f(); }, here = k.step === 'ready';
  return <Sheet title={k.kind === 'episode' ? lineOf(k) || k.title : k.title} onClose={onClose}><T soft s={14} c={k.step === 'failed' ? '#ff9d92' : undefined} style={{ paddingHorizontal: 12, paddingBottom: 8 }}>{how(k)}</T>
    {here && play && <Line icon="play" label={k.position > 0 && !k.over ? 'Resume' : 'Play'} onPress={then(play)} />}
    {(k.step === 'paused' || k.step === 'failed') && <Line icon="save" label={k.step === 'failed' ? 'Try again' : 'Carry on'} onPress={then(() => carryOn(k.key))} />}
    {k.step === 'failed' && k.quality > 0 && <Line icon="film" label="Get the original" hint="The file as it is." onPress={then(() => { drop(k.key); keep(k, 0); })} />}
    {(k.step === 'coming' || k.step === 'waiting') && <Line icon="pause" label="Pause" onPress={then(() => hold(k.key))} />}
    {details && <Line icon={k.kind === 'movie' ? 'film' : 'shows'} label={k.kind === 'movie' ? 'Details' : 'Go to the show'} onPress={then(details)} />}
    <Line icon={here ? 'trash' : 'close'} label={here ? 'Delete from this phone' : 'Cancel the download'} hint={here ? `Frees ${bytes(k.size)}. It stays on the server.` : undefined} onPress={then(() => drop(k.key))} /></Sheet>;
}

type Entry = { head: string; id: number; size: number; n: number } | Kept;
/** Everything on this phone. Also what there is to see when the server cannot be reached. */
export function Downloads({ play, open, note, top }: { play: (k: Kept) => void; /** Goes to the page of it, when the server is there */ open?: (k: Kept) => void; note?: ReactNode; top: ReactNode }) {
  const C = useC(), l = useKept(), safe = useSafeAreaInsets(), [menu, setMenu] = useState<string | null>(null), [clear, setClear] = useState(false), it = l.find((k) => k.key === menu), used = l.reduce((n, k) => n + k.got, 0), going = l.some((k) => ['waiting', 'making', 'coming'].includes(k.step));
  // Movies one by one, episodes together under their show.
  const rows = useMemo(() => { const out: Entry[] = [], shows = new Map<number, Kept[]>(); for (const k of [...l].sort((a, b) => b.added - a.added)) { if (k.kind === 'movie') out.push(k); else { const s = shows.get(k.titleId); if (s) s.push(k); else { const n = [k]; shows.set(k.titleId, n); } } } for (const [id, s] of shows) out.push({ head: s[0].title, id, size: s.reduce((n, k) => n + k.got, 0), n: s.length }, ...s.sort((a, b) => (a.season ?? 0) - (b.season ?? 0) || (a.number ?? 0) - (b.number ?? 0))); return out; }, [l]);
  return <View style={{ flex: 1, paddingTop: safe.top + 6 }}>{top}
    <FlatList {...STEPS} data={rows} keyExtractor={(x) => ('head' in x ? `s${x.id}` : x.key)} showsVerticalScrollIndicator={false} contentContainerStyle={{ flexGrow: 1, paddingBottom: safe.bottom + 30 }} ListHeaderComponent={<>{note}{l.length > 0 && <View style={{ paddingHorizontal: PAD, paddingBottom: 10 }}><T soft s={14}>{`${plural(l.length, 'video')}, ${bytes(used)}. ${bytes(free())} free.`}</T>{going && <T soft s={13} style={{ marginTop: 4 }}>Downloads go on while Mako is open, and carry on where they were the next time.</T>}</View>}</>}
      ListEmptyComponent={<Middle title="Nothing on this phone yet" text="Choose Download on the page of a movie or an episode. You can then watch it on a plane, in a tunnel, or anywhere else without a connection." />}
      ListFooterComponent={l.length > 1 ? <View style={{ alignItems: 'center', paddingTop: 22 }}><Btn quiet icon="trash" label="Delete all" onPress={() => setClear(true)} /></View> : undefined}
      renderItem={({ item: k }) => { if ('head' in k) return <View style={[st.row, { paddingHorizontal: PAD, paddingTop: 18, paddingBottom: 4, gap: 10 }]}><T w={700} s={17} numberOfLines={1} style={{ flexShrink: 1 }}>{k.head}</T><T soft s={13}>{plural(k.n, 'episode')} · {bytes(k.size)}</T></View>;
        const here = k.step === 'ready', long = k.d?.duration ?? 0, wide = picture(k, true);
        return <Tap onPress={() => (here ? play(k) : setMenu(k.key))} onLongPress={() => setMenu(k.key)} accessibilityLabel={`${k.kind === 'episode' ? lineOf(k) : k.title}, ${how(k)}`} style={[st.row, { gap: 14, padding: 8, marginHorizontal: PAD - 8, borderRadius: C.r(14) }]}>
          <Art title={k.title} src={wide} wide width={124}>{!here && <View style={[StyleSheet.absoluteFill, { backgroundColor: '#0a0f1c80', alignItems: 'center', justifyContent: 'center' }]}><Icon n={k.step === 'failed' ? 'warn' : k.step === 'paused' ? 'pause' : 'save'} size={22} /></View>}{here && k.over && <View style={[st.badge, { backgroundColor: '#0d1424d8' }]}><Icon n="check" size={14} /></View>}{here && !k.over && k.position > 0 && long > 0 ? <Bar at={k.position / long} style={st.under} /> : null}</Art>
          <View style={{ flex: 1 }}><T w={600} s={15.5} numberOfLines={2}>{k.kind === 'episode' ? lineOf(k) || k.title : k.title}</T><T soft s={13} c={k.step === 'failed' ? '#ff9d92' : undefined} numberOfLines={2} style={{ marginTop: 2 }}>{[here && long ? span(long) : '', how(k)].filter(Boolean).join(' · ')}</T>{!here && k.step !== 'failed' && at(k) > 0 && <Bar at={at(k)} style={{ marginTop: 8 }} />}</View>
          {k.step === 'coming' || k.step === 'paused' ? <Tap onPress={() => (k.step === 'paused' ? carryOn(k.key) : hold(k.key))} accessibilityLabel={k.step === 'paused' ? 'Carry on' : 'Pause'} style={{ width: 44, height: 44, alignItems: 'center', justifyContent: 'center' }}><Icon n={k.step === 'paused' ? 'play' : 'pause'} color={C.soft} /></Tap> : null}
          <Tap onPress={() => setMenu(k.key)} accessibilityLabel={`Options for ${k.kind === 'episode' ? lineOf(k) : k.title}`} style={{ width: 44, height: 44, marginRight: -6, marginLeft: -8, alignItems: 'center', justifyContent: 'center' }}><Icon n="more" color={C.soft} /></Tap></Tap>; }} />
    {it && <KeptSheet k={it} onClose={() => setMenu(null)} play={() => play(it)} details={open && it.titleId ? () => open(it) : undefined} />}
    {clear && <Sure title="Delete all downloads?" text={`This frees ${bytes(used)} on this phone. Everything stays on the server.`} yes="Delete all" onClose={() => setClear(false)} run={() => { for (const k of l) drop(k.key); }} />}
  </View>;
}

/** Plays from this phone. Nothing here needs a server, so it also works before anybody could be reached. */
export function KeptPlayer({ id, back }: { id: string; back: () => void }) {
  const [now, setNow] = useState(id), shelf = useMemo(() => new Shelf(now), [now]);
  return <ApiProvider value={shelf as Api}><Watch key={now} shelf={shelf} id={now} back={back} go={setNow} /></ApiProvider>;
}
function Watch({ shelf, id, back, go }: { shelf: Shelf; id: string; back: () => void; go: (id: string) => void }) {
  const [player] = useState(() => createPlayer(shelf)), p = player.playback, s = usePlayback(p), x = s.session, k = useKept().find((y) => y.key === id), { height } = useWindowDimensions(), safe = useSafeAreaInsets(), [menu, setMenu] = useState<'subs' | 'options' | null>(null), [stay, setStay] = useState(false), [scrub, setScrub] = useState(false), wake = useAwake(!!menu || scrub || s.status === 'paused' || s.status === 'ended' || s.status === 'error', 3500);
  const next = k && after(k), left = p.upNext, offer = !!next && !!x?.next && left !== null && !stay, auto = prefs.get('autoplay', true), marker = p.marker, skip = marker && !(marker.kind === 'credits' && offer) ? marker : null, on = () => next && go(next.key), gone = useRef(back); gone.current = back;
  p.next = next ? on : null; useKeepAwake(); useBackground(player); useSideways(true);
  useEffect(() => { void p.open({ kind: k?.kind ?? 'movie', id: k?.id ?? 0 }); return () => { void p.close().then(send); player.engine.release(); }; }, []);
  useEffect(() => { if (s.status !== 'ended') return; if (offer && auto) on(); else if (!offer) back(); }, [s.status]);
  useEffect(() => { const b = BackHandler.addEventListener('hardwareBackPress', () => { gone.current(); return true; }); return () => b.remove(); }, []);
  const playing = s.status === 'playing' || s.status === 'loading', close = () => { setMenu(null); wake.poke(); };
  return <View style={{ flex: 1, backgroundColor: '#000' }}>
    <StatusBar hidden /><NavigationBar hidden />
    <Screen player={player} pip /><Captions player={player} raised={wake.awake} size={Math.max(17, Math.min(30, height * 0.052))} />
    <Pressable style={StyleSheet.absoluteFill} accessibilityLabel="Show or hide controls" onPress={() => (wake.awake ? wake.rest() : wake.poke())} />
    <State player={player}><Btn label="Go back" onPress={back} /></State>
    {wake.awake && s.status !== 'error' && <View pointerEvents="box-none" style={StyleSheet.absoluteFill}>
      <LinearGradient pointerEvents="none" colors={['#0a0f1ccc', '#0a0f1c00']} style={{ position: 'absolute', top: 0, left: 0, right: 0, height: 120 }} /><LinearGradient pointerEvents="none" colors={['#0a0f1c00', '#0a0f1ce6']} style={{ position: 'absolute', bottom: 0, left: 0, right: 0, height: 190 }} />
      <View style={[st.row, { position: 'absolute', top: safe.top + 12, left: safe.left + 16, right: safe.right + 16, gap: 12 }]}><Tap onPress={back} hitSlop={10} accessibilityLabel="Back"><Icon n="left" size={26} /></Tap><View style={{ flex: 1 }}><T w={700} s={17} numberOfLines={1}>{x?.title}</T>{!!x?.subtitle && <T s={14} c="#dfe5f2" numberOfLines={1}>{x.subtitle}</T>}</View><View style={[st.row, { gap: 7 }]}><Icon n="phone" size={17} /><T w={600} s={13.5}>From this phone</T></View></View>
      {s.status !== 'loading' && s.seeking === null && <View pointerEvents="box-none" style={[StyleSheet.absoluteFill, st.row, { justifyContent: 'center', gap: 44 }]}><Big n="back10" label="Back 10 seconds" go={() => { p.skip(-10); wake.poke(); }} /><Big n={playing ? 'pause' : 'play'} label={playing ? 'Pause' : 'Play'} size={44} go={() => { p.toggle(); wake.poke(); }} /><Big n="forward30" label="Forward 30 seconds" go={() => { p.skip(30); wake.poke(); }} /></View>}
      <View style={{ position: 'absolute', bottom: safe.bottom + 10, left: safe.left + 18, right: safe.right + 18, gap: 4 }}><View style={[st.row, { gap: 14 }]}><T w={600} s={14}>{clock(s.position)}</T><Track first={false} player={player} focus={() => {}} hold={setScrub} /><T w={600} s={14} soft>{clock(s.duration)}</T></View>
        <View style={[st.row, { gap: 8, justifyContent: 'flex-end' }]}>{next && <Btn quiet icon="next" label="Next" onPress={on} />}{!!x?.subs.length && <Btn quiet icon="captions" label="Subtitles" on={!!s.subtitle} onPress={() => setMenu('subs')} />}<Btn quiet icon="sliders" label="Options" onPress={() => setMenu('options')} /></View></View>
    </View>}
    {skip && !offer && <Btn main big label={SKIP_NAMES[skip.kind]} onPress={() => p.seek(skip.end)} style={{ position: 'absolute', right: safe.right + 20, bottom: wake.awake ? 130 : 40 }} />}
    {offer && x?.next && <View style={{ position: 'absolute', right: safe.right + 20, bottom: wake.awake ? 124 : 32 }}><UpNext next={x.next} left={auto ? left! : 0} go={on} stay={() => setStay(true)} ended={s.status === 'ended'} /></View>}
    <Subtitles player={player} open={menu === 'subs'} onClose={close} /><Options player={player} open={menu === 'options'} onClose={close} />
  </View>;
}
/** In place of the app while the server cannot be reached. */
export function Lost({ name, signedIn, retry, forget, play }: { name: string; signedIn: boolean; retry: () => void; forget: () => void; play: (id: string) => void }) {
  const l = useKept(), here = !TV && signedIn ? ready(l) : [], [list, setList] = useState(false), nowhere = useMemo(() => new Api({ base: '', key: 'nowhere', device: '', platform: 'phone' }), []);
  useEffect(() => { if (!list) return; const b = BackHandler.addEventListener('hardwareBackPress', () => { setList(false); return true; }); return () => b.remove(); }, [list]);
  if (list && here.length) return <ApiProvider value={nowhere}><Downloads play={(k) => play(k.key)} top={<View style={[st.row, { minHeight: 48, paddingHorizontal: PAD, gap: 14, paddingBottom: 6 }]}><Tap onPress={() => setList(false)} hitSlop={10} accessibilityLabel="Back"><Icon n="left" size={26} /></Tap><T w={800} s={28} style={{ flex: 1 }}>Downloads</T><Btn icon="refresh" label="Try again" onPress={retry} /></View>} /></ApiProvider>;
  return <Middle title={`${name} cannot be reached`} text="Check that the server is on and that this device is online. Away from home, the owner has to allow it first.">
    {here.length > 0 && <Btn main big icon="play" label={`Watch your downloads (${here.length})`} onPress={() => setList(true)} style={{ marginTop: 6 }} />}
    <View style={{ flexDirection: 'row', gap: 10 }}><Btn main={!here.length} first label="Try again" onPress={retry} /><Btn label="Use another server" onPress={forget} /></View></Middle>;
}
