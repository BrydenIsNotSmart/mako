import type Hls from 'hls.js';
import { Playback, type Api, type Caps, type Engaged, type Engine, type EngineEvents } from '@mako/core';
import { prefs } from './prefs.ts';

type Most = NonNullable<Caps['most']>;
const can = (type: string) => (typeof MediaSource !== 'undefined' && MediaSource.isTypeSupported(type)) || document.createElement('video').canPlayType(type) !== '';
/** What this browser decodes. The server converts everything else. */
export function browserCaps(): Caps {
  const video = [['h264', 'video/mp4; codecs="avc1.640029"'], ['hevc', 'video/mp4; codecs="hvc1.1.6.L150.B0"'], ['av1', 'video/mp4; codecs="av01.0.08M.08"'], ['vp9', 'video/mp4; codecs="vp09.00.50.08"']];
  const audio = [['aac', 'audio/mp4; codecs="mp4a.40.2"'], ['mp3', 'audio/mpeg'], ['opus', 'audio/mp4; codecs="opus"'], ['flac', 'audio/mp4; codecs="flac"'], ['ac3', 'audio/mp4; codecs="ac-3"'], ['eac3', 'audio/mp4; codecs="ec-3"']];
  const has = (l: string[][]) => l.filter(([, t]) => can(t)).map(([n]) => n);
  return { containers: ['mp4', 'm4v', 'mov', 'webm'], video: has(video), audio: has(audio), hdr: matchMedia('(dynamic-range: high)').matches, surround: false, most };
}
/** How large, how fast and with how many bits. Starts from what the browser says it can read, and shrinks where it admits that 4K would stutter. */
const LARGE = [['h264', 'avc1.640033', 'avc1.6E0033'], ['hevc', 'hvc1.1.6.L153.B0', 'hvc1.2.4.L153.B0'], ['av1', 'av01.0.12M.08', 'av01.0.12M.10'], ['vp9', 'vp09.00.51.08', 'vp09.02.51.10']];
const most: Most = Object.fromEntries(LARGE.map(([name, plain, deep]) => { const large = can(`video/mp4; codecs="${plain}"`); return [name, { width: large ? 4096 : 1920, height: large ? 2160 : 1080, rate: 0, bits: name !== 'h264' && can(`video/mp4; codecs="${deep}"`) ? 10 : 8 }]; }));
for (const [name, plain, deep] of LARGE) {
  const m = most[name]; if (m.width < 3840) continue;
  void navigator.mediaCapabilities?.decodingInfo({ type: 'media-source', video: { contentType: `video/mp4; codecs="${m.bits > 8 ? deep : plain}"`, width: 3840, height: 2160, bitrate: 25_000_000, framerate: 24 } }).then((r) => { if (r.supported && r.smooth) return; m.width = 1920; m.height = 1080; }, () => {});
}

/** What the pages need from whatever draws the video. */
export interface Viewer extends Engine {
  /** Goes where the picture should be. */ readonly view: HTMLElement; readonly paused: boolean; readonly volume: number; readonly muted: boolean; /** The browser refused sound until someone clicks. */ blocked: boolean;
  setVolume(v: number): void; toggleMute(): void; unmute(): void; onSound(fn: () => void): () => void; /** A small window on top of the others, where there is such a thing. */ small?: () => void; /** The picture is a part of the page, so it can move to another place and be there more than once. */ floats?: boolean; /** Without sound for a while, which is not what somebody chose. */ hush?(on: boolean): void; /** No black bars: the picture fills its place, with its edges cut off. */ fill(on: boolean): void;
}
/** The part that reads playlists is large, so it only comes along once something is about to play. */
let reader: Promise<typeof Hls> | null = null;
// @ts-expect-error The small build does all we need, and comes without types of its own.
const read = () => (reader ??= import('hls.js/light').then((m) => m.default as unknown as typeof Hls, (e) => { reader = null; throw e; }));
/** One video element with hls.js in front of it when the stream needs it. */
export class WebEngine implements Viewer {
  readonly view = document.createElement('div');
  private soundListeners = new Set<() => void>();
  video = document.createElement('video');
  blocked = false; floats = true; private hushed = false;
  small = document.pictureInPictureEnabled ? () => void (document.pictureInPictureElement ? document.exitPictureInPicture() : this.video.requestPictureInPicture?.())?.catch(() => {}) : undefined;
  private on: EngineEvents; private hls: Hls | null = null; /** The reader is still on its way */ private coming = 0; private loads = 0; private want = false; private live = false; private recovered = 0; private saved = 0; private clock?: ReturnType<typeof setInterval>;
  constructor(on: EngineEvents) {
    this.on = on; const v = this.video; void read().catch(() => {});
    this.view.style.display = 'contents'; this.view.append(v); this.listen(v);
    v.playsInline = true; v.volume = prefs.get('volume', 1); v.muted = prefs.get('muted', false);
  }
  private listen(v: HTMLVideoElement) {
    const on = this.on;
    const report = () => { if (v.readyState < 1 || !v.currentSrc) return; if (this.live) { this.air(); return; } const b = v.buffered, s = v.seekable; on.time(v.currentTime, b.length ? b.end(b.length - 1) : 0, s.length ? s.end(s.length - 1) : 0); };
    v.onplaying = () => { on.playing(); clearInterval(this.clock); this.clock = setInterval(report, 200); };
    v.onpause = () => { clearInterval(this.clock); if (!v.ended && v.currentSrc) on.paused(); };
    v.oncanplay = () => { if (v.paused && v.currentSrc) on.paused(); };
    v.onwaiting = () => on.waiting(); v.onended = () => { clearInterval(this.clock); on.ended(); }; v.onseeked = report; v.onprogress = report;
    v.onerror = () => { if (!this.hls && v.getAttribute('src')) on.failed(v.error?.code === MediaError.MEDIA_ERR_NETWORK); };
    v.onvolumechange = () => { for (const f of this.soundListeners) f(); if (!this.blocked && !this.hushed) { prefs.set('volume', v.volume); prefs.set('muted', v.muted); } };
  }
  get paused() { return this.coming ? !this.want : this.video.paused; } get volume() { return this.video.volume; } get muted() { return this.video.muted; }
  setVolume(v: number) { this.blocked = false; this.video.muted = false; this.video.volume = Math.min(1, Math.max(0, v)); }
  onSound(fn: () => void) { this.soundListeners.add(fn); return () => { this.soundListeners.delete(fn); }; }
  /** The dated pieces of a live playlist. They tie the player's own clock to the channel's timeline. */
  private get pieces() { return (this.hls?.latestLevelDetails?.fragments ?? []).filter((f) => f.programDateTime); }
  /** Safari plays these lists by itself, and then only says when the first piece was. */
  private get dated() { const d = this.hls ? undefined : (this.video as HTMLVideoElement & { getStartDate?(): Date }).getStartDate?.().getTime(); return d === undefined || Number.isNaN(d) ? null : d / 1000; }
  private air() {
    const f = this.pieces, v = this.video, t = v.currentTime;
    if (!f.length) { const d = this.dated, b = v.buffered, s = v.seekable; if (d !== null) this.on.time(t + d, (b.length ? b.end(b.length - 1) : t) + d, (s.length ? s.end(s.length - 1) : t) + d, (s.length ? s.start(0) : t) + d); return; }
    const i = f.findIndex((x) => t < x.start + x.duration), at = f[i < 0 ? f.length - 1 : i], d = at.programDateTime! / 1000 - at.start, last = f[f.length - 1];
    let end = t; for (let i = 0; i < v.buffered.length; i++) if (v.buffered.start(i) <= t + 0.5) end = Math.max(end, v.buffered.end(i));
    this.on.time(t + d, end + d, last.programDateTime! / 1000 + last.duration, f[0].programDateTime! / 1000);
  }
  load({ url, hls, live, start }: { url: string; hls: boolean; live: boolean; start: number }) {
    this.stop(); this.live = live; this.recovered = this.saved = 0; const v = this.video;
    if (hls) { const n = this.coming = ++this.loads; void read().then((H) => { if (this.coming === n) this.attach(H, url, live, start); }, () => { if (this.coming === n) { this.coming = 0; this.on.failed(true); } }); return; }
    this.file(url, start);
  }
  private file(url: string, start: number) {
    const v = this.video; v.src = url; if (start > 0) v.onloadedmetadata = () => { v.onloadedmetadata = null; v.currentTime = start; };
  }
  private attach(H: typeof Hls, url: string, live: boolean, start: number) {
    this.coming = 0; const v = this.video; if (!H.isSupported()) { this.file(url, start); if (this.want) this.play(); return; }
    const h = this.hls = this.reader(H, start, live);
    h.loadSource(url); h.attachMedia(v); if (this.want) this.play();
  }
  private reader(H: typeof Hls, start: number, live: boolean, fail?: () => void) {
    const h = new H({ startPosition: live ? -1 : start, liveDurationInfinity: true, maxBufferLength: 40, maxMaxBufferLength: 90, backBufferLength: live ? 120 : 60, liveSyncDurationCount: 3, manifestLoadPolicy: { default: { maxTimeToFirstByteMs: 40_000, maxLoadTimeMs: 45_000, timeoutRetry: { maxNumRetry: 1, retryDelayMs: 0, maxRetryDelayMs: 0 }, errorRetry: { maxNumRetry: 3, retryDelayMs: 500, maxRetryDelayMs: 2000 } } } });
    h.on(H.Events.ERROR, (_e, d) => {
      if (!d.fatal) return;
      if (h !== this.hls) { fail?.(); return; }
      if (d.type === H.ErrorTypes.MEDIA_ERROR && this.recovered++ < 2) { this.saved++; h.recoverMediaError(); return; }
      this.on.failed(d.type === H.ErrorTypes.NETWORK_ERROR);
    });
    return h;
  }
  /** TV apps put the video itself on screen, so it has to stay the same element there. */
  get prepare() { return this.video.parentElement === this.view && document.pictureInPictureElement !== this.video && typeof MediaSource !== 'undefined' ? this.warm : undefined; }
  /** The second element is silent and off the page. The first may advance several seconds while ffmpeg starts. */
  private async warm(url: string, hls: boolean, offset: number, signal: AbortSignal): Promise<() => number> {
    const H = await read();
    if (signal.aborted || !H.isSupported() || document.pictureInPictureElement === this.video) throw new Error();
    const old = this.video, v = document.createElement('video'), position = () => Math.max(0, old.currentTime - offset);
    v.playsInline = true; v.preload = 'auto'; v.muted = true;
    return new Promise((resolve, reject) => {
      let h: Hls | null = null;
      const clear = () => { clearInterval(check); clearTimeout(timeout); signal.removeEventListener('abort', fail); v.onerror = v.onloadedmetadata = null; };
      const fail = () => { clear(); h?.destroy(); v.removeAttribute('src'); v.load(); reject(new Error()); };
      const timeout = setTimeout(fail, 30_000);
      const check = setInterval(() => {
        const t = position(), b = v.buffered;
        if (v.readyState < 2) return;
        let ready = false;
        for (let i = 0; i < b.length; i++) if (b.start(i) <= t + 0.1 && b.end(i) >= t + 0.5) ready = true;
        if (!ready) return;
        resolve(() => {
          clear(); const at = position();
          v.volume = old.volume; v.muted = old.muted; v.style.objectFit = old.style.objectFit; v.currentTime = at;
          old.onpause = old.onplaying = old.onwaiting = old.onended = old.oncanplay = old.onseeked = old.onprogress = old.onerror = old.onvolumechange = null;
          this.stop(); this.hls = h; this.recovered = this.saved = 0;
          this.video = v; this.listen(v); this.view.replaceChildren(v);
          return at;
        });
      }, 50);
      signal.addEventListener('abort', fail); v.onerror = fail;
      if (hls) { h = this.reader(H, position(), false, fail); h.loadSource(url); h.attachMedia(v); }
      else { v.onloadedmetadata = () => { v.currentTime = position(); }; v.src = url; }
    });
  }
  play() {
    this.want = true; if (this.coming) return; const v = this.video;
    v.play().catch((e: DOMException) => {
      if (e.name !== 'NotAllowedError') return;
      this.blocked = true; v.muted = true; v.play().catch(() => this.on.paused());
    });
  }
  unmute() { this.blocked = false; this.video.muted = false; if (!this.video.volume) this.video.volume = 0.6; }
  toggleMute() { if (this.video.muted || !this.video.volume) this.unmute(); else { this.blocked = false; this.video.muted = true; } }
  hush(on: boolean) { this.hushed = true; this.video.muted = on; if (!on) { this.blocked = false; this.video.volume = prefs.get('volume', 1) || 0.6; } }
  fill(on: boolean) { this.video.style.objectFit = on ? 'cover' : ''; }
  pause() { this.want = false; this.video.pause(); }
  seek(t: number) {
    if (this.live && this.dated !== null) t = Math.max(0, t - this.dated);
    else if (this.live) { const f = this.pieces, at = f.findLast((x) => x.programDateTime! / 1000 <= t) ?? f[0]; if (!at) return; t = at.start + Math.min(at.duration, Math.max(0, t - at.programDateTime! / 1000)); }
    this.video.currentTime = t;
  }
  rate(r: number) { this.video.defaultPlaybackRate = r; this.video.playbackRate = r; }
  stats(): Engaged {
    const v = this.video, q = v.getVideoPlaybackQuality?.(), b = v.buffered; let ready = 0;
    for (let i = 0; i < b.length; i++) if (b.start(i) <= v.currentTime + 0.5 && b.end(i) > v.currentTime) ready = b.end(i) - v.currentTime;
    const speed = this.hls ? this.hls.bandwidthEstimate / 1000 : NaN;
    return { buffer: Math.round(ready * 10) / 10, dropped: q?.droppedVideoFrames, frames: q?.totalVideoFrames, width: v.videoWidth || undefined, height: v.videoHeight || undefined, bandwidth: Number.isFinite(speed) ? Math.round(speed) : undefined, recovered: this.saved };
  }
  stop() { this.coming = 0; this.want = false; clearInterval(this.clock); this.hls?.destroy(); this.hls = null; const v = this.video; v.onloadedmetadata = null; if (v.getAttribute('src')) { v.pause(); v.removeAttribute('src'); v.load(); } }
}
export interface Player { playback: Playback; engine: Viewer }
export function createPlayer(api: Api, less: Partial<Caps> = {}): Player { const playback = new Playback(api, { ...browserCaps(), ...less }, prefs), engine = new WebEngine(playback); playback.engine = engine; return { playback, engine }; }
