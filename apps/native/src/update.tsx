import { useEffect, useRef, useState } from 'react';
import { Linking, View } from 'react-native';
import { usePathname } from 'expo-router';
import { ago, LATEST, readRelease, RELEASES, serverBehind, updateNote, Updates, useMe, useServer, useUpdates, whatsNew } from '@mako/core';
import { version } from '../package.json';
import { updater } from '../modules/caps';
import { Bar, Btn, Icon, Line, PAD, Sheet, st, T, Tap, TV, useC } from './kit.tsx';
import { prefs } from './store.ts';

let path = '/';
const updates = new Updates({
  current: version, prefs, busy: () => /^\/(watch|live)/.test(path),
  find: async () => { const r = await fetch(LATEST, { headers: { accept: 'application/vnd.github+json' } }).catch(() => null); if (!r?.ok) throw new Error('GitHub could not be reached. Try again later.'); return readRelease(await r.json(), true); },
  get: (v, at) => updater!.get(`${RELEASES}/download/v${v}/Mako_${v}_android.apk`, at),
  install: () => updater!.open(),
});
function useNote() {
  const s = useUpdates(updates), me = useMe().data, server = useServer().data?.version, r = s.release, busy = s.step === 'getting' || s.step === 'installing';
  return { s, r, server, busy, behind: !!r && serverBehind(server, r.version), what: updateNote(s, server, !!me?.admin), go: () => void (s.step === 'ready' ? updates.install() : updates.get()), label: s.step === 'ready' ? 'Install' : s.error ? 'Try again' : 'Update',
    line: s.error || (s.step === 'getting' ? `Downloading, ${Math.floor(s.at * 100)}%` : s.step === 'ready' || s.step === 'installing' ? 'Downloaded. Android asks before it installs it.' : '') };
}
/** Always there. Looks for new versions, and on a TV says so once on Home, where there is no room for a card. */
export function UpdateWatch() {
  const at = usePathname(), { what, s } = useNote(), [open, setOpen] = useState(false); path = at;
  useEffect(() => { if (updater) updates.start(); }, []);
  // Once when it is found, and once more when it was downloaded during a video and waits to be installed.
  const told = useRef(''), tell = TV && !!updater && at === '/' && what === 'offer' && (s.step === 'idle' || s.step === 'ready') ? `${s.release!.version} ${s.step}` : '';
  useEffect(() => { if (tell && told.current !== tell) { told.current = tell; setOpen(true); } }, [tell]);
  return <UpdateSheet open={open} asked onClose={() => { if (updates.state.step === 'idle') updates.later(); setOpen(false); }} />;
}
/** The card at the top of Home on a phone. */
export function UpdateCard() {
  const C = useC(), { what, r, s, line, busy, go, label, server } = useNote(), [open, setOpen] = useState(false); if (TV || !updater || !what || !r) return null;
  return <><Tap onPress={() => setOpen(true)} accessibilityLabel={`Mako ${r.version} is available. What's new`} style={{ marginHorizontal: PAD, marginBottom: 14, padding: 12, borderRadius: C.r(14), backgroundColor: C.raise, gap: 10 }}>
    <View style={[st.row, { gap: 11 }]}><View style={{ flex: 1 }}><T w={600} s={14.5}>{`Mako ${r.version} is ${s.step === 'ready' ? 'ready' : 'available'}`}</T><T soft s={13} c={s.error ? '#ff9d92' : undefined}>{line || (what === 'server' ? `Update your server first. It still runs ${server}.` : "See what's new")}</T></View>
      {what === 'offer' && !busy && <Btn main label={label} onPress={go} />}{!busy && s.step !== 'ready' && <Tap hitSlop={10} onPress={() => updates.later()} accessibilityLabel="Not now"><Icon n="close" size={20} color={C.soft} /></Tap>}</View>
    {s.step === 'getting' && <Bar at={s.at} />}
  </Tap><UpdateSheet open={open} onClose={() => setOpen(false)} /></>;
}
/** The line under "On this device". */
export function UpdateLine() {
  const { r, s, line } = useNote(), [open, setOpen] = useState(false); if (!updater) return null;
  return <><Line icon="refresh" label="Updates" hint={line || (r ? `Mako ${r.version} is available` : `Mako ${version}${s.checked ? ', the latest version' : ''}`)} onPress={() => { setOpen(true); if (!r) void updates.check(); }} /><UpdateSheet open={open} onClose={() => setOpen(false)} /></>;
}
/** `asked` is the one that comes by itself. The remote starts on "Not now" there, because somebody may be in the middle of pressing OK. */
function UpdateSheet({ open, onClose, asked }: { open: boolean; onClose: () => void; asked?: boolean }) {
  const { r, s, line, busy, behind, server, go, label } = useNote(), news = r ? whatsNew(r.notes, TV ? ['Android', 'Android TV'] : ['Android']) : [];
  return <Sheet open={open} title={r ? `Mako ${r.version} is available` : 'Updates'} onClose={onClose}>
    <View style={{ paddingHorizontal: 12, paddingBottom: 12, gap: 10 }}><T soft c={s.error ? '#ff9d92' : undefined}>{line || (behind ? `The server still runs ${server}. It has to be updated first.` : r ? `You have ${version}.` : s.step === 'checking' ? 'Looking for a new version.' : `You have ${version}, the latest version.${s.checked ? ` Checked ${ago(s.checked / 1000).toLowerCase()}.` : ''}`)}</T>{s.step === 'getting' && <Bar at={s.at} />}</View>
    {r && !behind ? !busy && <Line icon="refresh" first={!asked} label={label} onPress={go} /> : <Line icon="refresh" first label="Check now" onPress={() => void updates.check()} />}
    {asked ? <Line icon="close" first label={busy ? 'Hide' : 'Not now'} onPress={onClose} /> : <Line icon="bell" first={busy} label="Tell me about new versions" hint={s.on ? 'On. Mako asks GitHub once a day.' : 'Off'} onPress={() => updates.turn(!s.on)} />}
    {r && !TV && <Line icon="globe" label="All changes" onPress={() => void Linking.openURL(`${RELEASES}/tag/v${r.version}`)} />}
    {news.length > 0 && <View style={{ paddingHorizontal: 12, paddingTop: 12, gap: 10 }}><T w={700}>What's new</T>{news.slice(0, TV ? 5 : 99).map((x, i) => <T key={i} soft s={14} numberOfLines={TV ? 2 : undefined}>{x.lead ? <T w={600} s={14}>{x.lead}</T> : null}{x.text}</T>)}</View>}
  </Sheet>;
}
