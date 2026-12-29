import { requireOptionalNativeModule } from 'expo';
import { Platform } from 'react-native';
import type { VideoPlayer } from 'expo-video';
import type { Caps, Engaged } from '@mako/core';

export interface SoundItem { n: number; url: string; level: number; title: string; artist: string; album: string; art: string | null; duration: number }
export interface SoundNews { n: number; what: 'time' | 'playing' | 'paused' | 'waiting' | 'moved' | 'ended' | 'failed' | 'next' | 'previous' | 'play' | /** The app was swiped away, and the player with it */ 'gone'; t: number }
const native = requireOptionalNativeModule<{ get(): Omit<Caps, 'containers'>; key(code: number): Promise<void>; turns(): boolean; turn(by: number): void; opens?(url: string): boolean; stats?(p: VideoPlayer): Promise<{ [K in keyof Engaged]: Engaged[K] | null }>; fetchUpdate?(url: string): Promise<void>; openUpdate(): Promise<void>; road?(to: string): string; shift?(to: string): void; addListener(name: 'update', f: (e: { at: number }) => void): { remove(): void }; addListener(name: 'sound', f: (e: SoundNews) => void): { remove(): void };
  sounds?(): string[]; soundLoad(now: SoundItem, next: SoundItem | null, start: number, play: boolean, headers: Record<string, string>): Promise<void>; soundNext(next: SoundItem | null): Promise<void>; soundPlay(): Promise<void>; soundPause(): Promise<void>; soundSeek(to: number): Promise<void>; soundStop(): Promise<void>; aside(): Promise<void>; light?(): Promise<void>; nowAt(x: number): Promise<void> }>('MakoCaps');
/** Apple devices all decode the same short list, so only Android has to be asked. */
export function deviceCaps(): Caps {
  if (native) { try { return { containers: ['mp4', 'm4v', 'mov', 'mkv', 'webm', 'ts'], ...native.get() }; } catch { /* fall through to what everything plays */ } }
  return Platform.OS === 'ios' ? { containers: ['mp4', 'm4v', 'mov'], video: ['h264', 'hevc'], audio: ['aac', 'mp3', 'ac3', 'eac3', 'flac'], hdr: true, surround: true } : { containers: ['mp4'], video: ['h264'], audio: ['aac'], hdr: false, surround: false };
}
/** Presses a key, and turns the volume, as if the remote did it. Only on Android. */
export const hand = { keys: !!native, volume: (() => { try { return !!native?.turns(); } catch { return false; } })(), key: (code: number) => void native?.key(code).catch(() => {}), turn: (by: number) => native?.turn(by), /** Whether some app on this device shows this address */ opens: (url: string) => { try { return !!native?.opens?.(url); } catch { return false; } } };
/** What the player counted and which decoder it uses. Only on Android: Apple's player does not say. */
export const playerStats = async (p: VideoPlayer): Promise<Engaged> => { const s = await native?.stats?.(p).catch(() => null); return s ? (Object.fromEntries(Object.entries(s).filter(([, v]) => v != null)) as Engaged) : {}; };
/** A way to the server that stays the same for the player when the phone moves to another network. Only on Android phones: TVs do not leave the house. */
export const road = native?.road && !Platform.isTV ? { to: (base: string) => { try { return native.road!(base); } catch { return base; } }, /** The network or the address changed. */ shift: (base: string) => { try { native.shift?.(base); } catch { /* the player asks again by itself */ } } } : null;
/** Fetches a newer version of this app and opens Android's installer with it. Other systems do that in a store. */
const plain = (e: Error) => { throw new Error(e.message.replace(/^.*?Caused by: (?:[\w.]+: )?/s, '')); };
export const updater = native?.fetchUpdate ? { get: async (url: string, at: (n: number) => void) => { const l = native.addListener('update', (e) => at(e.at)); try { await native.fetchUpdate!(url).catch(plain); } finally { l.remove(); } }, open: () => native.openUpdate().catch(plain) } : null;
/** Plays music, also behind other apps. Only on Android. */
export const sound = native?.sounds ? native : null;
/** Draws where the remote is, in the same frame as it moves. Only on Android TV: elsewhere React does it. `nowAt` tells the guide's list where now is, in points from its beginning. */
export const light = native?.light && Platform.isTV ? { on: () => void native.light!().catch(() => {}), nowAt: (x: number) => void native.nowAt(x).catch(() => {}) } : null;
