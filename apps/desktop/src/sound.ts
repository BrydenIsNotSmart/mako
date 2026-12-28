import { invoke } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';
import type { DeckEvents, Song } from '@mako/core';
import type { Sound } from '../../web/src/sound.ts';
import { prefs } from '../../web/src/ui.tsx';

/** What mpv plays without a picture. */
export const FORMATS = ['mp3', 'flac', 'aac', 'adts', 'alac', 'opus', 'vorbis', 'wav', 'wma'];
interface Beat { n: number; what: 'playing' | 'paused' | 'waiting' | 'moved' | 'ended' | 'failed' | 'time'; t: number }
/** One after the other, so that none overtakes another. */
let last: Promise<unknown> = Promise.resolve();
const order = (what: string, more: object = {}) => { last = last.then(() => invoke('tune', { order: { do: what, ...more } })).catch(() => {}); };
const brief = (s: Song) => ({ n: s.n, url: s.url, level: s.level, length: s.duration });

/** Music from mpv, without a gap between the songs. */
export class MpvSound implements Sound {
  volume = prefs.get('music.volume', 1); muted = prefs.get('music.muted', false);
  private on: DeckEvents; private now = 0; private ahead = 0; private ears = new Set<() => void>();
  constructor(on: DeckEvents) { this.on = on; void listen<Beat>('sound', ({ payload }) => this.hear(payload)); }
  private hear(b: Beat) {
    if (b.what === 'moved' && b.n === this.ahead) { this.now = b.n; this.ahead = 0; this.on.moved(b.n); return; }
    if (b.what === 'failed' && b.n && (b.n === this.now || b.n === this.ahead)) { this.on.failed(b.n); return; }
    if (!this.now || b.n !== this.now) return;
    if (b.what === 'time') this.on.time(b.t); else if (b.what === 'playing') this.on.playing(); else if (b.what === 'paused') this.on.paused(); else if (b.what === 'waiting') this.on.waiting(); else if (b.what === 'ended') { this.now = 0; this.on.ended(); }
  }
  load(now: Song, next: Song | null, start: number, play: boolean) { if (!this.now) this.loud(); this.now = now.n; this.ahead = next?.n ?? 0; order('load', { now: brief(now), next: next && brief(next), start, paused: !play }); }
  next(s: Song | null) { this.ahead = s?.n ?? 0; order('next', { next: s && brief(s) }); }
  play() { order('play'); } pause() { order('pause'); } seek(t: number) { order('seek', { to: t }); } stop() { if (this.now) order('stop'); this.now = this.ahead = 0; }
  private loud() { order('volume', { to: this.volume, muted: this.muted }); }
  private put() { this.loud(); prefs.set('music.volume', this.volume); prefs.set('music.muted', this.muted); for (const f of this.ears) f(); }
  setVolume(v: number) { this.volume = Math.min(1, Math.max(0, v)); this.muted = false; this.put(); } toggleMute() { this.muted = !this.muted; this.put(); }
  onSound(fn: () => void) { this.ears.add(fn); return () => { this.ears.delete(fn); }; }
}
