import { useEffect, useLayoutEffect, useRef, useState, useSyncExternalStore, type ReactNode, type CSSProperties, type Ref } from 'react';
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

let worn = STYLE, art: number | null = null; const sheet = document.head.appendChild(document.createElement('style'));
const lean = () => { const h = pageHue(worn, art), s = document.documentElement.style; s.setProperty('--hue', String(h < 0 ? HUE : h)); s.setProperty('--calm', String(calm(h))); };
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
/** Artwork with a typographic stand-in underneath, so a missing poster still looks designed. */
export function Art({ title, src, wide, w, children }: { title: string; src: string | null; wide?: boolean; w?: number; children?: ReactNode }) {
  const c = posterColors(title), long = Math.max(...title.split(/\s+/).map((x) => x.length)), size = Math.min(17, 108 / Math.max(long, 6), 60 / Math.sqrt(title.length));
  const [bad, set] = useState<string | null>(null);
  return <span className={`art ${wide ? 'w' : 'p'}`}>
    {!src || src === bad || src.startsWith('frame:') && !wide ? <span className="type" style={{ background: `linear-gradient(160deg, ${c.from}, ${c.to})`, color: c.ink }} aria-hidden="true"><span style={wide ? undefined : { fontSize: `${size}cqw` }}>{title}</span></span> : <Img src={src} w={w ?? 400} onBad={() => set(src)} />}
    {children}
  </span>;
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
export function Rail({ title, more, width, mid, children }: { title: string; more?: string; width: string; mid?: string; children: ReactNode }) {
  const ul = useRef<HTMLUListElement>(null); const [end, set] = useState({ l: true, r: true });
  const look = () => { const e = ul.current; if (e) set({ l: e.scrollLeft < 8, r: e.scrollLeft + e.clientWidth > e.scrollWidth - 8 }); };
  useEffect(() => { look(); const o = new ResizeObserver(look); o.observe(ul.current!); return () => o.disconnect(); }, [children]);
  const go = (d: number) => ul.current?.scrollBy({ left: d * ul.current.clientWidth * 0.85, behavior: 'smooth' });
  return <section className="row-sec" aria-label={title} style={{ '--w': width, '--mid': mid ?? '42%' } as CSSProperties}>
    <header><h2>{title}</h2>{more && <Link to={more}>See all</Link>}</header>
    <div className="rail"><ul ref={ul} onScroll={look}>{children}</ul><button className="prev" hidden={end.l} onClick={() => go(-1)} aria-label="Scroll back" tabIndex={-1}><I n="left" /></button><button className="nxt" hidden={end.r} onClick={() => go(1)} aria-label="Scroll forward" tabIndex={-1}><I n="right" /></button></div>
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
/** A small menu under a button, or over it when there is no room. Closes on Escape, on a choice, or on a click elsewhere. It is drawn above everything, or a dialog would cut it off. */
export function Pop({ button, children, onToggle }: { button: (p: { onClick: () => void; 'aria-expanded': boolean; 'aria-haspopup': 'menu' }) => ReactNode; children: (close: () => void) => ReactNode; onToggle?: (open: boolean) => void }) {
  const [open, set] = useState(false); const box = useRef<HTMLDivElement>(null);
  useEffect(() => { onToggle?.(open); if (!open) return; const down = (e: Event) => { if (!box.current?.contains(e.target as Node)) set(false); }; const key = (e: KeyboardEvent) => { if (e.key === 'Escape') { e.stopPropagation(); e.preventDefault(); set(false); } }; document.addEventListener('pointerdown', down); document.addEventListener('keydown', key, true); return () => { document.removeEventListener('pointerdown', down); document.removeEventListener('keydown', key, true); }; }, [open]);
  const menu = useRef<HTMLDivElement>(null);
  useLayoutEffect(() => {
    if (!open) return; const m = menu.current!; m.showPopover?.();
    const put = () => { const b = box.current!.getBoundingClientRect(), w = innerWidth, h = innerHeight, below = h - b.bottom - 18, above = b.top - 18; m.style.maxHeight = ''; const tall = m.scrollHeight, up = tall > below && above > below; m.style.maxHeight = `${Math.max(120, up ? above : below)}px`; m.style.left = `${Math.max(8, Math.min(b.left + b.width / 2 < w / 2 ? b.left : b.right - m.offsetWidth, w - m.offsetWidth - 8))}px`; m.style.top = up ? 'auto' : `${b.bottom + 8}px`; m.style.bottom = up ? `${h - b.top + 8}px` : 'auto'; };
    put(); addEventListener('resize', put); addEventListener('scroll', put, true); const seen = new ResizeObserver(put); seen.observe(m); return () => { removeEventListener('resize', put); removeEventListener('scroll', put, true); seen.disconnect(); };
  }, [open]);
  return <div className="has-pop" ref={box}>{button({ onClick: () => set(!open), 'aria-expanded': open, 'aria-haspopup': 'menu' })}{open && <div className="pop" role="menu" popover="manual" ref={menu}>{children(() => set(false))}</div>}</div>;
}
export function Confirm({ title, text, yes, run, onClose }: { title: string; text: string; yes: string; run: () => Promise<unknown>; onClose: () => void }) { const s = useSend(run, onClose); return <Dialog title={title} onClose={onClose}><p className="soft">{text}</p>{s.error && <p className="err">{s.error}</p>}<div className="acts end"><button className="btn" onClick={onClose}>Cancel</button><button className="btn main" disabled={s.busy} onClick={() => s.send()}>{yes}</button></div></Dialog>; }
export const Field = ({ label, hint, ref, ...p }: { label: string; hint?: ReactNode; ref?: Ref<HTMLInputElement> } & React.InputHTMLAttributes<HTMLInputElement>) => <label className="field">{label}<input ref={ref} className="input" {...p} />{hint && <small>{hint}</small>}</label>;
export const Select = ({ label, children, ...p }: { label: string } & React.SelectHTMLAttributes<HTMLSelectElement>) => <span className="select"><select aria-label={label} {...p}>{children}</select><I n="down" /></span>;

let toasts: { id: number; text: string }[] = []; const subs = new Set<() => void>(); let ids = 0;
const emit = () => subs.forEach((f) => f());
export function toast(text: string) { const id = ++ids; toasts = [...toasts.slice(-2), { id, text }]; emit(); setTimeout(() => { toasts = toasts.filter((t) => t.id !== id); emit(); }, 4500); }
export function Toasts() {
  const t = useSyncExternalStore((f) => { subs.add(f); return () => { subs.delete(f); }; }, () => toasts); const box = useRef<HTMLDivElement>(null);
  // Shown again for each message, so it lands in front of any dialog opened since.
  useLayoutEffect(() => { const b = box.current; if (!b?.showPopover) return; if (b.matches(':popover-open')) b.hidePopover(); if (t.length) b.showPopover(); }, [t]);
  return <div className="toasts" role="status" popover="manual" ref={box}>{t.map((x) => <div className="toast" key={x.id}>{x.text}</div>)}</div>;
}
/** Runs an action and shows the server's message if it fails. */
export const copy = (t: string) => { const done = () => toast('Copied'); if (navigator.clipboard) attempt(navigator.clipboard.writeText(t).then(done)); else { const a = Object.assign(document.createElement('textarea'), { value: t }); (document.querySelector('dialog[open]') ?? document.body).append(a); a.select(); document.execCommand('copy'); a.remove(); done(); } };
export const attempt = (p: Promise<unknown>, ok?: string) => void p.then(() => ok && toast(ok), (e: Error) => toast(e.message));

export const prefs = {
  get<T>(k: string, or: T): T { try { const v = localStorage.getItem(`mako.${k}`); return v === null ? or : JSON.parse(v); } catch { return or; } },
  set(k: string, v: unknown) { try { localStorage.setItem(`mako.${k}`, JSON.stringify(v)); } catch { /* storage full or blocked */ } },
};

const KEYS: [string, [string, string][]][] = [
  ['Anywhere', [['/', 'Search'], ['?', 'This list'], ['Esc', 'Close or go back']]],
  ['While watching', [['Space', 'Play or pause'], ['← →', 'Back 10, forward 30 seconds'], ['↑ ↓', 'Volume'], ['M', 'Sound on or off'], ['F', 'Full screen'], ['C', 'Subtitles on or off'], ['G H', 'Subtitles earlier or later'], ['S', 'Skip intro or credits'], ['N', 'Next episode'], ['I', 'Stream details']]],
  ['Live TV', [['↑ ↓', 'Move in the guide'], ['L', 'Back to live'], ['T', 'Theater'], ['G', 'Guide']]],
];
export const Keys = ({ onClose }: { onClose: () => void }) => <Dialog title="Keyboard shortcuts" onClose={onClose}><div className="keys">{KEYS.map(([name, l]) => <section key={name}><h3>{name}</h3><dl>{l.map(([k, what]) => <div key={k + what}><dt>{k.split(' ').map((x) => <kbd key={x}>{x}</kbd>)}</dt><dd>{what}</dd></div>)}</dl></section>)}</div></Dialog>;
