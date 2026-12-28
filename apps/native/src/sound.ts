import { AppRegistry, Platform } from 'react-native';
import { MusicPlayer, type Api, type Deck, type DeckEvents, type Song } from '@mako/core';
import { road, sound, type SoundItem, type SoundNews } from '../modules/caps';
import { musicPrefs } from './store.ts';

/** This app can play music. */
export const plays = !!sound;
let over = () => {};
// Runs for as long as there is music. React Native keeps its timers going behind other apps only while something like this does.
if (Platform.OS === 'android') AppRegistry.registerHeadlessTask('MakoMusic', () => () => { over(); return new Promise<void>((done) => { over = done; }); });

/** Music from Android's own player, which goes on without a gap, behind other apps and with the screen off. */
class NativeDeck implements Deck {
  private on: DeckEvents; private api: Api; private now: Song | null = null; private ahead: Song | null = null; private at = 0; private gone = false; private ear?: { remove(): void };
  constructor(on: DeckEvents, api: Api) { this.on = on; this.api = api; this.ear = sound?.addListener('sound', (e) => this.hear(e)); }
  private hear(e: SoundNews) {
    if (e.what === 'gone') { this.gone = true; return; }
    if (e.what === 'next' || e.what === 'previous' || e.what === 'play') { this.on.order(e.what); return; }
    if (e.what === 'moved' && e.n === this.ahead?.n) { this.now = this.ahead; this.ahead = null; this.at = 0; this.on.moved(e.n); return; }
    if (!this.now || e.n !== this.now.n) return;
    if (e.what === 'time') this.on.time((this.at = e.t)); else if (e.what === 'playing') this.on.playing(); else if (e.what === 'paused') this.on.paused(); else if (e.what === 'waiting') this.on.waiting(); else if (e.what === 'ended') { this.now = null; this.on.ended(); } else if (e.what === 'failed') this.on.failed(e.n);
  }
  private brief(s: Song): SoundItem { const b = this.api.base, url = road && b && s.url.startsWith(`${b}/`) ? road.to(b) + s.url.slice(b.length) : s.url; return { n: s.n, url, level: s.level, title: s.title, artist: s.artist, album: s.album, art: s.art, duration: s.duration }; }
  load(now: Song, next: Song | null, start: number, play: boolean) { this.now = now; this.ahead = next; this.at = start; this.gone = false; void sound?.soundLoad(this.brief(now), next && this.brief(next), start, play, this.api.headers).catch(() => this.on.failed(now.n)); }
  next(s: Song | null) { this.ahead = s; if (!this.gone) void sound?.soundNext(s && this.brief(s)); }
  play() { if (this.gone && this.now) this.load(this.now, this.ahead, this.at, true); else void sound?.soundPlay(); } pause() { void sound?.soundPause(); }
  seek(t: number) { this.at = t; if (!this.gone) void sound?.soundSeek(t); }
  stop() { this.now = this.ahead = null; over(); void sound?.soundStop(); }
  release() { this.stop(); this.ear?.remove(); }
}
export function createMusic(api: Api): { music: MusicPlayer; release: () => void } { const music = new MusicPlayer(api, sound?.sounds?.() ?? [], musicPrefs), deck = new NativeDeck(music, api); music.deck = deck; return { music, release: () => deck.release() }; }
