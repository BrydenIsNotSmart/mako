import { memo, useState } from 'react';
import { View } from 'react-native';
import { router } from 'expo-router';
import { findWord, openSeasons, requestLine, requestTone, seasonLine, seasonsLine, useAct, useMe, type Find, type FindFull, type Kind, type Request } from '@mako/core';
import { POSTER, Ring } from './cards.tsx';
import { Art, attempt, Bar, Btn, Icon, Input, Line, Sheet, st, T, Tap, toast, TV, useC } from './kit.tsx';

export const openFind = (f: { kind: Kind; id: string }) => router.push(`/found/${f.kind}/${f.id}`);
const Marks = ({ f }: { f: Find }) => <>{f.state === 'coming' || f.state === 'waiting' ? <View style={[st.badge, { backgroundColor: '#0d1424d8' }]}><Icon n={f.state === 'waiting' ? 'clock' : 'save'} size={14} /></View> : null}{f.progress ? <Bar at={f.progress} style={st.under} /> : null}</>;
export const FindPoster = memo(function FindPoster({ f, width = POSTER, onFocus, first }: { f: Find; width?: number; onFocus?: () => void; first?: boolean }) {
  return <Tap scrollSnapAlign="start" first={first} onFocus={onFocus} onPress={() => openFind(f)} grow={1.06} accessibilityLabel={[f.title, f.year, findWord(f)].filter(Boolean).join(', ')} style={{ width }}>{(on) => <><Ring on={on}><Art title={f.title} src={f.poster} width={width}><Marks f={f} /></Art></Ring><T w={600} s={TV ? 13 : 14} numberOfLines={1} style={{ marginTop: 8 }}>{f.title}</T><T soft s={12.5}>{f.year ?? ''}</T></>}</Tap>;
});
/** The row at the top, with wide pictures. */
export const FindWide = memo(function FindWide({ f, width, onFocus }: { f: Find; width: number; onFocus?: () => void }) {
  return <Tap onFocus={onFocus} onPress={() => openFind(f)} grow={1.05} accessibilityLabel={f.title} style={{ width }}>{(on) => <><Ring on={on}><Art title={f.title} src={f.backdrop} wide width={width}><Marks f={f} /></Art></Ring><T w={600} s={14} numberOfLines={1} style={{ marginTop: 8 }}>{f.title}</T><T soft s={12.5} numberOfLines={1}>{[f.kind === 'movie' ? 'Movie' : 'Show', f.year, f.genres[0]].filter(Boolean).join(' · ')}</T></>}</Tap>;
});
/** What a request is doing now, with a bar while it downloads. */
export function Doing({ r, s = 14, ink }: { r: Request; s?: number; ink?: string }) {
  const C = useC(), dot = { wait: C.warn, busy: '#6ea8ff', good: C.good, bad: C.live, off: C.soft }[requestTone(r)];
  return <><View style={{ flexDirection: 'row', gap: 8 }}><View style={{ width: 8, height: 8, borderRadius: 9, marginTop: s * 0.4, backgroundColor: dot }} /><T w={600} s={s} c={ink} style={{ flex: 1 }}>{requestLine(r)}</T></View>{r.stage === 'downloading' && <Bar at={r.progress ?? 0} style={{ marginTop: 7, maxWidth: 260 }} color={ink} />}</>;
}
export const Asked = memo(function Asked({ r, onPress, width }: { r: Request; onPress: () => void; width: number }) {
  const C = useC();
  return <Tap onPress={onPress} ring style={[st.row, { width, gap: 12, padding: 9, borderRadius: C.r(12), backgroundColor: C.glass }]}><Art title={r.title} src={r.poster} width={46} radius={5} /><View style={{ flex: 1, gap: 3 }}><T w={600} s={14.5} numberOfLines={1}>{r.title}</T>{r.seasons.length > 0 && <T soft s={12.5} numberOfLines={1}>{seasonsLine(r.seasons)}</T>}<Doing r={r} s={13} /></View></Tap>;
});

/** Everything that can be done with one request. */
export function RequestSheet({ r, onClose, details = true }: { r: Request | null; onClose: () => void; details?: boolean }) {
  const me = useMe().data!, act = useAct(), [no, setNo] = useState(false), [note, setNote] = useState('');
  const close = () => { setNo(false); setNote(''); onClose(); }, then = (p: Promise<unknown>, ok: string) => { close(); attempt(p, ok); };
  if (!r) return null;
  if (no) return <Sheet title={`Decline ${r.title}?`} onClose={close}><View style={{ paddingHorizontal: 12, gap: 14, paddingBottom: 12 }}><Input label="Say why (optional)" value={note} maxLength={200} onChangeText={setNote} />{!r.mine && <T soft s={13}>{r.user} sees this next to the request.</T>}<Btn main big first label="Decline" onPress={() => then(act.answer(r.id, false, note), 'Declined')} /></View></Sheet>;
  return <Sheet title={r.title} onClose={close}>
    <View style={{ paddingHorizontal: 12, paddingBottom: 10, gap: 5 }}><Doing r={r} /><T soft s={13}>{[seasonsLine(r.seasons), r.mine ? 'Requested by you' : `Requested by ${r.user}`].filter(Boolean).join(' · ')}</T></View>
    {me.admin && r.state === 'waiting' && <><Line first icon="check" label="Approve" onPress={() => then(act.answer(r.id, true), `${r.title} is being looked for`)} /><Line icon="close" label="Decline" onPress={() => setNo(true)} /></>}
    {me.admin && r.state === 'approved' && (r.stage === 'problem' || r.stage === 'lost') && <Line first icon="refresh" label="Try again" onPress={() => then(act.answer(r.id, true), `${r.title} is being looked for`)} />}
    {r.titleId && <Line icon="play" label="Watch it here" onPress={() => { close(); router.push(`/title/${r.titleId}`); }} />}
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
export const asked = (r: Request) => toast(r.state === 'waiting' ? 'Requested. The owner will take a look.' : 'Requested. It is being looked for.');
