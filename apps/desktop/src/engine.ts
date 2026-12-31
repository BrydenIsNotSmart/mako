import { invoke } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';
import { Playback, type Api, type Caps, type Engaged, type EngineEvents } from '@mako/core';
import { createPlayer as createWebPlayer, type Player, type Viewer } from '../../web/src/engine.ts';
import { prefs } from '../../web/src/ui.tsx';
import { place } from './hole.ts';

/** mpv plays nearly everything there is, so the server hands over the file as it is. A channel's list has to begin at the moment asked for, because mpv does not read where a list says to start. */
const CAPS: Caps = {
  containers: ['mp4', 'webm', 'mkv', 'other'], hdr: true, surround: true, ts: true, whole: true,
  video: ['h264', 'hevc', 'av1', 'vp9', 'vp8', 'mpeg2video', 'mpeg1video', 'mpeg4', 'vc1', 'wmv3', 'msmpeg4v3', 'msmpeg4v2', 'h263', 'theora', 'prores', 'mjpeg'],
  audio: ['aac', 'mp3', 'mp2', 'opus', 'flac', 'vorbis', 'alac', 'ac3', 'eac3', 'dts', 'truehd', 'mlp', 'ac4', 'wmav2', 'wmapro', 'pcm_s16le', 'pcm_s24le', 'pcm_s32le', 'pcm_s16be', 'pcm_f32le', 'pcm_bluray', 'pcm_dvd', 'pcm_u8'],
};
interface News { n: number; what: 'loaded' | 'playing' | 'paused' | 'waiting' | 'ended' | 'failed' | 'time'; t: number; first: number; end: number; length: number; gone: boolean; why: string; stats: (Engaged & { decoder: string }) | null }

/** One after the other: sent together, "play" can overtake "load", and the video then sits there paused. */
let last: Promise<unknown> = Promise.resolve();
const order = (what: string, more: object = {}) => { last = last.then(() => invoke('play', { order: { do: what, ...more } })).catch(() => {}); };
let count = 0, now: MpvEngine | null = null;
void listen<News>('player', ({ payload }) => now?.hear(payload));

/** The player behind the page. */
export class MpvEngine implements Viewer {
  readonly view = Object.assign(document.createElement('div'), { className: 'hole' }); blocked = false; paused = false;
  volume = prefs.get('volume', 1); muted = prefs.get('muted', false);
  private on: EngineEvents; private n = 0; private src: { url: string; live: boolean; start: number; /** Has shown a picture */ shown?: boolean; /** Waiting for more video since */ dry?: number; asked?: boolean } | null = null; /** The moment on the channel's timeline where the player's own clock is at zero */ private shift = 0; private length = 0; /** How much was left when a stream broke off */ private cut = 0; private at = 0; private want = false; private speed = 1; private counted: Engaged = {}; private heard = new Set<() => void>(); private unplace?: () => void;
  constructor(on: EngineEvents) { this.on = on; }

  load({ url, hls, live, start, length, track }: { url: string; hls: boolean; live: boolean; start: number; length: number; track?: number }) {
    this.stop(); now = this; const n = this.n = ++count, src: NonNullable<typeof this.src> = this.src = { url, live, start }; this.length = length; this.shift = 0; this.at = start; this.counted = {};
    this.unplace = place(this.view); this.loud();
    const go = () => { if (this.src === src) { order('load', { n, url, hls, live, start, track: track ?? null, paused: !this.want }); if (this.speed !== 1) order('rate', { by: this.speed }); } };
    if (!live) { go(); return; }
    // Its first piece is where mpv starts counting, and the list says which moment that is.
    void fetch(url).then((r) => (r.ok ? r.text() : Promise.reject(new Error()))).then((t) => { const d = Date.parse(/#EXT-X-PROGRAM-DATE-TIME:(.+)/.exec(t)?.[1] ?? ''); if (Number.isNaN(d)) throw new Error(); this.shift = d / 1000; go(); }).catch(() => { if (this.src === src) this.on.failed(true); });
  }
  hear(e: News) {
    if (e.n !== this.n || !this.src) return;
    if (e.stats) { const { dropped, decoder, fps, width, height, bandwidth, buffer } = e.stats; this.counted = { dropped, buffer: Math.round((buffer ?? 0) * 10) / 10, decoder: decoder || undefined, fps: fps || undefined, width: width || undefined, height: height || undefined, bandwidth: bandwidth && bandwidth > 50 ? Math.round(bandwidth) : undefined }; }
    const on = this.on, d = this.shift;
    switch (e.what) {
      case 'loaded': break;
      case 'time': this.at = e.t; on.time(e.t + d, e.end + d, e.end + d, e.first + d); break;
      case 'playing': this.paused = false; this.src.shown = true; this.wet(); this.src.asked = false; on.playing(); break;
      case 'paused': this.paused = true; this.wet(); on.paused(); break;
      case 'waiting': if (!this.src.dry) { this.src.dry = Date.now(); clearInterval(this.looks); this.looks = setInterval(() => this.check(), 1000); } on.waiting(); break;
      // mpv also calls it the end when the connection broke for good. A file that is shorter than it says ends at the same place again.
      case 'ended': { const left = this.length - e.t; if (!this.src.live && left > 15 && Math.abs(left - this.cut) > 3) { this.cut = left; on.failed(true); } else on.ended(); break; }
      case 'failed': this.wet(); this.src = null; on.failed(e.gone); break;
    }
  }
  /** mpv says nothing while it waits, so a clock looks after it. */ private looks?: ReturnType<typeof setInterval>;
  private wet() { clearInterval(this.looks); if (this.src) this.src.dry = undefined; }
  /** mpv asks for a stream that is gone for ever, for example after the server started again. */
  private check() {
    const src = this.src, dry = src?.shown && src.dry ? Date.now() - src.dry : 0, over = () => { if (this.src === src && src?.dry) this.on.failed(true); };
    if (!src || dry < 5000) return; if (dry > 20_000) { over(); return; }
    if (!src.asked) { src.asked = true; void fetch(src.url, { method: 'HEAD' }).then((r) => { if (!r.ok) over(); }, over); }
  }
  play() { this.want = true; this.paused = false; if (this.src) order('play'); }
  pause() { this.want = false; this.paused = true; if (this.src) order('pause'); }
  seek(t: number) { if (this.src) order('seek', { to: Math.max(0, t - this.shift) }); }
  rate(r: number) { this.speed = r; if (this.src) order('rate', { by: r }); }
  sound(track: number) { order('sound', { track }); }
  fill(on: boolean) { order('fill', { on }); }
  picture(track: number | null) { order('picture', { track }); }
  stats(): Engaged { return this.src ? this.counted : {}; }
  stop() { this.wet(); this.unplace?.(); this.unplace = undefined; if (!this.src) return; this.src = null; order('stop'); }

  private loud() { order('volume', { to: this.volume, muted: this.muted }); prefs.set('volume', this.volume); prefs.set('muted', this.muted); for (const f of this.heard) f(); }
  setVolume(v: number) { this.volume = Math.min(1, Math.max(0, v)); this.muted = false; this.loud(); }
  unmute() { this.muted = false; if (!this.volume) this.volume = 0.6; this.loud(); }
  toggleMute() { if (this.muted || !this.volume) this.unmute(); else { this.muted = true; this.loud(); } }
  onSound(fn: () => void) { this.heard.add(fn); return () => { this.heard.delete(fn); }; }
}
/** Set once the app has said what it has. Without mpv, the page plays by itself. */
export const have = { mpv: false };
export function createPlayer(api: Api): Player {
  // What the page asks for goes through the app's memory, so it gets films in small pieces and never whole.
  if (!have.mpv) return createWebPlayer(api, { containers: [] });
  const playback = new Playback(api, CAPS, prefs), engine = new MpvEngine(playback); playback.engine = engine; return { playback, engine };
}
