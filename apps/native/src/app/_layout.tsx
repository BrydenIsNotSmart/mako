import { useEffect, useState } from 'react';
import { View } from 'react-native';
import { DarkTheme, Stack, ThemeProvider } from 'expo-router';
import * as SplashScreen from 'expo-splash-screen';
import { StatusBar } from 'expo-status-bar';
import { GestureHandlerRootView } from 'react-native-gesture-handler';
import { SafeAreaProvider } from 'react-native-safe-area-context';
import { colors, useMe } from '@mako/core';
import { Connect, SignIn } from '../gate.tsx';
import { Intro } from '../intro.tsx';
import { Btn, Failed, Middle, Toasts, TV } from '../kit.tsx';
import { Listen } from '../link.tsx';
import { SessionProvider, useSession } from '../session.tsx';

void SplashScreen.preventAutoHideAsync();
const bg = colors().bg, theme = { ...DarkTheme, colors: { ...DarkTheme.colors, background: bg, card: bg } };
export default function Root() {
  const [clear, setClear] = useState(!TV);
  return <GestureHandlerRootView style={{ flex: 1, backgroundColor: bg }}><SafeAreaProvider><ThemeProvider value={theme}><SessionProvider><StatusBar style="light" hidden={TV} />{clear && <Body />}<Toasts />{TV && <Intro clear={() => setClear(true)} />}</SessionProvider></ThemeProvider></SafeAreaProvider></GestureHandlerRootView>;
}
function Body() {
  const s = useSession(); useEffect(() => { if (s.where !== 'loading' && !TV) void SplashScreen.hideAsync(); }, [s.where]);
  if (s.where === 'loading') return <Middle busy />;
  if (s.where === 'connect') return <Connect />;
  if (s.where === 'signin') return <SignIn />;
  if (s.where === 'lost') return <Middle title={`${s.name} cannot be reached`} text="Check that the server is on and that this device is online. Away from home, the owner has to allow it first."><View style={{ flexDirection: 'row', gap: 10 }}><Btn main first label="Try again" onPress={s.retry} /><Btn label="Use another server" onPress={s.forget} /></View></Middle>;
  return <Inside />;
}
function Inside() {
  const s = useSession(), me = useMe();
  useEffect(() => { if (me.data) s.learn(me.data.addresses); }, [me.data]);
  if (me.data) return <><Listen /><Stack screenOptions={{ headerShown: false, contentStyle: { backgroundColor: bg }, animation: TV ? 'fade' : 'default' }}><Stack.Screen name="watch/[kind]/[id]" options={{ animation: 'fade', contentStyle: { backgroundColor: '#000' } }} /></Stack></>;
  return me.error ? <Failed error={me.error} retry={s.retry} /> : <Middle busy />;
}
