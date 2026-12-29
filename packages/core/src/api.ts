import type { PlaySession, User } from './types.ts';

export class ApiError extends Error {
  status: number;
  constructor(message: string, status: number) { super(message); this.status = status; }
}
export interface ApiOptions { base: string; /** Stays the same when the server is reached another way, so nothing loaded is thrown away. */ key?: string; token?: string | null; device: string; platform: string; onSignedOut?: () => void }

/** Talks to one Mako server. The web app uses its own origin and a cookie; native apps pass a base address and token. */
export class Api {
  base: string; readonly key: string; token: string | null; device: string; platform: string; onSignedOut?: () => void;
  /** Looks for the server at every address it is known by, and says whether it answers. Only for apps that keep more than one. */ find?: () => Promise<boolean>;
  private movers = new Set<() => void>(); private open = new Set<AbortController>();
  /** Calls back when the server is reached another way from now on. */
  onMove = (f: () => void) => { this.movers.add(f); return () => { this.movers.delete(f); }; };
  /** The network changed. What is on its way over the old one may never arrive, so it is given up, and whoever asked asks again. */
  move(base: string) { const same = base === this.base; this.base = base; for (const c of [...this.open]) c.abort(); if (!same) for (const f of [...this.movers]) f(); }
  constructor(o: ApiOptions) { this.base = o.base.replace(/\/$/, ''); this.key = o.key ?? this.base; this.token = o.token ?? null; this.device = o.device; this.platform = o.platform; this.onSignedOut = o.onSignedOut; }

  get headers(): Record<string, string> { return this.token ? { Authorization: `Bearer ${this.token}` } : {}; }

  async call<T>(method: string, path: string, body?: unknown, timeout = 60_000, end?: AbortSignal): Promise<T> {
    const stop = new AbortController(); const timer = setTimeout(() => stop.abort(), timeout), quit = () => stop.abort(); end?.addEventListener('abort', quit); if (end?.aborted) quit(); this.open.add(stop);
    const away = () => new ApiError('The server cannot be reached. Check that it is on and that you are connected.', 0);
    let r: Response, text: string | null = null;
    try {
      r = await fetch(`${this.base}/api${path}`, { method, signal: stop.signal, headers: { ...this.headers, ...(body !== undefined && { 'Content-Type': 'application/json' }) }, body: body === undefined ? undefined : JSON.stringify(body) });
      // The desktop app answers for a server it cannot reach.
      if (r.headers.has('x-mako-away')) throw new Error();
      text = await r.text().catch(() => null);
    } catch { if (!end?.aborted) void this.find?.(); throw away(); }
    finally { clearTimeout(timer); this.open.delete(stop); end?.removeEventListener('abort', quit); }
    let j = null, whole = text !== null; try { if (text) j = JSON.parse(text); else whole &&= !r.headers.get('content-type')?.includes('json'); } catch { whole = !r.headers.get('content-type')?.includes('json'); }
    if (!r.ok) {
      if (r.status === 401 && path !== '/login') this.onSignedOut?.();
      throw new ApiError(j?.error ?? `The server answered ${r.status}.`, r.status);
    }
    // An answer that broke off half way is not an empty one. Taken for that, it would bring down the page that waits for it.
    if (!whole) throw away();
    return j as T;
  }
  get<T>(path: string, timeout?: number) { return this.call<T>('GET', path, undefined, timeout); }
  post<T = unknown>(path: string, body: unknown = {}, timeout?: number) { return this.call<T>('POST', path, body, timeout); }
  patch<T = unknown>(path: string, body: unknown) { return this.call<T>('PATCH', path, body); }
  delete<T = unknown>(path: string) { return this.call<T>('DELETE', path); }

  url(path: string) { return `${this.base}${path}`; }
  image(ref: string, width: number) { return `${this.base}/api/image?w=${width}&s=${encodeURIComponent(ref)}`; }
  logo(channel: string) { return `${this.base}/api/live/channels/${channel}/logo`; }

  /** Somebody's photo, or null when they have none. Its random name is the key, so it needs no sign-in. */
  photo(face: string | undefined) { return face?.startsWith('photo:') ? `${this.base}/api/face/${face.slice(6)}` : null; }

  private signedIn(r: { token: string; user: User }) { if (this.base) this.token = r.token; return r; }
  private get me() { return { device: this.device, platform: this.platform }; }
  async login(name: string, password: string) { return this.signedIn(await this.post('/login', { name, password, ...this.me })); }
  async setup(name: string, password: string, server: string) { return this.signedIn(await this.post('/setup', { name, password, server, ...this.me })); }
  async join(code: string, name: string, password: string) { return this.signedIn(await this.post(`/invite/${encodeURIComponent(code)}`, { name, password, ...this.me })); }
  linkStart() { return this.post<{ code: string; secret: string; expires: number }>('/link/start', this.me); }
  async linkPoll(secret: string) { const r = await this.post<{ pending: true } | { token: string; user: User }>('/link/poll', { secret }); return 'token' in r ? this.signedIn(r) : null; }
  play(body: unknown) { return this.post<PlaySession>('/play', body); }
}
export const query = (o: Record<string, string | number | boolean | undefined>) => { const s = Object.entries(o).filter(([, v]) => v !== undefined && v !== '' && v !== false).map(([k, v]) => `${k}=${encodeURIComponent(String(v))}`).join('&'); return s ? `?${s}` : ''; };
