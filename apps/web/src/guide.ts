import { day, icons, initials, midnight, nowS, span, tagOf, time, type Api, type Channel, type Epg, type ShowRow } from '@mako/core';

const HALF = 1800;
export const esc = (s: string) => s.replace(/[&<>"]/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;' })[c]!);
type Row = HTMLDivElement & { key?: string; ch?: string };
export interface GuideEvents { onPlay(c: Channel): void; onInfo(c: Channel, p: ShowRow): void }
/**
 * The channel grid. Only rows and shows near the viewport exist in the page, so
 * 100,000 channels cost the same as 10. Rows are recycled as you scroll.
 */
export class Guide {
  /** Set while the tuned channel is being watched behind live, in clock times. */
  air: { from: number; edge: number; position: number } | null = null; currentId = ''; favorites = new Set<string>(); recorded = new Set<string>(); events: GuideEvents;
  private api: Api; private epg: Epg; private el: HTMLElement; private box: HTMLElement; private list: Channel[] = []; private horizon = 0;
  private focus: { row: number; t: number } | null = null; private live = new Map<number, Row>(); private pool: Row[] = []; private tick = 0;
  private rowH = 58; private colW = 208; private ppm = 7; private vw = 0; private vh = 0; private t0 = 0; private t1 = 0; private raf = 0; private lastLeft = -1; private tickKey = ''; private bad = new Set<string>();
  private $: Record<'canvas' | 'rows' | 'ticks' | 'past' | 'pill' | 'day', HTMLElement>; private undo: (() => void)[] = [];
  constructor(box: HTMLElement, api: Api, epg: Epg, events: GuideEvents) {
    this.box = box; this.api = api; this.epg = epg; this.events = events;
    box.innerHTML = `<div class="epg" tabindex="0" role="grid" aria-label="TV guide. Use the arrow keys to move and Enter to watch."><div class="canvas"><div class="ticker"><div class="corner"><button class="day" aria-haspopup="listbox"><span></span><svg class="i" viewBox="0 0 24 24" aria-hidden="true">${icons.down.map((p) => `<path d="${p.d}"/>`).join('')}</svg></button><button class="to-now">Now</button></div><div class="ticks"></div><span class="now-pill"></span></div><div class="rows"><div class="past"></div></div></div></div>`;
    const q = <T extends HTMLElement>(s: string) => box.querySelector<T>(s)!;
    this.el = q('.epg'); this.$ = { canvas: q('.canvas'), rows: q('.rows'), ticks: q('.ticks'), past: q('.past'), pill: q('.now-pill'), day: q('.day span') };
    this.measure(); this.setBase();
    this.el.addEventListener('scroll', () => this.schedule(), { passive: true });
    this.el.addEventListener('click', (e) => this.click(e)); this.el.addEventListener('keydown', (e) => this.key(e));
    this.el.addEventListener('error', (e) => { const i = e.target as HTMLImageElement; if (i.tagName === 'IMG') { this.bad.add(i.dataset.id!); i.replaceWith(i.alt); } }, true);
    q('.to-now').onclick = () => this.toNow(true); q('.day').onclick = (e) => this.pickDay(e.currentTarget as HTMLElement);
    const size = new ResizeObserver(() => { this.measure(); this.layout(); }); size.observe(this.el);
    const clock = setInterval(() => this.minute(), 20_000);
    this.undo.push(() => size.disconnect(), () => clearInterval(clock), epg.subscribe(() => this.schedule()), () => cancelAnimationFrame(this.raf));
  }
  destroy() { for (const f of this.undo) f(); this.menu?.remove(); this.box.innerHTML = ''; }
  private menu: HTMLElement | null = null; private shutAt = 0; private days: string[] = []; private onDay = -1;
  /** The list of days, under the button that says which one this is. The browser closes it on a click elsewhere. */
  private pickDay(b: HTMLElement) {
    if (this.menu || Date.now() - this.shutAt < 250) return;
    const m = this.menu = document.createElement('div'), at = b.getBoundingClientRect(); m.className = 'pop pick'; m.popover = 'auto'; m.setAttribute('role', 'listbox'); m.setAttribute('aria-label', 'Day');
    m.innerHTML = this.days.map((d, i) => `<button role="option" aria-selected="${i === this.onDay}">${esc(d)}</button>`).join('');
    m.onclick = (e) => { const i = [...m.children].indexOf((e.target as HTMLElement).closest('button')!); if (i < 0) return; m.hidePopover(); if (!i) this.toNow(true); else this.el.scrollTo({ left: this.x(midnight(nowS(), i) + 8 * 3600) }); };
    m.onkeydown = (e) => { e.stopPropagation(); const l = [...m.children] as HTMLElement[], i = l.indexOf(document.activeElement as HTMLElement), to = { ArrowDown: i + 1, ArrowUp: i - 1, Home: 0, End: l.length - 1 }[e.key]; if (to !== undefined) { e.preventDefault(); l[(to + l.length) % l.length].focus(); } };
    m.addEventListener('toggle', (e) => { if ((e as ToggleEvent).newState === 'closed') { this.shutAt = Date.now(); m.remove(); this.menu = null; } });
    this.box.append(m); m.style.left = `${at.left}px`; m.style.top = `${at.bottom + 6}px`; m.style.maxHeight = `${Math.max(140, innerHeight - at.bottom - 18)}px`; m.showPopover(); (m.children[Math.max(0, this.onDay)] as HTMLElement | undefined)?.focus();
  }
  private measure() {
    const cs = getComputedStyle(this.el), v = (n: string) => parseFloat(cs.getPropertyValue(n));
    this.rowH = v('--row'); this.colW = v('--col'); this.ppm = v('--ppm'); this.vw = this.el.clientWidth; this.vh = this.el.clientHeight;
  }
  private setBase() { this.t0 = Math.floor(nowS() / HALF) * HALF - 2 * 3600; this.t1 = Math.max(this.t0 + 12 * 3600, Math.min(this.horizon, this.t0 + 8 * 86400)); }
  private x(t: number) { return ((t - this.t0) / 60) * this.ppm; }
  private at(x: number) { return this.t0 + (x / this.ppm) * 60; }

  setData(list: Channel[], horizon: number) {
    this.list = list; this.horizon = horizon; if (this.focus && this.focus.row >= list.length) this.focus = null;
    this.setBase(); this.tick++;
    const days = Math.min(8, Math.ceil((this.t1 - midnight(nowS())) / 86400));
    this.days = Array.from({ length: days }, (_, i) => day(midnight(nowS(), i) + 43200).replace(/^(\w{3})\w*day/, '$1')); this.onDay = -1;
    this.layout();
  }
  private layout() {
    this.$.canvas.style.width = `${this.colW + this.x(this.t1)}px`; this.$.rows.style.height = `${this.list.length * this.rowH}px`;
    this.el.setAttribute('aria-rowcount', String(this.list.length)); for (const r of this.live.values()) r.key = '';
    this.drawNow(); this.draw();
  }
  toNow(smooth: boolean) { this.el.scrollTo({ left: Math.max(0, this.x(Math.min(Math.floor(nowS() / HALF) * HALF, nowS() - 330)) - 4), behavior: smooth ? 'smooth' : 'auto' }); }
  toTop() { this.el.scrollTop = 0; }
  reveal(id: string, first: boolean) {
    const i = this.list.findIndex((c) => c.id === id); if (i < 0) return;
    const y = i * this.rowH, top = this.el.scrollTop, room = this.vh - 36;
    if (first || y < top || y + this.rowH > top + room) this.el.scrollTop = Math.max(0, y - (first ? this.rowH : room / 2));
  }
  refresh() { this.tick++; this.schedule(); }
  private minute() {
    if (nowS() - this.t0 > 3 * 3600) { const t = this.at(this.el.scrollLeft); this.setBase(); this.layout(); this.el.scrollLeft = Math.max(0, this.x(t)); }
    this.drawNow(); this.refresh();
  }
  private drawNow() { const x = this.x(nowS()); this.$.past.style.width = `${this.colW + x}px`; this.$.pill.style.left = `${this.colW + x}px`; this.$.pill.textContent = time(Math.floor(nowS() / 60) * 60); this.clear(); }
  /** The time in the red pill hides the half hour it would cover. */
  private clear() {
    const x = this.x(nowS()), half = this.$.pill.offsetWidth / 2 + 4;
    for (const s of this.$.ticks.children as HTMLCollectionOf<HTMLElement>) s.classList.toggle('under', s.offsetLeft < x + half && s.offsetLeft + s.offsetWidth > x - half);
  }
  private schedule() { this.raf ||= requestAnimationFrame(() => { this.raf = 0; this.draw(); }); }

  private draw() {
    const { scrollTop, scrollLeft } = this.el; if (!this.vw) return;
    const first = Math.max(0, Math.floor(scrollTop / this.rowH) - 3), last = Math.min(this.list.length - 1, Math.ceil((scrollTop + this.vh) / this.rowH) + 3);
    // Quantised so small sideways scrolls redraw nothing.
    const step = 480, x0 = (Math.floor(scrollLeft / step) - 1) * step, x1 = (Math.ceil((scrollLeft + this.vw) / step) + 1) * step, from = Math.max(this.t0, this.at(x0)), to = Math.min(this.t1, this.at(x1));
    if (scrollLeft !== this.lastLeft) { this.lastLeft = scrollLeft; this.fit(); }
    const tk = `${x0}|${x1}|${this.t0}|${this.ppm}`;
    if (tk !== this.tickKey) { this.tickKey = tk; let h = ''; for (let t = Math.ceil(from / HALF) * HALF; t < to; t += HALF) h += `<span style="left:${this.x(t)}px">${time(t)}</span>`; this.$.ticks.innerHTML = h; this.clear(); }
    const d = Math.max(0, Math.round((midnight(this.at(scrollLeft + 60)) - midnight(nowS())) / 86400)); if (this.onDay !== d) { this.onDay = d; this.$.day.textContent = this.days[d] ?? ''; }
    for (const [i, r] of this.live) if (i < first || i > last) { this.live.delete(i); r.remove(); this.pool.push(r); }
    const wanted = new Map<number, Set<number>>();
    for (let i = first; i <= last; i++) {
      let r = this.live.get(i);
      if (!r) { r = this.pool.pop() ?? this.makeRow(); r.style.top = `${i * this.rowH}px`; r.key = ''; r.ch = ''; r.setAttribute('aria-rowindex', String(i + 1)); this.live.set(i, r); this.$.rows.append(r); }
      const c = this.list[i], { list, missing } = c.guide ? this.epg.range(c.guide, from, to) : { list: [], missing: [] };
      for (const b of missing) { if (!wanted.has(b)) wanted.set(b, new Set()); wanted.get(b)!.add(c.guide); }
      const key = `${c.id}|${x0}|${x1}|${missing.length}|${this.tick}`; if (r.key === key) continue;
      r.key = key; this.fill(r, c, i, list, missing.length > 0, from, to);
    }
    if (wanted.size) this.epg.want(wanted);
    this.el.setAttribute('aria-activedescendant', this.$.rows.querySelector('.cell.focus')?.id ?? '');
  }
  private makeRow(): Row { const r: Row = document.createElement('div'); r.className = 'erow'; r.setAttribute('role', 'row'); r.innerHTML = '<div class="ch" role="rowheader"></div><div class="cells"></div>'; return r; }
  private fill(r: Row, c: Channel, i: number, list: ShowRow[], loading: boolean, from: number, to: number) {
    const on = c.id === this.currentId, fav = this.favorites.has(c.id), ck = `${c.id}|${fav}`, n = initials(c.name);
    r.className = `erow${on ? ' on' : ''}`; r.dataset.i = String(i);
    if (r.ch !== ck) { r.ch = ck; r.firstElementChild!.innerHTML = `<span class="logo" aria-hidden="true">${c.logo && !this.bad.has(c.id) ? `<img src="${this.api.logo(c.id)}" alt="${esc(n)}" data-id="${esc(c.id)}">` : esc(n)}</span><span class="ch-text"><b title="${esc(c.name)}">${esc(c.name)}</b><small>${c.num}${c.quality ? ` <i>${esc(c.quality)}</i>` : ''}${fav ? ' <em aria-label="Favorite">♥</em>' : ''}</small></span>`; }
    const now = nowS(), f = this.focus?.row === i ? this.focus : null; let h = '', cur = from;
    const blank = (a: number, b: number) => {
      if (b - a < 240) return; const isF = f && f.t >= a && f.t < b, x = this.x(a);
      h += `<div class="cell blank${loading ? ' wait' : ''}${isF ? ' focus' : ''}" ${isF ? 'id="focus-cell"' : ''} role="gridcell" style="left:${x}px;width:${this.x(b) - x - 3}px"><span class="lbl">${loading ? '' : c.guide ? 'Nothing listed' : 'No schedule for this channel'}</span></div>`;
    };
    if (!list.length) blank(from, to);
    else for (const [ix, p] of list.entries()) {
      const s = Math.max(p[1], ix ? cur : p[1]), e = p[2]; if (e <= s) continue;
      if (s > cur) blank(cur, s); cur = Math.max(cur, e);
      const airing = p[1] <= now && p[2] > now, a = Math.max(s, this.t0), x = this.x(a), w = this.x(e) - x - 3; if (w < 3) continue;
      const isF = f && f.t >= a && f.t < e, rec = this.recorded.has(`${c.id}:${p[1]}`), tag = w > 96 ? tagOf(p) : '';
      h += `<div class="cell ${p[5] || c.genre || 'other'}${airing ? ' airing' : ''}${rec ? ' rec' : ''}${isF ? ' focus' : ''}" ${isF ? 'id="focus-cell"' : ''} role="gridcell" data-p="${p[0]}" style="left:${x}px;width:${w}px">${w > 52 ? `<span class="lbl"><b>${esc(p[3])}</b><small>${tag ? `<i class="flag${tag === 'Live' ? ' live' : ''}">${tag}</i>` : ''}${airing ? `${span(e - now)} left` : time(p[1])}${p[4] && w > 190 ? ` · ${esc(p[4])}` : ''}</small></span>` : ''}</div>`;
    }
    if (list.length && cur < to) blank(cur, to);
    if (on && this.air) { const { from: a, edge, position } = this.air, x = this.x(Math.max(a, this.t0)); h += `<i class="kept" style="left:${x}px;width:${Math.max(0, this.x(edge) - x)}px"></i><i class="here" style="left:${this.x(position)}px"></i>`; }
    r.lastElementChild!.innerHTML = h; this.fit(r);
  }
  /** A show that started off screen keeps its title inside the part you can see. */
  private fit(only?: Row) {
    const left = this.el.scrollLeft;
    for (const r of only ? [only] : this.live.values()) for (const cell of r.lastElementChild!.children as HTMLCollectionOf<HTMLElement>) {
      const x = parseFloat(cell.style.left), end = x + parseFloat(cell.style.width), l = cell.firstElementChild as HTMLElement | null; if (!l) continue;
      // With only a sliver of it left, a title would be two letters and dots.
      l.style.maxWidth = x < left && end > left ? `${Math.max(60, end - left)}px` : ''; l.style.visibility = x < left && end - left < 64 ? 'hidden' : ''; if (x > left) break;
    }
  }
  private click(e: MouseEvent) {
    const t = e.target as HTMLElement, row = t.closest<HTMLElement>('.erow'); if (!row) return;
    const c = this.list[Number(row.dataset.i)], cell = t.closest<HTMLElement>('.cell');
    if (cell?.dataset.p) { const p = this.epg.range(c.guide, this.t0, this.t1).list.find((x) => x[0] === Number(cell.dataset.p)); if (p) { this.focus = { row: Number(row.dataset.i), t: Math.max(p[1], this.t0) + 1 }; this.activate(c, p); return; } }
    this.events.onPlay(c);
  }
  private activate(c: Channel, p?: ShowRow) { const n = nowS(); if (p && (p[1] > n || p[2] < n)) this.events.onInfo(c, p); else this.events.onPlay(c); }
  private focused(): { c?: Channel; p?: ShowRow } { const f = this.focus, c = f ? this.list[f.row] : undefined; return c ? { c, p: this.epg.at(c.guide, f!.t) } : {}; }
  private key(e: KeyboardEvent) {
    if (e.target !== this.el || e.ctrlKey || e.metaKey || e.altKey || !this.list.length) return;
    const k = e.key; if (!['ArrowUp', 'ArrowDown', 'ArrowLeft', 'ArrowRight', 'Enter', 'Home', 'End'].includes(k)) return;
    e.preventDefault(); e.stopPropagation();
    if (!this.focus) { this.focus = { row: Math.max(0, this.list.findIndex((c) => c.id === this.currentId)), t: nowS() }; if (k !== 'Enter') { this.showFocus(); return; } }
    const f = this.focus, { c, p } = this.focused();
    if (k === 'Enter') { if (c) this.activate(c, p); return; }
    if (k === 'ArrowDown') f.row = Math.min(this.list.length - 1, f.row + 1); if (k === 'ArrowUp') f.row = Math.max(0, f.row - 1);
    if (k === 'Home') f.row = 0; if (k === 'End') f.row = this.list.length - 1;
    if (k === 'ArrowRight') f.t = Math.min(this.t1 - 60, p ? p[2] + 1 : f.t + HALF); if (k === 'ArrowLeft') f.t = Math.max(this.t0, p ? p[1] - 1 : f.t - HALF);
    // Coming back to what is on now should line up with "now", not its start.
    const n = this.focused().p, now = nowS(); if ((k === 'ArrowLeft' || k === 'ArrowRight') && n && n[1] <= now && n[2] > now) f.t = now;
    this.showFocus();
  }
  private showFocus() {
    const f = this.focus!, y = f.row * this.rowH, top = this.el.scrollTop, room = this.vh - 36;
    if (y < top) this.el.scrollTop = y; else if (y + this.rowH > top + room) this.el.scrollTop = y + this.rowH - room;
    const { p } = this.focused(), x = this.x(p ? Math.max(p[1], this.t0) : f.t), left = this.el.scrollLeft, w = this.vw - this.colW, xe = p ? this.x(p[2]) : x + 100;
    if (xe < left + 60) this.el.scrollLeft = Math.max(0, x - 20); else if (x > left + w - 160) this.el.scrollLeft = x - w / 3; else if (x < left && this.x(f.t) < left) this.el.scrollLeft = Math.max(0, x - 20);
    this.refresh();
  }
}
