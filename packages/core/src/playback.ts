import { AUTO, Automatic, type Memory } from './auto.ts';
import { ApiError, type Api } from './api.ts';
import { cuesAt, parseVtt, type Cue } from './subtitles.ts';
import type { AirWindow, Caps, Engaged, Marker, Measured, PlayKind, PlaySession, Signal, SubTrack } from './types.ts';

export { AUTO } from './auto.ts';

/** What a platform has to provide: hls.js and a video element on the web, ExoPlayer or AVPlayer on native. Times are the engine's own, except on live channels: there they are moments on the channel's timeline, read from the playlist's dates. */
export interface Engine {
  /** Fill a second player, then return the handoff to run while the first is still playing. */
  prepare?(url: string, hls: boolean, offset: number, signal: AbortSignal): Promise<() => number>;
  load(src: { url: string; hls: boolean; live: boolean; start: number; /** How long it goes on from its beginning, 0 when nobody knows */ length: number; /** The sound track in the file, when the file itself is played */ track?: number }): void; play(): void; pause(): void; seek(t: number): void; rate(r: number): void; stop(): void; /** Counted since `load` */ stats?(): Engaged; /** Switches the sound without starting over. */ sound?(track: number): void; /** Draws a subtitle that is a picture, from the file itself. Without this the server draws it in. */ picture?(track: number | null): void; /** Goes on by itself when the server is reached another way */ roams?: boolean }
export interface EngineEvents { time(position: number, buffered: number, seekable: number, first?: number): void; playing(): void; paused(): void; waiting(): void; ended(): void; failed(gone: boolean): void }
export interface Prefs { get<T>(key: string, or: T): T; set(key: string, value: unknown): void }

export interface Item { kind: PlayKind; id: number | string; file?: number; /** The playlist (p12) or show (t34) it belongs to, and how that is shuffled: 0 is in order */ queue?: string; seed?: number }
export interface PlayState {
  status: 'idle' | 'loading' | 'playing' | 'paused' | 'ended' | 'error'; error: string; item: Item | null; session: PlaySession | null;
  position: number; buffered: number; duration: number; seeking: number | null;
  /** Live only: the oldest moment that can be watched, the newest, and how far behind it this person is. */
  from: number; edge: number; behind: number; /** Only for a channel from an antenna */ signal: Signal | null;
  subtitle: string | null; loadingSubs: boolean; quality: number; rate: number;
  /** Seconds the subtitles come later, or earlier below zero */ delay: number;
  /** When it turns itself off: a moment in milliseconds, or once this one is over */ sleep: number | 'end' | null;
  /** It went on by itself for so long that it asks whether anybody is still there */ asking: boolean;
}
const IDLE: PlayState = { status: 'idle', error: '', item: null, session: null, position: 0, buffered: 0, duration: 0, from: 0, edge: 0, behind: 0, signal: null, seeking: null, subtitle: null, loadingSubs: false, quality: 0, rate: 1, delay: 0, sleep: null, asking: false };
type Stream = PlaySession & { local?: boolean; kbps?: number; overlap?: boolean };
interface Ready { session: Stream; take?: () => number }
export const QUALITIES = [{ value: AUTO, label: 'Automatic' }, { value: 0, label: 'Original' }, { value: 1080, label: '1080p' }, { value: 720, label: '720p' }, { value: 480, label: '480p' }];
/** Seconds behind that still count as watching live. */
export const LATE = 6;
/** What can be skipped by itself, and the setting for it on each device. */
export const SKIPS = { intro: 'skipIntros', recap: 'skipIntros', ads: 'skipAds', credits: 'skipCredits' } as const;
export const SKIP_NAMES = { intro: 'Skip intro', recap: 'Skip recap', ads: 'Skip commercials', credits: 'Skip credits' } as const;
export const SKIP_LINES = [['skipIntros', 'Skip intros by itself'], ['skipCredits', 'Skip credits by itself'], ['skipAds', 'Skip commercials by itself']] as const;
/** Set by itself on devices that say they play surround sound but stand still over it. */
export const STEREO = 'stereo';
/** Whether to ask if anybody is still watching: after this many episodes that began by themselves, and this long without anybody touching anything. */
export const STILL = 'still';
const STILL_AFTER = 3, STILL_LONG = 90 * 60_000;
/** How many began by themselves since somebody touched something, and when that was. The apps make a new player for the next episode, so this is not kept in one. */
const vigil = { alone: 0, touched: Date.now(), led: false }, woken = () => { vigil.alone = 0; vigil.touched = Date.now(); };
/** Minutes for the sleep timer. */
export const SLEEPS = [15, 30, 45, 60, 90];
/** How subtitles look on this device. The first of each is how they always were. */
export const SUB_SIZES = [['1', 'Normal'], ['0.8', 'Small'], ['1.25', 'Large'], ['1.6', 'Very large']] as const;
export const SUB_LOOKS = [['box', 'White on dark'], ['shadow', 'White with a shadow'], ['yellow', 'Yellow with a shadow']] as const;
export const RATES = [0.75, 1, 1.25, 1.5, 2];

/**
 * Everything about watching that is not drawing it. A repackaged or converted stream starts wherever
 * it was asked to, so the real position is always `session.offset` plus the engine's time.
 */
export class Playback implements EngineEvents {
  state: PlayState; engine!: Engine;
  private api: Api; private caps: Caps; private prefs: Prefs;
  private listeners = new Set<() => void>(); private run = 0; private mode = ''; private burn?: number; /** The picture subtitle has to be drawn in by the server after all */ private drawn = false; private audio?: number; private cues: Cue[] = [];
  private win: (AirWindow & { at: number }) | null = null; /** How far behind the newest moment a player sits when it is as live as it gets. */ private rest = 10; /** Watching live: nobody paused or went back since. */ private follow = false; private ticker?: ReturnType<typeof setInterval>; private since = 0;
  /** Where it was asked to begin, and whether it ever did. Until then nobody knows where this person stopped. */ private from?: number; private begun = false; /** Counts the subtitles that were asked for: only the last ones count. */ private asksub = 0;
  private pinger?: ReturnType<typeof setInterval>; private seeker?: ReturnType<typeof setTimeout>; private guard?: ReturnType<typeof setTimeout>; private retries = 0; private started = false; private want = true;
  constructor(api: Api, caps: Caps, prefs: Prefs) { this.api = api; this.caps = caps; this.prefs = prefs; this.state = { ...IDLE, quality: prefs.get('quality', AUTO) }; }
  /* How well it goes. Counted anew for every stream the server makes. */
  private stalls = 0; private stalled = 0; private stuck = 0; private errors = 0; private carried = 0; private startup: number | null = null; private asked = 0; private moved = 0; private told = '';
  /** Ends a wait. Very short ones cannot be seen. */
  private settle() { const s = this.stuck ? (Date.now() - this.stuck) / 1000 : 0; this.stuck = 0; if (s >= 0.25) { this.stalls++; this.stalled += s; } }
  get measured(): Measured {
    const { recovered = 0, ...e } = this.engine?.stats?.() ?? {}, now = this.stuck ? (Date.now() - this.stuck) / 1000 : 0, on = now >= 0.25;
    return { ...e, stalls: this.stalls + (on ? 1 : 0), stalled: Math.round((this.stalled + (on ? now : 0)) * 100) / 100, errors: this.errors + recovered, startup: this.startup };
  }
  subscribe = (fn: () => void) => { this.listeners.add(fn); return () => { this.listeners.delete(fn); }; };
  snapshot = () => this.state;
  private set(p: Partial<PlayState>) { this.state = { ...this.state, ...p }; for (const l of this.listeners) l(); }

  private auto?: Automatic; private ahead = 0; private announced = false;
  private get address() { return 'auto.' + (this.api.base || this.api.key || (typeof location === 'undefined' ? '' : location.origin)); }
  private get film() { return !this.party && !this.engine?.picture && !this.api.key?.startsWith('kept:') && (this.state.item?.kind === 'movie' || this.state.item?.kind === 'episode'); }
  get quality() { return this.state.quality === AUTO ? this.film ? this.auto?.quality ?? 0 : 0 : this.state.quality; }
  get choices() {
    const q = this.film ? this.state.quality : this.quality, h = this.state.session?.height;
    return QUALITIES.filter(({ value: v }) => v === AUTO ? this.film : !v || !h || v < h || v === q).map(({ value, label }) => ({
      value, on: value === q, label: value === AUTO && q === AUTO ? label + ' · ' + (this.quality ? this.quality + 'p' : 'Original') : !value && h ? label + ' (' + h + 'p)' : label,
    }));
  }
  /** Consumed once, even when the player moves between screens. */
  notice = '';
  private remember() { this.auto = this.state.quality === AUTO && this.film ? new Automatic(Date.now, this.prefs.get<Memory | undefined>(this.address, undefined)) : undefined; }
  private get hidden() { return typeof document !== 'undefined' && document.hidden; }
  /** Plain files have no HLS bandwidth estimate. Measure the media added to the buffer over a few seconds. */
  private flow?: { at: number; end: number; kbps: number };
  private throughput(s: Stream) {
    const speed = this.engine.stats?.().bandwidth;
    if (speed || !s.kbps || s.hls) return speed ?? 0;
    const at = Date.now(), end = this.state.buffered, was = this.flow;
    if (!was || end < was.end) this.flow = { at, end, kbps: 0 };
    else if (at - was.at >= 3000) this.flow = { at, end, kbps: (end - was.end) * s.kbps * 1000 / (at - was.at) };
    return this.flow?.kbps ?? 0;
  }
  private sample() {
    const s: Stream | null = this.state.session, a = this.auto;
    if (!a || !s || !this.started || this.pending || !this.film || this.hidden || !this.want || this.state.seeking !== null) { a?.reset(); return; }
    const playing = this.state.status === 'playing';
    if (!playing && this.state.status !== 'loading') { a.reset(); return; }
    const q = a.check({ height: s.height, original: s.kbps ?? 0, local: s.local ?? true, slow: s.mode === 'transcode' && this.ahead < 2, bandwidth: this.throughput(s) }, playing);
    if (q !== undefined) this.change(q);
  }
  private apply(step: number) {
    const memory = this.auto!.applied(step);
    if (!memory) return;
    this.prefs.set(this.address, memory);
    if (!this.announced) { this.notice = `Lowered to ${step}p for your connection`; this.announced = true; }
  }

  /** `start` undefined resumes where this person stopped. */
  open(item: Item, start?: number) { if (vigil.led) { vigil.led = false; vigil.alone++; } else woken(); void this.close(); this.mode = ''; this.off ??= this.api.onMove?.(() => this.moveOn()); this.burn = undefined; this.drawn = false; this.audio = undefined; this.cues = []; this.leapt.clear(); this.retries = this.cut = 0; this.plain = false; this.want = true; this.begun = false; this.from = start; this.set({ ...IDLE, quality: this.state.quality, sleep: this.state.sleep, /* Whoever watches a show faster wants the next one like that too. */ rate: item.kind === 'channel' || this.party ? 1 : this.state.rate, item, position: start ?? 0 }); this.announced = false; this.notice = ''; this.remember(); return this.begin(start); }
  private request(item: Item, start?: number, seen?: number, quality = this.quality, overlap = false): Promise<Stream> {
    return this.api.play({ ...item, start, seen: item.kind === 'channel' ? seen ?? 0 : undefined, caps: this.prefs.get(STEREO, false) || this.plain ? { ...this.caps, surround: false } : this.caps, mode: this.mode, audio: this.audio, lang: this.prefs.get('audio', ''), burn: this.engine.picture && !this.drawn ? undefined : this.burn, quality, overlap });
  }
  private drop(s: PlaySession) { return this.api.delete(`/play/${s.id}`).catch(() => {}); }
  private pending?: AbortController; private changing: Promise<void> = Promise.resolve();
  /** Keep only the last pick. Even a superseded POST must finish so we can return its place on the server. */
  private change(step?: number) {
    const old: Stream | null = this.state.session, item = this.state.item;
    if (!item || !this.film || !old?.overlap || !this.started || (!this.engine.prepare && step === undefined)) { void this.begin(this.here(), old?.live ? this.state.position : undefined, undefined, step); return; }
    this.pending?.abort(); this.pending = new AbortController(); const { signal } = this.pending;
    this.changing = this.changing.then(async () => {
      if (signal.aborted) return;
      let next: Stream | undefined;
      try {
        next = await this.request(item, this.state.position, undefined, step, true);
        if (signal.aborted) return;
        const take = await this.engine.prepare?.(this.api.url(next.url), next.hls, next.offset - old.offset, signal);
        if (signal.aborted) return;
        const session = next; next = undefined; this.pending = undefined;
        await this.begin(this.state.position, undefined, { session, take }, step);
      } catch (e) {
        if (signal.aborted) return;
        // A full server cannot help. A single free place after stopping the old conversion can.
        const status = e instanceof ApiError ? e.status : 0;
        if (step !== undefined && (status === 429 || (status === 409 && old.mode !== 'transcode'))) { this.pending = undefined; this.auto?.noRoom(); return; }
        if (next) { await this.drop(next); next = undefined; }
        if (signal.aborted || this.state.session?.id !== old.id) return;
        if (step !== undefined && status !== 409 && this.auto && (!step || step > this.auto.quality) && this.auto.quality) { this.auto.reject(step); step = undefined; }
        await this.begin(this.state.position, undefined, undefined, step);
      } finally { if (next) await this.drop(next); }
    });
  }
  private async begin(start?: number, /** Live only: what was shown already and should not come again. */ seen?: number, ready?: Ready, step?: number): Promise<void> {
    this.pending?.abort(); this.pending = undefined; this.auto?.reset(); this.ahead = 0; this.flow = undefined;
    const run = ++this.run, item = this.state.item; clearTimeout(this.seeker); this.unwind(); this.asksub++; this.stray = null; this.target = null; if (!item) return;
    const old = this.state.session, { stalls, errors } = this.measured;
    // What this stream still has to say has to arrive before it is gone.
    const said = old && `${stalls} ${errors}` !== this.told ? this.ping() : null;
    this.stalls = this.stalled = this.stuck = 0; this.errors = this.carried; this.carried = 0; this.startup = null; this.asked = Date.now(); this.told = '0 0';
    this.started = false; if (!ready?.take) this.engine.stop(); this.set({ status: 'loading', error: '', loadingSubs: false });
    if (ready) {
      if (old) void Promise.resolve(said).then(() => this.drop(old));
    } else {
      // The old stream goes first: some TV providers allow only one connection.
      await Promise.race([this.leaving, new Promise((r) => setTimeout(r, 2000))]);
      if (said) await Promise.race([said, new Promise((r) => setTimeout(r, 1500))]);
      if (old) await Promise.race([this.drop(old), new Promise((r) => setTimeout(r, 4000))]);
      if (run !== this.run) return;
    }
    try {
      const s = ready?.session ?? await this.request(item, start, seen, step);
      if (run !== this.run) { void this.api.delete(`/play/${s.id}`).catch(() => {}); return; }
      if (this.burn !== undefined && !this.drawn && this.engine.picture && s.mode !== 'direct') { this.drawn = true; this.state.session = s; return this.begin(start, seen, undefined, step); }
      if (ready) s.start = ready.take ? s.offset + ready.take() : Math.max(s.offset, this.state.position);
      if (step !== undefined && this.auto) this.apply(step);
      this.begun = true; this.set({ session: s, duration: s.duration, position: s.start, seeking: null, behind: 0 });
      this.since = s.start; this.follow = !!s.live && start === undefined;
      // The tuner needs a few seconds before it knows how good the signal is.
      if (s.live) { this.set({ signal: s.signal ?? null }); setTimeout(() => { if (run === this.run && !s.signal) void this.ping(); }, 5_000); }
      if (s.window) { this.heard(s.window); this.ticker = setInterval(() => this.tick(), 1000); }
      if (!ready?.take) this.engine.load({ url: this.api.url(s.url), hls: s.hls, live: !!s.live, start: s.live ? 0 : Math.max(0, s.start - s.offset), length: s.live ? 0 : Math.max(0, s.duration - s.offset), track: s.mode === 'direct' ? s.audioIndex ?? undefined : undefined });
      if (this.burn !== undefined && !this.drawn) this.engine.picture?.(this.burn);
      if (this.want) this.engine.play(); else if (ready?.take) this.paused();
      this.engine.rate(this.state.rate);
      this.pinger = setInterval(() => this.ping(), 10_000);
      this.steps = this.still = 0; this.spot = NaN; this.watcher = setInterval(() => this.watch(), 1000);
      this.guard = setTimeout(() => { if (run === this.run && !this.started && this.state.status === 'loading') this.failed(false); }, 45_000);
      // What somebody chose while this was on its way is read from the new stream: the old one is gone, and its subtitles with it.
      if (this.burn === undefined && !this.cues.length) { const on = this.state.subtitle; if (on && s.subs.some((x) => x.id === on && x.text)) void this.setSubtitle(on, false); else { if (on) this.set({ subtitle: null }); this.autoSubtitle(s); } }
    } catch (e) {
      if (run !== this.run) return;
      if (ready) void this.drop(ready.session);
      if (e instanceof ApiError && e.status === 429 && this.auto && (step !== undefined || this.quality)) {
        this.auto.noRoom(); if (step === undefined) this.auto.quality = 0;
        return this.begin(start, seen);
      }
      // A server that restarts is back in a moment, and so is a phone between two networks.
      if (e instanceof ApiError && !e.status) {
        this.stray = { start, seen };
        if ((old || this.retries || this.api.find) && this.retries++ < (this.api.find ? 20 : 6)) { this.set({ session: null }); this.seeker = setTimeout(() => void this.begin(start, seen), 2500); return; }
      }
      this.set({ status: 'error', session: null, seeking: null, error: e instanceof ApiError ? e.message : 'Playback could not start.' });
    }
  }
  /** What runs by the clock belongs to one stream, and stops with it. */
  private unwind() { clearInterval(this.watcher); clearInterval(this.pinger); clearInterval(this.ticker); clearTimeout(this.guard); }
  /** The stream before this one, on its way out. */ private leaving: Promise<unknown> = Promise.resolve();
  /** Resolves once the server knows where this stopped. */
  close(): Promise<unknown> {
    // Kept until here, or the next one would start by itself after all.
    const sleep = this.state.sleep === 'end' && this.state.status === 'ended' ? null : this.state.sleep;
    this.pending?.abort(); this.pending = undefined; this.auto = undefined; this.run++; this.off?.(); this.off = undefined; this.asksub++; this.stray = null; this.unwind(); clearTimeout(this.seeker);
    const s = this.state.session;
    // Before the engine stops, because it forgets what it counted.
    const told = this.ping(); this.engine?.stop(); this.stuck = 0;
    if (s) this.leaving = Promise.race([told, new Promise((r) => setTimeout(r, 1500))]).then(() => this.api.delete(`/play/${s.id}`).catch(() => {}));
    this.cues = []; this.set({ ...IDLE, quality: this.state.quality, sleep });
    return told;
  }
  private ping(): Promise<unknown> {
    const { session: s, position, status } = this.state;
    if (!s) return Promise.resolve();
    const stats = this.measured; this.told = `${stats.stalls} ${stats.errors}`;
    // Until the first frame, the position is only a plan.
    return this.api.post<{ window?: AirWindow; signal?: Signal | null; again?: boolean; ahead?: number }>(`/play/${s.id}`, { position: this.started || s.live ? position : 0, paused: status === 'paused', stats }, 9_000).then((r) => { if (this.state.session?.id !== s.id) return; this.ahead = r?.ahead ?? 0; if (r?.window) this.heard(r.window); if (s.live && (r?.signal ?? null) !== this.state.signal) this.set({ signal: r?.signal ?? null }); if (r?.again && this.started) this.again(); }).catch((e) => {
      // An account that only works at home has left it.
      if (e instanceof ApiError && e.status === 403 && this.state.session?.id === s.id) this.again();
    });
  }

  /* Another way to the server */
  private off?: () => void; /** What to go on with once the server is found again. */ private stray: { start?: number; seen?: number } | null = null; /** Since when it waits, to look for the server when that takes long. */ private dry = 0;
  /** The server is reached at another address now, for example because a phone left the Wi-Fi. */
  private moveOn() {
    this.remember();
    if (this.stray) { const { start, seen } = this.stray; this.retries = 0; void this.begin(start, seen); return; }
    if (!this.state.session || this.state.status === 'ended' || this.state.status === 'error') return;
    // The server may have other limits for people away from home, and says so.
    if (this.engine.roams) void this.ping(); else this.again();
  }

  /* The channel's timeline */
  private heard(w: AirWindow) { const d = w.now - w.edge; this.win = { ...w, at: Date.now() / 1000 }; this.drift = Math.abs(d) < 10 ? 0 : Math.abs(d - this.drift) > 10 ? d : this.drift; this.tick(); }
  /** The newest moment the server has, right now. */
  private get newest() { return this.win ? this.win.edge + Date.now() / 1000 - this.win.at : 0; }
  /** Channels arrive in lumps, so the distance to the newest moment goes up and down by itself. That is not falling behind. */
  private hug(t: number) { if (this.follow && this.state.status === 'playing') this.rest = Math.min(30, Math.max(3, this.newest - t)); }
  private tick() { if (!this.win) return; this.hug(this.state.position); const edge = Math.max(this.newest - this.rest, this.win.from), at = this.state.seeking ?? this.state.position; this.set({ from: this.win.from, edge, behind: Math.max(0, edge - at) }); }
  /** Moments on the timeline to clock times and back. The two drift apart when a channel drops out or starts with a burst; a few seconds are only the lumps it arrives in, and following those would make a clock wobble. */
  private drift = 0;
  clock(t: number) { return t + this.drift; }
  moment(clock: number) { return clock - this.drift; }

  /* What the engine reports */
  time(t: number, buffered: number, seekable: number, first = 0) {
    const s = this.state.session; if (!s || this.state.seeking !== null) return;
    // Right after a jump the engine can still report where it was, which would undo the step.
    if (this.target !== null) { if (Math.abs(t - this.target) > 1.5 && Date.now() - this.jumped < 1500) return; this.target = null; }
    this.first = first; this.seekable = seekable; if (t > this.spot + 0.02) this.steps++; this.spot = t;
    if (this.plain && this.steps === 12) { this.plain = false; this.prefs.set(STEREO, true); }
    if (this.started && Math.abs((s.live ? t : s.offset + t) - this.since) > 20) this.retries = 0;
    if (s.live) {
      this.hug(t);
      const edge = Math.max(this.newest - this.rest, this.state.from);
      this.set({ position: t, buffered, edge, behind: Math.max(0, edge - t) }); return;
    } this.set({ position: s.offset + t, buffered: s.offset + buffered }); this.leap();
  }
  /** Goes to the next episode. The screen that plays sets it when there is one. */
  next: (() => void) | null = null;
  /** Somebody is there: whoever touches the remote, the screen or the mouse. While it asks, only an answer counts. */
  stir() { if (!this.state?.asking) woken(); }
  private get tired() { return !this.party && vigil.alone >= STILL_AFTER && Date.now() - vigil.touched > STILL_LONG && this.prefs.get(STILL, true); }
  /** Goes on with the next one by itself. After a long time without anybody it asks first, so that nobody finds ten episodes marked as watched in the morning. */
  carryOn() { if (!this.next || this.state.asking) return; if (this.tired) { this.set({ asking: true }); return; } vigil.led = true; this.next(); }
  /** Skips by itself what this person never wants to see. Once each, so going back to it works. Not while others watch along: they may want to see it. */
  private leap() {
    const m = this.marker; if (!m || this.party || this.state.status !== 'playing' || this.state.position - m.start > 6 || this.leapt.has(m.start) || !this.prefs.get(SKIPS[m.kind], false)) return;
    this.leapt.add(m.start); if (m.kind === 'credits' && this.state.duration - m.end < 20 && this.state.session?.next && this.next && this.state.sleep !== 'end') { if (!this.tired) this.carryOn(); } else this.seek(m.end);
  }
  private leapt = new Set<number>();
  private seekable = 0; private first = 0;
  playing() { if (!this.started || this.state.status === 'paused') this.auto?.reset(); if (!this.started && this.want) this.startup = Math.round((Date.now() - this.asked) / 10) / 100; this.settle(); this.started = true; clearTimeout(this.guard);
    // Headphones and the system's own controls count too, when others watch along.
    if (this.party && !this.want && this.state.status === 'paused' && Date.now() - this.hushed > 1000) { this.want = true; this.did('play'); }
    this.set({ status: 'playing' }); this.sample(); }
  /** Also when a jump made while paused has arrived. */
  paused() { this.auto?.reset(); this.settle(); this.follow = false; const { status } = this.state; if (status === 'loading' && !this.want) { this.started = true; clearTimeout(this.guard); } else if (status !== 'playing') return; if (this.party && this.want) { this.want = false; this.did('pause'); } this.set({ status: 'paused' }); void this.ping(); }
  /** Waiting right after a jump is what a jump looks like. */
  waiting() { if (this.state.status !== 'playing') return; if (this.auto && !this.hidden && this.want && this.film && !this.pending) this.auto.waiting(); if (Date.now() - this.moved > 1500) this.stuck = Date.now(); this.set({ status: 'loading' }); }
  ended() {
    this.pending?.abort(); this.pending = undefined;
    // A live stream only ends when the channel dropped out or this place in it was forgotten; both have a way on.
    if (this.state.session?.live) { this.failed(true); return; }
    // So does a stream whose making broke off. A file that is shorter than it says ends at the same place again.
    const s = this.state.session, left = this.state.duration - this.state.position;
    if (s?.hls && left > Math.max(20, this.state.duration * 0.02) && Math.abs(left - this.cut) > 3) { this.cut = left; this.failed(s.mode === 'transcode'); return; }
    this.set({ status: 'ended', position: this.state.duration }); void this.ping();
  }
  /** Turns itself off after a while, or with `end` once this one is over, instead of going on with the next. */
  setSleep(minutes: number | 'end' | null) { this.set({ sleep: typeof minutes === 'number' ? Date.now() + minutes * 60_000 : minutes }); }
  private nap() {
    if (typeof this.state.sleep !== 'number' || Date.now() < this.state.sleep) return; this.set({ sleep: null });
    // A channel left on pause would keep the source busy all night.
    if (this.state.session?.live) { const item = this.state.item; void this.close(); this.set({ item, status: 'error', error: 'The sleep timer turned this off.' }); } else if (this.state.status !== 'paused' && this.state.status !== 'ended') this.pause();
  }
  /** Some devices say that they play while the picture stands still, and never notice. */
  private watch() {
    this.nap(); this.sample();
    if (this.state.status === 'loading' && this.started) { if (++this.dry === 3) void this.api.find?.(); } else this.dry = 0;
    const { status, seeking, position } = this.state; if (status !== 'playing' || seeking !== null || position !== this.held) { this.held = position; this.still = 0; return; }
    if (++this.still >= 8) { this.still = 0; this.failed(this.steps >= 4); }
  }
  private watcher?: ReturnType<typeof setInterval>; private still = 0; private held = 0; /** How often the player's clock moved on. */ private steps = 0; private spot = NaN;
  /** Whether the server turned the sound into 5.1, because this device takes it. */
  private made51(s: PlaySession) { const a = s.audio[s.audioIndex ?? 0]; return this.caps.surround && !this.prefs.get(STEREO, false) && s.mode !== 'direct' && !!a && a.channels > 2 && (!!s.live || !this.caps.audio.includes(a.codec)); }
  private asking = false;
  /** Trying it in stereo */ private plain = false;
  /** How much was left when a stream broke off. */
  private cut = 0;
  /** Falls back from the file itself, to a repackaged copy, to a conversion. `gone` means the stream itself ended, for example after the laptop slept. */
  failed(gone: boolean) {
    const s = this.state.session; if (!s) return;
    // Without a server every file looks broken. Converting it would not help, so first comes the question whether anybody answers.
    if (this.api.find && !gone && !this.asking) {
      const run = this.run, at = this.here(), seen = s.live ? this.state.position : undefined; this.asking = true; this.set({ status: 'loading' });
      void this.api.get('/server', 4_000).then(() => true, () => false).then((ok) => { this.asking = false; if (run !== this.run) return; if (ok) { this.asking = true; try { this.failed(false); } finally { this.asking = false; } } else { this.carried = 1; void this.begin(at, seen); } });
      return;
    }
    // Some TVs promise more than two loudspeakers and then never begin.
    if (!gone && this.started && this.steps < 4 && this.made51(s) && !this.plain) { this.carried = 1; this.plain = true; this.again(); return; }
    this.plain = false;
    // Once a channel has played, trouble is the connection's fault, not the format's.
    gone ||= !!s.live && this.started && Math.abs(this.state.position - this.since) > 5;
    // A channel that fell silent gets about a minute, because players give up on it after seven seconds and the server needs longer to call the source again.
    if (gone && this.retries++ < (s.live ? 8 : 3)) { this.carried = 1; this.again(); return; }
    if (s.mode !== 'transcode' && (!gone || s.live)) { this.carried = 1; this.mode = s.mode === 'direct' ? 'remux' : 'transcode'; this.again(); return; }
    this.errors++; void this.ping(); this.engine.stop(); this.set({ status: 'error', error: s.live ? (this.state.signal?.bars === 1 ? 'The antenna signal is too weak for this channel right now.' : 'The channel stopped sending video.') : 'This device could not play the video.' });
  }

  /* Watching together */
  /** Hears what this person does, so that the others see the same. */
  party: ((what: 'play' | 'pause' | 'seek', to?: number) => void) | null = null;
  private hush = false; private hushed = 0;
  /** For what the group did, not this person. */
  quietly(f: () => void) { this.hush = true; this.hushed = Date.now(); try { f(); } finally { this.hush = false; } }
  private did(what: 'play' | 'pause' | 'seek', to?: number) { if (!this.hush) this.party?.(what, to); }
  /** Plays, or will as soon as it can. */
  get wants() { return this.want; }

  /* What people do */
  toggle() { woken(); if (this.state.asking) this.set({ asking: false }); if (this.state.status === 'error') { this.mode = ''; this.retries = 0; void this.begin(this.state.item?.kind === 'channel' ? undefined : this.begun ? this.state.position : this.from); } else if (this.state.status === 'ended') this.seek(0); else if (this.state.status === 'paused' || !this.want) this.play(); else this.pause(); }
  play() { this.want = true; this.engine.play(); this.did('play'); }
  pause() { this.auto?.reset(); this.settle(); this.want = false; this.follow = false; this.engine.pause(); if (this.state.status !== 'error') this.set({ status: 'paused' }); this.did('pause'); }
  skip(by: number) {
    this.stir();
    if (by > 0 && this.state.session?.live && this.state.behind < LATE) return; // nothing is newer than live
    this.seek((this.state.seeking ?? this.state.position) + by);
  }
  seek(to: number) {
    this.flow = undefined; this.auto?.reset(); if (this.pending) { this.pending.abort(); this.pending = undefined; void this.begin(to); return; }
    const s = this.state.session; if (!s) return;
    clearTimeout(this.seeker);
    if (s.live) {
      const { from, edge } = this.state;
      // A group seek has an exact broadcast time, even inside our usual live cushion.
      if (!this.hush && to >= edge - 3) { this.goLive(); return; }
      const t = Math.max(to, this.hush ? from : from + 1), near = t >= this.first && t <= this.seekable - 3;
      this.follow = false; this.did('seek', t);
      this.set({ position: t, behind: Math.max(0, edge - t) }); if (near) this.jump(t, t); else { this.set({ seeking: t }); this.seeker = setTimeout(() => void this.begin(t), 350); }
      return;
    }
    const t = Math.max(0, Math.min(to, s.duration - 1)), rel = t - s.offset; this.did('seek', t);
    if (!s.hls || (rel >= 0 && rel <= this.seekable + 1)) { this.set({ position: t }); this.jump(t, Math.max(0, rel)); if (this.state.status === 'ended') this.play(); return; }
    // Outside what exists: ask for a new stream there, once the person has settled on a spot.
    this.set({ seeking: t, position: t });
    this.seeker = setTimeout(() => void this.begin(t), 350);
  }
  /** Goes there and plays, also when it was paused. A stream that has to be made for it starts by itself, so the old one is not heard again meanwhile. */
  goTo(to: number) {
    const s = this.state.session; if (!s) return;
    if (s.live) {
      const off = !this.want || this.state.status === 'paused', t = Math.max(to, this.state.from + 1), near = t >= this.first && t <= this.seekable - 3; this.seek(to);
      if (off && to < this.state.edge - 3) { if (near) this.play(); else { this.want = true; this.did('play'); } }
      return;
    }
    const rel = Math.max(0, Math.min(to, s.duration - 1)) - s.offset, here = !s.hls || (rel >= 0 && rel <= this.seekable + 1), on = this.want && this.state.status !== 'paused';
    this.seek(to); if (on) return; if (here) this.play(); else { this.want = true; this.did('play'); }
  }
  /** Moves within what the engine has. A run of quick steps ends in one move: jumping for each of them stalls slower devices. */
  private jump(t: number, to: number) {
    const go = () => { this.settle(); this.jumped = this.moved = Date.now(); this.target = to; this.engine.seek(to); this.set({ seeking: null }); };
    if (Date.now() - this.jumped > 450) { go(); return; }
    this.jumped = Date.now(); this.set({ seeking: t }); this.seeker = setTimeout(go, 280);
  }
  private jumped = 0; private target: number | null = null;
  goLive() {
    clearTimeout(this.seeker); this.target = null; const { edge, status } = this.state;
    this.did('seek', edge); if (!this.want) this.did('play'); this.want = true;
    this.set({ position: edge, seeking: null, behind: 0 });
    if (status !== 'error' && this.started && edge >= this.first && edge <= this.seekable - 1) { this.follow = true; this.settle(); this.moved = Date.now(); this.engine.seek(edge); this.engine.play(); } else void this.begin();
  }
  setQuality(q: number) { this.drawn = false; this.prefs.set('quality', q); this.set({ quality: q }); this.remember(); this.change(); }
  setAudio(i: number) { this.audio = i; const l = this.state.session?.audio.find((a) => a.index === i)?.lang; if (l) this.prefs.set('audio', l); const s = this.state.session; if (s?.mode === 'direct' && this.engine.sound) { this.engine.sound(i); this.set({ session: { ...s, audioIndex: i } }); } else this.change(); }
  setRate(r: number) { this.set({ rate: r }); this.engine.rate(r); }
  private again() { void this.begin(this.here(), this.state.session?.live ? this.state.position : undefined); }
  private here() { return this.state.session?.live && this.state.behind < LATE ? undefined : this.state.position; }

  private autoSubtitle(s: PlaySession) {
    const lang = this.prefs.get<string | null>('subtitles', null), own = s.mode === 'direct' && !!this.engine.picture, find = (f: (x: SubTrack) => boolean) => s.subs.find((x) => x.text && f(x)) ?? s.subs.find((x) => own && f(x));
    const pick = lang ? find((x) => x.lang === lang && !x.forced) : find((x) => x.forced && (x.default || x.lang === s.audio[s.audioIndex ?? 0]?.lang));
    if (pick) void this.setSubtitle(pick.id, false);
  }
  async setSubtitle(id: string | null, remember = true) {
    const s = this.state.session; if (!s) return; const n = ++this.asksub, mine = () => n === this.asksub;
    const sub: SubTrack | undefined = s.subs.find((x) => x.id === id);
    if (remember) this.prefs.set('subtitles', sub?.lang ?? null);
    const own = s.mode === 'direct' && !!this.engine.picture, wasBurned = this.burn !== undefined && !own;
    this.cues = []; this.burn = sub && !sub.text ? sub.index : undefined;
    this.set({ subtitle: sub ? sub.id : null, loadingSubs: false });
    if (own) this.engine.picture!(this.burn ?? null); else this.drawn = false;
    if (wasBurned || (this.burn !== undefined && !own)) { this.change(); return; }
    if (!sub?.url) return;
    this.set({ loadingSubs: true });
    try {
      const r = await fetch(this.api.url(sub.url)); if (!r.ok) throw new Error();
      const cues = parseVtt(await r.text());
      if (mine()) this.cues = cues;
    } catch { if (mine()) this.set({ subtitle: null }); }
    finally { if (mine()) this.set({ loadingSubs: false }); }
  }
  get captions(): Cue[] { return this.cues.length ? cuesAt(this.cues, this.state.position - this.state.delay) : []; }
  setDelay(s: number) { this.set({ delay: Math.max(-30, Math.min(30, Math.round(s * 10) / 10)) }); }
  /** Shows subtitles that were just found on the internet. */
  async addSubtitle(t: SubTrack) { const s = this.state.session; if (!s) return; this.set({ session: { ...s, subs: [t, ...s.subs.filter((x) => x.id !== t.id)] } }); await this.setSubtitle(t.id); }
  /** The intro, recap, commercials or credits playing right now. */
  get marker(): Marker | null { const p = this.state.position; return this.state.session?.markers.find((m) => p >= m.start && p < m.end - 1) ?? null; }
  /** Seconds until the next episode, once this one is nearly over. */
  get upNext(): number | null {
    const { session: s, position, duration, status } = this.state;
    if (!s?.next || !duration || this.state.sleep === 'end') return null;
    if (status === 'ended') return 0;
    const left = duration - position;
    // A scene after the credits is still part of it.
    return left < 25 || this.marker?.kind === 'credits' ? left : null;
  }
}
