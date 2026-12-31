import { createContext, useCallback, useContext, useEffect, useMemo, useRef, useState, type ReactNode } from 'react';
import { AppState, Platform } from 'react-native';
import * as Device from 'expo-device';
import * as Network from 'expo-network';
import { focusManager, QueryClientProvider } from '@tanstack/react-query';
import { Api, ApiProvider, MusicProvider, newQueryClient, styleOf, type Me, type ServerInfo, type Style } from '@mako/core';
import { road } from '../modules/caps';
import { another, ask, home, own, type Found } from './find.ts';
import { onCell, send } from './kept.ts';
import { createMusic } from './sound.ts';
import { saved, type Saved } from './store.ts';

type Where = 'loading' | 'connect' | 'signin' | 'lost' | 'in';
interface Session { where: Where; api: Api | null; server: ServerInfo | null; name: string; /** Somebody was signed in here, whether or not the server answers */ known: boolean; connect(f: Found): void; signedIn(): void; signOut(): void; forget(): void; retry(): void; learn(me: Me): void; /** How whoever is signed in wants Mako to look */ look: Style }
const Ctx = createContext<Session | null>(null);
export const useSession = () => useContext(Ctx)!;
const device = Device.deviceName ?? Device.modelName ?? (Platform.isTV ? 'TV' : 'Phone');

/** Remembers one server and every address it answers on, and uses whichever works from here. */
export function SessionProvider({ children }: { children: ReactNode }) {
  const [where, setWhere] = useState<Where>('loading'), [server, setServer] = useState<ServerInfo | null>(null), [api, setApi] = useState<Api | null>(null), keep = useRef<Saved | null>(saved.get()), [queries] = useState(newQueryClient), link = useRef<Api | null>(null), /** On a connection that is not the Wi-Fi at home */ cell = useRef(false), found = useRef(0), looking = useRef<Promise<boolean> | null>(null), again = useRef<() => Promise<boolean>>(async () => false), /** Counts what happened, so a search for the server that began before it is ignored */ run = useRef(0), [look, setLook] = useState(() => styleOf(keep.current?.look));
  // One player for as long as it is the same server.
  const tune = useRef<ReturnType<typeof createMusic> | null>(null), tuned = useRef<Api | null>(null); if (tuned.current !== api) { tune.current?.release(); tuned.current = api; tune.current = api && createMusic(api); }
  const store = (s: Saved | null) => { keep.current = s; saved.set(s); };
  const signedOut = useCallback(() => { run.current++; tune.current?.music.leave(); if (keep.current?.token) store({ ...keep.current, token: null, look: null }); setLook(styleOf(null)); queries.clear(); setWhere('signin'); }, []);
  const use = useCallback((f: Found, token: string | null) => { setServer(f.info); const old = link.current; if (old?.key === f.info.id && old.token === token) { const moved = old.base !== f.base; old.move(f.base); road?.shift(f.base); if (moved) void queries.invalidateQueries(); else void queries.refetchQueries({ type: 'active', predicate: (q) => q.state.status === 'error' }); /* What was watched on the way, while there was no connection */ if (token) void send(); } else setApi((link.current = Object.assign(new Api({ base: f.base, key: f.info.id, token, device, platform: Platform.isTV ? 'tv' : 'phone', onSignedOut: signedOut }), { find: () => again.current() }))); setWhere(token ? 'in' : 'signin'); }, []);
  /** Looks for the server at all its addresses, `tries` times with growing breaks. Only the newest search counts. */
  const find = useCallback((tries = 1): Promise<boolean> => {
    const n = ++run.current, s = keep.current;
    if (!s && own) return ask(own, 8000).then((f) => { if (n !== run.current) return false; if (f) { store({ id: f.info.id, name: f.info.name, addresses: [own!], token: null }); use(f, null); } else setWhere('lost'); return !!f; });
    if (!s) { setWhere('connect'); return Promise.resolve(false); }
    const job = (async () => {
      for (let i = 0; i < tries; i++) {
        if (i) await new Promise((r) => setTimeout(r, Math.min(5000, 500 * 2 ** (i - 1)))); if (n !== run.current) return false;
        // The one at home comes first, or a phone would stay on the long way round. On cellular it is the other way. Another one that answers waits a moment for it, and when the first is even later, Mako still changes over to it.
        const hit = await new Promise<Found | null>((done) => {
          const all = [...s.addresses].sort((a, b) => (Number(home(b)) - Number(home(a))) * (cell.current ? -1 : 1)); let left = all.length, best = all.length, over = false; if (!left) done(null);
          const end = (f: Found) => { if (!over) { over = true; done(f); } };
          all.forEach((a, i) => setTimeout(() => void ask(a, 5000).then((f) => {
            left--; if (!f || f.info.id !== s.id) { if (!left && !over && best === all.length) { over = true; done(null); } return; }
            if (i > best) return; best = i;
            if (over) { if (n === run.current) use(f, keep.current?.token ?? null); } else if (!i || !left) end(f); else setTimeout(() => { if (best === i) end(f); }, 700);
          }), i * 300));
        });
        if (n !== run.current) return false;
        if (hit) { found.current = Date.now(); use(hit, keep.current?.token ?? null); return true; }
        setWhere((w) => (w === 'in' ? 'in' : 'lost'));
      }
      return false;
    })();
    looking.current = job; void job.finally(() => { if (looking.current === job) looking.current = null; }); return job;
  }, []);
  // A request that failed, or a video that ran dry. Many come at once, and one search is enough for all of them.
  again.current = () => looking.current ?? (Date.now() - found.current < 3000 ? Promise.resolve(true) : find(8));
  useEffect(() => { void find(); }, []);
  // Nothing has to be kept up to date behind a locked screen.
  useEffect(() => { const s = AppState.addEventListener('change', (x) => focusManager.setFocused(x === 'active')); return () => s.remove(); }, []);
  // So does a network that changes while Mako is open. A few reports come for each change, so it waits until they agree.
  useEffect(() => {
    let was = '', t: ReturnType<typeof setTimeout> | undefined; const kind = (n: Network.NetworkState) => (n.isConnected ? String(n.type) : 'NONE');
    void Network.getNetworkStateAsync().then((n) => { was ||= kind(n); cell.current = n.type === Network.NetworkStateType.CELLULAR; if (!Platform.isTV && n.isConnected) onCell(cell.current); }).catch(() => {});
    const s = Network.addNetworkStateListener((n) => {
      const k = kind(n); if (k === was) return; was = k; clearTimeout(t); if (k === 'NONE') return;
      cell.current = n.type === Network.NetworkStateType.CELLULAR; if (!Platform.isTV) onCell(cell.current);
      t = setTimeout(() => { if (keep.current) void find(10); }, 150);
    });
    return () => { clearTimeout(t); s.remove(); };
  }, []);
  // Leaving the house or coming home changes which address works.
  useEffect(() => { const s = AppState.addEventListener('change', (x) => { if (x === 'active' && keep.current?.token) void find(); }); return () => s.remove(); }, []);
  const value = useMemo<Session>(() => ({
    where, api, server, name: server?.name ?? keep.current?.name ?? '', known: !!keep.current?.token,
    connect(f) { run.current++; const old = keep.current?.id === f.info.id ? keep.current : null; store({ id: f.info.id, name: f.info.name, addresses: [...new Set([f.base, ...(old?.addresses ?? [])])], token: old?.token ?? null }); use(f, old?.token ?? null); },
    signedIn() { run.current++; store({ ...keep.current!, token: api!.token }); queries.clear(); setWhere('in'); },
    signOut() { tune.current?.music.leave(); void api?.post('/logout').catch(() => {}); if (api) api.token = null; signedOut(); },
    forget() { run.current++; tune.current?.music.leave(); store(null); if (own) { another(); return; } queries.clear(); setApi((link.current = null)); setServer(null); setLook(styleOf(null)); setWhere('connect'); },
    retry() { setWhere('loading'); void find(); },
    learn({ addresses: a, look: l0 }) {
      let s = keep.current; if (!s) return; if (JSON.stringify(l0) !== JSON.stringify(s.look ?? undefined)) { s = { ...s, look: l0 ?? null }; store(s); setLook(styleOf(l0)); }
      const l = own ? [own] : [...new Set([a.lan, a.remote, ...s.addresses].filter((x): x is string => !!x))].slice(0, 5); if (l.join() !== s.addresses.join()) store({ ...s, addresses: l });
    },
    look,
  }), [where, api, server, look]);
  return <Ctx.Provider value={value}><QueryClientProvider client={queries}>{/* Always there: adding it later would build every screen again, and the opening animation would start over. */}<ApiProvider value={api}><MusicProvider value={tune.current?.music ?? null}>{children}</MusicProvider></ApiProvider></QueryClientProvider></Ctx.Provider>;
}
