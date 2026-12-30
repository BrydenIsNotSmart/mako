/** Which TV this is, and what only that kind can do. */
interface Tizen { application?: { getCurrentApplication(): { exit(): void } }; tvinputdevice?: { registerKeyBatch?(l: string[]): void; registerKey(k: string): void } }
interface Lg { platformBack?(): void; deviceInfo?: string }
const w = window as unknown as { tizen?: Tizen; webapis?: { appcommon?: { setScreenSaver(n: number): void; AppCommonScreenSaverState: { SCREEN_SAVER_ON: number; SCREEN_SAVER_OFF: number } } }; webOSSystem?: Lg; PalmSystem?: Lg }, ua = navigator.userAgent, lg = w.webOSSystem ?? w.PalmSystem;
const kind = /Tizen/i.test(ua) ? 'samsung' : /Web0S|webOS/i.test(ua) ? 'lg' : 'other', quiet = (f: () => void) => { try { f(); } catch { /* this one cannot */ } };
/** Opened by the small app, and not in a browser. */
const app = (() => { try { if (/[?&]app=1/.test(location.search)) sessionStorage.setItem('mako.tv.app', '1'); return sessionStorage.getItem('mako.tv.app') === '1'; } catch { return false; } })();
export const tv = {
  kind, name: kind === 'samsung' ? 'Samsung TV' : kind === 'lg' ? 'LG TV' : /VIDAA|Hisense/i.test(ua) ? 'Hisense TV' : /VIZIO|SmartCast/i.test(ua) ? 'Vizio TV' : /Philips|TitanOS|NetTV/i.test(ua) ? 'Philips TV' : /Xbox/i.test(ua) ? 'Xbox' : 'TV browser',
  /** The large TVs show HDR to everyone who can read the video at all, but only newer ones say so. */
  hdr: () => matchMedia('(dynamic-range: high)').matches || (kind !== 'other' && MediaSource.isTypeSupported('video/mp4; codecs="hvc1.2.4.L153.B0"')),
  /** Out of Mako. The small app that opened this page goes with it. */
  leave() { quiet(() => w.tizen?.application?.getCurrentApplication().exit()); quiet(() => lg?.platformBack?.()); quiet(() => window.close()); },
  /** Back to the small app that found the server, so somebody can choose another one. It lies before every page of Mako, so this goes back one at a time, until this page is gone. */
  another() { if (!app) { location.reload(); return; } addEventListener('popstate', () => history.back()); history.back(); },
};
// Samsung only passes on arrows, OK and Back, unless the page asks for more.
quiet(() => { const l = ['MediaPlay', 'MediaPause', 'MediaPlayPause', 'MediaStop', 'MediaRewind', 'MediaFastForward', 'MediaTrackPrevious', 'MediaTrackNext', 'ChannelUp', 'ChannelDown', ...'0123456789'], d = w.tizen?.tvinputdevice; if (d) for (const k of l) quiet(() => d.registerKey(k)); });
