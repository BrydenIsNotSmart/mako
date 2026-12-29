import { useState, useSyncExternalStore, type ReactNode } from 'react';
import { TVFocusGuideView, View } from 'react-native';
import { LinearGradient } from 'expo-linear-gradient';
import { language, SUB_LOOKS, SUB_SIZES, subLabel, useAct, useApi, useFoundSubs, usePlayback, usePlaybackOf, useSend, type Cue, type FoundSub, type SubTrack } from '@mako/core';
import type { Player } from './engine.ts';
import { Btn, Group, Late, Line, Sheet, Spin, st, T, toast, TV, useC } from './kit.tsx';
import { prefs } from './store.ts';

/** How subtitles look on this device: their size and their kind, in one string. */
const looks = { ears: new Set<() => void>(), get: () => `${prefs.get('subSize', '1')} ${prefs.get('subLook', 'box')}`, on: (f: () => void) => { looks.ears.add(f); return () => { looks.ears.delete(f); }; }, set: (k: 'subSize' | 'subLook', v: string) => { prefs.set(k, v); looks.ears.forEach((f) => f()); } };
const useLook = () => { const [size, look] = useSyncExternalStore(looks.on, looks.get).split(' '); return { by: Number(size) || 1, size, look }; };

function Words({ lines, size }: { lines: Cue['lines']; size: number }) {
  const { by, look } = useLook(), s = size * by, box = look === 'box';
  // One shadow is all a text can have here, so the soft ones lie on top of each other.
  const text = (x: Cue['lines'][number], over?: boolean) => <T w={600} s={s} center maxFontSizeMultiplier={1} c={look === 'yellow' ? '#ffe45c' : undefined} style={[x.italic && { fontStyle: 'italic' }, !box && { textShadowColor: over ? '#000000' : '#000000e0', textShadowRadius: over ? s * 0.12 : s * 0.34, textShadowOffset: { width: 0, height: over ? s * 0.05 : 0 }, paddingHorizontal: s * 0.35 }, over && { position: 'absolute', left: 0, right: 0, top: 0 }]}>{x.text}</T>;
  return <>{lines.map((x, i) => <View key={i} style={box ? { backgroundColor: '#0a0f1cc8', borderRadius: 5, paddingHorizontal: 9, paddingVertical: 1 } : undefined}>{text(x)}{!box && text(x, true)}</View>)}</>;
}
export function Captions({ player, raised, size = 20 }: { player: Player; raised: boolean; size?: number }) {
  const now = usePlaybackOf(player.playback, () => player.playback.captions);
  return <>{[false, true].map((top) => { const l = now.filter((c) => c.top === top); return l.length > 0 && <View key={String(top)} pointerEvents="none" style={[{ position: 'absolute', left: '7%', right: '7%', alignItems: 'center', gap: 3 }, top ? { top: raised ? 80 : 24 } : { bottom: raised ? 130 : 26 }]}>{l.map((c, i) => <Words key={`${c.start}${i}`} lines={c.lines} size={size} />)}</View>; })}</>;
}

/** Everything about subtitles: which ones, when they come, how they look, and more of them from the internet when `finds` is set. */
export function Subtitles({ player, open, onClose, finds }: { player: Player; open: boolean; onClose: () => void; finds?: boolean }) {
  const p = player.playback, s = usePlayback(p), [page, setPage] = useState<'look' | 'find' | 'lang' | null>(null), [lang, setLang] = useState(tongueHere), /** The page somebody comes back from, so the remote is on its line again */ [from, setFrom] = useState<typeof page>(null), shut = () => { onClose(); setPage(null); setFrom(null); }, home = () => { setFrom(page); setPage(null); }, pick = (id: string | null) => { shut(); void p.setSubtitle(id); }, on = s.session?.subs.find((x) => x.id === s.subtitle);
  if (page === 'look') return <Sheet open={open} title="How subtitles look" onClose={shut} back={home}><Look /></Sheet>;
  if (page === 'lang') return <Sheet open={open} title="Language" onClose={shut} back={() => setPage('find')}>{TONGUES.map((t) => <Line key={t} first={t === lang} on={t === lang} label={tongue(t)} onPress={() => { prefs.set('findLang', t); setLang(t); setPage('find'); }} />)}</Sheet>;
  if (page === 'find') return <Sheet open={open} title="Find subtitles" onClose={shut} back={home}><Finding player={player} lang={lang} other={() => setPage('lang')} done={shut} /></Sheet>;
  return <Sheet open={open} title="Subtitles" onClose={shut}><Line label="Off" on={!s.subtitle} first={!from && !s.subtitle} onPress={() => pick(null)} />{s.session?.subs.map((x, i) => <Line key={x.id} label={subLabel(x, i)} on={s.subtitle === x.id} first={!from && s.subtitle === x.id} onPress={() => pick(x.id)} />)}
    {on?.text && <Later label={s.delay ? `${Math.abs(s.delay).toFixed(1)} s ${s.delay > 0 ? 'later' : 'earlier'}` : 'On time'} turn={(by) => p.setDelay(s.delay + by * 0.2)} />}
    <Group title="More" />{finds && <Line first={from === 'find'} icon="search" label="Find on the internet" onPress={() => setPage('find')} />}<Line first={from === 'look'} icon="brush" label="How they look" onPress={() => setPage('look')} /></Sheet>;
}
const Later = ({ label, turn }: { label: string; turn: (by: number) => void }) => <><Group title="Timing" /><TVFocusGuideView autoFocus style={[st.row, { gap: 9, paddingHorizontal: 12, paddingVertical: 3 }]}><T w={500} s={15.5} style={{ flex: 1 }} accessibilityLiveRegion="polite">{label}</T><Btn icon="minus" accessibilityLabel="Subtitles earlier" onPress={() => turn(-1)} /><Btn icon="plus" accessibilityLabel="Subtitles later" onPress={() => turn(1)} /></TVFocusGuideView></>;

function Look() {
  const { size, look } = useLook(), C = useC(), line = (list: readonly (readonly [string, string])[], now: string, k: 'subSize' | 'subLook') => list.map(([v, n], i) => <Line key={v} first={k === 'subSize' && v === now} label={n} on={v === now} onPress={() => looks.set(k, v)} />);
  return <><LinearGradient colors={['#5f93a8', '#3d6b52', '#b08a4e']} start={{ x: 0, y: 0 }} end={{ x: 1, y: 1 }} style={{ height: 120, marginHorizontal: 10, marginBottom: 4, borderRadius: C.r(12), overflow: 'hidden', alignItems: 'center', justifyContent: 'flex-end', paddingBottom: 16 }}><Words lines={[{ text: 'Nobody said it would be easy.', italic: false }]} size={TV ? 15 : 16} /></LinearGradient>
    <Group title="Size" />{line(SUB_SIZES, size, 'subSize')}<Group title="Style" />{line(SUB_LOOKS, look, 'subLook')}<T soft s={13} style={{ padding: 12 }}>For this device. Subtitles that are pictures, as on Blu-ray, look the way they were made.</T></>;
}

const TONGUES = ['en', 'es', 'fr', 'de', 'it', 'pt-br', 'pt-pt', 'nl', 'pl', 'sv', 'da', 'no', 'fi', 'cs', 'hu', 'ro', 'ru', 'uk', 'el', 'tr', 'ar', 'he', 'hi', 'ja', 'ko', 'zh-cn', 'zh-tw', 'th', 'vi', 'id', 'hr', 'sr', 'sl', 'bg'];
const tongue = (c: string) => ({ 'pt-br': 'Portuguese (Brazil)', 'pt-pt': 'Portuguese', 'zh-cn': 'Chinese (simplified)', 'zh-tw': 'Chinese (traditional)' })[c] ?? language(c);
const tongueHere = () => { const l = prefs.get<string>('findLang', Intl.DateTimeFormat().resolvedOptions().locale.toLowerCase()); return TONGUES.find((t) => t === l) ?? TONGUES.find((t) => t === l.split('-')[0]) ?? 'en'; };
/** Subtitles other people made, from OpenSubtitles. Whoever finds good ones finds them for everybody on this server. */
function Finding({ player, lang, other, done }: { player: Player; lang: string; other: () => void; done: () => void }): ReactNode {
  const p = player.playback, api = useApi(), { fresh } = useAct(), { item, session } = usePlayback(p), what = item && session ? { kind: item.kind, id: item.id, file: session.file, lang } : null, q = useFoundSubs(what), [which, setWhich] = useState(0);
  const add = useSend(async (x: FoundSub) => { setWhich(x.id); const r = await api.post<{ track: SubTrack }>('/subtitles', { kind: what!.kind, id: Number(what!.id), file: what!.file, sub: x.id, lang: x.lang, name: x.name, play: session!.id }); await p.addSubtitle(r.track); void fresh('foundsubs'); }, () => { toast('Subtitles added for everyone here'); done(); });
  return <><Line first icon="globe" label={tongue(lang)} hint="Language" onPress={other} />{!!add.error && <T c="#ff9d92" s={14} accessibilityLiveRegion="polite" style={{ paddingHorizontal: 12, paddingVertical: 6 }}>{add.error}</T>}
    {q.isFetching && !q.data ? <View style={{ height: 130, alignItems: 'center', justifyContent: 'center' }}><Late><Spin /></Late></View> : q.error ? <T c="#ff9d92" s={14} style={{ padding: 12 }}>{q.error.message}</T> : !q.data?.length ? <T soft style={{ padding: 12 }}>Nobody has made any in {tongue(lang)} for this yet.</T>
      : <><Group title="Found" />{q.data.map((x) => <Line key={x.id} on={x.here} label={x.name} hint={add.busy && which === x.id ? 'Adding' : [x.exact ? 'Made for this very file' : '', x.foreign ? 'Only foreign parts' : '', x.sdh ? 'With sounds described' : '', x.machine ? 'Translated by a machine' : '', `${x.downloads.toLocaleString()} downloads`].filter(Boolean).join(' · ')} onPress={() => { if (!add.busy) add.send(x); }} />)}</>}
    <T soft s={13} style={{ padding: 12 }}>From OpenSubtitles. If they come too early or too late, move them in the subtitle menu.</T></>;
}
