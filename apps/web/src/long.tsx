import { useImperativeHandle, useLayoutEffect, useRef, useState, type CSSProperties, type Ref } from 'react';
import { flushSync } from 'react-dom';

/** How to get around in a long list, for the letters next to it. */
export interface Ways { /** The last one in the top row on the screen */ top(): number; go(i: number): void }
interface Size { wide: number; cols: number; high: number; /** What the list needs besides its rows */ rest: number; /** and how much of that comes before the first */ lead: number }
/** What was measured last, so that going back finds a page as long as it was. */
const known = new Map<string, Size>(); const AHEAD = 900;

/** Draws only the part of a long list that is near the screen, in a box as tall as all of it. `box` and `list` go around and on the list. */
export function useNear(name: string, count: number, on = true, ways?: Ref<Ways>) {
  const box = useRef<HTMLDivElement>(null), list = useRef<HTMLElement>(null), [size, setSize] = useState<Size | null>(() => { const k = known.get(name); return k?.wide === innerWidth ? k : null; }), all = !on || count <= 60;
  const [range, setRange] = useState<[number, number]>([0, 60]), a = all ? 0 : Math.min(range[0], Math.max(0, count - 1)), b = all ? count : Math.min(count, range[1]);
  const now = useRef({ size, a, b, count }), /** What is at the top of the screen, and which part of its row is above it */ place = useRef<[number, number] | null>(null); now.current = { size, a, b, count };
  const look = (/** Not while React is drawing: it does the same by itself then. */ early = false) => {
    const { size: s, a, b, count } = now.current, e = box.current; if (!s || !e) return;
    const top = -e.getBoundingClientRect().top, row = (y: number) => Math.floor(y / s.high); place.current = top > s.high / 2 ? [row(top) * s.cols, top / s.high - row(top)] : null; const first = Math.max(0, row(top - AHEAD) & ~1) * s.cols, last = Math.min(count, ((row(top + innerHeight + AHEAD) | 1) + 1) * s.cols); if (first === a && last === b) return;
    const bare = Math.max(0, row(top)) * s.cols < a || Math.min(count, (row(top + innerHeight) + 1) * s.cols) > b, set = () => setRange([Math.min(first, Math.max(0, count - 1)), Math.max(last, first + s.cols)]);
    // After a jump there would be nothing on the screen for a moment.
    if (bare && !early) flushSync(set); else set();
  };
  useLayoutEffect(() => {
    if (all) return; const e = list.current!, wrap = box.current!;
    const measure = (keep?: [number, number] | null) => {
      const l = e.children, cols = getComputedStyle(e).gridTemplateColumns.split(' ').length; if (l.length <= cols) return;
      const y = (i: number) => l[i].getBoundingClientRect().top, rows = Math.ceil(l.length / cols), far = Math.floor((l.length - 1) / cols), high = (y(far * cols) - y(0)) / far; if (!(high > 1)) return;
      const n = { wide: innerWidth, cols, high, rest: e.offsetHeight - rows * high, lead: y(0) - e.getBoundingClientRect().top }, o = now.current.size; known.set(name, n); if (o && o.cols === cols && Math.abs(o.high - high) < 0.01 && Math.abs(o.rest - n.rest) < 1) return; now.current.size = n; if (!keep || !o) { setSize(n); return; }
      // Another width gives other rows. What was at the top stays there.
      flushSync(() => setSize(n)); scrollTo(0, scrollY + wrap.getBoundingClientRect().top + (Math.floor(keep[0] / cols) + keep[1]) * high);
    };
    measure(); let raf = 0; const roll = () => look(), sized = new ResizeObserver(() => { const keep = place.current; cancelAnimationFrame(raf); raf = requestAnimationFrame(() => { measure(keep); look(); }); }); sized.observe(wrap);
    addEventListener('scroll', roll, { passive: true }); return () => { cancelAnimationFrame(raf); sized.disconnect(); removeEventListener('scroll', roll); };
  }, [all, name]);
  useLayoutEffect(() => { if (!all) look(true); }, [all, count, size]);
  const node = (i: number) => (list.current?.children[i - now.current.a] as HTMLElement | undefined);
  useImperativeHandle(ways, () => ({
    top() { const e = box.current, s = now.current.size ?? known.get(name); if (!e || !s) return 0; return Math.max(0, Math.floor((90 - e.getBoundingClientRect().top + s.high * 0.1) / s.high)) * s.cols + s.cols - 1; },
    go(i) { const e = box.current, s = now.current.size; if (!e) return; if (!s || all) { node(i)?.scrollIntoView({ block: 'start' }); return; } scrollTo(0, scrollY + e.getBoundingClientRect().top + Math.floor(i / s.cols) * s.high + s.lead - 76); },
  }));
  const rows = size ? Math.ceil(count / size.cols) : 0;
  return { box, list, from: a, to: b, tall: (all || !size ? undefined : { height: rows * size.high + size.rest }) as CSSProperties | undefined, shift: (all || !size || !a ? undefined : { translate: `0 ${(a / size.cols) * size.high}px` }) as CSSProperties | undefined };
}
/** A place in a list whose poster is still on its way. It is exactly as tall as one that is there. */
export const Blank = ({ square }: { square?: boolean }) => <span className="card" aria-hidden="true"><span className={`art ${square ? 's' : 'p'}`} /><b>{'\u00a0'}</b><small>{'\u00a0'}</small></span>;
