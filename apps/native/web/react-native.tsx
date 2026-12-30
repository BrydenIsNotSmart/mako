/** React Native for a TV with a browser: what react-native-web has, plus what react-native-tvos adds for a remote. */
import { createElement, useEffect, useLayoutEffect, useMemo, useRef, useState, useSyncExternalStore, type ReactNode, type Ref } from 'react';
import { createPortal } from 'react-dom';
import * as Real from 'react-native-web';
import { aims, go, listen, onBack, panels, presses } from './focus.ts';

export * from 'react-native-web';
/** It takes more than the types say, which are those of phones. */
const Web = Real as unknown as Record<string, any>;
/** Every screen is drawn for a TV of 960 points across, and enlarged by the page as a whole. */
const WIDE = 960;
const grow = () => { const z = innerWidth / WIDE; document.documentElement.style.setProperty('--zoom', String(z)); return { width: WIDE, height: Math.round(innerHeight / z), scale: z, fontScale: 1 }; };
let size = grow(); const heard = new Set<() => void>(); addEventListener('resize', () => { size = grow(); for (const f of heard) f(); });
export const useWindowDimensions = () => useSyncExternalStore((f) => { heard.add(f); return () => { heard.delete(f); }; }, () => size);
export const Platform = { ...Web.Platform, OS: 'web', isTV: true, select: (o: Record<string, unknown>) => o.web ?? o.default };
export const BackHandler = { exitApp() {}, addEventListener: (_: string, f: () => boolean) => onBack(f) };
export const useTVEventHandler = (f: (e: { eventType: string; eventKeyAction: number }) => void) => { useEffect(() => listen(f), [f]); };
export const Keyboard = { addListener: () => ({ remove() {} }), dismiss() { (document.activeElement as HTMLElement | null)?.blur(); } };
export const AppRegistry = Web.AppRegistry, KeyboardAvoidingView = Web.View;

type Props = Record<string, any>;
const set = (ref: Ref<any> | undefined, n: unknown) => { if (typeof ref === 'function') return ref(n); if (ref) ref.current = n; };
/** One ref for the page's own use and for whoever asked for it. */
function useBoth(ref: Ref<any> | undefined) { const own = useRef<HTMLElement | null>(null), theirs = useRef(ref), node = useRef(own.current); if (theirs.current !== ref) { if (typeof theirs.current !== 'function' || typeof ref !== 'function') set(theirs.current, null); theirs.current = ref; if (own.current && typeof ref !== 'function') set(ref, own.current); } const [both] = useState(() => (n: HTMLElement | null) => { own.current = node.current = n; set(theirs.current, n); }); return [own, both] as const; }
const snaps = ({ scrollSnapAlign, scrollSnapOffset }: Props) => ({ ...(scrollSnapAlign && { snap: scrollSnapAlign }), ...(scrollSnapOffset && { off: scrollSnapOffset }) });

export function Pressable({ ref, style, children, onPress, onLongPress, onFocus, onBlur, disabled, focusable, isTVSelectable, hasTVPreferredFocus: first, dataSet, hitSlop: _h, scrollSnapAlign, scrollSnapOffset, ...p }: Props) {
  const [own, both] = useBoth(ref), live = useRef({ onPress, onLongPress }), able = !disabled && focusable !== false && isTVSelectable !== false; live.current = { onPress, onLongPress };
  useLayoutEffect(() => { const e = own.current; if (e) presses.set(e, { press: () => live.current.onPress?.(), ...(onLongPress && { hold: () => live.current.onLongPress?.() }) }); }, [!onLongPress]);
  // A page that is still sliding in, or behind another one, cannot take the remote yet.
  useEffect(() => { if (!first || !able) return; let n = 0, t: ReturnType<typeof setTimeout>; const ask = () => { if (own.current && !go(own.current) && n++ < 6) t = setTimeout(ask, 30); }; ask(); return () => clearTimeout(t); }, [first, able]);
  return <Web.View {...p} ref={both} tabIndex={able ? -1 : undefined} aria-disabled={disabled || undefined} dataSet={{ ...dataSet, ...snaps({ scrollSnapAlign, scrollSnapOffset }), ...(able && { tap: '' }) }}
    onFocus={(e: Props) => { if (e.target === e.currentTarget) onFocus?.(e); }} onBlur={(e: Props) => { if (e.target === e.currentTarget) onBlur?.(e); }}
    onClick={(e: Props) => { e.stopPropagation(); if (!disabled) live.current.onPress?.(); }}
    style={typeof style === 'function' ? style({ pressed: false, focused: false }) : style}>{typeof children === 'function' ? children({ pressed: false }) : children}</Web.View>;
}
export function TVFocusGuideView({ ref, autoFocus, destinations, trapFocusLeft, trapFocusRight, trapFocusUp, trapFocusDown, scrollSnapAlign, scrollSnapOffset, dataSet, ...p }: Props) {
  const [own, both] = useBoth(ref), to = useRef(destinations); to.current = destinations;
  useLayoutEffect(() => { if (own.current) aims.set(own.current, () => to.current ?? []); }, []);
  return <Web.View {...p} ref={both} dataSet={{ ...dataSet, ...snaps({ scrollSnapAlign, scrollSnapOffset }), guide: `${autoFocus || destinations ? 'a' : ''}${trapFocusLeft ? 'l' : ''}${trapFocusRight ? 'r' : ''}${trapFocusUp ? 'u' : ''}${trapFocusDown ? 'd' : ''}` }} />;
}
/** Only a View somebody scrolls to needs more than react-native-web's own. */
export function View(p: Props) { return p.scrollSnapAlign ? <Web.View {...p} dataSet={{ ...p.dataSet, ...snaps(p) }} /> : <Web.View {...p} />; }
const still = (p: Props) => ({ ...p.dataSet, ...(p.snapToInterval && { every: p.snapToInterval }), ...(p.snapToItemPadding && { pad: p.snapToItemPadding }), ...(p.scrollAnimationEnabled === false && { still: '' }) });
// Their snapping would fight with the remote's.
const calm = ({ snapToAlignment: _a, snapToInterval: _i, snapToOffsets: _o, snapToItemPadding: _p, scrollAnimationDuration: _d, scrollAnimationEasing: _e, scrollAnimationEnabled: _n, ...p }: Props) => p;
export const ScrollView = (p: Props) => <Web.ScrollView {...calm(p)} dataSet={still(p)} />;
export const FlatList = (p: Props) => <Web.FlatList {...calm(p)} dataSet={still(p)} />;
export const Animated = Web.Animated;
/** A browser makes one space of many on a single line, but the facts below a title are kept apart by them. */
const apart = (c: ReactNode): ReactNode => (typeof c === 'string' ? c.replace(/ {2,}/g, (x) => '\u00a0'.repeat(x.length)) : Array.isArray(c) ? c.map(apart) : c);
export const Text = ({ children, maxFontSizeMultiplier: _m, ...p }: Props) => createElement(Web.Text, p, ...(p.numberOfLines === 1 ? [apart(children)] : [children]).flatMap((c) => (Array.isArray(c) ? c : [c])));

/** A field is walked past like a button. OK opens it, and with it the TV's keyboard. */
export function TextInput({ ref, autoFocus, onSubmitEditing, onFocus, onBlur, hasTVPreferredFocus: _t, ...p }: Props) {
  const [own, both] = useBoth(ref), done = useRef(onSubmitEditing); done.current = onSubmitEditing;
  useLayoutEffect(() => {
    const e = own.current as HTMLInputElement | null; if (!e) return; e.dataset.tap = ''; e.readOnly = true;
    const open = () => { e.blur(); e.readOnly = false; e.focus({ preventScroll: true }); go(e); }, close = () => { e.readOnly = true; }, end = () => { close(); done.current?.({ nativeEvent: { text: e.value } }); };
    presses.set(e, { press: open }); e.addEventListener('blur', close); e.addEventListener('click', open); e.addEventListener('done', end); if (autoFocus) setTimeout(open, 60);
    const focus = e.focus.bind(e); let own_ = false; e.focus = (o) => { if (o || own_) { focus(o); return; } own_ = true; open(); own_ = false; };
    return () => { e.removeEventListener('blur', close); e.removeEventListener('click', open); e.removeEventListener('done', end); };
  }, []);
  return <Web.TextInput {...p} ref={both} onFocus={onFocus} onBlur={onBlur} />;
}
/** A panel above everything, which keeps the remote until it is closed. */
export function Modal({ visible = true, onRequestClose, children }: { visible?: boolean; onRequestClose?: () => void; children?: ReactNode }) {
  const close = useRef(onRequestClose), el = useRef<HTMLDivElement>(null), before = useMemo(() => (visible ? (document.activeElement as HTMLElement | null) : null), [visible]); close.current = onRequestClose;
  useLayoutEffect(() => { if (!visible || !el.current) return; const p = { el: el.current, close: () => close.current?.() }; panels.push(p); return () => { panels.splice(panels.indexOf(p), 1); setTimeout(() => { if (!panels.length || panels.at(-1)!.el.contains(before)) if (document.activeElement === document.body || !document.activeElement) go(before, true); }, 0); }; }, [visible]);
  return visible ? createPortal(<div ref={el} className="panel">{children}</div>, document.getElementById('root')!) : null;
}
