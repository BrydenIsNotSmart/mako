import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import { ApiError, type Api } from './api.ts';
import { audioLabel, subLabel } from './format.ts';
import { useApi, useGet } from './hooks.ts';
import type { Playback, PlayState } from './playback.ts';
import type { PlayKind } from './types.ts';

/** A phone as the remote. Every TV app keeps a request open at the server; what a phone asks for comes back as its answer. */
export type TvKey = 'up' | 'down' | 'left' | 'right' | 'ok' | 'back' | 'home';
export interface TvPlay {
  kind: PlayKind; id: string; titleId: number | null; title: string; sub: string; art: string | null; status: PlayState['status']; error: string; position: number; duration: number;
  /** On a channel, in clock times: the oldest moment kept, the newest, where the TV is, and seconds behind. */
  live: { from: number; edge: number; at: number; behind: number } | null;
  audio: [number, string][]; audioIndex: number | null; subs: [string, string][]; subtitle: string | null; next: boolean;
}
export interface TvState { page: string; can: { keys: boolean; volume: boolean }; play: TvPlay | null }
export interface Tv { id: number; name: string; user: string; mine: boolean; on: boolean; rev: number; /** Milliseconds since the TV said this */ age: number; state: TvState | null; seen?: number }
export type TvOrder = { do: 'play' | 'pause' | 'toggle' | 'stop' | 'live' | 'next' | 'mute' | /** The person or their look changed */ 'renew' } | { do: 'skip' | 'zap' | 'volume'; by: number } | { do: 'seek'; to: number } | { do: 'key'; key: TvKey } | { do: 'open'; kind: PlayKind; id: string | number; from?: number } | { do: 'sub'; id: string | null } | { do: 'audio'; id: number } | { do: 'search' | 'say'; text: string };

/* ---------- On the TV ---------- */

/** Whatever is playing, and what only its screen knows how to do. */
export interface Stage { playback: Playback; stop(): void; next?(): void; zap?(by: number): void }
export interface Hands { can: TvState['can']; page(): string; open(o: { kind: PlayKind; id: string | number; from?: number }): void; key(k: TvKey): void; volume(by: number): void; search(text: string): void; say(text: string): void; renew(): void }
export class TvLink {
  private api: Api; private hands: Hands; private stage: Stage | null = null; private run = 0; private hold?: AbortController; private timer?: ReturnType<typeof setInterval>; private soon?: ReturnType<typeof setTimeout>; private sent = { what: '', at: 0, position: 0, moving: false };
  constructor(api: Api, hands: Hands) { this.api = api; this.hands = hands; }

  start() { if (this.timer) return; this.sent.what = ''; void this.listen(++this.run); this.timer = setInterval(() => void this.report(true), 15_000); void this.report(true); }
  stop() { this.run++; this.hold?.abort(); clearInterval(this.timer); this.timer = undefined; clearTimeout(this.soon); this.soon = undefined; }
  /** A screen that plays something says so, and takes it back when it goes. */
  enter(stage: Stage) { this.stage = stage; const off = stage.playback.subscribe(() => this.changed()); this.changed(); return () => { off(); if (this.stage === stage) { this.stage = null; this.changed(); } }; }
  changed() { if (this.timer && !this.soon) this.soon = setTimeout(() => { this.soon = undefined; void this.report(false); }, 150); }

  private async listen(run: number) {
    let after: number | undefined, wait = 1000;
    while (run === this.run) {
      this.hold = new AbortController();
      try {
        const r = await this.api.call<{ after: number; orders: TvOrder[] }>('POST', '/tv/listen', { after }, 40_000, this.hold.signal);
        if (run !== this.run) return;
        after = r.after; wait = 1000; for (const o of r.orders) { try { this.obey(o); } catch { /* one that fails must not end the rest */ } }
      } catch (e) {
        if (run !== this.run || e instanceof ApiError && e.status === 401) return;
        await new Promise((r) => setTimeout(r, wait)); wait = Math.min(wait * 2, 15_000);
      }
    }
  }
  private obey(o: TvOrder) {
    const s = this.stage, p = s?.playback, h = this.hands;
    switch (o.do) {
      case 'key': h.key(o.key); break; case 'open': h.open(o); break; case 'volume': h.volume(o.by); break; case 'mute': h.volume(0); break; case 'search': h.search(o.text); break; case 'say': h.say(o.text); break; case 'renew': h.renew(); break;
      case 'play': p?.play(); break; case 'pause': p?.pause(); break; case 'toggle': p?.toggle(); break; case 'skip': p?.skip(o.by); break; case 'live': p?.goLive(); break;
      case 'seek': p?.seek(p.state.session?.live ? p.moment(o.to) : o.to); break;
      case 'stop': s?.stop(); break; case 'next': s?.next?.(); break; case 'zap': s?.zap?.(o.by); break;
      case 'sub': void p?.setSubtitle(o.id); break; case 'audio': p?.setAudio(o.id); break;
    }
  }
  private play(): TvPlay | null {
    const p = this.stage?.playback, s = p?.state; if (!p || !s?.item || s.status === 'idle') return null;
    const x = s.session;
    return {
      kind: s.item.kind, id: String(s.item.id), titleId: x?.titleId ?? null, title: x?.title ?? '', sub: x?.subtitle ?? '', art: x?.art ?? null, status: s.seeking !== null ? 'loading' : s.status, error: s.error, position: s.position, duration: s.duration,
      live: x?.live ? { from: p.clock(s.from), edge: p.clock(s.edge), at: p.clock(s.position), behind: s.behind } : null,
      audio: x?.audio.map((a) => [a.index, audioLabel(a)]) ?? [], audioIndex: x?.audioIndex ?? null, subs: x?.subs.map((b, i) => [b.id, subLabel(b, i)]) ?? [], subtitle: s.subtitle, next: !!x?.next && !!this.stage?.next,
    };
  }
  private async report(anyway: boolean) {
    const play = this.play(), state: TvState = { page: this.hands.page(), can: this.hands.can, play }, now = Date.now();
    const what = JSON.stringify({ ...state, play: play && { ...play, position: 0, live: play.live && play.live.behind < 6 } }), position = play?.position ?? 0, moving = play?.status === 'playing';
    // The phone moves the clock on by itself, so only a jump is news.
    const guess = this.sent.position + (this.sent.moving ? (now - this.sent.at) / 1000 : 0);
    if (!anyway && what === this.sent.what && Math.abs(guess - position) < 2) return;
    this.sent = { what, at: now, position, moving };
    await this.api.post('/tv/state', state).catch(() => { this.sent.what = ''; });
  }
}

/* ---------- On the phone ---------- */

export const useTvs = (poll?: number | false) => useGet<Tv[]>(['tvs'], poll === false ? null : '/tvs', { poll: poll || undefined, stale: 0 });
/** One TV, kept up to date for as long as `on`. */
export function useTv(id: number | null, on = true) {
  const api = useApi(), [tv, set] = useState<(Tv & { at: number }) | null>(null), chain = useRef<Promise<unknown>>(Promise.resolve()), waiting = useRef(0);
  useEffect(() => {
    if (id === null) { set(null); return; } if (!on) return;
    let off = false, rev: number | undefined; const stop = new AbortController(); set((t) => (t?.id === id ? t : null));
    void (async () => {
      while (!off) {
        try { const t = await api.call<Tv>('GET', `/tvs/${id}${rev === undefined ? '' : `?rev=${rev}`}`, undefined, 40_000, stop.signal); if (off) return; rev = t.rev; set({ ...t, at: Date.now() - t.age }); if (!t.on) await new Promise((r) => setTimeout(r, 2000)); }
        catch (e) { if (off || e instanceof ApiError && (e.status === 401 || e.status === 404)) return; await new Promise((r) => setTimeout(r, 2000)); }
      }
    })();
    return () => { off = true; stop.abort(); };
  }, [api, id, on]);
  /** One after the other, so quick presses arrive in the order they were made. */
  const send = useCallback((o: TvOrder) => { if (id === null || waiting.current > 12) return Promise.resolve(); waiting.current++; const p = chain.current.then(() => api.post(`/tvs/${id}`, o)).finally(() => { waiting.current--; }); chain.current = p.catch(() => {}); return p; }, [api, id]);
  return useMemo(() => ({ tv, send }), [tv, send]);
}
/** Where a TV is by now, from what it said last. */
export function tvAt(t: { at: number }, p: TvPlay): { position: number; live: TvPlay['live'] } {
  const gone = Math.max(0, (Date.now() - t.at) / 1000), on = p.status === 'playing' ? gone : 0;
  return { position: p.duration ? Math.min(p.duration, p.position + on) : p.position + on, live: p.live && { from: p.live.from, edge: p.live.edge + gone, at: p.live.at + on, behind: p.live.behind + gone - on } };
}
