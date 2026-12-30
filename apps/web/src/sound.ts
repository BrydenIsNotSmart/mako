import type { Deck, DeckEvents, Song } from '@mako/core';
import { prefs } from './prefs.ts';

/** What the pages need from whatever makes the sound of music, on top of what the player asks of it. */
export interface Sound extends Deck { readonly volume: number; readonly muted: boolean; setVolume(v: number): void; toggleMute(): void; onSound(fn: () => void): () => void }

const TYPES = [['mp3', 'audio/mpeg'], ['flac', 'audio/flac'], ['aac', 'audio/mp4; codecs="mp4a.40.2"'], ['adts', 'audio/aac'], ['alac', 'audio/mp4; codecs="alac"'], ['opus', 'audio/ogg; codecs="opus"'], ['vorbis', 'audio/ogg; codecs="vorbis"'], ['wav', 'audio/wav; codecs="1"']];
/** Files this browser plays as they are. The server sends the others as MP3. */
export const soundFormats = () => { const a = document.createElement('audio'); return TYPES.filter(([, t]) => a.canPlayType(t) !== '').map(([n]) => n); };

/** Two audio elements: one plays while the other has the next song ready, so an album goes on without a gap. */
export class WebSound implements Sound {
  volume = prefs.get('music.volume', 1); muted = prefs.get('music.muted', false);
  private on: DeckEvents; private a = new Audio(); private b = new Audio(); private now: Song | null = null; private ahead: Song | null = null; private ears = new Set<() => void>();
  private clock?: ReturnType<typeof setInterval>; private turn?: ReturnType<typeof setTimeout>;
  constructor(on: DeckEvents) { this.on = on; for (const e of [this.a, this.b]) this.listen(e); }
  private listen(e: HTMLAudioElement) {
    const mine = () => e === this.a && !!this.now; e.preload = 'auto';
    e.onplaying = () => { if (!mine()) return; this.on.playing(); clearInterval(this.clock); this.clock = setInterval(this.look, 250); };
    e.onpause = () => { if (!mine()) return; this.halt(); if (!e.ended) this.on.paused(); };
    e.onwaiting = () => { if (mine() && !e.ended) this.on.waiting(); };
    e.onseeked = () => { if (mine()) this.on.time(e.currentTime); };
    e.onended = () => { if (mine() && !this.go()) { this.halt(); this.on.ended(); } };
    e.onerror = () => { if (!e.getAttribute('src')) return; if (mine()) { this.halt(); this.on.failed(this.now!.n); } else if (this.ahead) { const n = this.ahead.n; this.ahead = null; this.on.failed(n); } };
  }
  private halt() { clearInterval(this.clock); clearTimeout(this.turn); this.turn = undefined; }
  private look = () => {
    const a = this.a, b = this.b, left = a.duration - a.currentTime; this.on.time(a.currentTime); if (!this.ahead || !Number.isFinite(left)) return;
    // The next one loads once this one is all here, or in the last half minute.
    if (!b.getAttribute('src') && (left < 30 || (a.buffered.length && a.buffered.end(a.buffered.length - 1) > a.duration - 1))) { b.src = this.ahead.url; b.volume = this.loud(this.ahead); b.muted = this.muted; b.load(); }
    // Waiting for the end to be told would leave a hole, so it is timed.
    if (left < 0.7 && this.turn === undefined && b.readyState >= 3) this.turn = setTimeout(() => this.go(), Math.max(0, left * 1000 - 25));
  };
  /** On to the song that is ready. */
  private go(): boolean {
    const next = this.ahead, old = this.a; if (!next) return false; this.halt();
    if (this.b.getAttribute('src')) { [this.a, this.b] = [this.b, this.a]; } else { this.a.src = next.url; this.a.volume = this.loud(next); }
    this.now = next; this.ahead = null; const e = this.a;
    // A phone may only let the element play that somebody touched the button for.
    e.play().catch((x: Error) => { if (x.name !== 'NotAllowedError' || this.now !== next || e === old) return; [this.a, this.b] = [old, e]; this.empty(e); old.src = next.url; old.volume = this.loud(next); this.start(old); });
    this.on.moved(next.n); if (old !== e) setTimeout(() => { if (old === this.b) this.empty(old); }, 60); return true;
  }
  private empty(e: HTMLAudioElement) { if (!e.getAttribute('src')) return; e.pause(); e.removeAttribute('src'); e.load(); }
  private start(e: HTMLAudioElement) { e.play().catch((x: Error) => { if (x.name === 'NotAllowedError' && e === this.a) this.on.order('pause'); }); }
  private loud(s: Song) { return this.volume * s.level; }
  load(now: Song, next: Song | null, start: number, play: boolean) {
    this.halt(); this.empty(this.b); this.now = now; this.ahead = next; const a = this.a; a.src = now.url; a.volume = this.loud(now); a.muted = this.muted; if (start > 0) a.currentTime = start; if (play) this.start(a);
  }
  next(s: Song | null) { clearTimeout(this.turn); this.turn = undefined; this.empty(this.b); this.ahead = s; }
  play() { this.start(this.a); } pause() { this.halt(); this.a.pause(); }
  seek(t: number) { clearTimeout(this.turn); this.turn = undefined; this.a.currentTime = t; }
  stop() { this.halt(); this.now = this.ahead = null; this.empty(this.a); this.empty(this.b); }
  setVolume(v: number) { this.volume = Math.min(1, Math.max(0, v)); this.muted = false; this.put(); } toggleMute() { this.muted = !this.muted; this.put(); }
  private put() { this.a.muted = this.b.muted = this.muted; if (this.now) this.a.volume = this.loud(this.now); if (this.ahead) this.b.volume = this.loud(this.ahead); prefs.set('music.volume', this.volume); prefs.set('music.muted', this.muted); for (const f of this.ears) f(); }
  onSound(fn: () => void) { this.ears.add(fn); return () => { this.ears.delete(fn); }; }
}
