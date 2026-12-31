/** The remote. Android finds the next thing to go to by itself; a browser has to be told how. This follows Android's rules, so the screens behave the same on both. */
type Dir = 'left' | 'right' | 'up' | 'down';
interface Box { left: number; top: number; right: number; bottom: number }
interface Press { press?: () => void; hold?: () => void }
export const presses = new WeakMap<Element, Press>(), aims = new WeakMap<Element, () => (Element | null)[]>();
const last = new WeakMap<Element, Element>();
/** The panels that are open. The remote stays in the topmost. */
export const panels: { el: HTMLElement; close: () => void }[] = [];
const back: (() => boolean | null | undefined)[] = [];
export const onBack = (f: () => boolean | null | undefined) => { back.push(f); return { remove: () => { const i = back.lastIndexOf(f); if (i >= 0) back.splice(i, 1); } }; };
/** What Back does when nothing on the page wants it. */
export const root = { back: () => {} };
type Heard = { eventType: string; eventKeyAction: number };
const ears = new Set<(e: Heard) => void>();
export const listen = (f: (e: Heard) => void) => { ears.add(f); return () => { ears.delete(f); }; };
const tell = (eventType: string, eventKeyAction: number) => { for (const f of [...ears]) f({ eventType, eventKeyAction }); };

const scope = (): HTMLElement => panels.at(-1)?.el ?? document.body;
const box = (e: Element): Box => e.getBoundingClientRect();
/** On screen, or could be scrolled there. Pages behind the open one are not drawn. */
const shown = (e: Element) => e.isConnected && e.getClientRects().length > 0 && !e.closest('[inert],[aria-hidden="true"]') && getComputedStyle(e).visibility !== 'hidden';
let now: HTMLElement | null = null, spot: Box | null = null;
/** Where the remote has been, for the way back. */
const been: HTMLElement[] = [];
const alive = (e: HTMLElement | null) => !!e && shown(e) && scope().contains(e);

export function go(e: HTMLElement | null, keepStill = false) {
  if (!e || !shown(e) || !scope().contains(e)) return false;
  if (now !== e || document.activeElement !== e) { now = e; e.focus({ preventScroll: true }); }
  if (now !== e) return true; // whoever heard about it went on somewhere else
  spot = box(e); const i = been.indexOf(e); if (i >= 0) been.splice(i, 1); been.push(e); if (been.length > 60) been.shift();
  for (let p = e.parentElement; p; p = p.parentElement) if (p.dataset.guide !== undefined) last.set(p, e);
  if (!keepStill) reveal(e); return true;
}
// Something was clicked, or took the focus itself.
document.addEventListener('focusin', (x) => { const e = x.target as HTMLElement; if (e.dataset?.tap !== undefined && e !== now) go(e, true); });

const scrolls = (e: HTMLElement, across: boolean) => { const s = getComputedStyle(e), o = across ? s.overflowX : s.overflowY; return o === 'auto' || o === 'scroll'; };
const slides = new WeakMap<Element, { to: number; stop: () => void }>();
/** Moves a list there quickly, starting at full speed. */
function slide(e: HTMLElement, across: boolean, to: number) {
  const key = across ? 'scrollLeft' : 'scrollTop', from = e[key], every = Number(e.dataset.every ?? 0); if (every) to = Math.round(to / every) * every; to = Math.round(Math.max(0, Math.min(to, across ? e.scrollWidth - e.clientWidth : e.scrollHeight - e.clientHeight)));
  slides.get(e)?.stop(); if (Math.abs(from - to) < 1) return; if (e.dataset.still !== undefined) { e[key] = to; return; }
  let id = 0; const t0 = performance.now(), stop = () => { cancelAnimationFrame(id); slides.delete(e); }, step = () => { const x = Math.min(1, (performance.now() - t0) / 130); e[key] = from + (to - from) * (1 - (1 - x) ** 3); if (x < 1) id = requestAnimationFrame(step); else slides.delete(e); };
  slides.set(e, { to, stop }); id = requestAnimationFrame(step);
}
/** Brings it into view in every list around it. What says how it wants to lie there gets that. */
function reveal(e: HTMLElement) {
  let snap: HTMLElement | null = e.dataset.snap !== undefined ? e : null;
  for (let p = e.parentElement; p && p !== document.body; p = p.parentElement) {
    for (const across of [true, false]) if (scrolls(p, across) && (across ? p.scrollWidth - p.clientWidth : p.scrollHeight - p.clientHeight) > 1) {
      const t = snap ?? e, a = box(p), b = box(t), k = (across ? a.right - a.left : a.bottom - a.top) / ((across ? p.offsetWidth : p.offsetHeight) || 1), at = p[across ? 'scrollLeft' : 'scrollTop'], view = across ? p.clientWidth : p.clientHeight;
      const s = (across ? b.left - a.left : b.top - a.top) / k + at, end = (across ? b.right - a.left : b.bottom - a.top) / k + at, how = t.dataset.snap, room = Number(t.dataset.off ?? p.dataset.pad ?? 0), was = slides.get(p)?.to ?? at;
      if (how === 'start') slide(p, across, s - room); else if (how === 'center') slide(p, across, (s + end) / 2 - view / 2); else if (s - 8 < was) slide(p, across, s - 8); else if (end + 8 > was + view) slide(p, across, end + 8 - view);
      snap = null;
    }
    if (p.dataset.snap !== undefined) snap = p;
  }
}

const candidate = (s: Box, d: Box, w: Dir) => w === 'left' ? (s.right > d.right || s.left >= d.right) && s.left > d.left : w === 'right' ? (s.left < d.left || s.right <= d.left) && s.right < d.right : w === 'up' ? (s.bottom > d.bottom || s.top >= d.bottom) && s.top > d.top : (s.top < d.top || s.bottom <= d.top) && s.bottom < d.bottom;
const flat = (w: Dir) => w === 'left' || w === 'right';
const beam = (s: Box, d: Box, w: Dir) => (flat(w) ? d.bottom > s.top && d.top < s.bottom : d.right > s.left && d.left < s.right);
const near = (s: Box, d: Box, w: Dir) => Math.max(0, w === 'left' ? s.left - d.right : w === 'right' ? d.left - s.right : w === 'up' ? s.top - d.bottom : d.top - s.bottom);
const far = (s: Box, d: Box, w: Dir) => Math.max(1, w === 'left' ? s.left - d.left : w === 'right' ? d.right - s.right : w === 'up' ? s.top - d.top : d.bottom - s.bottom);
const beyond = (s: Box, d: Box, w: Dir) => (w === 'left' ? s.left >= d.right : w === 'right' ? s.right <= d.left : w === 'up' ? s.top >= d.bottom : s.bottom <= d.top);
const wins = (s: Box, a: Box, b: Box, w: Dir) => (!beam(s, b, w) && beam(s, a, w) ? !beyond(s, b, w) || flat(w) || near(s, a, w) < far(s, b, w) : false);
const cost = (s: Box, d: Box, w: Dir) => { const m = near(s, d, w), n = flat(w) ? (s.top + s.bottom - d.top - d.bottom) / 2 : (s.left + s.right - d.left - d.right) / 2; return 13 * m * m + n * n; };
const better = (s: Box, a: Box, b: Box, w: Dir) => (wins(s, a, b, w) ? true : wins(s, b, a, w) ? false : cost(s, a, w) < cost(s, b, w));

const taps = (e: Element) => [...e.querySelectorAll<HTMLElement>('[data-tap]')].filter(shown);
/** A row that remembers where the remote was takes it there again. */
function inside(e: HTMLElement): HTMLElement | null {
  if (e.dataset.tap !== undefined) return e;
  const to = aims.get(e)?.().find((x) => x && shown(x)) as HTMLElement | undefined; if (to) return to;
  const old = last.get(e) as HTMLElement | undefined; return old && e.contains(old) && shown(old) ? old : taps(e)[0] ?? null;
}
/** The best thing in that direction below `area`. Rows that place the remote themselves count as one thing. */
function find(area: HTMLElement, from: HTMLElement, w: Dir): HTMLElement | null {
  const s = box(from), seen = new Set<HTMLElement>(); let best: HTMLElement | null = null, bestBox: Box | null = null;
  for (const t of taps(area)) {
    if (t === from || t.contains(from)) continue; let c = t;
    for (let p = t.parentElement; p && p !== area; p = p.parentElement) if (p.dataset.guide?.includes('a') && !p.contains(from)) c = p;
    if (seen.has(c)) continue; seen.add(c); const d = box(c);
    if (candidate(s, d, w) && (!bestBox || better(s, d, bestBox, w))) { best = c; bestBox = d; }
  }
  return best && inside(best);
}
/** The guide knows by itself what is above and below: it says whether it took the press. */
export const steer: { by: ((w: Dir) => boolean) | null } = { by: null };
function move(w: Dir) {
  if (!panels.length && steer.by?.(w)) return;
  if (!now || !alive(now)) { settle(); return; }
  for (let p = now.parentElement, top = scope(); p; p = p.parentElement) {
    const wall = p === top || !!p.dataset.guide?.includes(w[0]); if (!wall && !scrolls(p, flat(w))) continue;
    const to = find(p, now, w); if (to) { go(to); return; } if (wall) return;
  }
}
/** Somewhere sensible, when what had the remote is gone: where it was before on this page, or the first thing on it. */
function settle() {
  const old = [...been].reverse().find(alive); if (old) { go(old, true); return; }
  const l = taps(scope()), s = spot; if (!l.length) return; const on = l.filter((x) => { const b = box(x); return b.bottom > 0 && b.top < innerHeight && b.right > 0 && b.left < innerWidth; });
  const first = panels.length || !s ? undefined : on.find((x) => x.closest('[data-guide]') === null); go(first ?? on[0] ?? l[0], true);
}
// Things disappear without a word. The page gets a moment to say itself where the remote goes.
let gone = 0;
setInterval(() => { if (now && alive(now)) { gone = 0; if (document.activeElement !== now && document.hasFocus()) now.focus({ preventScroll: true }); return; } if (++gone >= 2) { gone = 0; settle(); } }, 70);

export function goBack() {
  const p = panels.at(-1); if (p) { p.close(); return; }
  for (const f of [...back].reverse()) if (f()) return;
  root.back();
}
const NAMES: Record<number, string> = { 37: 'left', 38: 'up', 39: 'right', 40: 'down', 13: 'ok', 415: 'play', 19: 'pause', 179: 'playPause', 10252: 'playPause', 413: 'pause', 412: 'rewind', 417: 'fastForward', 10232: 'previous', 10233: 'next', 176: 'next', 177: 'previous', 427: 'channelUp', 428: 'channelDown', 33: 'channelUp', 34: 'channelDown', 10009: 'back', 461: 'back', 27: 'back' };
const KEYS: Record<string, string> = { GoBack: 'back', BrowserBack: 'back', MediaPlayPause: 'playPause', MediaPlay: 'play', MediaPause: 'pause', MediaStop: 'pause', MediaRewind: 'rewind', MediaFastForward: 'fastForward', MediaTrackNext: 'next', MediaTrackPrevious: 'previous', ChannelUp: 'channelUp', ChannelDown: 'channelDown' };
const field = (e: Element | null): HTMLInputElement | null => (e instanceof HTMLInputElement || e instanceof HTMLTextAreaElement ? (e as HTMLInputElement) : null);
export const nameOf = (e: KeyboardEvent) => KEYS[e.key] ?? (/^\d$/.test(e.key) ? e.key : e.keyCode >= 48 && e.keyCode <= 57 && !e.key ? String(e.keyCode - 48) : e.key === 'Backspace' ? 'back' : NAMES[e.keyCode]);
const long = (k: string) => `long${k[0].toUpperCase()}${k.slice(1)}`;
let held: { key: string; at: number; long: boolean; on: HTMLElement | null; seen: number } | null = null;
function down(k: string, again: boolean) {
  const t = performance.now();
  if (again && held?.key === k) { held.seen = t; if (held.long) { if (/^(left|right|up|down)$/.test(k)) move(k as Dir); return; } if (k === 'ok') { const p = held.on && presses.get(held.on); if (t - held.at > 450 && p?.hold) { held.long = true; p.hold(); } return; } if (t - held.at > 350) { held.long = true; tell(long(k), 0); } if (/^(left|right|up|down)$/.test(k)) move(k as Dir); return; }
  if (held) up(held.key); held = { key: k, at: t, long: false, on: now, seen: t };
  if (k === 'ok') { if (!now || !alive(now)) { settle(); held.on = null; } return; }
  tell(k, 0); if (/^(left|right|up|down)$/.test(k)) move(k as Dir);
}
function up(k: string) {
  const h = held; if (h?.key !== k) return; held = null;
  if (k === 'ok') { if (!h.long && h.on && h.on === now && alive(now)) presses.get(now!)?.press?.(); return; }
  tell(h.long ? long(k) : k, 1);
}
// Some TVs forget to say that a key was let go.
setInterval(() => { if (held?.long && performance.now() - held.seen > 900) up(held.key); }, 300);
/** Presses a key as if the remote did it. */
export const press = (k: string) => { if (k === 'back') goBack(); else { down(k, false); up(k); } };
addEventListener('keydown', (e) => {
  const k = nameOf(e), f = field(document.activeElement), typing = !!f && !f.readOnly;
  if (e.ctrlKey || e.metaKey || e.altKey) return;
  if (typing) {
    // The keyboards of TVs have keys of their own for "done" and "cancel".
    if (e.keyCode === 65376 || k === 'ok') { e.preventDefault(); if (!e.repeat) f.dispatchEvent(new CustomEvent('done')); return; }
    if (e.keyCode === 65385 || (k === 'back' && e.key !== 'Backspace')) { e.preventDefault(); f.readOnly = true; return; }
    if (k !== 'up' && k !== 'down') return; f.readOnly = true;
  } else if (f && e.key.length === 1) { f.readOnly = false; return; }
  if (!k) return; e.preventDefault(); e.stopPropagation(); if (k === 'back') { if (!e.repeat) goBack(); return; } down(k, e.repeat || (held?.key === k && performance.now() - held.seen < 300));
}, true);
addEventListener('keyup', (e) => { const k = nameOf(e); if (k) up(k); }, true);
addEventListener('blur', () => { if (held) { const h = held; held = null; if (h.long && h.key !== 'ok') tell(long(h.key), 1); } });
// The pointer of an LG remote: what it is on is where the remote is.
let moved = 0;
addEventListener('mousemove', (e) => { if (!e.movementX && !e.movementY) return; const t = performance.now(); if (t - moved < 60) return; moved = t; const x = (e.target as Element).closest?.<HTMLElement>('[data-tap]'); if (x && x !== now) go(x, true); }, { passive: true });
declare global { interface HTMLElement { requestTVFocus(): void } }
HTMLElement.prototype.requestTVFocus = function () { const e = this.dataset.tap !== undefined ? this : inside(this); if (e) go(e); };
