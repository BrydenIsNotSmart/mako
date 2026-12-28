import { useEffect, useRef, useState, type ReactNode } from 'react';
import { View } from 'react-native';
import { router } from 'expo-router';
import { episodeCode, plural, span, useAct, useMe, usePlaylists, useSend, useTitle, type Card, type IconName } from '@mako/core';
import { watchPath } from './cards.tsx';
import { attempt, Btn, Icon, Input, Late, Line, Pic, Sheet, Spin, st, T, Tap, toast, TV, useC } from './kit.tsx';

/* The menu of a card. There is one for the whole app, so that long rows of posters stay light. */
interface Asked { c: Card; /** From Continue watching, so it can be taken out of there */ going?: boolean }
let show: ((a: Asked) => void) | null = null, put: ((p: Put) => void) | null = null;
export const openMenu = (c: Card, going?: boolean) => show?.({ c, going });
/** What goes in a playlist. */
export interface Put { kind: 'movie' | 'episode' | 'show'; id: number; season?: number; name: string }
export const putIn = (p: Put) => put?.(p);
/** The server knows playlists, extras, downloads and the like. */
export const useAble = () => useMe().data?.findsSubs !== undefined;
/** Goes to a new order of a show (t34) or playlist (p12), or to its own with `plain`. */
export const useShuffle = () => { const act = useAct(); return (queue: string, plain = false) => attempt(act.shuffle(queue, plain).then((to) => router.push((plain ? `${to}&from=0` : to) as '/'))); };

export function CardMenu() {
  const [a, setA] = useState<Asked | null>(null), [open, setOpen] = useState(false), [p, setP] = useState<Put | null>(null);
  useEffect(() => { show = (x) => { setA(x); setOpen(true); }; put = setP; return () => { show = put = null; }; }, []);
  // What it says stays there while it fades away.
  return <>{a && <Sheet open={open} title={a.c.title} onClose={() => setOpen(false)}><Lines key={a.c.id} {...a} close={() => setOpen(false)} /></Sheet>}{p && <PutIn key={`${p.kind}${p.id}${p.season}`} {...p} onClose={() => setP(null)} />}</>;
}
function Lines({ c, going, close }: Asked & { close: () => void }) {
  const act = useAct(), able = useAble(), mix = useShuffle(), movie = c.kind === 'movie', t = useTitle(c.id).data, plays = movie || !!c.episode, then = (f: () => void) => () => { close(); f(); };
  return <>
    {plays && <Line first icon="play" label={c.progress ? 'Resume' : c.episode ? `Play ${episodeCode(c.episode)}` : 'Play'} onPress={then(() => router.push(watchPath(c)))} />}
    <Line first={!plays} icon={movie ? 'film' : 'shows'} label={movie ? 'Details' : 'All episodes'} onPress={then(() => router.push(`/title/${c.id}`))} />
    {!movie && able && <Line icon="shuffle" label="Shuffle episodes" onPress={then(() => mix(`t${c.id}`))} />}
    <Line icon="check" label={c.watched ? 'Mark as not watched' : 'Mark as watched'} onPress={then(() => attempt(act.watched(movie ? 'movie' : 'show', c.id, !c.watched), c.watched ? 'Marked as not watched' : 'Marked as watched'))} />
    <Line icon="heart" label={t?.listed ? 'Remove from my list' : 'Add to my list'} onPress={then(() => attempt(act.listed(c.id, !t?.listed), t?.listed ? 'Removed from your list' : 'Added to your list'))} />
    {able && <Line icon="queue" label="Add to a playlist" onPress={then(() => putIn({ kind: c.kind, id: c.id, name: c.title }))} />}
    {going && able && <Line icon="close" label="Remove from Continue watching" onPress={then(() => attempt(act.pass(c.id), 'Removed. It comes back when you play it again.'))} />}
  </>;
}

/** How much is in a playlist. */
export const told = (p: { count: number; minutes: number }) => (p.count ? `${plural(p.count, 'video')} · ${span(p.minutes * 60)}` : 'Empty');
/** What a playlist looks like: four of its posters, or one. */
export function Mosaic({ art, size, radius = 10, icon = 'queue' }: { art: string[]; size: number; radius?: number; icon?: IconName }) {
  const C = useC(), l = art.slice(0, art.length > 3 ? 4 : 1), w = l.length > 1 ? size / 2 : size;
  return <View style={{ width: size, height: size, borderRadius: C.r(radius), overflow: 'hidden', backgroundColor: C.lift, flexDirection: 'row', flexWrap: 'wrap', alignItems: 'center', alignContent: 'center', justifyContent: 'center' }}>{l.length ? l.map((a) => <Pic key={a} src={a} w={size > 90 ? 400 : 200} style={{ width: w, height: w }} />) : <Icon n={icon} size={size * 0.36} color={C.soft} />}</View>;
}
/** Puts a film, an episode, a season or a whole show in a playlist, or in a new one. */
function PutIn({ kind, id, season, name, onClose }: Put & { onClose: () => void }) {
  const C = useC(), q = usePlaylists({ kind, id }), act = useAct(), [fresh, setFresh] = useState(false), mine = q.data?.filter((p) => p.mine) ?? [], naming = fresh || (!!q.data && !mine.length);
  const said = (n: number, to: string) => { toast(n ? `${kind === 'show' ? plural(n, 'episode') : name} added to ${to}` : `Already in ${to}`); onClose(); };
  const add = useSend((p: { id: number; name: string }) => act.putIn(p.id, kind, id, season).then((n) => said(n, p.name)));
  return <Sheet title={naming ? 'New playlist' : 'Add to a playlist'} onClose={onClose}>
    {q.error ? <T c="#ff9d92" style={{ padding: 12 }}>{q.error.message}</T> : !q.data ? <View style={{ height: 120, alignItems: 'center', justifyContent: 'center' }}><Late><Spin /></Late></View> : naming ? <Naming yes="Create" run={async (n) => { const p = await act.makePlaylist(n); said(await act.putIn(p, kind, id, season), n); }} />
      : <><Line first icon="plus" label="New playlist" onPress={() => setFresh(true)} />
        {mine.map((p) => <Tap key={p.id} scrollSnapAlign="center" disabled={add.busy} onPress={() => add.send(p)} accessibilityLabel={`${p.name}${p.holds ? ', already in it' : ''}`} lit={{ backgroundColor: C.main }} style={[st.row, { gap: 13, padding: 7, paddingRight: 12, borderRadius: C.r(10) }]}>{(f) => <><Mosaic art={p.art} size={46} radius={7} /><View style={{ flex: 1 }}><T w={600} s={15.5} numberOfLines={1} c={f ? C.onMain : C.text}>{p.name}</T><T s={13} c={f ? C.lift : C.soft}>{p.count ? plural(p.count, 'video') : 'Empty'}</T></View><Icon n={p.holds ? 'check' : 'plus'} size={19} color={f ? C.onMain : p.holds ? C.text : C.soft} /></>}</Tap>)}
        {!!add.error && <T c="#ff9d92" s={14} style={{ padding: 12 }}>{add.error}</T>}</>}
  </Sheet>;
}
/** A name and a button, for the inside of a sheet. */
export function Naming({ start = '', yes, run }: { start?: string; yes: string; run: (name: string) => Promise<unknown> }) {
  const [v, set] = useState(start), s = useSend(() => run(v.trim())), go = () => { if (v.trim() && !s.busy) s.send(); }, box = useRef<{ focus(): void }>(null);
  // Asked for a little later: a keyboard that comes up while the sheet still opens goes away again.
  useEffect(() => { const t = setTimeout(() => box.current?.focus(), TV ? 150 : 250); return () => clearTimeout(t); }, []);
  return <View style={{ paddingHorizontal: 12, paddingBottom: 12, gap: 14 }}><Input ref={box} value={v} onChangeText={set} maxLength={80} placeholder="Name" accessibilityLabel="Name of the playlist" returnKeyType="done" onSubmitEditing={go} />{!!s.error && <T c="#ff9d92" s={14}>{s.error}</T>}<Btn main big label={yes} busy={s.busy} disabled={!v.trim()} onPress={go} /></View>;
}
/** Asks once more before something goes away. */
export const Sure = ({ title, text, yes, run, onClose }: { title: string; text: ReactNode; yes: string; run: () => void; onClose: () => void }) => <Sheet title={title} onClose={onClose}><T soft style={{ paddingHorizontal: 12, paddingBottom: 10 }}>{text}</T><Line first icon="close" label="Cancel" onPress={onClose} /><Line icon="trash" label={yes} onPress={() => { onClose(); run(); }} /></Sheet>;
