/** The little of it that the guide uses. The browser moves things by itself, which stays smooth on slow TVs. */
import { useEffect, useLayoutEffect, useRef, useState, type ComponentType } from 'react';
import { View as Plain } from 'react-native-web';

const Box = Plain as unknown as ComponentType<Record<string, unknown>>;
interface Way { to: number; ms: number }
export interface SharedValue<T> { value: T }
class Shared { private n: number; ms = 0; heard = new Set<() => void>(); constructor(n: number) { this.n = n; } get value(): number { reading?.add(this); return this.n; } set value(v: number | Way) { const w = typeof v === 'number' ? { to: v, ms: 0 } : v; if (w.to === this.n) return; this.n = w.to; this.ms = w.ms; for (const f of this.heard) f(); } }
let reading: Set<Shared> | null = null;
const read = <T,>(f: () => T): [T, Set<Shared>] => { const s = (reading = new Set<Shared>()); try { return [f(), s]; } finally { reading = null; } };
export const useSharedValue = (n: number) => useState(() => new Shared(n))[0];
export const withTiming = (to: number, { duration = 200 } = {}): Way => ({ to, ms: duration });
export const withDecay = (_: unknown, then?: () => void): Way => { then?.(); return { to: 0, ms: 0 }; };
export const cancelAnimation = () => {};
export function useAnimatedReaction(what: () => number, then: (n: number, old: number | null) => void) {
  const f = useRef(then); f.current = then; useEffect(() => { let old: number | null = null; const [, all] = read(what), run = () => { const n = what(), o = old; old = n; f.current(n, o); }; run(); for (const s of all) s.heard.add(run); return () => { for (const s of all) s.heard.delete(run); }; }, []);
}
type Moving = { run: () => { transform: { translateX: number }[] } };
export const useAnimatedStyle = (run: Moving['run']) => useState<Moving>(() => ({ run }))[0];
function View({ style, ...p }: { style?: unknown }) {
  const el = useRef<HTMLElement>(null), all = [style].flat(3) as (Moving | object)[], own = all.find((s): s is Moving => !!s && 'run' in s);
  useLayoutEffect(() => { if (!own) return; const [, l] = read(own.run), put = () => { const e = el.current; if (!e) return; const ms = Math.max(0, ...[...l].map((s) => s.ms)); e.style.transition = ms ? `transform ${ms}ms cubic-bezier(.2,.7,.3,1)` : 'none'; e.style.transform = `translateX(${own.run().transform[0].translateX}px)`; }; const was = [...l].map((s) => s.ms); for (const s of l) s.ms = 0; put(); [...l].forEach((s, i) => { s.ms = was[i]; }); for (const s of l) s.heard.add(put); return () => { for (const s of l) s.heard.delete(put); }; }, [own]);
  return <Box {...p} ref={el} style={all.filter((s) => s !== own)} />;
}
export default { View };
