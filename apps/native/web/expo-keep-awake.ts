import { useEffect } from 'react';
type Saver = { setScreenSaver(n: number): void; AppCommonScreenSaverState: { SCREEN_SAVER_ON: number; SCREEN_SAVER_OFF: number } };
/** Browsers keep the screen on while a video plays; Samsung wants to be asked. */
export function useKeepAwake() {
  useEffect(() => {
    const s = (window as unknown as { webapis?: { appcommon?: Saver } }).webapis?.appcommon; let lock: { release(): Promise<void> } | null = null, off = false;
    try { s?.setScreenSaver(s.AppCommonScreenSaverState.SCREEN_SAVER_OFF); } catch { /* not here */ }
    void (navigator as { wakeLock?: { request(k: 'screen'): Promise<{ release(): Promise<void> }> } }).wakeLock?.request('screen').then((l) => { if (off) void l.release(); else lock = l; }, () => {});
    return () => { off = true; void lock?.release(); try { s?.setScreenSaver(s.AppCommonScreenSaverState.SCREEN_SAVER_ON); } catch { /* not here */ } };
  }, []);
}
