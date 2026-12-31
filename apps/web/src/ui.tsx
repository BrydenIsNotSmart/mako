import { Children, isValidElement, useEffect, useLayoutEffect, useRef, useState, useSyncExternalStore, type ReactNode, type CSSProperties, type MouseEvent as ReactMouse, type Ref } from 'react';
import { prefs } from './prefs.ts';
import { Link } from 'react-router';
import { avatar, calm, cssVars, faces, HUE, icons, initials, mark, pageHue, posterColors, STYLE, useApi, useSend, type FaceName, type IconName, type Style, type Who } from '@mako/core';

export const I = ({ n }: { n: IconName }) => <svg className="i" viewBox="0 0 24 24" aria-hidden="true">{icons[n].map((p, i) => <path key={i} d={p.d} className={'fill' in p ? 'f' : undefined} />)}</svg>;
export const Mark = () => <svg viewBox={mark.box} aria-hidden="true"><path d={mark.glyph} fillRule="evenodd" fill={mark.white} /><path d={mark.water} fill="var(--logo)" /></svg>;
export const Brand = () => <Link className="brand" to="/" aria-label="Mako home"><Mark />Mako</Link>;
export const Spinner = ({ s }: { s?: boolean }) => <div className={s ? 'spin s' : 'spin'} role="status" aria-label="Loading" />;
export const Loading = () => { const [on, set] = useState(false); useEffect(() => { const t = setTimeout(() => set(true), 250); return () => clearTimeout(t); }, []); return <div className="center">{on && <Spinner />}</div>; };
/** A person: their photo, the drawing they picked, or the first letters of their name. */
export function Avatar({ name, hue, face }: Who) {
  const c = avatar(hue), photo = useApi().photo(face), [bad, set] = useState(''), d = faces[face as FaceName];
  return <span className="avatar" style={{ background: c.back, color: c.ink }} aria-hidden="true">{photo && bad !== photo ? <img src={photo} alt="" onError={() => set(photo)} /> : d ? <svg viewBox="0 0 24 24"><path d={d[0]} fill={c.ink} />{d[1] && <path d={d[1]} fill={c.back} />}</svg> : initials(name)}</span>;
}
export const Empty = ({ title, children }: { title: string; children?: ReactNode }) => <div className="center"><h1>{title}</h1>{children}</div>;
export const Problem = ({ error, retry }: { error: Error; retry?: () => void }) => <div className="center"><h1>That did not load</h1><p>{error.message}</p>{retry && <button className="btn" onClick={retry}>Try again</button>}</div>;

let worn = STYLE, art: number | null = null, turned = HUE; const sheet = document.head.appendChild(document.createElement('style'));
const lean = () => { const h = pageHue(worn, art), s = document.documentElement.style; /* The short way around: from pink to orange not through all the others. */ turned += (((h < 0 ? HUE : h) - turned) % 360 + 540) % 360 - 180; s.setProperty('--hue', String(turned)); s.setProperty('--calm', String(calm(h))); };
/** Puts on somebody's look. */
export function wear(s: Style) { worn = s; sheet.textContent = cssVars(s); document.documentElement.toggleAttribute('data-guide', s.guide); lean(); }
/** Leans the whole page towards the artwork on it. */
export function useHue(hue: number | null | undefined) { useEffect(() => { art = hue ?? null; lean(); return () => { art = null; lean(); }; }, [hue]); }
export function useTitleTag(t: string | undefined) { useEffect(() => { document.title = t ? `${t} · Mako` : 'Mako'; }, [t]); }

/** Pictures come in softly the first time and at once when they are there already. */
const come = (e: HTMLImageElement | null) => { if (e && !e.complete) e.classList.add('coming'); };
export function Img({ src, w, alt = '', eager, onBad }: { src: string; w: number; alt?: string; eager?: boolean; onBad?: () => void }) {
  const api = useApi(); const [bad, set] = useState('');
  return bad === src ? null : <img ref={eager ? undefined : come} src={api.image(src, w)} alt={alt} loading={eager ? 'eager' : 'lazy'} fetchPriority={eager && w > 400 ? 'high' : undefined} decoding="async" onLoad={(e) => e.currentTarget.classList.remove('coming')} onError={() => { set(src); onBad?.(); }} />;
}
/** Artwork far out of focus, as the light behind a page. It is blurred once, into a small picture that is stretched over the place: a blur in the style sheet is made anew
 * with every part of the page that is drawn again, and WebKit sometimes leaves it out of some of them. `dim` is for pages with a lot of text on top, `fade` lets it end towards the bottom. */
export function Glow({ src, blur = 70, rich = 1.3, dim = 1, fade }: { src: string; blur?: number; rich?: number; dim?: number; fade?: boolean }) {
  const api = useApi(), ref = useRef<HTMLCanvasElement>(null), url = api.image(src, 320);
  useEffect(() => {
    const c = ref.current!, img = new Image(); let w = 0, h = 0, later: ReturnType<typeof setTimeout> | undefined;
    const draw = () => { const { clientWidth: W, clientHeight: H } = c; if (!img.naturalWidth || !W || !H || (Math.abs(W - w) < W / 50 && Math.abs(H - h) < H / 50)) return; w = W; h = H; soften(c, img, W, H, blur, rich, dim, fade); };
    // While somebody pulls at the window, the picture only stretches along.
    const o = new ResizeObserver(() => { clearTimeout(later); later = setTimeout(draw, w ? 150 : 0); }); o.observe(c); img.onload = draw; img.src = url;
    return () => { o.disconnect(); clearTimeout(later); img.onload = null; };
  }, [url]);
  return <canvas ref={ref} width={GLOW} height={GLOW} />;
}
const GLOW = 144;
function soften(c: HTMLCanvasElement, img: HTMLImageElement, W: number, H: number, blur: number, rich: number, dim: number, fade?: boolean) {
  const g = c.getContext('2d', { willReadFrequently: true }); if (!g) return; const N = GLOW, iw = img.naturalWidth, ih = img.naturalHeight, k = Math.max(W / iw, H / ih), sw = W / k, sh = H / k;
  g.clearRect(0, 0, N, N); g.imageSmoothingQuality = 'high'; g.drawImage(img, (iw - sw) / 2, (ih - sh) / 2, sw, sh, 0, 0, N, N);
  const px = g.getImageData(0, 0, N, N), d = px.data; let a = Float32Array.from(d), b = new Float32Array(a.length);
  // First along the rows, then along the columns. Past the edges there is nothing, so it gets fainter towards them.
  for (const [step, line, s] of [[4, N * 4, (blur / W) * N], [N * 4, 4, (blur / H) * N]]) {
    const r = Math.min(N - 1, Math.ceil(s * 2.6)), f = Array.from({ length: r + 1 }, (_, i) => Math.exp((-i * i) / (2 * s * s))), all = f.reduce((x, y) => x + 2 * y, -f[0]);
    for (let y = 0; y < N; y++) for (let x = 0; x < N; x++) { const at = y * line + x * step; let R = 0, G = 0, B = 0, A = 0; for (let i = Math.max(-r, -x), to = Math.min(r, N - 1 - x); i <= to; i++) { const q = at + i * step, m = f[i < 0 ? -i : i]; R += a[q] * m; G += a[q + 1] * m; B += a[q + 2] * m; A += a[q + 3] * m; } b[at] = R / all; b[at + 1] = G / all; b[at + 2] = B / all; b[at + 3] = A / all; }
    [a, b] = [b, a];
  }
  for (let i = 0; i < d.length; i += 4) {
    const A = a[i + 3] / 255 || 1, R = a[i] / A, G = a[i + 1] / A, B = a[i + 2] / A, grey = 0.213 * R + 0.715 * G + 0.072 * B, y = (i >> 2) / N / N;
    d[i] = (grey + (R - grey) * rich) * dim; d[i + 1] = (grey + (G - grey) * rich) * dim; d[i + 2] = (grey + (B - grey) * rich) * dim; d[i + 3] = a[i + 3] * (fade ? Math.min(1, Math.max(0, (0.96 - y) / 0.56)) : 1);
  }
  g.putImageData(px, 0, 0);
}
/** Artwork with a typographic stand-in underneath, so a missing poster still looks designed. */
export function Art({ title, src, wide, square, w, children }: { title: string; src: string | null; wide?: boolean; square?: boolean; w?: number; children?: ReactNode }) {
  const c = posterColors(title), long = Math.max(...title.split(/\s+/).map((x) => x.length)), size = Math.min(17, 108 / Math.max(long, 6), 60 / Math.sqrt(title.length));
  const [bad, set] = useState<string | null>(null);
  return <span className={`art ${wide ? 'w' : square ? 's' : 'p'}`}>
    {!src || src === bad || src.startsWith('frame:') && !wide ? <span className="type" style={{ background: `linear-gradient(160deg, ${c.from}, ${c.to})`, color: c.ink }} aria-hidden="true"><span style={wide ? undefined : { fontSize: `${size}cqw` }}>{title}</span></span> : <Img src={src} w={w ?? 400} onBad={() => set(src)} />}
    {children}
  </span>;
}
/** Anything with a volume: a video, or the music. */
export interface Loud { engine: { readonly volume: number; readonly muted: boolean; setVolume(v: number): void; toggleMute(): void; onSound(fn: () => void): () => void } }
export function useMuted(player: Loud) { const v = player.engine, [s, set] = useState({ muted: v.muted, volume: v.volume }); useEffect(() => { const f = () => set({ muted: v.muted, volume: v.volume }); f(); return v.onSound(f); }, [v]); return { ...s, off: s.muted || s.volume === 0 }; }
export function Volume({ player }: { player: Loud }) {
  const { off, volume } = useMuted(player);
  return <div className="vol keep"><button className="ctl" onClick={() => player.engine.toggleMute()} aria-label={off ? 'Unmute' : 'Mute'} title={off ? 'Unmute (M)' : 'Mute (M)'}><I n={off ? 'mute' : 'volume'} /></button>
    <input type="range" min={0} max={1} step={0.02} value={off ? 0 : volume} aria-label="Volume" style={{ '--v': `${(off ? 0 : volume) * 100}%` } as CSSProperties} onChange={(e) => player.engine.setVolume(Number(e.target.value))} /></div>;
}
/** Rows in an order of their own: dragged by their grip, or moved with the arrow keys. `save` hears where a row was and where it went, once it is let go. */
export function useReorder<T>(items: T[], id: (x: T) => number, save: (list: T[], from: number, to: number) => void) {
  const [list, setList] = useState(items), held = useRef<number | null>(null), from = useRef(0), [drag, setDrag] = useState<number | null>(null), box = useRef<HTMLOListElement>(null);
  // Rows are only drawn again when they change themselves, so what they call looks here for the list and what to do with it.
  const now = useRef({ list, save }); now.current = { list, save };
  useEffect(() => { if (held.current === null) setList(items); }, [items]);
  const move = (a: number, b: number) => { const l = [...now.current.list]; l.splice(Math.max(0, Math.min(l.length - 1, b)), 0, ...l.splice(a, 1)); now.current.list = l; setList(l); return l; };
  // The row goes where the pointer is.
  const over = (y: number) => {
    const rows = box.current!.children, at = now.current.list.findIndex((x) => id(x) === held.current); let a = 0, b = rows.length;
    // Halving finds the first row below the pointer without measuring thousands of them.
    while (a < b) { const m = (a + b) >> 1, r = rows[m].getBoundingClientRect(); if (y < r.top + r.height / 2) b = m; else a = m + 1; }
    const want = Math.min(rows.length - 1, a > at ? a - 1 : a); if (want !== at) move(at, want);
  };
  const grip = (x: T, i: number, name: string) => <button key={`${i}/${list.length}`} className="grip" aria-label={`Move ${name}. Place ${i + 1} of ${list.length}. Use the arrow keys.`} title="Drag to move" onPointerDown={(e) => { e.preventDefault(); e.currentTarget.setPointerCapture(e.pointerId); held.current = id(x); from.current = i; setDrag(id(x)); e.currentTarget.focus({ preventScroll: true }); }} onPointerMove={(e) => { if (held.current === id(x)) over(e.clientY); }} onLostPointerCapture={() => { if (held.current === null) return; const { list, save } = now.current, to = list.findIndex((y) => id(y) === held.current); held.current = null; setDrag(null); if (to !== from.current) save(list, from.current, to); }}
    onKeyDown={(e) => { const d = { ArrowUp: -1, ArrowDown: 1 }[e.key]; if (d && now.current.list[i + d]) { e.preventDefault(); now.current.save(move(i, i + d), i, i + d); } }}><I n="grip" /></button>;
  return { list, drag, box, grip };
}
export const Bar = ({ at, busy }: { at?: number; busy?: boolean }) => <span className={busy ? 'bar busy' : 'bar'}><i style={busy ? undefined : { width: `${Math.round((at ?? 0) * 100)}%` }} /></span>;
/** Where the page will be, in grey, while it is on its way. It waits a moment: most pages are faster than that. */
export function Bones({ of }: { of: 'home' | 'grid' | 'title' | 'list' }) {
  const [on, set] = useState(false); useEffect(() => { const t = setTimeout(() => set(true), 160); return () => clearTimeout(t); }, []);
  if (!on) return <div style={{ minHeight: '100vh' }} />;
  const cards = (n: number, wide?: boolean) => Array.from({ length: n }, (_, i) => <li key={i}><span className={`art ${wide ? 'w' : 'p'}`} /><i className="bone" style={{ width: '72%' }} /><i className="bone thin" /></li>);
  const rail = (n: number, width: string, wide?: boolean) => <div className="row-sec" style={{ '--w': width } as CSSProperties}><header><i className="bone head" /></header><div className="rail"><ul>{cards(n, wide)}</ul></div></div>;
  const words = <><i className="bone" style={{ width: 120 }} /><i className="bone big" /><i className="bone" style={{ width: '60%' }} /><i className="bone" /><i className="bone" style={{ width: '84%' }} /><i className="bone btn" /></>;
  return <div className="bones" role="status" aria-label="Loading">{of === 'home' ? <><div className="stage"><span className="screen" /><div className="info">{words}</div></div>{rail(6, 'clamp(210px, 21vw, 330px)', true)}{rail(12, 'clamp(116px, 11.4vw, 178px)')}</>
    : of === 'title' ? <><div className="about">{words}</div>{rail(12, 'clamp(116px, 11.4vw, 178px)')}</>
    : of === 'list' ? <div className="narrow"><i className="bone big" style={{ width: 260, margin: '18px 0' }} />{Array.from({ length: 8 }, (_, i) => <i key={i} className="bone line" />)}</div>
    : <><div className="tools"><i className="bone big" style={{ width: 180 }} /></div><ul className="grid">{cards(24)}</ul></>}</div>;
}
/** How many cards of this width reach past the edge of the window. */
const some = (width: string) => { const [, a, b, c] = /([\d.]+)px, *([\d.]+)vw, *([\d.]+)px/.exec(width)?.map(Number) ?? [0, 120, 0, 120]; return Math.ceil((innerWidth * 1.25) / Math.min(c, Math.max(a, (b * innerWidth) / 100))) + 1; };
export function Rail({ title, more, width, mid, children }: { title: string; more?: string; width: string; mid?: string; children: ReactNode }) {
  const ul = useRef<HTMLUListElement>(null), [end, set] = useState({ l: true, r: true }), [whole, setWhole] = useState(false), cards = Children.toArray(children), first = some(width);
  // Most rows are never moved. The cards past the edge come once a hand, a pointer or the keyboard is on the row.
  const part = !whole && cards.length > first + 3, all = part ? () => setWhole(true) : undefined;
  const look = () => { const e = ul.current; if (!e) return; const l = e.scrollLeft < 8, r = e.scrollLeft + e.clientWidth > e.scrollWidth - 8; if (part && (!l || r)) setWhole(true); set((x) => (x.l === l && x.r === r ? x : { l, r })); };
  useEffect(() => { look(); const o = new ResizeObserver(look); o.observe(ul.current!); return () => o.disconnect(); }, [children]);
  const go = (d: number) => ul.current?.scrollBy({ left: d * ul.current.clientWidth * 0.85, behavior: 'smooth' });
  return <section className="row-sec" aria-label={title} style={{ '--w': width, '--mid': mid ?? '42%' } as CSSProperties}>
    <header><h2>{title}</h2>{more && <Link to={more}>See all</Link>}</header>
    <div className="rail" onPointerEnter={all} onTouchStart={all} onFocus={all}><ul ref={ul} onScroll={look}>{part ? cards.slice(0, first) : cards}</ul><button className="prev" hidden={end.l} onClick={() => go(-1)} aria-label="Scroll back" tabIndex={-1}><I n="left" /></button><button className="nxt" hidden={end.r} onClick={() => go(1)} aria-label="Scroll forward" tabIndex={-1}><I n="right" /></button></div>
  </section>;
}
export function Logo({ id, name, has, big }: { id: string; name: string; has: boolean; big?: boolean }) {
  const api = useApi(); const [bad, set] = useState(false); useEffect(() => set(false), [id]);
  return <span className={big ? 'logo big' : 'logo'} aria-hidden="true">{has && !bad ? <img src={api.logo(id)} alt="" loading="lazy" onError={() => set(true)} /> : initials(name)}</span>;
}

export function Dialog({ title, onClose, children, className, bare }: { title: string; onClose: () => void; children: ReactNode; className?: string; bare?: boolean }) {
  const ref = useRef<HTMLDialogElement>(null);
  useEffect(() => { const d = ref.current!; if (!d.open) d.showModal(); return () => d.close(); }, []);
  return <dialog ref={ref} className={className} aria-label={title} onCancel={(e) => { e.preventDefault(); onClose(); }} onMouseDown={(e) => { if (e.target === ref.current) onClose(); }}>
    {bare ? children : <div className="sheet"><header><h2>{title}</h2><button className="icon-btn" onClick={onClose} aria-label="Close"><I n="close" /></button></header>{children}</div>}
  </dialog>;
}
/** A small menu under a button, or over it when there is no room. Closes on Escape, on a choice, or on a click elsewhere, and the arrow keys walk through it. It is drawn above everything, or a dialog would cut it off. With `list` it is a list to choose one thing from. */
export function Pop({ button, children, onToggle, list }: { button: (p: { onClick: (e: ReactMouse) => void; 'aria-expanded': boolean; 'aria-haspopup': 'menu' | 'listbox' }) => ReactNode; children: (close: () => void) => ReactNode; onToggle?: (open: boolean) => void; list?: string }) {
  const [open, set] = useState(false), box = useRef<HTMLDivElement>(null), menu = useRef<HTMLDivElement>(null), keys = useRef(false);
  // Whoever came with the keyboard finds themselves back on the button.
  const shut = () => { if ((list || keys.current) && menu.current?.contains(document.activeElement)) box.current!.querySelector<HTMLElement>('button')?.focus({ preventScroll: true }); set(false); };
  useEffect(() => {
    onToggle?.(open); if (!open) return;
    const down = (e: Event) => { const t = e.target as Node; if (!box.current?.contains(t) && !box.current?.closest('label')?.contains(t)) set(false); };
    const key = (e: KeyboardEvent) => {
      if (e.key === 'Escape') { e.stopPropagation(); e.preventDefault(); shut(); return; }
      if (e.ctrlKey || e.metaKey || e.altKey) return; if (e.key === 'Tab') { if (list) shut(); return; }
      const all = [...menu.current!.querySelectorAll<HTMLElement>('a, button:enabled, input:enabled')], at = all.indexOf(document.activeElement as HTMLElement), last = all.length - 1;
      let to = { ArrowDown: at < last ? at + 1 : 0, ArrowUp: at > 0 ? at - 1 : last, Home: 0, End: last }[e.key];
      if (to === undefined && list && e.key.length === 1 && e.key !== ' ') { const k = e.key.toLowerCase(), hits = all.flatMap((x, i) => (x.textContent!.trim().toLowerCase().startsWith(k) ? [i] : [])); to = hits.find((i) => i > at) ?? hits[0] ?? at; }
      if (to === undefined) return; e.preventDefault(); e.stopPropagation(); keys.current = true; all[to]?.focus();
    };
    document.addEventListener('pointerdown', down); document.addEventListener('keydown', key, true); return () => { document.removeEventListener('pointerdown', down); document.removeEventListener('keydown', key, true); };
  }, [open]);
  useLayoutEffect(() => {
    if (!open) return; const m = menu.current!; m.showPopover?.();
    const put = () => { const b = box.current!.getBoundingClientRect(), w = innerWidth, h = innerHeight, below = h - b.bottom - 18, above = b.top - 18, most = list ? 380 : Infinity; m.style.maxHeight = ''; if (list) m.style.minWidth = `${Math.max(150, b.width)}px`; const tall = Math.min(m.scrollHeight, most), up = tall > below && above > below; m.style.maxHeight = `${Math.min(most, Math.max(120, up ? above : below))}px`; m.style.left = `${Math.max(8, Math.min(b.left + b.width / 2 < w / 2 ? b.left : b.right - m.offsetWidth, w - m.offsetWidth - 8))}px`; m.style.top = up ? 'auto' : `${b.bottom + 8}px`; m.style.bottom = up ? `${h - b.top + 8}px` : 'auto'; };
    put(); if (list || keys.current) (m.querySelector<HTMLElement>('[aria-selected=true], [aria-checked=true]') ?? m.querySelector<HTMLElement>('a, button:enabled, input'))?.focus();
    addEventListener('resize', put); addEventListener('scroll', put, true); const seen = new ResizeObserver(put); seen.observe(m); return () => { removeEventListener('resize', put); removeEventListener('scroll', put, true); seen.disconnect(); };
  }, [open]);
  // A click made with the keyboard has no number of clicks.
  return <div className="has-pop" ref={box}>{button({ onClick: (e) => { keys.current = e.detail === 0; set(!open); }, 'aria-expanded': open, 'aria-haspopup': list ? 'listbox' : 'menu' })}{open && <div className={list ? 'pop pick' : 'pop'} role={list ? 'listbox' : 'menu'} aria-label={list} popover="manual" ref={menu}>{children(shut)}</div>}</div>;
}
/** The same menu at a place on the page, for things there are thousands of. */
export function Floating({ x, y, title, onClose, children }: { x: number; y: number; title: string; onClose: () => void; children: ReactNode }) {
  const box = useRef<HTMLDivElement>(null), shut = useRef(onClose); shut.current = onClose;
  useLayoutEffect(() => {
    const m = box.current!; m.showPopover?.(); const from = document.activeElement as HTMLElement | null;
    const w = m.offsetWidth, h = m.offsetHeight; m.style.left = `${Math.max(8, Math.min(x, innerWidth - w - 8))}px`; m.style.top = `${y + h > innerHeight - 8 ? Math.max(8, y - h - 12) : y}px`;
    m.querySelector<HTMLElement>('a, button')?.focus({ preventScroll: true }); return () => from?.focus?.({ preventScroll: true });
  }, [x, y]);
  useEffect(() => {
    const close = () => shut.current(), down = (e: Event) => { if (!box.current?.contains(e.target as Node)) close(); };
    const key = (e: KeyboardEvent) => { const n = { ArrowDown: 1, ArrowUp: -1 }[e.key]; if (e.key === 'Escape' || e.key === 'Tab') { e.preventDefault(); e.stopPropagation(); close(); } else if (n) { e.preventDefault(); const l = [...box.current!.querySelectorAll<HTMLElement>('a, button')]; l[(l.indexOf(document.activeElement as HTMLElement) + n + l.length) % l.length].focus(); } };
    const roll = (e: Event) => { if (!box.current?.contains(e.target as Node)) close(); };
    document.addEventListener('pointerdown', down); document.addEventListener('keydown', key, true); addEventListener('scroll', roll, { passive: true, capture: true }); addEventListener('resize', close); return () => { document.removeEventListener('pointerdown', down); document.removeEventListener('keydown', key, true); removeEventListener('scroll', roll, true); removeEventListener('resize', close); };
  }, []);
  return <div className="pop" role="menu" popover="manual" ref={box} style={{ minWidth: 240 }}><h3 className="cut" style={{ maxWidth: 260 }}>{title}</h3>{children}</div>;
}
export function Confirm({ title, text, yes, run, onClose }: { title: string; text: string; yes: string; run: () => Promise<unknown>; onClose: () => void }) { const s = useSend(run, onClose); return <Dialog title={title} onClose={onClose}><p className="soft">{text}</p>{s.error && <p className="err">{s.error}</p>}<div className="acts end"><button className="btn" onClick={onClose}>Cancel</button><button className="btn main" disabled={s.busy} onClick={() => s.send()}>{yes}</button></div></Dialog>; }
export const Field = ({ label, hint, ref, ...p }: { label: string; hint?: ReactNode; ref?: Ref<HTMLInputElement> } & React.InputHTMLAttributes<HTMLInputElement>) => <label className="field">{label}<input ref={ref} className="input" {...p} />{hint && <small>{hint}</small>}</label>;
/** One choice out of several. It takes options like the browser's own, but its list looks like the rest of Mako on every system. */
export function Select({ label, value, disabled, onChange, children }: { label: string; value: string | number; disabled?: boolean; onChange: (e: { target: { value: string } }) => void; children: ReactNode }) {
  const all = Children.toArray(children).filter(isValidElement).map((o) => { const p = o.props as { value: string | number; disabled?: boolean; children: ReactNode }; return { value: String(p.value), off: p.disabled, text: Children.toArray(p.children).join('') }; }), now = String(value), text = all.find((o) => o.value === now)?.text ?? now;
  return <Pop list={label} button={(p) => <button type="button" className="select" disabled={disabled} aria-label={`${label}: ${text}`} {...p}><span className="cut">{text}</span><I n="down" /></button>}>
    {(close) => all.map((o) => <button type="button" key={o.value} role="option" aria-selected={o.value === now} disabled={o.off} onClick={() => { close(); if (o.value !== now) onChange({ target: { value: o.value } }); }}><span className="cut">{o.text}</span></button>)}</Pop>;
}
/** A row of chips that may be longer than its place. Then it fades out where there is more, has arrows for a mouse, and shows the chosen one. */
export function Chips({ label, className = '', nav, children }: { label: string; className?: string; nav?: boolean; children: ReactNode }) {
  const row = useRef<HTMLDivElement>(null), [more, set] = useState({ l: false, r: false }), Tag = nav ? 'nav' : 'div';
  const look = () => { const e = row.current; if (e) set((m) => { const l = e.scrollLeft > 4, r = e.scrollLeft + e.clientWidth < e.scrollWidth - 4; return m.l === l && m.r === r ? m : { l, r }; }); };
  useEffect(() => {
    const e = row.current!, o = new ResizeObserver(look), all = () => { o.disconnect(); o.observe(e); for (const c of e.children) o.observe(c); }, m = new MutationObserver(all);
    look(); all(); m.observe(e, { childList: true }); return () => { o.disconnect(); m.disconnect(); };
  }, []);
  const on = useRef<Element>(undefined);
  useEffect(() => { const e = row.current!, c = e.querySelector<HTMLElement>('[aria-pressed=true], [aria-current=page]'); if (!c || c === on.current) return; const b = c.getBoundingClientRect(), a = e.getBoundingClientRect(), first = !on.current; on.current = c; if (b.left < a.left + 44 || b.right > a.right - 44) e.scrollBy({ left: b.left - a.left - (a.width - b.width) / 2, behavior: first ? 'instant' : 'smooth' }); });
  const go = (d: number) => row.current?.scrollBy({ left: d * row.current.clientWidth * 0.75, behavior: 'smooth' });
  return <div className={`chips-box ${className}${more.l ? ' l' : ''}${more.r ? ' r' : ''}`}><Tag className="chips" ref={row as Ref<HTMLDivElement>} role={nav ? undefined : 'group'} aria-label={label} onScroll={look}>{children}</Tag>{more.l && <button className="step prev" onClick={() => go(-1)} aria-label="Scroll back" tabIndex={-1}><I n="left" /></button>}{more.r && <button className="step nxt" onClick={() => go(1)} aria-label="Scroll forward" tabIndex={-1}><I n="right" /></button>}</div>;
}

interface Offer { label: string; run: () => void }
let toasts: { id: number; text: string; offer?: Offer }[] = []; const subs = new Set<() => void>(); let ids = 0;
const emit = () => subs.forEach((f) => f());
const drop = (id: number) => { toasts = toasts.filter((t) => t.id !== id); emit(); };
/** With something to do about it, it stays longer. */
export function toast(text: string, offer?: Offer) { const id = ++ids; toasts = [...toasts.slice(-2), { id, text, offer }]; emit(); setTimeout(() => drop(id), offer ? 25_000 : 4500); }
export function Toasts() {
  const t = useSyncExternalStore((f) => { subs.add(f); return () => { subs.delete(f); }; }, () => toasts); const box = useRef<HTMLDivElement>(null);
  // Shown again for each message, so it lands in front of any dialog opened since.
  useLayoutEffect(() => { const b = box.current; if (!b?.showPopover) return; if (b.matches(':popover-open')) b.hidePopover(); if (t.length) b.showPopover(); }, [t]);
  return <div className="toasts" role="status" popover="manual" ref={box}>{t.map((x) => <div className={x.offer ? 'toast offers' : 'toast'} key={x.id}>{x.text}{x.offer && <><button onClick={() => { drop(x.id); x.offer!.run(); }}>{x.offer.label}</button><button aria-label="Close" onClick={() => drop(x.id)}><I n="close" /></button></>}</div>)}</div>;
}
/** Runs an action and shows the server's message if it fails. */
export const copy = (t: string) => { const done = () => toast('Copied'); if (navigator.clipboard) attempt(navigator.clipboard.writeText(t).then(done)); else { const a = Object.assign(document.createElement('textarea'), { value: t }); (document.querySelector('dialog[open]') ?? document.body).append(a); a.select(); document.execCommand('copy'); a.remove(); done(); } };
export const attempt = (p: Promise<unknown>, ok?: string) => void p.then(() => ok && toast(ok), (e: Error) => toast(e.message));

export { prefs };

const KEYS: [string, [string, string][]][] = [
  ['Anywhere', [['/', 'Search'], ['?', 'This list'], ['Esc', 'Close or go back']]],
  ['While watching', [['Space', 'Play or pause'], ['← →', 'Back 10, forward 30 seconds'], ['↑ ↓', 'Volume'], ['M', 'Sound on or off'], ['F', 'Full screen'], ['C', 'Subtitles on or off'], ['G H', 'Subtitles earlier or later'], ['S', 'Skip intro or credits'], ['N', 'Next episode'], ['E', 'Episodes'], ['0 9', 'Jump to a tenth of it'], ['< >', 'Slower or faster'], ['I', 'Stream details']]],
  ['Music', [['Space', 'Play or pause'], ['Shift ← →', 'Previous or next song'], ['← →', 'Back or forward 10 seconds, in the open player']]],
  ['Live TV', [['↑ ↓', 'Move in the guide'], ['0 9', 'Type a channel number'], ['B', 'The channel before'], ['L', 'Back to live'], ['T', 'Theater'], ['G', 'Guide']]],
];
export const Keys = ({ onClose }: { onClose: () => void }) => <Dialog title="Keyboard shortcuts" onClose={onClose}><div className="keys">{KEYS.map(([name, l]) => <section key={name}><h3>{name}</h3><dl>{l.map(([k, what]) => <div key={k + what}><dt>{k.split(' ').map((x) => <kbd key={x}>{x}</kbd>)}</dt><dd>{what}</dd></div>)}</dl></section>)}</div></Dialog>;
