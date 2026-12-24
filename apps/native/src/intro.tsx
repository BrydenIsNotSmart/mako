import { useEffect, useRef, useState } from 'react';
import { AccessibilityInfo, Animated, Easing, StyleSheet } from 'react-native';
import * as SplashScreen from 'expo-splash-screen';
import Svg, { Path } from 'react-native-svg';
import { colors, mark, useHome, useMe } from '@mako/core';
import { T } from './kit.tsx';
import { useSession } from './session.tsx';

/** As large as the opening picture in app.config.ts, so the animation carries on from it without a jump. */
const SIZE = 130, unit = SIZE / 46, bg = colors().bg, LEAST = 2200, MOST = 9000;
const Layer = ({ d, fill }: { d: string; fill: string }) => <Svg width={SIZE} height={SIZE} viewBox={mark.box} style={StyleSheet.absoluteFill}><Path d={d} fill={fill} /></Svg>;

/** Opening the app on a TV: the fin comes up through the play button. It covers the first loading, and swims until that is done. */
export function Intro() {
  const s = useSession(), [gone, setGone] = useState(false), [seen, setSeen] = useState(false), [loaded, setLoaded] = useState(false), [late, setLate] = useState(false);
  const [rise, word, bob, out] = useRef([0, 0, 0, 0].map((n) => new Animated.Value(n))).current;
  const start = () => {
    void SplashScreen.hideAsync(); setTimeout(() => setSeen(true), LEAST); setTimeout(() => setLate(true), MOST);
    void AccessibilityInfo.isReduceMotionEnabled().catch(() => false).then((still) => {
      const go = (v: Animated.Value, delay: number, duration: number, easing: (t: number) => number) => Animated.timing(v, { toValue: 1, delay, duration, easing, useNativeDriver: true });
      if (still) { rise.setValue(1); go(word, 200, 400, Easing.linear).start(); return; }
      Animated.parallel([go(rise, 260, 900, Easing.out(Easing.back(1.5))), go(word, 860, 520, Easing.out(Easing.cubic))]).start();
      Animated.loop(Animated.sequence([1, -1, 0].map((toValue) => Animated.timing(bob, { toValue, duration: toValue === -1 ? 1500 : 750, easing: Easing.inOut(Easing.sin), useNativeDriver: true })))).start();
    });
  };
  const ready = (s.where !== 'loading' && s.where !== 'in') || loaded || late;
  useEffect(() => { if (seen && ready) Animated.timing(out, { toValue: 1, duration: 380, easing: Easing.in(Easing.quad), useNativeDriver: true }).start(() => setGone(true)); }, [seen, ready]);
  if (gone) return null;
  const to = (v: Animated.Value, a: number, b: number) => v.interpolate({ inputRange: [0, 1], outputRange: [a, b] }), swim = (n: number) => bob.interpolate({ inputRange: [-1, 1], outputRange: [-n, n] });
  return <Animated.View onLayout={start} pointerEvents="none" accessibilityLabel="Mako" style={[StyleSheet.absoluteFill, { backgroundColor: bg, alignItems: 'center', justifyContent: 'center', opacity: to(out, 1, 0) }]}>
    {s.where === 'in' && <Loaded done={() => setLoaded(true)} />}
    <Animated.View style={{ width: SIZE, height: SIZE, transform: [{ translateY: to(word, 0, -26) }, { scale: to(out, 1, 1.12) }] }}>
      <Layer d={mark.play} fill={mark.white} />
      <Animated.View style={[StyleSheet.absoluteFill, { transform: [{ translateX: Animated.add(to(rise, -9 * unit, 0), swim(1.1 * unit)) }, { translateY: Animated.add(to(rise, 24 * unit, 0), swim(0.5 * unit)) }] }]}><Layer d={mark.fin} fill={bg} /></Animated.View>
      <Layer d={mark.water} fill={mark.blue} />
    </Animated.View>
    <Animated.View style={{ position: 'absolute', left: 0, right: 0, top: '50%', marginTop: SIZE / 2 - 8, opacity: word, transform: [{ translateY: to(word, 14, 0) }] }}><T w="wide" s={36} center>Mako</T></Animated.View>
  </Animated.View>;
}
/** What the first screen shows is here, or will not come. */
function Loaded({ done }: { done: () => void }) { const me = useMe(), home = useHome(), ok = !!me.error || (!!me.data && !home.isLoading); useEffect(() => { if (ok) done(); }, [ok]); return null; }
