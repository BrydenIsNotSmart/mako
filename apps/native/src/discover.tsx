import { memo, useState } from 'react';
import { View } from 'react-native';
import { router } from 'expo-router';
import { albumGroups, askAlbums, findKind, findLine, findWord, isMusic, openAlbums, openSeasons, requestLine, requestPart, requestTone, seasonLine, seasonsLine, useAct, useMe, type Find, type FindFull, type FindKind, type Request } from '@mako/core';
import { POSTER, Rail, Ring } from './cards.tsx';
import { Art, attempt, Bar, Btn, Icon, Input, Line, Sheet, st, T, Tap, toast, TV, useC } from './kit.tsx';
import { Face, ROUND, SQUARE } from './music.tsx';

export const openFind = (f: { kind: FindKind; id: string }) => router.push(`/found/${f.kind}/${f.id}`);
const Marks = ({ f }: { f: Find }) => <>{f.state === 'coming' || f.state === 'waiting' ? <View style={[st.badge, { backgroundColor: '#0d1424d8' }]}><Icon n={f.state === 'waiting' ? 'clock' : 'save'} size={14} /></View> : isMusic(f.kind) && (f.state === 'here' || f.state === 'partly') ? <View style={[st.badge, { backgroundColor: '#0d1424d8' }]}><Icon n="play" size={14} /></View> : null}{f.progress ? <Bar at={f.progress} style={st.under} /> : null}</>;
/** How wide the card of one is: a poster, the cover of an album, or a face. */
export const findSize = (kind?: string) => (kind === 'album' ? SQUARE : kind === 'artist' ? ROUND : POSTER);
export const FindPoster = memo(function FindPoster({ f, width = findSize(f.kind), onFocus, first, line }: { f: Find; width?: number; onFocus?: () => void; first?: boolean; /** Instead of whoever an album is by */ line?: string }) {
  if (f.kind === 'artist') return <Tap scrollSnapAlign="start" first={first} onFocus={onFocus} onPress={() => openFind(f)} grow={1.06} accessibilityLabel={[f.title, findWord(f)].filter(Boolean).join(', ')} style={{ width, alignItems: 'center' }}>{(on) => <><Ring on={on} r={99}><Face a={{ name: f.title, image: f.poster }} size={width} /></Ring><T w={600} s={13} center numberOfLines={2} style={{ marginTop: 8 }}>{f.title}</T>{f.state !== '' && <T soft s={12.5} center numberOfLines={1}>{findWord(f)}</T>}</>}</Tap>;
  return <Tap scrollSnapAlign="start" first={first} onFocus={onFocus} onPress={() => openFind(f)} grow={1.06} accessibilityLabel={[f.title, f.artist ?? f.year, findWord(f)].filter(Boolean).join(', ')} style={{ width }}>{(on) => <><Ring on={on}><Art title={f.title} src={f.poster} square={f.kind === 'album'} width={width}><Marks f={f} /></Art></Ring><T w={600} s={TV ? 13 : 14} numberOfLines={1} style={{ marginTop: 8 }}>{f.title}</T><T soft s={12.5} numberOfLines={1}>{line ?? findLine(f)}</T></>}</Tap>;
});
/** A row of what is not here. All of it is of one kind, or looks the same. */
export const FindRail = ({ title, items, more, onFocus }: { title: string; items: Find[]; more?: () => void; onFocus?: (f: Find) => void }) => { const w = findSize(items[0]?.kind); return <Rail title={title} data={items} width={w} high={isMusic(items[0]?.kind) ? w : undefined} more={more} id={(f) => f.kind + f.id} render={(f) => <FindPoster f={f} onFocus={onFocus && (() => onFocus(f))} />} />; };
/** The row at the top, with wide pictures. */
export const FindWide = memo(function FindWide({ f, width, onFocus }: { f: Find; width: number; onFocus?: () => void }) {
  return <Tap onFocus={onFocus} onPress={() => openFind(f)} grow={1.05} accessibilityLabel={f.title} style={{ width }}>{(on) => <><Ring on={on}><Art title={f.title} src={f.backdrop} wide width={width}><Marks f={f} /></Art></Ring><T w={600} s={14} numberOfLines={1} style={{ marginTop: 8 }}>{f.title}</T><T soft s={12.5} numberOfLines={1}>{[findKind(f), f.year, f.genres[0]].filter(Boolean).join(' · ')}</T></>}</Tap>;
});
/** What a request is doing now, with a bar while it downloads. */
export function Doing({ r, s = 14, ink }: { r: Request; s?: number; ink?: string }) {
  const C = useC(), dot = { wait: C.warn, busy: '#6ea8ff', good: C.good, bad: C.live, off: C.soft }[requestTone(r)];
  return <><View style={{ flexDirection: 'row', gap: 8 }}><View style={{ width: 8, height: 8, borderRadius: 9, marginTop: s * 0.4, backgroundColor: dot }} /><T w={600} s={s} c={ink} style={{ flex: 1 }}>{requestLine(r)}</T></View>{r.stage === 'downloading' && <Bar at={r.progress ?? 0} style={{ marginTop: 7, maxWidth: 260 }} color={ink} />}</>;
}
/** The picture of what was asked for. */
export const AskedArt = ({ r, width, radius }: { r: Request; width: number; radius: number }) => (r.kind === 'artist' ? <Face a={{ name: r.title, image: r.poster }} size={width} /> : <Art title={r.title} src={r.poster} square={r.kind === 'album'} width={width} radius={radius} />);
export const Asked = memo(function Asked({ r, onPress, width }: { r: Request; onPress: () => void; width: number }) {
  const C = useC();
  return <Tap onPress={onPress} ring style={[st.row, { width, gap: 12, padding: 9, borderRadius: C.r(12), backgroundColor: C.glass }]}><AskedArt r={r} width={isMusic(r.kind) ? 56 : 46} radius={5} /><View style={{ flex: 1, gap: 3 }}><T w={600} s={14.5} numberOfLines={1}>{r.title}</T>{!!requestPart(r) && <T soft s={12.5} numberOfLines={1}>{requestPart(r)}</T>}<Doing r={r} s={13} /></View></Tap>;
});

/** Everything that can be done with one request. */
export function RequestSheet({ r, onClose, details = true }: { r: Request | null; onClose: () => void; details?: boolean }) {
  const me = useMe().data!, act = useAct(), [no, setNo] = useState(false), [note, setNote] = useState('');
  const close = () => { setNo(false); setNote(''); onClose(); }, then = (p: Promise<unknown>, ok: string) => { close(); attempt(p, ok); };
  if (!r) return null;
  if (no) return <Sheet title={`Decline ${r.title}?`} onClose={close}><View style={{ paddingHorizontal: 12, gap: 14, paddingBottom: 12 }}><Input label="Say why (optional)" value={note} maxLength={200} onChangeText={setNote} />{!r.mine && <T soft s={13}>{r.user} sees this next to the request.</T>}<Btn main big first label="Decline" onPress={() => then(act.answer(r.id, false, note), 'Declined')} /></View></Sheet>;
  return <Sheet title={r.title} onClose={close}>
    <View style={{ paddingHorizontal: 12, paddingBottom: 10, gap: 5 }}><Doing r={r} /><T soft s={13}>{[requestPart(r), r.mine ? 'Requested by you' : `Requested by ${r.user}`].filter(Boolean).join(' · ')}</T></View>
    {me.admin && r.state === 'waiting' && <><Line first icon="check" label="Approve" onPress={() => then(act.answer(r.id, true), `${r.title} is being looked for`)} /><Line icon="close" label="Decline" onPress={() => setNo(true)} /></>}
    {me.admin && r.state === 'approved' && (r.stage === 'problem' || r.stage === 'lost') && <Line first icon="refresh" label="Try again" onPress={() => then(act.answer(r.id, true), `${r.title} is being looked for`)} />}
    {r.titleId && <Line icon="play" label="Watch it here" onPress={() => { close(); router.push(`/title/${r.titleId}`); }} />}
    {r.musicId && <Line icon="play" label={r.kind === 'album' ? 'Play it here' : 'Play what is here'} onPress={() => { close(); router.push(`/music/${r.kind as 'album'}/${r.musicId}`); }} />}
    {details && <Line icon="compass" label="See details" onPress={() => { close(); openFind({ kind: r.kind, id: r.ref }); }} />}
    {(me.admin || r.state !== 'approved') && <Line icon="trash" label={r.state === 'waiting' && !me.admin ? 'Take back' : 'Remove from the list'} onPress={() => then(act.dropRequest(r.id), 'Removed')} />}
  </Sheet>;
}
/** Which seasons to ask for. */
export function SeasonSheet({ f, onClose, send }: { f: FindFull; onClose: () => void; send: (s: number[]) => void }) {
  // Long running shows would be a lot at once, so then nothing is chosen for you.
  const free = openSeasons(f).map((s) => s.number), [on, set] = useState<number[]>(free.length <= 3 ? free : []), all = free.every((n) => on.includes(n)), C = useC();
  return <Sheet title={`Request ${f.title}`} onClose={onClose}>
    {free.length > 1 && <Line first icon={all ? 'check' : 'plus'} label="All seasons" onPress={() => set(all ? [] : free)} />}
    {f.seasons.map((s) => (free.includes(s.number) ? <Line key={s.number} icon={on.includes(s.number) ? 'check' : 'plus'} label={`Season ${s.number}`} hint={seasonLine(s)} onPress={() => set(on.includes(s.number) ? on.filter((x) => x !== s.number) : [...on, s.number].sort((a, b) => a - b))} accessibilityState={{ checked: on.includes(s.number) }} />
      : <View key={s.number} style={[st.row, { minHeight: 46, paddingHorizontal: 12, paddingVertical: 9, gap: 13, opacity: 0.55 }]}><Icon n={s.state === 'here' ? 'play' : s.state === 'waiting' ? 'clock' : 'save'} size={20} color={C.soft} /><View style={{ flex: 1 }}><T w={500} s={15.5}>Season {s.number}</T><T soft s={13}>{seasonLine(s)}</T></View></View>))}
    <View style={{ padding: 12, paddingTop: 14 }}><Btn main big disabled={!on.length} label={on.length ? `Request ${seasonsLine(on).toLowerCase()}` : 'Choose seasons'} onPress={() => { onClose(); send(on); }} /></View>
  </Sheet>;
}
/** Which albums of somebody to ask for. Everything but the albums starts folded away. */
export function AlbumSheet({ f, onClose, send }: { f: FindFull; onClose: () => void; send: (s: string[]) => void }) {
  const free = new Set(openAlbums(f).map((a) => a.id)), groups = albumGroups(f.albums ?? []), [on, set] = useState<string[]>([]), [shown, show] = useState<string[]>(groups.slice(0, 1).map((g) => g.name)), C = useC();
  return <Sheet title={`Request ${f.title}`} onClose={onClose}>
    {groups.map((g, i) => { const ids = g.items.filter((a) => free.has(a.id)).map((a) => a.id), all = ids.length > 0 && ids.every((x) => on.includes(x)), low = g.name.toLowerCase().replace('eps', 'EPs');
      if (!shown.includes(g.name)) return <Line key={g.name} first={!i} icon="down" label={g.name} hint={ids.length ? `${ids.length} to choose from` : 'All of them are here or on their way'} onPress={() => show([...shown, g.name])} />;
      return <View key={g.name} style={{ gap: 2 }}>{ids.length > 1 ? <Line first icon={all ? 'check' : 'plus'} label={`All ${low}`} accessibilityState={{ checked: all }} onPress={() => set(all ? on.filter((x) => !ids.includes(x)) : [...new Set([...on, ...ids])])} /> : i > 0 && <T w={600} s={13} soft style={{ paddingHorizontal: 12, paddingTop: 12, paddingBottom: 4 }}>{g.name}</T>}
        {g.items.map((a) => { const has = on.includes(a.id); return free.has(a.id) ? <Line key={a.id} icon={has ? 'check' : 'plus'} label={a.title} hint={[a.year, findWord(a)].filter(Boolean).join(' · ')} accessibilityState={{ checked: has }} onPress={() => set(has ? on.filter((x) => x !== a.id) : [...on, a.id])} />
          : <View key={a.id} style={[st.row, { minHeight: 46, paddingHorizontal: 12, paddingVertical: 9, gap: 13, opacity: 0.55 }]}><Icon n={a.state === 'here' ? 'play' : a.state === 'waiting' ? 'clock' : 'save'} size={20} color={C.soft} /><View style={{ flex: 1 }}><T w={500} s={15.5}>{a.title}</T><T soft s={13}>{findWord(a)}</T></View></View>; })}</View>; })}
    <View style={{ padding: 12, paddingTop: 14 }}><Btn main big disabled={!on.length} label={askAlbums(f.albums!.filter((a) => on.includes(a.id)))} onPress={() => { onClose(); send(on); }} /></View>
  </Sheet>;
}
export const asked = (r: Request) => toast(r.state === 'waiting' ? 'Requested. The owner will take a look.' : 'Requested. It is being looked for.');
