import { memo, useContext, useEffect, useRef, useState, type ReactNode } from 'react';
import { BackHandler, StyleSheet, View } from 'react-native';
import { router, usePathname, useSegments } from 'expo-router';
import { LinearGradient } from 'expo-linear-gradient';
import { SafeAreaInsetsContext, useSafeAreaInsets } from 'react-native-safe-area-context';
import { albumLine, avatar, clock, hueOf, initials, plural, posterColors, soundOf, useLiked, useMe, useMusic, useMusicAct, useMusicLists, useMusicSecond, useMusicState, useOnAir, useSend, type Album, type Artist, type Genre, type Mix, type MusicList, type MusicRow, type Track } from '@mako/core';
import { Rail, Ring } from './cards.tsx';
import { Art, attempt, Floor, Halo, Icon, Late, Line, Pic, Sheet, Spin, st, T, Tap, toast, TV, useC } from './kit.tsx';
import { Mosaic, Naming } from './menu.tsx';
import { plays } from './sound.ts';
import { sound } from '../modules/caps';

/** There is music on the server, and this device can play it. */
export const useHasMusic = () => !!useMe().data?.hasMusic && plays;
export const SQUARE = TV ? 124 : 132, ROUND = TV ? 96 : 100, SONG = TV ? 54 : 62;
let here = '';
/** Opens the large player. On a TV it comes up with the music, because that is what a TV should show then. */
export const toNow = () => { if (here !== '/music/now') router.push('/music/now'); };
/** Starts something, and says so when that does not work. */
export function usePlay() { const m = useMusic(); return (from: string, o?: { shuffle?: boolean; at?: number; title?: string }) => attempt(m.start(from, o).then(() => { if (TV) toNow(); })); }
/** The page something was started from. */
export function whereFrom(from: string): string | null { const [whole, id] = from.split(/:(.*)/s), [what, lib] = whole.split('@'); return { album: `/music/album/${id}`, artist: `/music/artist/${id}`, popular: `/music/artist/${id}`, playlist: `/music/list/${id}`, genre: `/music/genre/${encodeURIComponent(id)}${lib ? `?in=${lib}` : ''}`, liked: '/music/songs/liked', top: '/music/songs/top', recent: '/music/songs/recent' }[what] ?? null; }

/* ---------- The menu of a song, an album, an artist or a playlist ---------- */

type Thing = { kind: 'track'; t: Track; /** Taken out of the list it is shown in */ out?: () => void; from?: 'queue' | 'now'; /** Moves it in its list, for the remote of a TV */ move?: { up?: () => void; down?: () => void } } | { kind: 'album'; a: Album } | { kind: 'artist'; a: Artist } | { kind: 'list'; l: MusicList };
interface Putting { from: string; ids?: number[]; name: string }
let show: ((it: Thing) => void) | null = null, put: ((p: Putting) => void) | null = null;
export const openMusic = (it: Thing) => show?.(it);
export const putSongs = (p: Putting) => put?.(p);
const facts = (it: Thing) => (it.kind === 'track' ? { from: `track:${it.t.id}`, name: it.t.title, mix: `radio-track:${it.t.id}` } : it.kind === 'album' ? { from: `album:${it.a.id}`, name: it.a.title, mix: `radio-album:${it.a.id}` } : it.kind === 'artist' ? { from: `artist:${it.a.id}`, name: it.a.name, mix: `radio-artist:${it.a.id}` } : { from: `playlist:${it.l.id}`, name: it.l.name, mix: '' });
export function MusicMenu() {
  const [it, setIt] = useState<Thing | null>(null), [open, setOpen] = useState(false), [p, setP] = useState<Putting | null>(null);
  useEffect(() => { show = (x) => { setIt(x); setOpen(true); }; put = setP; return () => { show = put = null; }; }, []);
  return <>{it && <Sheet open={open} title={facts(it).name} onClose={() => setOpen(false)}><Lines it={it} close={() => setOpen(false)} /></Sheet>}{p && <PutSongs key={p.from} {...p} onClose={() => setP(null)} />}</>;
}
function Lines({ it, close }: { it: Thing; close: () => void }) {
  const m = useMusic(), play = usePlay(), act = useMusicAct(), f = facts(it), kind = it.kind === 'list' ? null : it.kind, x = it.kind === 'track' ? it.t : it.kind === 'list' ? null : it.a, liked = useLiked(kind ?? 'track', x), one = it.kind === 'track', then = (g: () => void) => () => { close(); g(); }, go = (to: string) => then(() => { if (here === '/music/now') router.replace(to as '/'); else router.push(to as '/'); });
  const add = (where: 'next' | 'end') => then(() => attempt(m.add(one ? [it.t] : f.from, where).then((n) => toast(`${n === 1 && one ? f.name : plural(n, 'song')} ${where === 'next' ? 'will play next' : 'added to the queue'}`))));
  return <>
    {one && it.move?.up && <Line first icon="up" label="Move up" onPress={then(it.move.up)} />}{one && it.move?.down && <Line icon="down" label="Move down" onPress={then(it.move.down)} />}
    {!one && <><Line first icon="play" label="Play" onPress={then(() => play(f.from))} /><Line icon="shuffle" label="Shuffle" onPress={then(() => play(f.from, { shuffle: true }))} /></>}
    {!(one && it.from) && <><Line first={one && !it.move} icon="next" label="Play next" onPress={add('next')} /><Line icon="queue" label="Add to the queue" onPress={add('end')} /></>}
    <Line first={one && !!it.from && !it.move} icon="plus" label="Add to a playlist" onPress={then(() => putSongs({ from: f.from, ids: one ? [it.t.id] : undefined, name: f.name }))} />
    {!!f.mix && <Line icon="radio" label="Start a mix" onPress={then(() => play(f.mix))} />}
    {kind && x && <Line icon="heart" label={liked ? 'Do not like any more' : 'Like'} onPress={then(() => attempt(act.like(kind, x.id, !liked)))} />}
    {one && <Line icon="disc" label="Go to the album" onPress={go(`/music/album/${it.t.albumId}`)} />}
    {one && it.t.artistId !== null && <Line icon="mic" label="Go to the artist" onPress={go(`/music/artist/${it.t.artistId}`)} />}{it.kind === 'album' && <Line icon="mic" label="Go to the artist" onPress={go(`/music/artist/${it.a.artistId}`)} />}
    {one && it.out && <Line icon="trash" label={it.from === 'queue' ? 'Remove from the queue' : 'Remove from this playlist'} onPress={then(it.out)} />}
    {one && <T soft s={13} style={{ paddingHorizontal: 12, paddingVertical: 8 }}>{soundOf(it.t)}</T>}
  </>;
}
/** Puts songs in a playlist, or in a new one. */
function PutSongs({ from, ids, name, onClose }: Putting & { onClose: () => void }) {
  const C = useC(), q = useMusicLists(), act = useMusicAct(), [fresh, setFresh] = useState(false), mine = q.data?.lists.filter((l) => l.mine) ?? [], what = ids ?? from, naming = fresh || (!!q.data && !mine.length);
  const said = (n: number, to: string) => { toast(n ? `${n === 1 && ids ? name : plural(n, 'song')} added to ${to}` : `Already in ${to}`); onClose(); }, add = useSend((l: MusicList) => act.putIn(l.id, what).then((n) => said(n, l.name)));
  return <Sheet title={naming ? 'New playlist' : 'Add to a playlist'} onClose={onClose}>
    {q.error ? <T c="#ff9d92" style={{ padding: 12 }}>{q.error.message}</T> : !q.data ? <View style={{ height: 120, alignItems: 'center', justifyContent: 'center' }}><Late><Spin /></Late></View> : naming ? <Naming yes="Create" run={async (n) => { const l = await act.makeList(n); said(await act.putIn(l, what), n); }} />
      : <><Line first icon="plus" label="New playlist" onPress={() => setFresh(true)} />
        {mine.map((l) => <Tap key={l.id} scrollSnapAlign="center" disabled={add.busy} onPress={() => add.send(l)} accessibilityLabel={l.name} lit={{ backgroundColor: C.main }} style={[st.row, { gap: 13, padding: 7, paddingRight: 12, borderRadius: C.r(10) }]}>{(f) => <><Mosaic art={l.art} icon="music" size={46} radius={7} /><View style={{ flex: 1 }}><T w={600} s={15.5} numberOfLines={1} c={f ? C.onMain : C.text}>{l.name}</T><T s={13} c={f ? C.lift : C.soft}>{l.songs ? plural(l.songs, 'song') : 'Empty'}</T></View><Icon n="plus" size={19} color={f ? C.onMain : C.soft} /></>}</Tap>)}
        {!!add.error && <T c="#ff9d92" s={14} style={{ padding: 12 }}>{add.error}</T>}</>}
  </Sheet>;
}
export function Heart({ kind, x, size = 22 }: { kind: 'track' | 'album' | 'artist'; x: { id: number; liked: boolean }; size?: number }) {
  const C = useC(), on = useLiked(kind, x), act = useMusicAct();
  return <Tap onPress={() => attempt(act.like(kind, x.id, !on))} hitSlop={6} accessibilityState={{ selected: on }} accessibilityLabel={on ? 'Do not like any more' : 'Like'} lit={{ backgroundColor: C.main }} style={{ width: 40, height: 40, borderRadius: C.pill, alignItems: 'center', justifyContent: 'center' }}>{(f) => <Icon n="heart" size={size} color={on ? C.live : f ? C.onMain : C.soft} />}</Tap>;
}

/* ---------- Cards and rows ---------- */

const two = (name: string, more: string) => <><T w={600} s={TV ? 13 : 14} numberOfLines={1} style={{ marginTop: 8 }}>{name}</T><T soft s={12.5} numberOfLines={1}>{more}</T></>;
/** Shown on what is on right now. */
const On = ({ on }: { on: boolean }) => { const C = useC(); return <View style={[st.badge, { borderRadius: C.pill, backgroundColor: C.main }]}><Icon n={on ? 'volume' : 'pause'} size={14} color={C.onMain} /></View>; };
export const AlbumCard = memo(function AlbumCard({ a, width = SQUARE, by = true, first, onFocus }: { a: Album; width?: number; by?: boolean; first?: boolean; onFocus?: () => void }) {
  const air = useOnAir(), mine = air?.from === `album:${a.id}`;
  return <Tap scrollSnapAlign="start" first={first} onFocus={onFocus} onPress={() => router.push(`/music/album/${a.id}`)} onLongPress={() => openMusic({ kind: 'album', a })} grow={1.06} accessibilityLabel={`${a.title}, ${a.artist}`} style={{ width }}>{(f) => <><Ring on={f}><Art title={a.title} src={a.cover} square width={width}>{mine && <On on={air.playing} />}</Art></Ring>{two(a.title, albumLine(a, by))}</>}</Tap>;
});
/** An artist's picture, or the first letters of their name. */
export const Face = ({ a, size }: { a: { name: string; image: string | null }; size: number }) => { const c = avatar(hueOf(a.name)); return <View style={{ width: size, height: size, borderRadius: 999, overflow: 'hidden', backgroundColor: a.image ? '#ffffff14' : c.back, alignItems: 'center', justifyContent: 'center' }}>{a.image ? <Pic src={a.image} w={size > 200 ? 780 : 400} style={StyleSheet.absoluteFill} /> : <T w={700} s={size * 0.3} c={c.ink}>{initials(a.name)}</T>}</View>; };
export const ArtistCard = memo(function ArtistCard({ a, width = ROUND, first }: { a: Artist; width?: number; first?: boolean }) {
  return <Tap scrollSnapAlign="start" first={first} onPress={() => router.push(`/music/artist/${a.id}`)} onLongPress={() => openMusic({ kind: 'artist', a })} grow={1.06} accessibilityLabel={a.name} style={{ width, alignItems: 'center' }}>{(f) => <><View><Face a={a} size={width} />{f && <Halo r={99} />}</View><T w={600} s={13} center numberOfLines={2} style={{ marginTop: 8 }}>{a.name}</T></>}</Tap>;
});
export const ListCard = ({ l, width = SQUARE }: { l: MusicList; width?: number }) => <Tap scrollSnapAlign="center" onPress={() => router.push(`/music/list/${l.id}`)} onLongPress={() => openMusic({ kind: 'list', l })} grow={1.05} accessibilityLabel={l.name} style={{ width }}>{(f) => <><Ring on={f}><Mosaic art={l.art} icon="music" size={width} /></Ring>{two(l.name, [l.mine ? '' : l.by, l.songs ? plural(l.songs, 'song') : 'Empty'].filter(Boolean).join(' · '))}</>}</Tap>;
/** Plays at once: a mix has no page of its own. */
const MixCard = ({ x, width = SQUARE }: { x: Mix; width?: number }) => { const C = useC(), play = usePlay(), p = posterColors(x.title); return <Tap scrollSnapAlign="start" onPress={() => play(x.from, { title: x.title })} grow={1.06} accessibilityLabel={`Play ${x.title}`} style={{ width }}>{(f) => <><Ring on={f}><View style={{ width, height: width, borderRadius: C.r(10), overflow: 'hidden', backgroundColor: p.from }}>{x.image && <Pic src={x.image} w={400} style={StyleSheet.absoluteFill} />}<LinearGradient colors={['#0a0f1c00', '#0a0f1cd9']} locations={[0.25, 1]} style={[StyleSheet.absoluteFill, { justifyContent: 'flex-end', padding: 10, gap: 4 }]}><Icon n="radio" size={18} color="#fff" /><T w={700} s={15} c="#fff" numberOfLines={2}>{x.title}</T></LinearGradient></View></Ring><T soft s={12.5} numberOfLines={2} style={{ marginTop: 8 }}>{x.note}</T></>}</Tap>; };
export const GenreTile = ({ g, width, lib }: { g: Genre; width: number; /** Only what this library has of it */ lib?: number }) => { const C = useC(), p = posterColors(g.name), h = Math.round(width * 0.5); return <Tap scrollSnapAlign="center" onPress={() => router.push(`/music/genre/${encodeURIComponent(g.name)}${lib ? `?in=${lib}` : ''}`)} grow={1.05} accessibilityLabel={g.name} style={{ width }}>{(f) => <Ring on={f}><LinearGradient colors={[p.from, p.to]} start={{ x: 0, y: 0 }} end={{ x: 1, y: 1 }} style={{ width, height: h, borderRadius: C.r(10), overflow: 'hidden', padding: 12 }}>{g.cover && <Pic src={g.cover} w={200} style={{ position: 'absolute', right: -h * 0.14, bottom: -h * 0.12, width: h * 0.8, height: h * 0.8, borderRadius: 6, transform: [{ rotate: '14deg' }] }} />}<T w={700} s={15.5} c={p.ink} numberOfLines={2} style={{ maxWidth: '68%' }}>{g.name}</T></LinearGradient></Ring>}</Tap>; };
/** One row of the front page. */
export function MusicRail({ r, more, onFocus }: { r: MusicRow; more?: () => void; onFocus?: (a: Album) => void }) {
  const m = useMusic(), air = useOnAir();
  if (r.kind === 'track') { const go = (t: Track) => { if (air?.id === t.id && !TV) m.toggle(); else { if (air?.id !== t.id) m.playList(r.items, { from: r.id, title: r.title, at: r.items.indexOf(t) }); if (TV) toNow(); } }, w = TV ? 330 : 300, cols: Track[][] = []; for (let i = 0; i < r.items.length; i += 3) cols.push(r.items.slice(i, i + 3));
    return <Rail title={r.title} more={more} data={cols} width={w} high={SONG * 3} id={(c) => c[0].id} render={(c) => <View style={{ width: w }}>{c.map((t) => <SongRow key={t.id} t={t} cover on={air?.id === t.id ? (air.playing ? 'plays' : 'waits') : ''} play={go} flush />)}</View>} />; }
  return r.kind === 'album' ? <Rail title={r.title} more={more} data={r.items} width={SQUARE} high={SQUARE} id={(a) => a.id} render={(a) => <AlbumCard a={a} onFocus={onFocus && (() => onFocus(a))} />} />
    : r.kind === 'artist' ? <Rail title={r.title} more={more} data={r.items} width={ROUND} high={ROUND} id={(a) => a.id} render={(a) => <ArtistCard a={a} />} />
      : <Rail title={r.title} data={r.items} width={SQUARE} id={(x) => x.from} render={(x) => <MixCard x={x} />} />;
}
/** One song in a list. The whole row plays it. */
export const SongRow = memo(function SongRow({ t, n, on, cover, artist = true, album, play, out, move, menu, flush, lead, end, first }: { t: Track; n?: number; on: '' | 'plays' | 'waits'; cover?: boolean; /** `false` leaves out who it is by, on an album where that is always the same */ artist?: boolean; album?: boolean; play: (t: Track) => void; out?: () => void; move?: { up?: () => void; down?: () => void }; menu?: () => void; /** Without room at the sides */ flush?: boolean; lead?: ReactNode; end?: ReactNode; first?: boolean }) {
  const C = useC(), ask = menu ?? (() => openMusic({ kind: 'track', t, out, move }));
  return <Tap scrollSnapAlign="center" first={first} onPress={() => play(t)} onLongPress={ask} lit={{ backgroundColor: C.glassUp }} accessibilityLabel={`${t.title}, ${t.artist}`} accessibilityState={{ selected: !!on }} style={[st.row, { height: SONG, gap: 12, paddingHorizontal: 8, marginHorizontal: flush ? -8 : 0, borderRadius: C.r(10) }]}>
    {lead}
    <View style={{ width: cover ? SONG - 14 : 26, alignItems: 'center' }}>{cover ? <Art title="" src={t.cover} square width={SONG - 14} radius={6}>{on && <View style={[StyleSheet.absoluteFill, { backgroundColor: '#0a0f1c99', alignItems: 'center', justifyContent: 'center' }]}><Icon n={on === 'plays' ? 'volume' : 'pause'} size={20} color="#fff" /></View>}</Art> : on ? <Icon n={on === 'plays' ? 'volume' : 'pause'} size={18} color={C.main} /> : <T soft s={14}>{n}</T>}</View>
    <View style={{ flex: 1 }}><T w={on ? 700 : 600} s={15} numberOfLines={1}>{t.title}</T>{(artist || t.explicit) && <View style={[st.row, { gap: 6 }]}>{t.explicit && <View accessibilityLabel="Explicit" style={{ backgroundColor: C.glassUp, borderRadius: 3, paddingHorizontal: 4 }}><T w={700} s={9.5} soft>E</T></View>}{artist && <T soft s={13} numberOfLines={1} style={{ flexShrink: 1 }}>{album && TV ? `${t.artist} · ${t.album}` : t.artist}</T>}</View>}</View>
    {end ?? <>{!flush && <T soft s={13}>{clock(t.duration)}</T>}{!TV && <Tap onPress={ask} accessibilityLabel={`Options for ${t.title}`} style={{ width: 40, height: 44, marginRight: -6, alignItems: 'center', justifyContent: 'center' }}><Icon n="more" color={C.soft} /></Tap>}</>}
  </Tap>;
});
/** What pressing a song in a list does: that one plays, and those after it follow. */
export function useSongs(start: (t: Track) => void) {
  const m = useMusic(), air = useOnAir(), latest = useRef<(t: Track) => void>(() => {});
  latest.current = (t) => { if (air?.id !== t.id) start(t); else if (TV) toNow(); else m.toggle(); };
  const play = useRef((t: Track) => latest.current(t)).current;
  return { play, on: (t: Track): '' | 'plays' | 'waits' => (air?.id === t.id ? (air.playing ? 'plays' : 'waits') : ''), air };
}

/* ---------- What stays on every page ---------- */

const MINI = 66;
/** The small player: above the tabs, and at the bottom of every other page. */
export function Mini() {
  const C = useC(), m = useMusic(), s = useMusicState(), t = s.queue[s.index]?.track, on = s.status === 'playing' || s.status === 'loading'; if (!t) return null;
  return <View style={{ height: MINI, backgroundColor: C.deep, paddingHorizontal: 8, paddingTop: 8 }}><Tap onPress={toNow} accessibilityLabel={`${t.title}, ${t.artist}. Open the player`} style={[st.row, { height: MINI - 8, backgroundColor: C.lift, borderRadius: C.r(12), padding: 7, gap: 11, overflow: 'hidden' }]}>
    <Art title={t.album} src={t.cover} square width={44} radius={7} />
    <View style={{ flex: 1 }}><T w={600} s={14.5} numberOfLines={1}>{t.title}</T><T soft s={12.5} numberOfLines={1}>{t.artist}</T></View>
    <Heart kind="track" x={t} />
    <Tap onPress={() => m.toggle()} hitSlop={6} accessibilityLabel={on ? 'Pause' : 'Play'} style={{ width: 40, height: 44, alignItems: 'center', justifyContent: 'center' }}><Icon n={on ? 'pause' : 'play'} size={25} /></Tap>
    <Tap onPress={() => m.next()} hitSlop={6} accessibilityLabel="Next song" style={{ width: 40, height: 44, alignItems: 'center', justifyContent: 'center' }}><Icon n="next" size={23} /></Tap>
    <Along long={m.duration} />
  </Tap></View>;
}
function Along({ long }: { long: number }) { const C = useC(), at = useMusicSecond(); return <View pointerEvents="none" style={{ position: 'absolute', left: 0, bottom: 0, height: 2.5, width: `${Math.min(100, (at / (long || 1)) * 100)}%`, backgroundColor: C.main }} />; }
/** Whether the small player is on this page. Where something else fills the screen, it is not. */
export function useMini() { const at = usePathname(), t = useMusicState().index >= 0; return !TV && t && plays && !/^\/(live|watch|kept|remote)(\/|$)/.test(at) && at !== '/music/now'; }
/** Goes around every page, so that those without tabs have the small player and end above it. */
export function Around({ children }: { children: ReactNode }) {
  const at = usePathname(), tabs = (useSegments() as string[])[0] === '(tabs)', mini = useMini() && !tabs, safe = useSafeAreaInsets(), floor = mini ? MINI : 0, s = useMusicState(), m = useMusic(), C = useC(); here = at;
  // Leaving with Back would close the app, and the music with it. Asked last of all, so it is set up before any page is there.
  const [back] = useState(() => BackHandler.addEventListener('hardwareBackPress', () => { const on = m.state.status; if (router.canGoBack() || on !== 'playing' && on !== 'loading') return false; void sound?.aside(); return true; })); useEffect(() => () => back.remove(), []);
  useEffect(() => { if (s.error) toast(s.error); }, [s.error]);
  return <><SafeAreaInsetsContext.Provider value={{ ...safe, bottom: safe.bottom + floor }}><Floor.Provider value={floor}>{children}</Floor.Provider></SafeAreaInsetsContext.Provider>{mini && <View style={{ position: 'absolute', left: 0, right: 0, bottom: 0, paddingBottom: safe.bottom + 6, backgroundColor: C.deep }}><Mini /></View>}</>;
}
/** The safe area as the phone gives it, without the small player. */
export const useGround = () => useSafeAreaInsets().bottom - useContext(Floor);

