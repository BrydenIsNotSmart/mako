import { useEffect, useMemo, useState } from 'react';
import { DarkTheme, Stack, ThemeProvider } from 'expo-router';
import * as SplashScreen from 'expo-splash-screen';
import { StatusBar } from 'expo-status-bar';
import { GestureHandlerRootView } from 'react-native-gesture-handler';
import { SafeAreaProvider } from 'react-native-safe-area-context';
import { ApiError, useApi, useMe } from '@mako/core';
import { useQueryClient } from '@tanstack/react-query';
import { KeptPlayer, Lost } from '../downloads.tsx';
import { Connect, SignIn } from '../gate.tsx';
import { Intro } from '../intro.tsx';
import { Failed, Middle, Toasts, TV, useC, Wear } from '../kit.tsx';
import { attend } from '../kept.ts';
import { Listen } from '../link.tsx';
import { CardMenu } from '../menu.tsx';
import { Around, MusicMenu } from '../music.tsx';
import { Reminders } from '../ontv.tsx';
import { SessionProvider, useSession } from '../session.tsx';
import { UpdateWatch } from '../update.tsx';

void SplashScreen.preventAutoHideAsync();
export default function Root() { return <SafeAreaProvider><SessionProvider><Dressed /></SessionProvider></SafeAreaProvider>; }
function Dressed() { const { look } = useSession(); return <Wear style={look}><All /></Wear>; }
function All() {
  const [clear, setClear] = useState(false), { bg } = useC(), theme = useMemo(() => ({ ...DarkTheme, colors: { ...DarkTheme.colors, background: bg, card: bg } }), [bg]);
  return <GestureHandlerRootView style={{ flex: 1, backgroundColor: bg }}><ThemeProvider value={theme}><StatusBar style="light" hidden={TV} />{clear && <Body />}<Toasts /><Intro clear={() => setClear(true)} /></ThemeProvider></GestureHandlerRootView>;
}
function Body() {
  const s = useSession(), [kept, setKept] = useState<string | null>(null);
  // Stays when the server is found again: nobody wants to be thrown out of a film for that.
  if (kept) return <KeptPlayer id={kept} back={() => setKept(null)} />;
  if (s.where === 'loading') return <Middle busy />;
  if (s.where === 'connect') return <Connect />;
  if (s.where === 'signin') return <SignIn />;
  if (s.where === 'lost') return <Lost name={s.name} signedIn={s.known} retry={s.retry} forget={s.forget} play={setKept} />;
  return <Inside play={setKept} />;
}
function Inside({ play }: { play: (id: string) => void }) {
  const s = useSession(), me = useMe(), api = useApi(), queries = useQueryClient(), id = me.data?.id, { bg } = useC();
  useEffect(() => { if (me.data) s.learn(me.data); }, [me.data]);
  useEffect(() => (TV || id === undefined ? undefined : attend(api, id, () => { for (const k of ['home', 'title', 'titles', 'playlist', 'seen', 'music']) void queries.invalidateQueries({ queryKey: [api.key, k] }); })), [api, id]);
  if (me.data) return <Around><Listen /><Reminders /><UpdateWatch /><Stack screenOptions={{ headerShown: false, contentStyle: { backgroundColor: bg }, animation: TV ? 'fade' : 'default' }}><Stack.Screen name="watch/[kind]/[id]" options={{ animation: 'fade', contentStyle: { backgroundColor: '#000' } }} /><Stack.Screen name="music/now" options={{ animation: TV ? 'fade' : 'slide_from_bottom' }} /><Stack.Screen name="kept/[id]" options={{ animation: 'fade', contentStyle: { backgroundColor: '#000' } }} /></Stack><CardMenu /><MusicMenu /></Around>;
  const again = () => { void me.refetch(); s.retry(); };
  if (me.error instanceof ApiError && !me.error.status) return <Lost name={s.name} signedIn retry={again} forget={s.forget} play={play} />;
  return me.error ? <Failed error={me.error} retry={again} /> : <Middle busy />;
}
