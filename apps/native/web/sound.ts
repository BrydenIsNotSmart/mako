import { MusicPlayer, type Api } from '@mako/core';
import { listen } from './focus.ts';
import { soundFormats, WebSound } from '../../web/src/sound.ts';
import { musicPrefs } from './store.ts';

export const plays = true;
export function createMusic(api: Api): { music: MusicPlayer; release: () => void } {
  const music = new MusicPlayer(api, soundFormats(), musicPrefs), deck = new WebSound(music); music.deck = deck;
  // On Android the system hands these keys to whoever plays. Here nobody does, so they are for the music unless a video is there.
  const quiet = listen(({ eventType: k, eventKeyAction: a }) => {
    if (a !== 1 || !music.track || document.querySelector('video')) return;
    if (k === 'playPause') music.toggle(); else if (k === 'play') music.play(); else if (k === 'pause') music.pause(); else if (k === 'next' || k === 'fastForward') music.next(); else if (k === 'previous' || k === 'rewind') music.previous();
  });
  return { music, release: () => { quiet(); deck.stop(); } };
}
