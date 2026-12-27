import { createContext, useCallback, useContext, useEffect, useMemo, useRef, useState, type ReactNode } from 'react';
import { AppState, Platform } from 'react-native';
import * as Device from 'expo-device';
import { focusManager, QueryClientProvider } from '@tanstack/react-query';
import { Api, ApiProvider, newQueryClient, styleOf, type Me, type ServerInfo, type Style } from '@mako/core';
import { ask, type Found } from './find.ts';
import { saved, type Saved } from './store.ts';

type Where = 'loading' | 'connect' | 'signin' | 'lost' | 'in';
interface Session { where: Where; api: Api | null; server: ServerInfo | null; name: string; /** Somebody was signed in here, whether or not the server answers */ known: boolean; connect(f: Found): void; signedIn(): void; signOut(): void; forget(): void; retry(): void; learn(me: Me): void; /** How whoever is signed in wants Mako to look */ look: Style }
const Ctx = createContext<Session | null>(null);
export const useSession = () => useContext(Ctx)!;
const device = Device.deviceName ?? Device.modelName ?? (Platform.isTV ? 'TV' : 'Phone');

/** Remembers one server and every address it answers on, and uses whichever works from here. */
export function SessionProvider({ children }: { children: ReactNode }) {
  const [where, setWhere] = useState<Where>('loading'), [server, setServer] = useState<ServerInfo | null>(null), [api, setApi] = useState<Api | null>(null), keep = useRef<Saved | null>(saved.get()), [queries] = useState(newQueryClient), now = useRef(''), /** Counts what happened, so a search for the server that began before it is ignored */ run = useRef(0), [look, setLook] = useState(() => styleOf(keep.current?.look));
  const store = (s: Saved | null) => { keep.current = s; saved.set(s); };
  const signedOut = useCallback(() => { run.current++; if (keep.current?.token) store({ ...keep.current, token: null, look: null }); setLook(styleOf(null)); queries.clear(); setWhere('signin'); }, []);
  const use = useCallback((f: Found, token: string | null) => { setServer(f.info); setApi((old) => { if (old?.key === f.info.id && old.token === token) { old.base = f.base; return old; } return new Api({ base: f.base, key: f.info.id, token, device, platform: Platform.isTV ? 'tv' : 'phone', onSignedOut: signedOut }); }); now.current = f.base; setWhere(token ? 'in' : 'signin'); }, []);
  const find = useCallback(async () => {
    const n = ++run.current, s = keep.current; if (!s) { setWhere('connect'); return; }
    // The first address that answers wins, with a head start for the one in use, then the one at home.
    const hit = await new Promise<Found | null>((done) => { const all = [...s.addresses].sort((a, b) => Number(b === now.current) - Number(a === now.current)); let left = all.length; if (!left) done(null); all.forEach((a, i) => setTimeout(() => void ask(a, 5000).then((f) => { if (f && f.info.id === s.id) done(f); else if (!--left) done(null); }), i * 400)); });
    if (n !== run.current) return;
    if (hit) use(hit, s.token); else setWhere((w) => (w === 'in' ? 'in' : 'lost'));
  }, []);
  useEffect(() => { void find(); }, []);
  // Nothing has to be kept up to date behind a locked screen.
  useEffect(() => { const s = AppState.addEventListener('change', (x) => focusManager.setFocused(x === 'active')); return () => s.remove(); }, []);
  // Leaving the house or coming home changes which address works.
  useEffect(() => { const s = AppState.addEventListener('change', (x) => { if (x === 'active' && keep.current?.token) void find(); }); return () => s.remove(); }, []);
  const value = useMemo<Session>(() => ({
    where, api, server, name: server?.name ?? keep.current?.name ?? '', known: !!keep.current?.token,
    connect(f) { run.current++; const old = keep.current?.id === f.info.id ? keep.current : null; store({ id: f.info.id, name: f.info.name, addresses: [...new Set([f.base, ...(old?.addresses ?? [])])], token: old?.token ?? null }); use(f, old?.token ?? null); },
    signedIn() { run.current++; store({ ...keep.current!, token: api!.token }); queries.clear(); setWhere('in'); },
    signOut() { void api?.post('/logout').catch(() => {}); if (api) api.token = null; signedOut(); },
    forget() { run.current++; store(null); queries.clear(); setApi(null); setServer(null); setLook(styleOf(null)); setWhere('connect'); },
    retry() { setWhere('loading'); void find(); },
    learn({ addresses: a, look: l0 }) {
      let s = keep.current; if (!s) return; if (JSON.stringify(l0) !== JSON.stringify(s.look ?? undefined)) { s = { ...s, look: l0 ?? null }; store(s); setLook(styleOf(l0)); }
      const l = [...new Set([a.lan, a.remote, ...s.addresses].filter((x): x is string => !!x))].slice(0, 5); if (l.join() !== s.addresses.join()) store({ ...s, addresses: l });
    },
    look,
  }), [where, api, server, look]);
  return <Ctx.Provider value={value}><QueryClientProvider client={queries}>{/* Always there: adding it later would build every screen again, and the opening animation would start over. */}<ApiProvider value={api}>{children}</ApiProvider></QueryClientProvider></Ctx.Provider>;
}
