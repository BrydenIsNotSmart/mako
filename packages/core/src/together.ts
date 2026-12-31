import { useCallback, useEffect, useRef, useState, useSyncExternalStore } from 'react';
import { ApiError, type Api } from './api.ts';
import { clock } from './format.ts';
import { useApi } from './hooks.ts';
import type { Playback } from './playback.ts';
import type { PlayKind } from './types.ts';

/** Watching together. The server keeps one clock per group; every player follows it, and tells it what its own person does. */
export interface TogetherView {
  code: string; rev: number; kind: PlayKind; id: number | string; delay?: number; /** What everyone wants */ playing: boolean; /** Playing, and nobody has to be waited for */ moving: boolean; position: number;
  /** Changes with every jump. Everyone goes there before it carries on. */ moved: number; you: number; people: { n: number; name: string; device: string }[]; waiting: number[];
  note: { n: number; by: number; who: string; what: 'play' | 'pause' | 'seek' | 'open' | 'join' | 'left'; to: number } | null;
}
export interface TogetherState { code: string; /** Everyone in it, this device included */ people: string[]; /** Something that just happened, or who is being waited for */ line: string }
export interface TogetherHands { /** Something else is on now */ go(kind: PlayKind, id: number | string): void; /** It is over, or never was. `text` says why. */ gone(text: string, joined: boolean): void }

const NOTE = 4500, BEAT = 5000;
export class Together {
  state: TogetherState; view: TogetherView | null = null;
  private api: Api; private p: Playback; private hands: TogetherHands; private code: string; private me = Math.random().toString(36).slice(2, 12);
  private got = 0; private lag = 0; private run = 0; private hold?: AbortController; private timer?: ReturnType<typeof setInterval>; private listeners = new Set<() => void>();
  private pending = 0; private chain: Promise<unknown> = Promise.resolve(); private wish?: { to: number; timer: ReturnType<typeof setTimeout> };
  private applied = 0; private jumped = 0; private slow = 0; private told = ''; private toldAt = 0; private noted = 0; private noteAt = 0; private note = ''; private speed = 1;
  /** How much later than asked for this device starts after a jump, and how long to leave it alone after one. */
  private lead = 0; private rest = 6000; private caught = false;
  constructor(api: Api, p: Playback, code: string, hands: TogetherHands) { this.api = api; this.p = p; this.code = code; this.hands = hands; this.state = { code, people: [], line: '' }; }
  subscribe = (fn: () => void) => { this.listeners.add(fn); return () => { this.listeners.delete(fn); }; };
  snapshot = () => this.state;

  start() {
    if (this.timer) return; this.p.setRate(1); this.speed = 1; this.p.party = (what, to) => this.did(what, to);
    this.timer = setInterval(() => this.tick(), 250); void this.listen(++this.run);
  }
  /** Everybody else carries on. */
  stop(resume = true) {
    if (!this.timer) return; this.away(); this.p.party = null;
    // Somebody who leaves does not wait for the others any more.
    if (resume && this.view?.playing && !this.p.wants) this.p.play();
    void this.api.post(`/together/${this.code}/leave`, { me: this.me }).catch(() => {});
  }
  private away() { this.run++; this.hold?.abort(); clearInterval(this.timer); this.timer = undefined; if (this.wish) { clearTimeout(this.wish.timer); this.wish = undefined; this.pending--; } this.pace(1); }
  /** The app went to the background, or came back. The others do not have to stop for that. */
  asleep(on: boolean) { if (on === !this.timer) return; if (on) { this.p.quietly(() => this.p.pause()); this.stop(false); } else { this.view = null; this.told = ''; this.start(); } }
  /** The next episode, for everyone. */
  open(kind: PlayKind, id: number | string) { this.order({ do: 'open', kind, id }); }

  private async listen(run: number) {
    let wait = 1000; let joined = false;
    while (run === this.run) {
      this.hold = new AbortController();
      try {
        const v = await this.api.call<TogetherView>('POST', `/together/${this.code}/listen`, { me: this.me, rev: joined ? this.view?.rev : undefined }, 40_000, this.hold.signal);
        if (run !== this.run) return; joined = true; wait = 1000; this.heard(v, this.lag);
      } catch (e) {
        if (run !== this.run) return;
        if (e instanceof ApiError && e.status >= 400 && e.status < 500) { this.away(); this.p.party = null; if (e.status === 410) { this.p.pause(); void this.api.post(`/together/${this.code}/leave`, { me: this.me }).catch(() => {}); } this.hands.gone(e.status === 404 ? 'Watching together has ended.' : e.message, joined || !!this.view); return; }
        await new Promise((r) => setTimeout(r, wait)); wait = Math.min(wait * 2, 5000);
      }
    }
  }
  /** `lag`: seconds the answer was on its way */
  private heard(v: TogetherView, lag: number) {
    if (this.view && v.rev < this.view.rev) return;
    this.view = v; this.got = Date.now() - lag * 1000 + (v.delay ?? 0);
    if (v.note && v.note.n > this.noted) { if (v.note.by !== v.you && (this.noted || v.note.what === 'pause')) { this.note = this.words(v.note); this.noteAt = Date.now(); } this.noted = v.note.n; } else if (!v.note) this.noted ||= 1;
    this.tick();
  }
  /** Where everybody is by now. */
  get target() { const v = this.view!; return v.position + (v.moving ? Math.max(0, Date.now() - this.got) / 1000 : 0); }
  private name(n: number, or = 'Somebody') { const all = this.view!.people, x = all.find((y) => y.n === n); return !x ? or : all.some((y) => y !== x && y.name === x.name) ? `${x.name} (${x.device})` : x.name; }
  private words(n: NonNullable<TogetherView['note']>) { const who = this.name(n.by, n.who); return n.what === 'play' ? `${who} pressed play` : n.what === 'pause' ? `${who} paused` : n.what === 'seek' ? this.view?.kind === 'channel' ? `${who} moved on the live timeline` : `${who} went to ${clock(n.to)}` : n.what === 'open' ? `${who} switched what’s playing` : n.what === 'join' ? `${who} is watching too` : `${who} left`; }

  /* What this person does */
  private did(what: 'play' | 'pause' | 'seek', to?: number) {
    // A run of quick steps is one jump.
    if (what === 'seek') { if (this.wish) clearTimeout(this.wish.timer); else this.pending++; this.wish = { to: to!, timer: setTimeout(() => this.flush(), 350) }; return; }
    this.flush(); this.order({ do: what, ...(what === 'pause' && { to: this.p.state.position }) });
  }
  private flush() { const w = this.wish; if (!w) return; clearTimeout(w.timer); this.wish = undefined; this.order({ do: 'seek', to: w.to }); this.pending--; }
  private order(o: Record<string, unknown>) {
    const on = this.view?.id, onKind = this.view?.kind; this.pending++;
    this.chain = this.chain.then(() => this.tell({ ...o, on, onKind })).catch((error) => {
      this.note = o.do === 'open' && error instanceof ApiError && error.status === 404 ? 'This item isn’t available to everyone in the group.' : 'Couldn’t send that change to the group.';
      this.noteAt = Date.now();
    }).finally(() => { this.pending--; this.tick(); });
  }
  private async tell(o: Record<string, unknown> = {}) {
    const v = this.view, s = this.p.state, run = this.run, t = Date.now(); if (!v) return;
    this.toldAt = t; const r = await this.api.post<TogetherView>(`/together/${this.code}`, { me: this.me, seen: this.applied, ready: this.ready, on: v.id, onKind: v.kind, position: s.session && s.item?.kind === v.kind && s.item.id === v.id && s.status !== 'loading' ? s.position : undefined, ...o });
    if (run !== this.run) return; const lag = (Date.now() - t) / 2000; this.lag = this.lag ? Math.min(this.lag * 1.1, lag) : lag; this.heard(r, lag);
  }

  /* Keeping up */
  private get ready() {
    const s = this.p.state, busy = !s.session && s.status !== 'error' || s.status === 'loading' || s.seeking !== null;
    if (s.status === 'error') return true;
    if (!busy) this.slow = 0; else if (!this.slow) this.slow = Date.now();
    // Very short waits are over before the others could stop.
    return Date.now() - this.jumped > 300 && (!busy || this.jumped < this.slow && !!s.session && Date.now() - this.slow < 1200 && this.told.startsWith('true'));
  }
  private pace(r: number) { if (r !== this.speed) { this.speed = r; this.p.engine?.rate(r); } }
  private tick() {
    const v = this.view, p = this.p; if (!v || !this.timer) return;
    const s = p.state, now = Date.now();
    this.show(now);
    if (!this.pending && (s.item?.kind !== v.kind || s.item.id !== v.id)) { this.applied = v.moved; this.jumped = now; this.caught = false; void p.open({ kind: v.kind, id: v.id }, v.kind === 'channel' && !v.position ? undefined : Math.max(0, this.target)); this.hands.go(v.kind, v.id); }
    if (!this.pending) this.follow(v, now);
    const say = `${this.ready} ${this.applied}`;
    if (say !== this.told || now - this.toldAt > BEAT) { this.told = say; void this.tell().catch(() => { this.told = ''; }); }
  }
  private follow(v: TogetherView, now: number) {
    const p = this.p, s = p.state; if (!s.session || s.item?.kind !== v.kind || s.item.id !== v.id || s.status === 'error') return;
    const live = v.kind === 'channel', moving = v.moving && now >= this.got;
    const target = live ? v.position ? Math.max(s.from, this.target) : s.position : Math.min(this.target, s.duration), alone = v.people.length < 2, off = target - s.position, busy = s.status === 'loading' || s.seeking !== null;
    if (v.moved !== this.applied) {
      this.applied = v.moved; this.caught = false; this.rest = 6000;
      if (Math.abs(off) > 0.5) { this.jumped = now; p.quietly(() => p.seek(target)); return; }
    }
    if (s.status === 'ended') return;
    if (moving && !p.wants) p.quietly(() => p.play()); else if (p.wants && (!v.playing || !moving && s.status === 'playing')) p.quietly(() => p.pause());
    // One person alone sets the clock. At the very end there is nothing left to catch up with.
    if (alone || busy || (!live && target > s.duration - 3)) { this.pace(1); return; }
    const far = Math.abs(off);
    if (!moving) { this.pace(1); if (s.status === 'paused' && far > 0.7 && now - this.jumped > 2000) { this.jumped = now; p.quietly(() => p.seek(target)); } return; }
    if (now - this.jumped < 1200) return;
    // Still behind after the last try: this device needs a head start.
    if (this.caught) { this.caught = false; this.lead = Math.min(10, Math.max(0, this.lead + off)); }
    if (far > 2.5) { if (now - this.jumped > this.rest) { this.jumped = now; this.rest = Math.min(this.rest * 2, 60_000); this.caught = true; p.quietly(() => p.seek(live ? target : Math.min(target + this.lead, s.duration - 1))); } else this.pace(off > 0 ? 1.1 : 0.9); return; }
    // Small differences go away without anyone noticing.
    if (far > 0.35) this.pace(1 + Math.sign(off) * (far > 0.6 ? 0.1 : 0.05)); else if (far < 0.12) this.pace(1);
  }
  private show(now: number) {
    const v = this.view!, people = v.people.map((x) => this.name(x.n)), late = v.waiting.filter((n) => n !== v.you).map((n) => this.name(n));
    const line = now - this.noteAt < NOTE ? this.note : late.length ? `Waiting for ${late.join(' and ')}` : '';
    if (line === this.state.line && people.join() === this.state.people.join()) return;
    this.state = { code: this.code, people, line }; for (const l of this.listeners) l();
  }
}

const NOBODY: TogetherState = { code: '', people: [], line: '' }, silent = () => () => {}, none = () => NOBODY;
// A live guide can start a group without joining it until the full player opens.
export function useStartTogether(p: Playback, enter: (code: string) => void) {
  const api = useApi();
  const begin = useCallback(async () => {
    const s = p.state; if (!s.item) return;
    const r = await api.post<{ code: string }>('/together', { kind: s.item.kind, id: s.item.id, position: s.position, playing: s.status !== 'paused' && s.status !== 'ended' });
    if (p.state.item === s.item) enter(r.code);
  }, [api, p, enter]);
  return { party: null, ...NOBODY, begin };
}

/** For the screen that plays. `code` comes from its address; `hands.go` and `enter` change that address. */
export function useTogether(p: Playback, code: string | null | undefined, hands: TogetherHands & { enter(code: string): void }) {
  const api = useApi(), h = useRef(hands), [party, set] = useState<Together | null>(null); h.current = hands;
  useEffect(() => {
    if (!code) { set(null); return; }
    const t = new Together(api, p, code, { go: (k, i) => h.current.go(k, i), gone: (x, j) => { set(null); h.current.gone(x, j); } }); set(t); t.start();
    return () => t.stop();
  }, [api, p, code]);
  const state = useSyncExternalStore(party?.subscribe ?? silent, party?.snapshot ?? none, party?.snapshot ?? none);
  const { begin } = useStartTogether(p, hands.enter);
  return { party, ...state, begin };
}
