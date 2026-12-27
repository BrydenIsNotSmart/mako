import { createVideoPlayer, type VideoPlayer } from 'expo-video';
import { Platform } from 'react-native';
import { Playback, type Api, type Engaged, type Engine, type EngineEvents } from '@mako/core';
import { deviceCaps, playerStats, road } from '../modules/caps';
import { prefs } from './store.ts';

/** ExoPlayer or AVPlayer, reporting in the shape the shared playback logic expects. */
export class NativeEngine implements Engine {
  readonly player: VideoPlayer; /** Where the server is now */ private base: () => string; private on: EngineEvents; private src: { start: number; live: boolean } | null = null; private placed = false; /** An empty player also reports that it reached the end. */ private moved = false; private want = false; /** Turns the player's clock into the channel's timeline. */ private shift: number | null = null; private subs: { remove(): void }[]; /** Asked for once a second, because the answer takes a moment. */ private counted: Engaged = {}; private counter?: ReturnType<typeof setInterval>;
  /** True while the picture is not yet the moment that was asked for: resuming should not flash the opening frame. */
  covered = false; onCover?: () => void; private cover(c: boolean) { if (c !== this.covered) { this.covered = c; this.onCover?.(); } }
  constructor(on: EngineEvents, base: () => string) {
    this.on = on; this.base = base; const p = this.player = createVideoPlayer(null);
    p.timeUpdateEventInterval = 0.25; p.audioMixingMode = 'doNotMix'; p.keepScreenOnWhilePlaying = true; p.preservesPitch = true;
    if (Platform.OS === 'android') p.bufferOptions = { preferredForwardBufferDuration: 50, minBufferForPlayback: 1.2, prioritizeTimeOverSizeThreshold: false };
    this.subs = [
      p.addListener('statusChange', ({ status, error }) => {
        if (!this.src) return;
        // The last kind has no words of its own: nothing new came for a while, because the channel fell silent.
        if (status === 'error') { const live = this.src.live; this.src = null; on.failed((live ? /\b(404|410)\b|Source error\s*$/ : /\b(404|410)\b/).test(error?.message ?? '')); return; }
        if (status === 'loading') { on.waiting(); return; }
        if (status === 'readyToPlay') { if (!this.placed) { this.placed = true; if (!this.src.live && Math.abs(p.currentTime - this.src.start) > 0.75) p.currentTime = this.src.start; if (this.want) p.play(); } if (p.playing) on.playing(); else if (!this.want && Math.abs(p.currentTime - this.src.start) < 3) { this.cover(false); on.paused(); } }
      }),
      // Also hears about pauses from outside: the remote's play key, headphones, a phone call.
      p.addListener('playingChange', ({ isPlaying }) => { if (!this.src) return; if (isPlaying) { this.want = true; on.playing(); } else if (!this.want) on.paused(); else setTimeout(() => { if (this.src && this.want && this.moved && !p.playing && p.status === 'readyToPlay') { this.want = false; on.paused(); } }, 200); }),
      p.addListener('playToEnd', () => { if (this.src && this.moved) on.ended(); }),
      p.addListener('timeUpdate', (t) => {
        if (!this.src || !this.placed) return;
        if (p.playing) this.moved = true;
        if (this.covered && (this.src.live || t.currentTime >= this.src.start - 3)) this.cover(false);
        if (this.covered) return; // still on its way there
        if (this.src.live) {
          // The playlist is dated, so the player knows which moment it is showing. Its window starts at zero and ends at the newest piece.
          if (!t.currentLiveTimestamp) return;
          const d = this.shift = t.currentLiveTimestamp / 1000 - t.currentTime, len = Number.isFinite(p.duration) ? p.duration : 0;
          on.time(t.currentTime + d, Math.max(t.currentTime, t.bufferedPosition) + d, Math.max(len, t.bufferedPosition, t.currentTime) + d, len ? d : t.currentTime + d);
        } else on.time(t.currentTime, Math.max(t.currentTime, t.bufferedPosition), Math.max(p.duration || 0, t.bufferedPosition));
      }),
    ];
  }
  load({ url, hls, live, start }: { url: string; hls: boolean; live: boolean; start: number }) { this.placed = this.moved = false; this.shift = null; this.count(); this.src = { start: Math.max(0, start), live }; this.cover(!live && start > 3); const b = this.base(), uri = road && b && url.startsWith(`${b}/`) ? road.to(b) + url.slice(b.length) : url; void this.player.replaceAsync({ uri, contentType: hls ? 'hls' : 'auto' }).catch(() => { if (this.src) this.on.failed(false); }); }
  private count() {
    clearInterval(this.counter); this.counted = {}; void playerStats(this.player);
    // The first answers can still be about the last video.
    this.counter = setInterval(() => { const s = this.src; if (s && this.placed) void playerStats(this.player).then((x) => { if (this.src === s) this.counted = x; }); }, 1000);
  }
  stats(): Engaged { const p = this.player, b = this.placed ? p.bufferedPosition - p.currentTime : 0; return { ...this.counted, buffer: b > 0 ? Math.round(b * 10) / 10 : 0 }; }
  play() { this.want = true; if (this.placed || !this.src) this.player.play(); }
  pause() { this.want = false; this.player.pause(); }
  seek(t: number) { if (this.src?.live) { if (this.shift === null) return; t -= this.shift; } this.player.currentTime = t; }
  /** Never twice within a second. expo-video sets the speed again when it hears that it changed, so two changes at once go back and forth forever and the video stops. */
  rate(r: number) { this.wish = r; if (this.pacer) return; if (r === this.pace) return; this.pace = this.player.playbackRate = r; this.pacer = setTimeout(() => { this.pacer = undefined; this.rate(this.wish); }, 1000); }
  /** On Android phones the player asks the app itself, which passes it on to wherever the server is. */ readonly roams = !!road;
  private wish = 1; private pace = 1; private pacer?: ReturnType<typeof setTimeout>;
  stop() { clearInterval(this.counter); if (!this.src) return; this.src = null; this.player.pause(); void this.player.replaceAsync(null).catch(() => {}); }
  release() { this.stop(); clearTimeout(this.pacer); this.pacer = undefined; this.wish = this.pace; for (const s of this.subs) s.remove(); setTimeout(() => this.player.release(), 300); }
}
export interface Player { playback: Playback; engine: NativeEngine }
export function createPlayer(api: Api): Player { const playback = new Playback(api, deviceCaps(), prefs), engine = new NativeEngine(playback, () => api.base); playback.engine = engine; return { playback, engine }; }
