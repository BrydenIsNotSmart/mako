import { requireOptionalNativeModule } from 'expo';
import { Platform } from 'react-native';
import type { VideoPlayer } from 'expo-video';
import type { Caps, Engaged } from '@mako/core';

const native = requireOptionalNativeModule<{ get(): Omit<Caps, 'containers'>; key(code: number): Promise<void>; turns(): boolean; turn(by: number): void; stats?(p: VideoPlayer): Promise<{ [K in keyof Engaged]: Engaged[K] | null }> }>('MakoCaps');
/** Apple devices all decode the same short list, so only Android has to be asked. */
export function deviceCaps(): Caps {
  if (native) { try { return { containers: ['mp4', 'm4v', 'mov', 'mkv', 'webm', 'ts'], ...native.get() }; } catch { /* fall through to what everything plays */ } }
  return Platform.OS === 'ios' ? { containers: ['mp4', 'm4v', 'mov'], video: ['h264', 'hevc'], audio: ['aac', 'mp3', 'ac3', 'eac3', 'flac'], hdr: true, surround: true } : { containers: ['mp4'], video: ['h264'], audio: ['aac'], hdr: false, surround: false };
}
/** Presses a key, and turns the volume, as if the remote did it. Only on Android. */
export const hand = { keys: !!native, volume: (() => { try { return !!native?.turns(); } catch { return false; } })(), key: (code: number) => void native?.key(code).catch(() => {}), turn: (by: number) => native?.turn(by) };
/** What the player counted and which decoder it uses. Only on Android: Apple's player does not say. */
export const playerStats = async (p: VideoPlayer): Promise<Engaged> => { const s = await native?.stats?.(p).catch(() => null); return s ? (Object.fromEntries(Object.entries(s).filter(([, v]) => v != null)) as Engaged) : {}; };
