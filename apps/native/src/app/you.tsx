import { useState } from 'react';
import { Linking, ScrollView, View } from 'react-native';
import { router } from 'expo-router';
import { useSafeAreaInsets } from 'react-native-safe-area-context';
import { AUTO, bytes, plural, QUALITIES, SKIP_LINES, SOUND_QUALITIES, STEREO, STILL, useApart, useApi, useComing, useMe, useMusic, useSend, type Me } from '@mako/core';
import { attempt, Avatar, Btn, Group, Icon, Input, Line, PAD, Sheet, st, STEPS, T, Tap, toast, TV } from '../kit.tsx';
import { useMayKeep } from '../downloads.tsx';
import { useKept } from '../kept.ts';
import { useHasMusic } from '../music.tsx';
import { useSession } from '../session.tsx';
import { prefs } from '../store.ts';
import { UpdateLine } from '../update.tsx';
import { deviceCaps } from '../../modules/caps';

export default function You() {
  const s = useSession(), me = useMe().data!, api = useApi(), safe = useSafeAreaInsets(), [auto, setAuto] = useState(() => prefs.get('autoplay', true)), [q, setQ] = useState(() => prefs.get<number>('quality', AUTO)), kept = useKept(), keeps = useMayKeep(), [sheet, setSheet] = useState<'quality' | 'sound' | 'link' | 'leave' | null>(null), tunes = useHasMusic(), m = useMusic(), split = useApart(), soon = useComing();
  return <ScrollView {...STEPS} contentContainerStyle={{ paddingTop: safe.top + (TV ? 36 : 12), paddingBottom: safe.bottom + 30, paddingHorizontal: PAD - 12, alignSelf: 'center', width: '100%', maxWidth: 620 }}>
    <View style={[st.row, { gap: 14, paddingHorizontal: 12, marginBottom: 10 }]}>{!TV && <Tap onPress={() => router.back()} hitSlop={10} accessibilityLabel="Back"><Icon n="left" size={26} /></Tap>}<Avatar name={me.name} hue={me.hue} face={me.face} size={52} /><View style={{ flex: 1 }}><T w={800} s={24}>{me.name}</T><T soft s={14}>{s.name} · {api.base.startsWith('https') ? 'Away from home' : 'At home'}</T></View></View>
    <Line first icon="heart" label="My list" onPress={() => router.push('/list')} />
    {me.findsSubs !== undefined && <><Line icon="queue" label="Playlists" onPress={() => router.push('/playlists')} /><Line icon="history" label="History" hint="What you watched" onPress={() => router.push('/seen')} /></>}
    {soon.data && soon.data.length > 0 && <Line icon="calendar" label="Coming up" hint="New episodes and films that are on their way" onPress={() => router.push('/coming')} />}
    {tunes && <Line icon="music" label="Songs you like" onPress={() => router.push('/music/songs/liked')} />}
    {!TV && (keeps || kept.length > 0) && <Line icon="save" label="Downloads" hint={kept.length ? `${plural(kept.length, 'video')}, ${bytes(kept.reduce((n, k) => n + k.got, 0))}` : 'To watch without a connection'} onPress={() => router.push('/downloads')} />}
    {me.discover && <Line icon="list" label="Requests" hint={me.waiting ? `${me.waiting} waiting for your answer` : undefined} onPress={() => router.push('/requests')} />}
    <Line icon="user" label="Profile picture" onPress={() => router.push('/face')} /><Line icon="brush" label="Appearance" hint="Colors, corners and the guide" onPress={() => router.push('/look')} />
    {split.able && <Line icon="browse" label="Keep libraries separate" hint={split.apart ? 'On' : 'Off, libraries of one kind are shown together'} onPress={() => attempt(split.set(!split.apart))} />}
    {!TV && <Line icon="remote" label="TV remote" hint="Use this phone to control a TV that has Mako open" onPress={() => router.push('/remote')} />}
    {!TV && <Line icon="tv" label="Sign in a TV" hint="Enter the code the TV shows" onPress={() => setSheet('link')} />}
    <Group title="On this device" />
    <Line icon="next" label="Play the next episode automatically" hint={auto ? 'On' : 'Off'} onPress={() => { prefs.set('autoplay', !auto); setAuto(!auto); }} />
    {auto && <Skip k={STILL} name="Ask if you are still watching" icon="moon" or />}
    {SKIP_LINES.map(([k, name]) => <Skip key={k} k={k} name={name} />)}
    {deviceCaps().surround && <Skip k={STEREO} name="Always stereo sound" icon="volume" />}
    <Line icon="sliders" label="Video quality" hint={QUALITIES.find((x) => x.value === q)?.label} onPress={() => setSheet('quality')} />
    {tunes && <Line icon="music" label="Music quality" hint={SOUND_QUALITIES.find((x) => x[0] === m.quality)?.[1]} onPress={() => setSheet('sound')} />}
    <UpdateLine />
    {me.admin && !TV && <><Group title="Server" /><Line icon="gear" label="Server settings" hint="Opens in your browser" onPress={() => void Linking.openURL(`${api.base}/settings`)} /></>}
    <Group title="Account" /><Line icon="out" label="Sign out" onPress={s.signOut} /><Line icon="swap" label="Use another server" onPress={() => setSheet('leave')} />
    <Sheet open={sheet === 'quality'} title="Video quality" onClose={() => setSheet(null)}>{QUALITIES.map((x) => <Line key={x.value} first={x.value === q} on={x.value === q} label={x.label} hint={x.value ? undefined : 'Best picture, uses the most data'} onPress={() => { prefs.set('quality', x.value); setQ(x.value); setSheet(null); }} />)}</Sheet>
    <Sheet open={sheet === 'sound'} title="Music quality" onClose={() => setSheet(null)}>{SOUND_QUALITIES.map(([k, n]) => <Line key={k} first={k === m.quality} on={k === m.quality} label={n} hint={k ? undefined : 'As it is on the server, uses the most data'} onPress={() => { m.setQuality(k); setSheet(null); }} />)}</Sheet>
    <Sheet open={sheet === 'leave'} title="Use another server?" onClose={() => setSheet(null)}><T soft style={{ paddingHorizontal: 12, paddingBottom: 8 }}>This device forgets {s.name}. You can add it again at any time.</T><Line first label="Cancel" onPress={() => setSheet(null)} /><Line label="Forget this server" onPress={s.forget} /></Sheet>
    <Sheet open={sheet === 'link'} title="Sign in a TV" onClose={() => setSheet(null)}><LinkTv me={me} done={() => setSheet(null)} /></Sheet>
  </ScrollView>;
}
function Skip({ k, name, icon = 'forward30', or = false }: { k: string; name: string; icon?: 'forward30' | 'volume' | 'moon'; /** How it is until somebody chooses */ or?: boolean }) { const [on, set] = useState(() => prefs.get(k, or)); return <Line icon={icon} label={name} hint={on ? 'On' : 'Off'} onPress={() => { prefs.set(k, !on); set(!on); }} />; }
function LinkTv({ me, done }: { me: Me; done: () => void }) {
  const api = useApi(), [code, setCode] = useState(''), go = useSend(() => api.post<{ device: string }>('/link/approve', { code }), (r) => { toast(`${r.device} is signed in`); done(); });
  return <View style={{ paddingHorizontal: 12, gap: 14, paddingBottom: 12 }}><T soft>Enter the six digits shown by Mako or Jellyfin Quick Connect on your TV. It will be signed in as {me.name}. If your Roku shows no code, sign in there with your name and password.</T><Input value={code} onChangeText={(t) => setCode(t.replace(/\D/g, '').slice(0, 6))} inputMode="numeric" autoFocus accessibilityLabel="Six digit code" placeholder="000000" style={{ height: 64, fontSize: 30, letterSpacing: 10, textAlign: 'center', fontFamily: 'Archivo-700' }} />{!!go.error && <T c="#ff9d92" s={14}>{go.error}</T>}<Btn main big label="Sign in the TV" disabled={code.length < 6} busy={go.busy} onPress={() => go.send()} /></View>;
}
