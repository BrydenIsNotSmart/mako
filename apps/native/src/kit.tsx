import { createContext, useCallback, useContext, useEffect, useMemo, useRef, useState, useSyncExternalStore, type ComponentRef, type ReactNode, type Ref } from 'react';
import { ActivityIndicator, Animated, Keyboard, Modal, Platform, Pressable, processColor, ScrollView, StyleSheet, Text, TextInput, TVFocusGuideView, useWindowDimensions, View, type PressableProps, type StyleProp, type TextInputProps, type TextProps, type TextStyle, type ViewStyle } from 'react-native';
import { router } from 'expo-router';
import { Image, type ImageProps } from 'expo-image';
import { LinearGradient } from 'expo-linear-gradient';
import Svg, { Path } from 'react-native-svg';
import { useSafeAreaInsets } from 'react-native-safe-area-context';
import { light } from '../modules/caps/index.ts';
import { avatar, colors, CORNERS, faces, icons, initials, mark, posterColors, STYLE, useApi, type Card, type Colors, type FaceName, type IconName, type Style, type Who } from '@mako/core';

export const TV = Platform.isTV;
/** Screens keep this distance from the edge. Many TVs still cut off the outermost few percent. */
export const PAD = TV ? 40 : 16;
export const R = 10;
/** For every scrolling view. Left alone, Android moves the page first and the focus only on the next press when the next thing is far away. This way one press is one step, and what has `scrollSnapAlign` is brought fully into view. The movement starts at full speed: Android's own curve starts slowly, again on every press, and feels like lag. */
export const STEPS = TV ? { /* Android cannot go to a row it has taken out of the page, and the one above is always just outside. */ removeClippedSubviews: false, snapToAlignment: 'item' as const, scrollAnimationDuration: 110, scrollAnimationEasing: [0, 0, 0.2, 1] as [number, number, number, number] } : {};
/** The colours of the page, and the corners somebody likes: `r` for boxes, `pill` for buttons. */
export interface Theme extends Colors { style: Style; r(n: number): number; pill: number }
const theme = (style: Style, hue: number | null = null): Theme => { const { by, pill } = CORNERS[style.corners]; return { ...colors(hue, style), style, r: (n) => n * by, pill }; };
const Palette = createContext(theme(STYLE));
export const useC = () => useContext(Palette);
/** Puts on somebody's look. */
export const Wear = ({ style, children }: { style: Style; children: ReactNode }) => { const c = useMemo(() => theme(style), [style]); return <Palette.Provider value={c}>{children}</Palette.Provider>; };
/** Leans a page towards the artwork on it. */
export const Tint = ({ hue, children }: { hue: number | null; children: ReactNode }) => { const { style } = useC(), c = useMemo(() => theme(style, hue), [style, hue]); return <Palette.Provider value={c}>{children}</Palette.Provider>; };
/** What Live TV leans towards. The bars around it are not inside its page, so it is kept here. */
let air: number | null = null; const heard = new Set<() => void>(), hear = (fn: () => void) => { heard.add(fn); return () => { heard.delete(fn); }; };
export const lean = (hue: number | null) => { if (hue === air) return; air = hue; for (const fn of heard) fn(); };
export const Leaning = ({ on = true, children }: { on?: boolean; children: ReactNode }) => { const hue = useSyncExternalStore(hear, () => air); return <Tint hue={on ? hue : null}>{children}</Tint>; };

type Weight = 400 | 500 | 600 | 700 | 800 | 'wide';
export function T({ w = 400, s = 15, c, soft, center, style, ...p }: TextProps & { w?: Weight; s?: number; c?: string; soft?: boolean; center?: boolean }) {
  const C = useC();
  return <Text maxFontSizeMultiplier={1.3} style={[{ fontFamily: w === 'wide' ? 'Archivo-Wide' : `Archivo-${w}`, fontSize: s, lineHeight: Math.round(s * (s > 24 ? 1.12 : 1.35)), color: c ?? (soft ? C.soft : C.text), letterSpacing: s > 24 ? -s * 0.022 : 0, includeFontPadding: false }, center && { textAlign: 'center' }, style as StyleProp<TextStyle>]} {...p} />;
}
export const Icon = ({ n, size = 20, color }: { n: IconName; size?: number; color?: string }) => { const C = useC(), c = color ?? C.text; return <Svg width={size} height={size} viewBox="0 0 24 24">{icons[n].map((p, i) => ('fill' in p && p.fill ? <Path key={i} d={p.d} fill={c} /> : <Path key={i} d={p.d} stroke={c} strokeWidth={1.8} strokeLinecap="round" strokeLinejoin="round" fill="none" />))}</Svg>; };
export const Mark = ({ size = 28 }: { size?: number }) => { const C = useC(); return <Svg width={size} height={size} viewBox={mark.box}><Path d={mark.glyph} fillRule="evenodd" fill={mark.white} /><Path d={mark.water} fill={C.logo} /></Svg>; };
export const Brand = () => <View style={st.row}><Mark /><T w="wide" s={19} style={{ marginLeft: 10 }}>Mako</T></View>;

/** The remote's focus ring. Outlines ignore the corner radius on Android, so this is a border around the outside. */
const Halo = ({ r }: { r?: number }) => { const C = useC(), n = r ?? C.r(R); return <View pointerEvents="none" style={{ position: 'absolute', left: -5, top: -5, right: -5, bottom: -5, borderWidth: 3, borderColor: C.main, borderRadius: n > 90 ? 999 : n + 5 }} />; };
/** Android draws the ring itself (`Light.kt`), so it moves with the remote also while React is busy with new rows. Not in panels, which are windows of their own, and not on other systems. */
const Quick = createContext(!!light), Lit = createContext(false); light?.on();
/** Whether what the remote is on shows without React. */
export const useQuick = () => useContext(Quick);
/** Around the picture of something you can press: the ring comes here instead of around the whole of it. */
export const Ring = ({ r, children }: { r?: number; children: ReactNode }) => { const C = useC(), f = useContext(Lit), quick = useQuick(); return <View collapsable={false} nativeID={quick ? `ring;${r ?? C.r(R)}` : undefined}>{children}{f && <Halo r={r} />}</View>; };
const inks = new Map<string, string>(), ink = (c?: string) => { if (!c) return ''; let n = inks.get(c); if (n === undefined) inks.set(c, n = String(processColor(c) ?? '')); return n; };
export interface TapProps extends Omit<PressableProps, 'style' | 'children' | 'ref'> { style?: StyleProp<ViewStyle>; lit?: StyleProp<ViewStyle>; /** `in` draws it inside the edge, for things without room around them. */ ring?: boolean | 'in'; /** A second line inside the ring, where its colour is that of the background */ inner?: string; grow?: number; first?: boolean; ref?: Ref<any>; children?: ReactNode | ((focused: boolean) => ReactNode) }
/** Anything you can press. On a TV it also shows clearly when the remote is on it. What does not have to look different inside then is not drawn again: give a function as children only where it does. */
export function Tap({ ref, style, lit, ring, inner, grow = 1, first, children, onFocus, onBlur, ...p }: TapProps) {
  const [f, set] = useState(false), C = useC(), quick = useQuick(), r = ring ? Number(StyleSheet.flatten(style)?.borderRadius ?? C.r(R)) : 0, still = typeof children !== 'function';
  const on = lit && StyleSheet.flatten(lit), fill = quick && still && on && Object.keys(on).length === 1 ? on.backgroundColor as string | undefined : undefined, hears = !quick || !still || (!!on && !fill);
  return <Pressable ref={ref} nativeID={quick ? `tap;${grow};${ring ? (ring === 'in' ? 2 : 1) : 0};${r};${ink(C.main)};${ink(inner)};${ink(fill)}` : undefined} hasTVPreferredFocus={first} accessibilityRole="button" onFocus={(e) => { if (hears) set(true); onFocus?.(e); }} onBlur={(e) => { if (hears) set(false); onBlur?.(e); }} {...p}
    style={({ pressed }) => [style, f && TV && !fill && lit, f && TV && !quick && grow !== 1 && { transform: [{ scale: grow }] }, pressed && !TV && { opacity: 0.7 }]}>{still ? (quick || !TV ? children : <Lit.Provider value={f}>{children}</Lit.Provider>) : children(f && TV)}{f && TV && ring && !quick && (ring === 'in' ? <Inside r={r} inner={inner} /> : <Halo r={r} />)}</Pressable>;
}
const Inside = ({ r, inner }: { r: number; inner?: string }) => { const C = useC(), all = { position: 'absolute' as const, left: 0, top: 0, right: 0, bottom: 0 }; return <View pointerEvents="none" style={[all, { borderWidth: 3, borderColor: C.main, borderRadius: r }]}>{inner && <View style={[all, { borderWidth: 2.5, borderColor: inner, borderRadius: Math.max(0, r - 2) }]} />}</View>; };
/** For what follows the remote around, like the text and the picture above the rows. One press shows at once; while somebody holds the button it waits until they are there. */
export function useCalm() { const s = useRef({ at: 0, t: undefined as ReturnType<typeof setTimeout> | undefined }); useEffect(() => () => clearTimeout(s.current.t), []); return useCallback((fn: () => void) => { const o = s.current, n = Date.now(), quick = n - o.at < 260; o.at = n; clearTimeout(o.t); if (quick) o.t = setTimeout(fn, 180); else fn(); }, []); }
export interface BtnProps extends Omit<TapProps, 'children' | 'lit' | 'style'> { icon?: IconName; label?: string; main?: boolean; quiet?: boolean; on?: boolean; busy?: boolean; big?: boolean; /** Instead of the usual colour of the icon and words */ ink?: string; style?: StyleProp<ViewStyle> }
/** The white pill is the main action on a phone. On a TV, white means "the remote is here". */
export function Btn({ ref, icon, label, main, quiet, on, busy, big, ink: own, style, disabled, ...p }: BtnProps) {
  const C = useC(), h = big ? 48 : TV ? 38 : 44;
  return <Tap ref={ref} disabled={disabled || busy} accessibilityLabel={label} accessibilityState={{ selected: on, disabled: !!disabled }} lit={{ backgroundColor: C.main }} {...p} style={[st.row, { height: h, borderRadius: C.pill, justifyContent: 'center', gap: 8, paddingHorizontal: label ? 18 : 0, minWidth: h, backgroundColor: main && !TV ? C.main : main ? C.glassUp : quiet ? 'transparent' : C.glass, opacity: disabled ? 0.5 : 1 }, style]}>
    {(f) => { const ink = f || (main && !TV) ? C.onMain : own ?? (quiet ? C.soft : C.text); return <>{busy ? <ActivityIndicator size="small" color={ink} /> : icon && <Icon n={icon} size={18} color={on ? C.live : ink} />}{label && <T w={600} s={14.5} c={ink} numberOfLines={1}>{label}</T>}</>; }}
  </Tap>;
}
/** Chips are small to look at, not to touch. */
const CHIP = { top: 5, bottom: 5 };
export const Chip = ({ label, on, ...p }: { label: string; on: boolean } & Omit<TapProps, 'children' | 'style'>) => { const C = useC(); return <Tap scrollSnapAlign="center" hitSlop={CHIP} accessibilityState={{ selected: on }} lit={{ backgroundColor: C.main }} {...p} style={{ height: 34, paddingHorizontal: 14, borderRadius: C.pill, justifyContent: 'center', backgroundColor: on ? (TV ? C.glassUp : C.main) : 'transparent' }}>{(f) => <T w={600} s={14} c={f || (on && !TV) ? C.onMain : on ? C.text : C.soft}>{label}</T>}</Tap>; };
export const Bar = ({ at, style, color }: { at: number; style?: StyleProp<ViewStyle>; color?: string }) => { const C = useC(); return <View style={[{ height: 4, borderRadius: 9, backgroundColor: '#ffffff3a', overflow: 'hidden' }, style]}><View style={{ height: 4, borderRadius: 9, width: `${Math.max(0, Math.min(1, at)) * 100}%`, backgroundColor: color ?? C.main }} /></View>; };
/** A person: their photo, the drawing they picked, or the first letters of their name. */
export const Avatar = ({ name, hue, face, size = 34 }: Who & { size?: number }) => { const a = avatar(hue), C = useC(), uri = useApi()?.photo(face), [bad, set] = useState<string | null>(null), d = faces[face as FaceName]; return <View style={{ width: size, height: size, borderRadius: size > 90 ? C.r(size * 0.27) : 99, overflow: 'hidden', backgroundColor: a.back, alignItems: 'center', justifyContent: 'center' }}>{uri && bad !== uri ? <Image source={{ uri }} contentFit="cover" transition={120} style={StyleSheet.absoluteFill} onError={() => set(uri)} /> : d ? <Svg width={size * 0.66} height={size * 0.66} viewBox="0 0 24 24"><Path d={d[0]} fill={a.ink} />{!!d[1] && <Path d={d[1]} fill={a.back} />}</Svg> : <T w={700} s={size * 0.38} c={a.ink}>{initials(name)}</T>}</View>; };
/** The round buttons in the middle of the picture on a phone. */
export const Big = ({ n, label, go, size = 34, dim }: { n: 'back10' | 'forward30' | 'play' | 'pause'; label: string; go: () => void; size?: number; dim?: boolean }) => { const C = useC(); return <Tap onPress={go} disabled={dim} hitSlop={14} accessibilityLabel={label} style={{ width: size + 26, height: size + 26, borderRadius: C.pill, backgroundColor: '#0a0f1c66', alignItems: 'center', justifyContent: 'center', opacity: dim ? 0.35 : 1 }}><Icon n={n} size={size} /></Tap>; };
export const Spin = ({ size = 'large' }: { size?: 'small' | 'large' }) => <ActivityIndicator size={size} color="#fff" />;
export function Middle({ title, text, children, busy }: { title?: string; text?: string; children?: ReactNode; busy?: boolean }) { return <View style={st.middle}>{busy && <Late><Spin /></Late>}{title && <T w={700} s={24} center>{title}</T>}{text && <T soft center style={{ maxWidth: 420 }}>{text}</T>}{children}</View>; }
/** Quick loads should not flash a spinner. */
export function Late({ children, ms = 300 }: { children: ReactNode; ms?: number }) { const [on, set] = useState(false); useEffect(() => { const t = setTimeout(() => set(true), ms); return () => clearTimeout(t); }, []); return on ? <>{children}</> : null; }
export const Failed = ({ error, retry, children }: { error: Error; retry: () => void; children?: ReactNode }) => <Middle title="That did not load" text={error.message}><Btn label="Try again" main first onPress={retry} />{children}</Middle>;
/** The top of a page that is not a tab: the way back, its name, and what can be done here. */
export const Title = ({ name, children }: { name: string; children?: ReactNode }) => <View style={[st.row, { minHeight: TV ? 40 : 48, paddingHorizontal: PAD, gap: 14, paddingBottom: 6 }]}>{!TV && <Tap onPress={() => (router.canGoBack() ? router.back() : router.replace('/'))} hitSlop={10} accessibilityLabel="Back"><Icon n="left" size={26} /></Tap>}<T w={800} s={TV ? 24 : 28} numberOfLines={1} style={{ flex: 1 }}>{name}</T>{children}</View>;
/** Grey shapes where something is about to be, breathing slowly. All of them on a page breathe together. */
export function Bones({ children, style }: { children: ReactNode; style?: StyleProp<ViewStyle> }) {
  const [v] = useState(() => new Animated.Value(1)); useEffect(() => { const a = Animated.loop(Animated.sequence([Animated.timing(v, { toValue: 0.45, duration: 750, useNativeDriver: true }), Animated.timing(v, { toValue: 1, duration: 750, useNativeDriver: true })])); a.start(); return () => a.stop(); }, []);
  return <Late ms={120}><Animated.View accessibilityLabel="Loading" accessibilityLiveRegion="polite" pointerEvents="none" style={[{ opacity: v }, style]}>{children}</Animated.View></Late>;
}
export const Bone = ({ w, h, r = 6, style }: { w: number | `${number}%`; h: number; r?: number; style?: StyleProp<ViewStyle> }) => { const C = useC(); return <View style={[{ width: w, height: h, borderRadius: C.r(r), backgroundColor: C.lift }, style]} />; };
/** A row of cards that is on its way. */
export const BoneRail = ({ w, h }: { w: number; h: number }) => <View style={{ marginTop: TV ? 10 : 24, paddingHorizontal: PAD, gap: 14, overflow: 'hidden' }}><Bone w={150} h={18} /><View style={{ flexDirection: 'row', gap: 14 }}>{Array.from({ length: TV ? 8 : 5 }, (_, i) => <View key={i}><Bone w={w} h={h} r={R} /><Bone w={w * 0.7} h={12} style={{ marginTop: 10 }} /></View>)}</View></View>;
export const BoneRows = ({ n = 7, w = 118 }: { n?: number; w?: number }) => <Bones style={{ paddingHorizontal: PAD, paddingTop: 10, gap: 16 }}>{Array.from({ length: n }, (_, i) => <View key={i} style={[st.row, { gap: 14 }]}><Bone w={w} h={w * 0.5625} r={R} /><View style={{ gap: 9 }}><Bone w={150 + (i % 3) * 24} h={14} /><Bone w={96} h={11} /></View></View>)}</Bones>;

/** A picture the server still had to make can come too late the first time, so it is asked for again. */
export function Pic({ src, w, onError, ...p }: { src: string; w: number } & Omit<ImageProps, 'source' | 'src'>) { const api = useApi(), [n, again] = useState(0), bad = useRef(false), t = useRef<ReturnType<typeof setTimeout>>(undefined), own = src.startsWith('file:'), uri = own ? src : src.startsWith('logo:') ? api.logo(src.slice(5)) : api.image(src, w); useEffect(() => { again(0); bad.current = false; return () => clearTimeout(t.current); }, [src]); useEffect(() => api.onMove(() => { if (bad.current) { bad.current = false; again((x) => x + 1); } }), [api]); return <Image key={n} onError={(e) => { bad.current = true; onError?.(e); if (!onError && n < 2) { clearTimeout(t.current); t.current = setTimeout(() => again(n + 1), 2500); } }} source={own ? { uri } : { uri, headers: api.headers, cacheKey: `${w}:${src}` }} contentFit="cover" transition={180} recyclingKey={src} {...p} />; }
/** Artwork with a typographic stand-in underneath, so a missing poster still looks designed. */
export function Art({ title, src, wide, square, width, children, radius }: { title: string; src: string | null; wide?: boolean; /** The cover of an album */ square?: boolean; width: number; children?: ReactNode; radius?: number }) {
  const p = posterColors(title), C = useC(), long = Math.max(...title.split(/\s+/).map((x) => x.length)), size = width * (wide ? 0.09 : Math.min(17, 108 / Math.max(long, 6), 60 / Math.sqrt(title.length)) / 100), [bad, setBad] = useState<string | null>(null), bare = !src || bad === src || (src.startsWith('frame:') && !wide);
  return <View style={{ width, height: square ? width : wide ? width * 0.5625 : width * 1.5, borderRadius: C.r(radius ?? R), overflow: 'hidden', backgroundColor: C.raise }}>
    {bare ? <LinearGradient colors={[p.from, p.to]} style={[StyleSheet.absoluteFill, { justifyContent: 'flex-end', padding: width * 0.09, paddingBottom: Math.max(18, width * 0.09) }]}><T w="wide" s={size} c={p.ink} style={{ letterSpacing: -size * 0.03, lineHeight: size * 1.02 }}>{title}</T></LinearGradient> : <Pic src={src!} w={square ? (width > 200 ? 780 : width > 70 ? 400 : 200) : wide ? 480 : 400} style={StyleSheet.absoluteFill} onError={() => setBad(src)} />}
    {children}
  </View>;
}
export function PosterMarks({ c }: { c: Card }) {
  const C = useC();
  return <>{c.watched ? <View style={[st.badge, { borderRadius: C.pill, backgroundColor: '#0d1424d8' }]}><Icon n="check" size={14} /></View> : c.kind === 'show' && c.left > 0 ? <View style={[st.badge, { borderRadius: C.pill, backgroundColor: C.main }]}><T w={700} s={12} c={C.onMain}>{c.left}</T></View> : null}{c.progress ? <Bar at={c.progress} style={st.under} /> : null}</>;
}
export function Logo({ id, name, has, w = 54 }: { id: string; name: string; has: boolean; w?: number }) { const [bad, set] = useState<string | null>(null), C = useC(); return <View style={{ width: w, height: w * 0.645, borderRadius: C.r(7), overflow: 'hidden', backgroundColor: C.glass, alignItems: 'center', justifyContent: 'center' }}>{has && bad !== id ? <Pic src={`logo:${id}`} w={248} style={StyleSheet.absoluteFill} onError={() => set(id)} transition={0} /> : <T w={700} s={w * 0.24} soft>{initials(name)}</T>}</View>; }

export function Input({ ref, label, style, ...p }: Omit<TextInputProps, 'ref'> & { label?: string; ref?: Ref<any> }) {
  const C = useC(), [f, set] = useState(false);
  return <View style={{ gap: 6, alignSelf: 'stretch' }}>{label && <T w={600} s={14}>{label}</T>}<TextInput ref={ref} placeholderTextColor={C.soft} selectionColor={C.text} accessibilityLabel={label} onFocus={() => set(true)} onBlur={() => set(false)} {...p} style={[{ height: 46, borderRadius: C.r(R), paddingHorizontal: 14, backgroundColor: '#ffffff16', color: C.text, fontFamily: 'Archivo-400', fontSize: 16, borderWidth: 2, borderColor: f ? C.text : 'transparent' }, style]} /></View>;
}
/** How much of the screen the keyboard covers. A sheet lies in a window of its own, which does not make room for it. */
function useKeys(on: boolean) { const [h, set] = useState(0); useEffect(() => { if (!on) return; const a = Keyboard.addListener('keyboardDidShow', (e) => set(e.endCoordinates.height)), b = Keyboard.addListener('keyboardDidHide', () => set(0)); return () => { a.remove(); b.remove(); set(0); }; }, [on]); return h; }
/** How much of the bottom of a page lies under the small music player. Pages find it in their safe area. */
export const Floor = createContext(0);
/** A panel over the screen: from below on a phone, from the side on a TV. */
export function Sheet({ title, onClose, children, open = true, back, wide, aim }: { title?: string; onClose: () => void; children: ReactNode; open?: boolean; /** For a second page: goes to the first one instead of closing */ back?: () => void; /** More room, for pictures */ wide?: boolean; /** How far down it opens */ aim?: number }) {
  const page = useRef<ComponentRef<typeof ScrollView>>(null); useEffect(() => { if (open && aim !== undefined && !TV) page.current?.scrollTo({ y: aim, animated: false }); }, [open, aim]);
  const C = useC(), safe = useSafeAreaInsets(), floor = useContext(Floor), { height, width } = useWindowDimensions(), side = TV || width > height, keys = useKeys(open && !TV);
  return <Quick.Provider value={false}><Modal visible={open} transparent animationType="fade" onRequestClose={back ?? onClose} statusBarTranslucent navigationBarTranslucent supportedOrientations={['portrait', 'landscape']}>
    <Pressable focusable={false} isTVSelectable={false} style={{ flex: 1, backgroundColor: '#060a14a8', justifyContent: 'flex-end', alignItems: side ? 'flex-end' : 'stretch', paddingBottom: keys }} onPress={onClose}>
      <TVFocusGuideView autoFocus trapFocusUp trapFocusDown trapFocusLeft trapFocusRight style={[{ backgroundColor: C.raise, overflow: 'hidden' }, side ? { width: wide ? 420 : 340, height: height - keys, borderTopLeftRadius: C.r(18), borderBottomLeftRadius: C.r(18), paddingVertical: TV ? 24 : safe.top } : { borderTopLeftRadius: C.r(20), borderTopRightRadius: C.r(20), maxHeight: keys ? height - keys - safe.top - 20 : height * 0.8, paddingBottom: keys ? 8 : safe.bottom - floor + 8 }]}>
        <Pressable focusable={false} isTVSelectable={false} style={side ? { flex: 1 } : { flexShrink: 1 }}>{title && <View style={[st.row, { paddingHorizontal: 22, paddingTop: 20, paddingBottom: 8, gap: 12 }]}>{back && !TV && <Tap onPress={back} hitSlop={12} accessibilityLabel="Back"><Icon n="left" size={22} /></Tap>}<T w={700} s={20} numberOfLines={2} style={{ flex: 1 }}>{title}</T></View>}<ScrollView ref={page} key={title} {...STEPS} keyboardShouldPersistTaps="handled" contentContainerStyle={{ padding: 12, gap: 2 }}>{children}</ScrollView></Pressable>
      </TVFocusGuideView>
    </Pressable>
  </Modal></Quick.Provider>;
}
export function Line({ icon, label, hint, on, ...p }: { icon?: IconName; label: string; hint?: string; on?: boolean } & Omit<TapProps, 'children' | 'style'>) { const C = useC(); return <Tap scrollSnapAlign="center" lit={{ backgroundColor: C.main }} accessibilityState={{ selected: on }} {...p} style={[st.row, { minHeight: 46, paddingHorizontal: 12, paddingVertical: 9, borderRadius: C.r(10), gap: 13 }]}>{(f) => <>{icon && <Icon n={icon} size={20} color={f ? C.onMain : C.soft} />}<View style={{ flex: 1 }}><T w={on ? 700 : 500} s={15.5} c={f ? C.onMain : C.text}>{label}</T>{hint && <T s={13} c={f ? C.lift : C.soft}>{hint}</T>}</View>{on && <Icon n="check" size={18} color={f ? C.onMain : C.text} />}</>}</Tap>; }
/** How many things wait for you. */
export const Count = ({ n }: { n: number }) => { const C = useC(); return <View style={{ minWidth: 18, height: 18, borderRadius: C.pill, paddingHorizontal: 5, backgroundColor: C.live, alignItems: 'center', justifyContent: 'center' }}><T w={700} s={11} c={C.onLive} maxFontSizeMultiplier={1}>{n}</T></View>; };
export const Group = ({ title }: { title: string }) => <T w={600} s={13} soft style={{ paddingHorizontal: 12, paddingTop: 14, paddingBottom: 4 }}>{title}</T>;

interface Offer { label: string; run: () => void }
let show: ((t: string, ms?: number, offer?: Offer) => void) | null = null;
/** `offer` is a button next to the words, for fingers only. */
export const toast = (t: string, ms?: number, offer?: Offer) => show?.(t, ms, offer);
export const attempt = (p: Promise<unknown>, ok?: string) => void p.then(() => ok && toast(ok), (e: Error) => toast(e.message));
export function Toasts() { const [t, set] = useState(''), [offer, setOffer] = useState<Offer>(), C = useC(), safe = useSafeAreaInsets(), timer = useRef<ReturnType<typeof setTimeout>>(undefined); useEffect(() => { show = (x, ms = 3500, o) => { set(x); setOffer(o); clearTimeout(timer.current); timer.current = setTimeout(() => set(''), ms); }; return () => { show = null; }; }, []); return t ? <View collapsable={false} pointerEvents={offer ? 'box-none' : 'none'} style={{ position: 'absolute', left: 16, right: 16, bottom: safe.bottom + (TV ? 28 : 84), alignItems: 'center' }}><View style={[st.row, { backgroundColor: C.text, borderRadius: C.r(12), paddingHorizontal: 18, paddingVertical: 12, maxWidth: 460, gap: 16 }]} accessibilityLiveRegion="polite"><T w={600} s={14.5} c={C.onMain} style={{ flexShrink: 1 }}>{t}</T>{offer && <Tap hitSlop={12} onPress={() => { set(''); offer.run(); }}><T w={800} s={14.5} c={C.onMain}>{offer.label}</T></Tap>}</View></View> : null; }
export const st = StyleSheet.create({
  row: { flexDirection: 'row', alignItems: 'center' }, middle: { flex: 1, alignItems: 'center', justifyContent: 'center', gap: 14, padding: 24 },
  badge: { position: 'absolute', top: 6, right: 6, minWidth: 23, height: 23, borderRadius: 99, paddingHorizontal: 4.5, alignItems: 'center', justifyContent: 'center' }, under: { position: 'absolute', left: 8, right: 8, bottom: 8, backgroundColor: '#00000088' },
});
