import type { Caps } from '@mako/core';
import { browserCaps } from '../../web/src/engine.ts';
import { press } from './focus.ts';
export { steer } from './focus.ts';
import './leave.ts';
import { tv } from './tv.ts';

/** What this TV's browser plays. Many also read MKV files, which most libraries are made of. */
export function deviceCaps(): Caps { const c = browserCaps(), mkv = document.createElement('video').canPlayType('video/x-matroska; codecs="avc1.640028"') !== ''; return { ...c, containers: mkv ? [...c.containers, 'mkv'] : c.containers, hdr: tv.hdr(), surround: c.audio.includes('ac3') || c.audio.includes('eac3') }; }
const KEYS: Record<number, string> = { 4: 'back', 19: 'up', 20: 'down', 21: 'left', 22: 'right', 23: 'ok' };
/** A phone can press this TV's keys. Its volume belongs to the TV. */
export const hand = { keys: true, volume: false, key: (code: number) => press(KEYS[code]), turn: (_: number) => {}, opens: (_: string) => false };
export const playerStats = async () => ({}), road = null, light = null, TvGuide = null, updater = null, sound = { is: 'here' };
