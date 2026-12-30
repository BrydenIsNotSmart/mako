import { Playback, type Api, type EngineEvents } from '@mako/core';
import { WebEngine } from '../../web/src/engine.ts';
import { deviceCaps } from './caps.ts';
import { prefs } from './store.ts';

/** The web app's player, in the shape the TV screens expect. The loudness is the TV's own. */
export class NativeEngine extends WebEngine {
  readonly player = this.video; covered = false; onCover?: () => void;
  constructor(on: EngineEvents) { super(on); this.video.volume = 1; this.video.muted = false; }
  release() { this.stop(); this.video.remove(); }
}
export interface Player { playback: Playback; engine: NativeEngine }
export function createPlayer(api: Api): Player { const playback = new Playback(api, deviceCaps(), prefs), engine = new NativeEngine(playback); playback.engine = engine; return { playback, engine }; }
