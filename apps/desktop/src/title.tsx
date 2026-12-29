import { useEffect, useState, type ReactNode } from 'react';
import { createRoot } from 'react-dom/client';
import { invoke } from '@tauri-apps/api/core';
import { getCurrentWindow } from '@tauri-apps/api/window';

/* The title bar is the top of whatever page is open: its empty parts move the window, and its buttons lie over the page.
   They are drawn apart from the pages, so they are there while one loads and after one broke. */
const win = getCurrentWindow(), root = document.documentElement, mac = /Mac/.test(navigator.userAgent);
let full = false; root.classList.toggle('mac', mac);

const line = (d: string) => <svg viewBox="0 0 16 16" fill="none" stroke="currentColor" strokeWidth="1.4" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true"><path d={d} /></svg>;
const acts = { minimize: () => win.minimize(), maximize: () => win.toggleMaximize(), close: () => win.close() }; type Act = keyof typeof acts;
const looks: Record<Act | 'restore', [string, ReactNode]> = {
  minimize: ['Minimize', line('M3.500 8h9')], maximize: ['Maximize', line('M5.300 3.500h5.400a1.800 1.800 0 0 1 1.800 1.800v5.400a1.800 1.800 0 0 1-1.800 1.800H5.300a1.800 1.800 0 0 1-1.800-1.800V5.300a1.800 1.800 0 0 1 1.800-1.800z')],
  restore: ['Restore', line('M4.800 5.800h4a1.500 1.500 0 0 1 1.500 1.500v4a1.500 1.500 0 0 1-1.500 1.500h-4a1.500 1.500 0 0 1-1.500-1.500v-4a1.500 1.500 0 0 1 1.500-1.500zM6 3.300h5a1.800 1.800 0 0 1 1.800 1.800v4.900')], close: ['Close', line('m4 4 8 8M12 4l-8 8')],
};
/** "icon:minimize,maximize,close": what is left and what is right, as the desktop has it. */
const sides = (s: string | null) => (s ?? ':minimize,maximize,close').split(':').map((x) => x.split(',').filter((b): b is Act => b in acts));

function Buttons() {
  const [[left = [], right = []], set] = useState<Act[][]>([]), [max, setMax] = useState(false), [wide, setWide] = useState(false), [away, setAway] = useState(!document.hasFocus());
  useEffect(() => {
    void invoke<string | null>('buttons').then((s) => set(mac ? [] : sides(s)));
    const look = () => { void win.isMaximized().then(setMax); void win.isFullscreen().then((f) => { full = f; setWide(f); }); }, here = () => setAway(false), gone = () => setAway(true); look();
    const off = win.onResized(look); addEventListener('focus', here); addEventListener('blur', gone); return () => { void off.then((f) => f()); removeEventListener('focus', here); removeEventListener('blur', gone); };
  }, []);
  // The room that the pages leave for them.
  const room = (n: number) => (wide || !n ? '0px' : `${n * 36 + 24}px`), l = mac && !wide ? '88px' : room(left.length), r = room(right.length);
  useEffect(() => { root.style.setProperty('--room-left', l); root.style.setProperty('--room-right', r); }, [l, r]);
  if (wide) return null;
  return <>{[left, right].map((list, i) => list.length > 0 && <div key={i} className={`win${i ? '' : ' left'}${away ? ' away' : ''}`}>{list.map((b) => { const [name, icon] = looks[b === 'maximize' && max ? 'restore' : b]; return <button key={b} data-act={b} tabIndex={-1} title={name} aria-label={name} onClick={(e) => { if (!e.detail) void acts[b](); }}>{icon}</button>; })}</div>)}</>;
}
const home = document.createElement('div'); document.body.append(home); createRoot(home).render(<Buttons />);

/* A dialog makes everything around it deaf, but a window can still be moved and closed. So the place decides, and not what was hit. */
const taken = 'button, a, input, select, textarea, label, video, [role=button], [role=slider], [contenteditable], .pop, .toast';
const inBar = (e: MouseEvent) => {
  const t = e.target as Element, bar = t.closest?.('.wtop') ? 74 : innerWidth > 860 ? 64 : 56; if (full || e.clientY >= bar || t.closest?.(taken)) return false;
  const d = t.closest?.('dialog')?.getBoundingClientRect(); return !d || e.clientY < d.top || e.clientX < d.left || e.clientX > d.right;
};
const under = (e: MouseEvent) => (e.target as Element).closest?.<HTMLElement>('.win button') ?? ((e.target as Element).closest?.('dialog') && [...document.querySelectorAll<HTMLElement>('.win button')].find((b) => { const r = b.getBoundingClientRect(); return e.clientX >= r.left && e.clientX <= r.right && e.clientY <= r.bottom; }));
let from: [number, number] | null = null, held: HTMLElement | null = null, moved = false;
// A dialog closes with a press beside it. In the bar, the press is for the window.
addEventListener('mousedown', (e) => { if ((e.target as Element).closest?.('dialog') && inBar(e)) e.stopImmediatePropagation(); }, true);
// The page's scroll bar lies over the last button and takes the click there, but not the press and the release.
addEventListener('pointerdown', (e) => { moved = false; held = (e.button === 0 && under(e)) || null; from = e.button === 0 && e.pointerType !== 'touch' && inBar(e) && !under(e) ? [e.clientX, e.clientY] : null; }, true);
addEventListener('pointermove', (e) => { if (!from) return; if (!(e.buttons & 1)) { from = null; return; } if (Math.hypot(e.clientX - from[0], e.clientY - from[1]) > 4) { from = null; getSelection()?.removeAllRanges(); moved = true; void invoke('drag'); } }, true);
addEventListener('pointerup', (e) => { from = null; const b = held; held = null; if (b && under(e) === b) void acts[b.dataset.act as Act](); }, true);
addEventListener('click', (e) => { if (moved) { moved = false; e.stopImmediatePropagation(); e.preventDefault(); } }, true);
addEventListener('dblclick', (e) => { if (e.button === 0 && inBar(e) && !under(e)) { e.stopImmediatePropagation(); getSelection()?.removeAllRanges(); void win.toggleMaximize(); } }, true);
addEventListener('contextmenu', (e) => { if (inBar(e)) { e.preventDefault(); void invoke('menu'); } }, true);
