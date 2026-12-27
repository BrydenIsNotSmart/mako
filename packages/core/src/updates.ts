import { useSyncExternalStore } from 'react';
import type { Prefs } from './playback.ts';

/* Newer versions of the app itself. How one is found, fetched and installed differs, so each app brings that along as a `Port`. */

export interface Release { version: string; notes: string; /** This copy of the app can be replaced by itself. If not, there is only the page to download from. */ self: boolean }
export interface Port {
  current: string; prefs: Prefs;
  /** The latest release, whatever its version. */
  find(): Promise<Release>;
  /** Fetches and checks it, and tells how far it is, from 0 to 1. */
  get(version: string, at: (n: number) => void): Promise<void>;
  /** Installs what was fetched. The app usually does not live to see the end of this. */
  install(): Promise<void>;
  /** Something is playing, and an update would end it. */
  busy(): boolean;
}
export interface UpdateState { release: Release | null; step: 'idle' | 'checking' | 'getting' | 'ready' | 'installing'; at: number; error: string; /** When the last answer came, in this run of the app */ checked: number; later: string; on: boolean }

const parts = (v: string) => v.replace(/^v/, '').split('.').map((x) => Number.parseInt(x, 10) || 0);
export const newer = (a: string, b: string) => { const [x, y] = [parts(a), parts(b)]; for (let i = 0; i < 3; i++) if ((x[i] ?? 0) !== (y[i] ?? 0)) return (x[i] ?? 0) > (y[i] ?? 0); return false; };
/** An app may ask its server for things that only came with the same version. The last number never changes that. */
export const serverBehind = (server: string | undefined, version: string) => !!server && newer(parts(version).slice(0, 2).join('.'), parts(server).slice(0, 2).join('.'));

/** What GitHub says about a release, in the form used here. */
export const RELEASES = 'https://github.com/BrydenIsNotSmart/mako/releases', LATEST = 'https://api.github.com/repos/BrydenIsNotSmart/mako/releases/latest';
export function readRelease(r: { tag_name?: string; body?: string | null }, self: boolean): Release {
  const version = r.tag_name?.replace(/^v/, '') ?? ''; if (!/^\d+\.\d+\.\d+$/.test(version)) throw new Error('GitHub gave an answer Mako does not understand.');
  return { version, notes: r.body ?? '', self };
}

/** The points of the release notes that matter to this app. One that starts with "Roku:" is for nobody else. `text` goes on right where `lead` ends. */
export function whatsNew(notes: string, mine: string[]): { lead: string; text: string }[] {
  const apps = /\b(Roku|Android TV|Android|Web|Desktop|Windows|macOS|Mac|Linux|Server)\b/g;
  return notes.split(/\r?\n(?=[-*] )/).flatMap((x) => {
    const line = /^[-*] ([^]*?)(?:\r?\n\r?\n[^]*)?$/.exec(x.trim())?.[1].replace(/\s+/g, ' ').replace(/\[([^\]]+)\]\([^)]+\)/g, '$1').replace(/`/g, ''); if (!line) return [];
    const m = /^\*\*(.+?)\*\*(.*)$/.exec(line), lead = m?.[1] ?? '', text = (m?.[2] ?? line).replace(/\*\*/g, '');
    const named = /^([^:.]{3,50}):/.exec(lead || text)?.[1].match(apps);
    return named && !named.some((n) => mine.includes(n)) ? [] : [{ lead, text }];
  });
}

const DAY = 24 * 3600_000;
export class Updates {
  state: UpdateState; readonly port: Port; private listeners = new Set<() => void>(); private begun = false;
  constructor(port: Port) { this.port = port; this.state = { release: null, step: 'idle', at: 0, error: '', checked: 0, later: port.prefs.get('updatesLater', ''), on: port.prefs.get('updates', true) }; }
  subscribe = (f: () => void) => { this.listeners.add(f); return () => { this.listeners.delete(f); }; };
  snapshot = () => this.state;
  private set(s: Partial<UpdateState>) { this.state = { ...this.state, ...s }; for (const l of this.listeners) l(); }
  /** Looks shortly after the app has opened, and then once a day for as long as it stays open. */
  start() {
    if (this.begun) return; this.begun = true;
    const look = () => { if (this.state.on && Date.now() - this.state.checked > DAY) void this.check(true); };
    setTimeout(look, 4000); setInterval(look, DAY / 24);
  }
  /** Nobody asked for the quiet kind, so nobody hears when it fails. */
  async check(quiet = false) {
    if (this.state.step !== 'idle') return; this.set({ step: 'checking', error: '' });
    try { const r = await this.port.find(); this.set({ step: 'idle', checked: Date.now(), release: newer(r.version, this.port.current) ? r : null }); }
    catch (e) { this.set({ step: 'idle', error: quiet ? '' : message(e) }); }
  }
  /** Fetches the release and installs it straight away, unless something plays by then. */
  async get() {
    const r = this.state.release; if (!r || this.state.step !== 'idle') return; this.set({ step: 'getting', at: 0, error: '' });
    try { await this.port.get(r.version, (at) => { if (Math.floor(at * 100) !== Math.floor(this.state.at * 100)) this.set({ at }); }); this.set({ step: 'ready', at: 1 }); }
    catch (e) { this.set({ step: 'idle', error: message(e) }); return; }
    if (!this.port.busy()) await this.install();
  }
  async install() {
    if (this.state.step !== 'ready') return; this.set({ step: 'installing', error: '' });
    try { await this.port.install(); this.set({ step: 'ready' }); } catch (e) { this.set({ step: 'ready', error: message(e) }); }
  }
  /** Not this version again, until somebody looks for it. */
  later() { const v = this.state.release?.version ?? ''; this.port.prefs.set('updatesLater', v); this.set({ later: v }); }
  turn(on: boolean) { this.port.prefs.set('updates', on); this.set({ on }); if (on) void this.check(true); }
}
const message = (e: unknown) => (typeof e === 'string' ? e : e instanceof Error ? e.message : '') || 'That did not work. Try again later.';
export const useUpdates = (u: Updates) => useSyncExternalStore(u.subscribe, u.snapshot);
/** What to say without being asked: that there is an update, that the server has to go first, or nothing. Only the owner can do something about the server. */
export function updateNote(s: UpdateState, server: string | undefined, admin: boolean): 'offer' | 'server' | null {
  if (!s.release || !s.on || (s.later === s.release.version && s.step !== 'ready')) return null;
  return serverBehind(server, s.release.version) ? (admin ? 'server' : null) : 'offer';
}
