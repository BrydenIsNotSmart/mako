import { useEffect, useRef, useState } from 'react';
import { KeyboardAvoidingView, ScrollView, View } from 'react-native';
import { useSafeAreaInsets } from 'react-native-safe-area-context';
import { useApi, useSend } from '@mako/core';
import { reach, scan, type Found } from './find.ts';
import { Avatar, Brand, Btn, Halo, Icon, Input, Spin, st, STEPS, T, Tap, TV, useC } from './kit.tsx';
import { useSession } from './session.tsx';

function Frame({ children }: { children: React.ReactNode }) {
  const safe = useSafeAreaInsets();
  return <KeyboardAvoidingView behavior="padding" style={{ flex: 1 }}><ScrollView {...STEPS} keyboardShouldPersistTaps="handled" contentContainerStyle={{ flexGrow: 1, paddingTop: safe.top + (TV ? 28 : 16), paddingBottom: safe.bottom + 24, paddingHorizontal: TV ? 40 : 22 }}><Brand /><View style={{ flexGrow: 1, alignItems: 'center', justifyContent: 'center', gap: 20, paddingVertical: 24 }}>{children}</View></ScrollView></KeyboardAvoidingView>;
}
const Col = ({ children }: { children: React.ReactNode }) => <View style={{ width: '100%', maxWidth: 420, gap: 14 }}>{children}</View>;

export function Connect() {
  const s = useSession(), C = useC(), [list, setList] = useState<Found[]>([]), [busy, setBusy] = useState(true), [text, setText] = useState(''), [run, setRun] = useState(0);
  useEffect(() => { let stop = false; setBusy(true); setList([]); void scan((f) => setList((l) => [...l, f]), () => stop).finally(() => { if (!stop) setBusy(false); }); return () => { stop = true; }; }, [run]);
  const go = useSend(async () => { const f = await reach(text); if (!f) throw new Error('No Mako server answered there. Check the address and try again.'); return f; }, s.connect);
  return <Frame>
    <T w={800} s={TV ? 36 : 34} center>{list.length ? 'Choose your server' : busy ? 'Looking for your server' : 'Find your server'}</T>
    <Col>
      {list.map((f, i) => <Tap key={f.info.id} first={i === 0} lit={{ backgroundColor: C.main }} onPress={() => s.connect(f)} style={[st.row, { padding: 16, borderRadius: C.r(14), gap: 14, backgroundColor: C.glass }]}>{(on) => <><Icon n="tv" size={24} color={on ? C.onMain : C.text} /><View style={{ flex: 1 }}><T w={700} s={17} c={on ? C.onMain : C.text}>{f.info.name}</T><T s={13.5} c={on ? C.lift : C.soft}>{f.base.replace('http://', '')}</T></View><Icon n="right" color={on ? C.onMain : C.soft} /></>}</Tap>)}
      {busy ? <View style={[st.row, { gap: 12, justifyContent: 'center', padding: 8 }]}><Spin size="small" /><T soft>Searching your home network</T></View> : !list.length && <View style={{ gap: 12, alignItems: 'center' }}><T soft center>Nothing answered on this network. Is the server on, and is this device on the same Wi-Fi?</T><Btn icon="refresh" label="Search again" first onPress={() => setRun(run + 1)} /></View>}
      <View style={{ height: 6 }} />
      <Input label="Or enter the address" placeholder="192.168.1.20 or tv.example.com" value={text} onChangeText={setText} autoCapitalize="none" autoCorrect={false} inputMode="url" returnKeyType="go" onSubmitEditing={() => go.send()} />
      {!!go.error && <T c="#ff9d92" s={14}>{go.error}</T>}
      <Btn label="Connect" main big busy={go.busy} disabled={!text.trim()} onPress={() => go.send()} />
    </Col>
  </Frame>;
}
export function SignIn() { const [typed, setTyped] = useState(!TV); return typed ? <Password other={TV ? () => setTyped(false) : undefined} /> : <Code other={() => setTyped(true)} />; }

/** Typing a password with a remote is miserable, so a TV shows a code to approve on a phone. */
function Code({ other }: { other: () => void }) {
  const api = useApi(), s = useSession(), [code, setCode] = useState(''), [err, setErr] = useState(''), [run, setRun] = useState(0), C = useC();
  useEffect(() => {
    let t: ReturnType<typeof setTimeout>, off = false; setErr(''); setCode('');
    api.linkStart().then((l) => { if (off) return; setCode(l.code); const poll = async () => { try { if (await api.linkPoll(l.secret)) { if (!off) s.signedIn(); return; } } catch (e) { const gone = (e as { status?: number }).status; if (gone === 410 || gone === 404) { if (!off) setRun((r) => r + 1); return; } } if (!off) t = setTimeout(poll, 2000); }; t = setTimeout(poll, 2000); }, (e: Error) => { if (!off) setErr(e.message); });
    return () => { off = true; clearTimeout(t); };
  }, [run]);
  const at = (s.server ? api.base : '').replace(/^https?:\/\//, '');
  return <Frame><T w={800} s={36} center>Sign in to {s.name}</T>
    <T soft s={17} center style={{ maxWidth: 560 }}>On your phone or computer, open <T w={700} s={17}>{at}/link</T> or choose “Sign in a TV” in the Mako app, then enter this code.</T>
    <View style={[st.row, { gap: 10, marginVertical: 8 }]} accessibilityLabel={`Code ${code}`}>{(code || '      ').split('').map((d, i) => <View key={i} style={{ width: 62, height: 78, borderRadius: C.r(12), backgroundColor: C.glass, alignItems: 'center', justifyContent: 'center', marginRight: i === 2 ? 14 : 0 }}><T w={700} s={42}>{d}</T></View>)}</View>
    {err ? <><T c="#ff9d92">{err}</T><Btn label="Try again" first onPress={() => setRun(run + 1)} /></> : null}
    <View style={[st.row, { gap: 10 }]}><Btn label="Type a password instead" first={!err} onPress={other} /><Btn quiet label="Another server" onPress={s.forget} /></View>
  </Frame>;
}
function Password({ other }: { other?: () => void }) {
  const api = useApi(), s = useSession(), users = s.server?.users ?? [], [who, setWho] = useState<string | null>(users.length === 1 ? users[0].name : users.length ? null : ''), [name, setName] = useState(''), [pass, setPass] = useState(''), field = useRef<{ focus(): void }>(null), C = useC();
  const go = useSend(() => api.login(who || name.trim(), pass), s.signedIn), user = users.find((u) => u.name === who);
  if (s.server?.setup) return <Frame><T w={800} s={32} center>Almost there</T><T soft center style={{ maxWidth: 420 }}>This server has no owner yet. Open {api.base.replace(/^https?:\/\//, '')} in a browser to set it up, then come back.</T><Btn main label="Check again" onPress={s.retry} /></Frame>;
  if (who === null) return <Frame><T w={800} s={TV ? 36 : 34} center>Who is watching?</T><View style={{ flexDirection: 'row', flexWrap: 'wrap', justifyContent: 'center', gap: 22 }}>{users.map((u, i) => <Tap key={u.name} first={i === 0} grow={1.06} onPress={() => setWho(u.name)} style={{ alignItems: 'center', gap: 10, width: 112 }}>{(f) => <><View><Avatar name={u.name} hue={u.hue} face={u.face} size={96} />{f && <Halo r={C.r(26)} />}</View><T w={600} s={16} numberOfLines={1}>{u.name}</T></>}</Tap>)}</View><Btn quiet label="Someone else" onPress={() => setWho('')} />{other && <Btn quiet label="Use a code instead" onPress={other} />}</Frame>;
  return <Frame>
    {user ? <View style={{ alignItems: 'center', gap: 10 }}><Avatar name={user.name} hue={user.hue} face={user.face} size={96} /><T w={700} s={20}>{user.name}</T></View> : <T w={800} s={32} center>Sign in to {s.name}</T>}
    <Col>
      {!user && <Input label="Name" value={name} onChangeText={setName} autoCapitalize="none" autoCorrect={false} autoComplete="username" returnKeyType="next" onSubmitEditing={() => field.current?.focus()} autoFocus />}
      <Input ref={field} label="Password" value={pass} onChangeText={setPass} secureTextEntry autoComplete="current-password" autoFocus={!!user} returnKeyType="go" onSubmitEditing={() => go.send()} />
      {!!go.error && <T c="#ff9d92" s={14} accessibilityLiveRegion="polite">{go.error}</T>}
      <Btn main big label="Sign in" busy={go.busy} disabled={!pass} onPress={() => go.send()} />
      <Btn quiet label={users.length > 1 && user ? 'Choose someone else' : user ? `Not ${user.name}?` : users.length ? 'Back' : 'Another server'} onPress={() => { go.clear(); setPass(''); if (user) setWho(users.length > 1 ? null : ''); else if (users.length) setWho(users.length > 1 ? null : users[0].name); else s.forget(); }} />
      <Btn quiet label={other ? 'Use a code instead' : 'Use another server'} onPress={other ?? s.forget} />
    </Col>
  </Frame>;
}
