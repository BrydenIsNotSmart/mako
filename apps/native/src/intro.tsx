import { useEffect, useRef, useState } from 'react';
import { AccessibilityInfo, Animated, Easing, StyleSheet } from 'react-native';
import * as SplashScreen from 'expo-splash-screen';
import Svg, { Path } from 'react-native-svg';
import { colors, mark, useHome, useMe } from '@mako/core';
import { T } from './kit.tsx';
import { useSession } from './session.tsx';

/** As large as the opening picture in app.config.ts, so the animation carries on from it without a jump. */
const SIZE = 130, unit = SIZE / 46, bg = colors().bg, MOST = 9000;
const Layer = ({ d, fill }: { d: string; fill: string }) => <Svg width={SIZE} height={SIZE} viewBox={mark.box} style={StyleSheet.absoluteFill}><Path d={d} fill={fill} /></Svg>;

/** Opening the app on a TV: the fin comes up through the play button, and the app is built behind it.
 * Building a screen stops everything that moves for a moment, so that waits until the picture stands still. `clear` says when.
 * If the server takes longer than the animation, the fin swims until it answers. */
export function Intro({ clear }: { clear: () => void }) {
  const s = useSession(), [gone, setGone] = useState(false), [seen, setSeen] = useState(false), [loaded, setLoaded] = useState(false), [late, setLate] = useState(false), begun = useRef(false), swims = useRef<Animated.CompositeAnimation | null>(null);
  const [rise, word, bob, out] = useRef([0, 0, 0, 0].map((n) => new Animated.Value(n))).current;
  const go = (v: Animated.Value, toValue: number, delay: number, duration: number, easing: (t: number) => number) => Animated.timing(v, { toValue, delay, duration, easing, useNativeDriver: true });
  const start = () => {
    // A layout can be reported more than once.
    if (begun.current) return; begun.current = true;
    void AccessibilityInfo.isReduceMotionEnabled().catch(() => false).then((still) => requestAnimationFrame(() => {
      void SplashScreen.hideAsync(); setTimeout(() => setLate(true), MOST);
      if (still) rise.setValue(1);
      (still ? go(word, 1, 200, 400, Easing.linear) : Animated.parallel([go(rise, 1, 380, 900, Easing.out(Easing.back(1.5))), go(word, 1, 980, 520, Easing.out(Easing.cubic))])).start(() => setTimeout(() => setSeen(true), still ? 900 : 350));
    }));
  };
  const ready = (s.where !== 'loading' && s.where !== 'in') || loaded || late;
  useEffect(() => {
    if (!seen) return;
    if (!ready) { swims.current = Animated.loop(Animated.sequence([1, -1, 0].map((to) => go(bob, to, 0, to === -1 ? 1500 : 750, Easing.inOut(Easing.sin))))); swims.current.start(); return; }
    const open = () => { clear(); setTimeout(() => requestAnimationFrame(() => go(out, 1, 0, 380, Easing.in(Easing.quad)).start(() => setGone(true))), 300); };
    if (!swims.current) { open(); return; }
    swims.current.stop(); go(bob, 0, 0, 300, Easing.out(Easing.quad)).start(open);
  }, [seen, ready]);
  if (gone) return null;
  const to = (v: Animated.Value, a: number, b: number) => v.interpolate({ inputRange: [0, 1], outputRange: [a, b] }), swim = (n: number) => bob.interpolate({ inputRange: [-1, 1], outputRange: [-n, n] });
  return <Animated.View onLayout={start} pointerEvents="none" accessibilityLabel="Mako" style={[StyleSheet.absoluteFill, { backgroundColor: bg, alignItems: 'center', justifyContent: 'center', opacity: to(out, 1, 0) }]}>
    {s.where === 'in' && <Loaded done={() => setLoaded(true)} />}
    <Animated.View style={{ width: SIZE, height: SIZE, transform: [{ translateY: to(word, 0, -26) }, { scale: to(out, 1, 1.12) }] }}>
      <Layer d={mark.play} fill={mark.white} />
      <Animated.View renderToHardwareTextureAndroid style={[StyleSheet.absoluteFill, { transform: [{ translateX: Animated.add(to(rise, -9 * unit, 0), swim(1.1 * unit)) }, { translateY: Animated.add(to(rise, 24 * unit, 0), swim(0.5 * unit)) }] }]}><Layer d={mark.fin} fill={bg} /></Animated.View>
      <Layer d={mark.water} fill={mark.blue} />
    </Animated.View>
    <Animated.View style={{ position: 'absolute', left: 0, right: 0, top: '50%', marginTop: SIZE / 2 - 8, opacity: word, transform: [{ translateY: to(word, 14, 0) }] }}><T w="wide" s={36} center>Mako</T></Animated.View>
  </Animated.View>;
}
/** What the first screen shows is here, or will not come. */
function Loaded({ done }: { done: () => void }) { const me = useMe(), home = useHome(), ok = !!me.error || (!!me.data && !home.isLoading); useEffect(() => { if (ok) done(); }, [ok]); return null; }
