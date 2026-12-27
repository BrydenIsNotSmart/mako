import { useEffect, useRef, useState, type ReactNode } from 'react';
import { span } from '@mako/core';

/** Checked for colour blindness and contrast on the page's dark blue. A kind keeps its colour everywhere. */
export const KINDS = [['movie', 'Movies', '#338ced'], ['episode', 'TV shows', '#e76624'], ['channel', 'Live TV', '#00a888'], ['recording', 'Recordings', '#d28e05']] as const;
const LINE = '#338ced';
export function useWidth() { const ref = useRef<HTMLDivElement>(null), [w, set] = useState(0); useEffect(() => { const o = new ResizeObserver(([e]) => set(e.contentRect.width)); o.observe(ref.current!); return () => o.disconnect(); }, []); return [ref, w] as const; }
/** The box that follows the pointer. It stays inside the chart. */
const Tip = ({ x, w, children }: { x: number; w: number; children: ReactNode }) => <div className="chart-tip" style={x > w / 2 ? { right: w - x + 12 } : { left: x + 12 }}>{children}</div>;
export const AsTable = ({ head, rows }: { head: string[]; rows: (string | number)[][] }) => <details className="as-table"><summary>Show as a table</summary><div><table><thead><tr>{head.map((h) => <th key={h}>{h}</th>)}</tr></thead><tbody>{rows.map((r, i) => <tr key={i}>{r.map((c, j) => <td key={j}>{c}</td>)}</tr>)}</tbody></table></div></details>;
/** A round number at or above the largest value, that splits evenly in two. */
function nice(max: number) { if (max <= 0) return 1; const p = 10 ** Math.floor(Math.log10(max)); return [1, 2, 4, 6, 8, 10].map((n) => n * p).find((n) => n >= max)!; }

/** One measure over the last half hour. */
export function Trend({ title, points, top, show }: { title: string; points: [t: number, v: number][]; top?: number; show: (v: number) => string }) {
  const [ref, w] = useWidth(), [at, setAt] = useState<number | null>(null), H = 84, max = top ?? nice(Math.max(...points.map((p) => p[1]), 0)), t0 = points[0]?.[0] ?? 0, t1 = points.at(-1)?.[0] ?? 1;
  const x = (t: number) => ((t - t0) / Math.max(1, t1 - t0)) * w, y = (v: number) => H - (Math.min(v, max) / max) * (H - 4), d = points.map((p, i) => `${i ? 'L' : 'M'}${x(p[0]).toFixed(1)} ${y(p[1]).toFixed(1)}`).join(''), last = points.at(-1), hit = at === null ? null : points[at];
  const near = (px: number) => { let b = 0; points.forEach((p, i) => { if (Math.abs(x(p[0]) - px) < Math.abs(x(points[b][0]) - px)) b = i; }); setAt(b); };
  const step = (e: React.KeyboardEvent) => { const m = e.key === 'ArrowLeft' ? -1 : e.key === 'ArrowRight' ? 1 : 0; if (m) { e.preventDefault(); setAt((a) => Math.min(points.length - 1, Math.max(0, (a ?? points.length - 1) + m))); } };
  return <figure className="panel trend"><figcaption><span>{title}</span><b>{last ? show(last[1]) : '–'}</b></figcaption>
    <div ref={ref} className="plot" style={{ height: H }} tabIndex={points.length ? 0 : -1} role="img" aria-label={`${title}, now ${last ? show(last[1]) : 'unknown'}, highest ${show(Math.max(0, ...points.map((p) => p[1])))} in the last ${span(t1 - t0)}`} onKeyDown={step} onBlur={() => setAt(null)} onPointerMove={(e) => points.length && near(e.clientX - e.currentTarget.getBoundingClientRect().left)} onPointerLeave={() => setAt(null)}>
      {w > 0 && points.length > 1 && <svg width={w} height={H} aria-hidden="true"><path d={`M0 .5H${w}M0 ${H - 0.5}H${w}`} className="grid-line" /><path d={`${d}L${w} ${H}L0 ${H}z`} fill={LINE} opacity=".12" /><path d={d} fill="none" stroke={LINE} strokeWidth="2" strokeLinejoin="round" strokeLinecap="round" />{hit && <><path d={`M${x(hit[0])} 0V${H}`} className="cross" /><circle cx={x(hit[0])} cy={y(hit[1])} r="4.5" fill={LINE} stroke="var(--raise)" strokeWidth="2" /></>}</svg>}
      {hit && <Tip x={x(hit[0])} w={w}><b>{show(hit[1])}</b><span>{new Date(hit[0] * 1000).toLocaleTimeString(undefined, { hour: 'numeric', minute: '2-digit' })}</span></Tip>}
    </div><div className="axis"><span>{points.length > 1 ? `${span(t1 - t0)} ago` : 'Collecting'}</span><span>{show(max)} at the top</span></div></figure>;
}

export interface Mark { label: string; long: string; /** Null where nothing was measured */ value: number | null; note: string }
/** One number per day or week. */
export function Bars({ title, about, marks, show, head, unit = '' }: { title: string; about?: string; marks: Mark[]; show: (v: number) => string; head: string; /** Written after the numbers on the left */ unit?: string }) {
  const [ref, w] = useWidth(), [at, setAt] = useState<number | null>(null), H = 140, L = 46, max = nice(Math.max(...marks.map((m) => m.value ?? 0), 0)), band = (w - L) / marks.length, bw = Math.max(2, Math.min(24, band - 2)), y = (v: number) => H - (v / max) * (H - 8), every = Math.ceil(marks.length / Math.max(1, Math.floor((w - L) / 64))), hit = at === null ? null : marks[at];
  return <figure className="panel"><figcaption className="split-head"><b>{title}</b>{about && <span className="soft small">{about}</span>}</figcaption>
    <div ref={ref} className="plot" style={{ height: H + 24 }} onPointerLeave={() => setAt(null)}>
      {w > 0 && <svg width={w} height={H + 24}>{[0, max / 2, max].map((v) => <g key={v}><path d={`M${L} ${Math.round(y(v)) + 0.5}H${w}`} className="grid-line" /><text x={L - 8} y={y(v) + 4} textAnchor="end">{+v.toFixed(2)}{v ? unit : ''}</text></g>)}
        {marks.map((m, i) => { const x = L + band * i + (band - bw) / 2, h = m.value ? Math.max(1.5, H - y(m.value)) : 0, r = Math.min(4, h, bw / 2); return <g key={i} tabIndex={0} role="img" aria-label={`${m.long}: ${m.value === null ? 'too little watched' : show(m.value)}`} onPointerEnter={() => setAt(i)} onFocus={() => setAt(i)} onBlur={() => setAt(null)} opacity={at === null || at === i ? 1 : 0.45}>
          <rect x={L + band * i} y={0} width={band} height={H + 24} fill="transparent" />{h > 0 && <path fill={LINE} d={`M${x} ${H}v${-(h - r)}a${r} ${r} 0 0 1 ${r} ${-r}h${bw - 2 * r}a${r} ${r} 0 0 1 ${r} ${r}v${h - r}z`} />}
          {i % every === 0 && <text x={L + band * i + band / 2} y={H + 18} textAnchor="middle">{m.label}</text>}</g>; })}</svg>}
      {hit && <Tip x={L + band * (at! + 0.5)} w={w}><b>{hit.value === null ? 'Too little watched' : show(hit.value)}</b><span>{hit.long}</span>{hit.value !== null && <p>{hit.note}</p>}</Tip>}
    </div><AsTable head={['When', head, 'Plays']} rows={marks.filter((m) => m.value !== null).map((m) => [m.long, show(m.value!), m.note])} /></figure>;
}

export interface Slot { label: string; long: string; secs: Record<string, number> }
/** Watch time per day, or per week on long ranges, split by what it was. */
export function Stack({ slots }: { slots: Slot[] }) {
  const [ref, w] = useWidth(), [at, setAt] = useState<number | null>(null), H = 200, L = 40, sum = (s: Slot) => KINDS.reduce((n, [k]) => n + (s.secs[k] ?? 0), 0);
  const top = Math.max(...slots.map(sum), 0) / 3600, max = top < 1 ? 1 : nice(top), used = KINDS.filter(([k]) => slots.some((s) => s.secs[k])), band = (w - L) / slots.length, bw = Math.max(2, Math.min(24, band - 2)), y = (h: number) => H - (h / max) * (H - 8), every = Math.ceil(slots.length / Math.max(1, Math.floor((w - L) / 64)));
  const hit = at === null ? null : slots[at], hours = (s: number) => (s < 60 ? '0 min' : span(s));
  return <figure className="panel"><figcaption className="split-head"><b>Watch time per {slots.length > 40 && slots.length < 60 ? 'week' : 'day'}</b>{used.length > 1 && <ul className="legend">{used.map(([k, n, c]) => <li key={k}><i style={{ background: c }} />{n}</li>)}</ul>}</figcaption>
    <div ref={ref} className="plot" style={{ height: H + 24 }} onPointerLeave={() => setAt(null)}>
      {w > 0 && <svg width={w} height={H + 24}>{[0, max / 2, max].map((v) => <g key={v}><path d={`M${L} ${Math.round(y(v)) + 0.5}H${w}`} className="grid-line" /><text x={L - 8} y={y(v) + 4} textAnchor="end">{v ? `${+v.toFixed(1)} h` : '0'}</text></g>)}
        {slots.map((s, i) => { const x = L + band * i + (band - bw) / 2, parts = KINDS.filter(([k]) => (s.secs[k] ?? 0) > 0); let up = 0; return <g key={i} tabIndex={0} role="img" aria-label={`${s.long}: ${hours(sum(s))}`} onPointerEnter={() => setAt(i)} onFocus={() => setAt(i)} onBlur={() => setAt(null)} opacity={at === null || at === i ? 1 : 0.45}>
          <rect x={L + band * i} y={0} width={band} height={H + 24} fill="transparent" />
          {parts.map(([k, , c], j) => { const a = y(up / 3600), b = y((up += s.secs[k]) / 3600), last = j === parts.length - 1, h = Math.max(1.5, a - b - (last ? 0 : 2)), r = last ? Math.min(4, h, bw / 2) : 0; return <path key={k} fill={c} d={`M${x} ${a}v${-(h - r)}a${r} ${r} 0 0 1 ${r} ${-r}h${bw - 2 * r}a${r} ${r} 0 0 1 ${r} ${r}v${h - r}z`} />; })}
          {i % every === 0 && <text x={L + band * i + band / 2} y={H + 18} textAnchor="middle">{s.label}</text>}</g>; })}</svg>}
      {hit && <Tip x={L + band * (at! + 0.5)} w={w}><b>{hours(sum(hit))}</b><span>{hit.long}</span>{used.length > 1 && KINDS.filter(([k]) => hit.secs[k]).map(([k, n, c]) => <p key={k}><i style={{ background: c }} /><b>{hours(hit.secs[k])}</b> {n}</p>)}</Tip>}
    </div><AsTable head={['When', ...used.map((u) => u[1]), 'Total']} rows={slots.filter(sum).map((s) => [s.long, ...used.map(([k]) => hours(s.secs[k] ?? 0)), hours(sum(s))])} /></figure>;
}

const DAYS = [1, 2, 3, 4, 5, 6, 0].map((d) => [d, new Date(2024, 0, 7 + d).toLocaleDateString(undefined, { weekday: 'short' }), new Date(2024, 0, 7 + d).toLocaleDateString(undefined, { weekday: 'long' })] as const);
const hourName = (h: number) => new Date(2024, 0, 1, h).toLocaleTimeString(undefined, { hour: 'numeric' });
/** When in the week people press play. One hue: more light is more time. */
export function Week({ hours }: { hours: [number, number, number][] }) {
  const at = new Map(hours.map(([d, h, s]) => [d * 24 + h, s])), max = Math.max(...hours.map((h) => h[2]), 1), [hit, setHit] = useState<{ d: string; h: number; s: number; x: number; y: number } | null>(null), box = useRef<HTMLDivElement>(null);
  const fill = (s: number) => (s ? `color-mix(in oklab, #7db9ff ${Math.round(18 + 82 * Math.sqrt(s / max))}%, #16294d)` : 'oklch(1 0 0 / .045)');
  const on = (e: { currentTarget: HTMLElement }, d: string, h: number, s: number) => { const c = e.currentTarget.getBoundingClientRect(), b = box.current!.getBoundingClientRect(); setHit({ d, h, s, x: c.left - b.left + c.width / 2, y: c.top - b.top }); };
  return <figure className="panel"><figcaption className="split-head"><b>When people watch</b><span className="scale">Less {[0, 0.05, 0.3, 0.65, 1].map((x) => <i key={x} style={{ background: fill(x * max) }} />)} More</span></figcaption>
    <div ref={box} className="week" onPointerLeave={() => setHit(null)}>{DAYS.map(([d, short, long]) => <div key={d}><span>{short}</span>{Array.from({ length: 24 }, (_, h) => { const s = at.get(d * 24 + h) ?? 0; return <button key={h} tabIndex={s ? 0 : -1} style={{ background: fill(s) }} aria-label={`${long}, ${hourName(h)}: ${s ? span(s) : 'nothing'}`} onPointerEnter={(e) => on(e, long, h, s)} onFocus={(e) => on(e, long, h, s)} onBlur={() => setHit(null)} />; })}</div>)}
      <div className="hours"><span />{Array.from({ length: 24 }, (_, h) => <span key={h}>{h % 6 === 0 ? hourName(h) : ''}</span>)}</div>
      {hit && <div style={{ position: 'absolute', top: hit.y, left: 0, right: 0 }}><Tip x={hit.x} w={box.current?.clientWidth ?? 0}><b>{hit.s ? span(hit.s) : 'Nothing'}</b><span>{hit.d}, {hourName(hit.h)} to {hourName((hit.h + 1) % 24)}</span></Tip></div>}</div>
    <AsTable head={['Day', 'Hour', 'Watched']} rows={DAYS.flatMap(([d, , long]) => Array.from({ length: 24 }, (_, h) => [long, hourName(h), at.get(d * 24 + h) ?? 0] as const).filter((r) => r[2]).map((r) => [r[0], r[1], span(r[2])]))} /></figure>;
}

export interface Rank { key: string | number; name: string; note?: string; value: number; text: string; pic?: ReactNode }
/** Most to least. The bar is only there to compare: the number is written out. */
export const Ranked = ({ title, items, none }: { title: string; items: Rank[]; none: string }) => { const max = Math.max(...items.map((i) => i.value)) || 1; return <section className="panel ranked"><h2>{title}</h2>{items.length ? <ol>{items.map((i) => <li key={i.key}>{i.pic}<div className="grow"><div className="rank-line"><b className="cut">{i.name}</b><span>{i.text}</span></div><i style={{ width: `${Math.max(1, (i.value / max) * 100)}%` }} />{i.note && <small>{i.note}</small>}</div></li>)}</ol> : <p className="soft small">{none}</p>}</section>; };
