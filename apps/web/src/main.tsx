import './app.css';
import { lazy, StrictMode, Suspense, useEffect, useState, type ReactNode } from 'react';
import { createRoot } from 'react-dom/client';
import { QueryClientProvider } from '@tanstack/react-query';
import { createBrowserRouter, NavLink, Navigate, Outlet, ScrollRestoration, useLocation, useNavigate, useRouteError, Link } from 'react-router';
import { RouterProvider } from 'react-router/dom';
import { Api, ApiError, ApiProvider, forgetAll, MusicProvider, newQueryClient, STYLE, styleOf, useAct, useApi, useMe, useMusic, useServer } from '@mako/core';
import { Avatar, Bones, Brand, Empty, I, Keys, Loading, Pop, prefs, Problem, Toasts, attempt, wear } from './ui.tsx';
import { Join, Setup, SignIn } from './pages/gate.tsx';
import { createMusic, Door, UpdateNote, who } from './platform.tsx';
import { HomePage } from './pages/home.tsx';
import { LibraryPage } from './pages/library.tsx';
import { BrowsePage } from './pages/browse.tsx';
import { TitlePage } from './pages/title.tsx';
import { CollectionPage, CollectionsPage } from './pages/collections.tsx';
import { CardMenu } from './cards.tsx';
import { MusicBar, MusicLife, MusicMenu } from './music.tsx';
import { Preparing } from './downloads.tsx';
import { MiniPlayer, Reminders } from './mini.tsx';

// What most visits do not need comes when it is asked for, or once there is nothing else to do.
const parts = { watch: () => import('./pages/watch.tsx'), live: () => import('./pages/live.tsx'), search: () => import('./pages/search.tsx'), lists: () => import('./pages/playlists.tsx'), music: () => import('./pages/music.tsx'), person: () => import('./pages/person.tsx'), discover: () => import('./pages/discover.tsx'), seen: () => import('./pages/seen.tsx'), recap: () => import('./pages/recap.tsx'), coming: () => import('./pages/coming.tsx'), genre: () => import('./pages/genre.tsx'), settings: () => import('./pages/settings.tsx') };
const Watch = lazy(parts.watch), Live = lazy(parts.live), Settings = lazy(parts.settings), Search = lazy(() => parts.search().then((m) => ({ default: m.Search })));
const PlaylistsPage = lazy(() => parts.lists().then((m) => ({ default: m.PlaylistsPage }))), PlaylistPage = lazy(() => parts.lists().then((m) => ({ default: m.PlaylistPageView })));
const MusicPageView = lazy(() => parts.music().then((m) => ({ default: m.MusicPageView }))), AlbumPageView = lazy(() => parts.music().then((m) => ({ default: m.AlbumPageView }))), ArtistPageView = lazy(() => parts.music().then((m) => ({ default: m.ArtistPageView }))), MusicListView = lazy(() => parts.music().then((m) => ({ default: m.MusicListView }))), AutoListView = lazy(() => parts.music().then((m) => ({ default: m.AutoListView }))), GenrePage = lazy(() => parts.music().then((m) => ({ default: m.GenrePage }))), NowPlayingPage = lazy(() => parts.music().then((m) => ({ default: m.NowPlayingPage })));
const PersonPage = lazy(() => parts.person().then((m) => ({ default: m.PersonPage }))), SeenPage = lazy(() => parts.seen().then((m) => ({ default: m.SeenPage }))), RecapPage = lazy(() => parts.recap().then((m) => ({ default: m.RecapPage })));
const ComingPage = lazy(() => parts.coming().then((m) => ({ default: m.ComingPage }))), GenreTitles = lazy(() => parts.genre().then((m) => ({ default: m.GenreTitles })));
const DiscoverPage = lazy(() => parts.discover().then((m) => ({ default: m.DiscoverPage }))), FindListPage = lazy(() => parts.discover().then((m) => ({ default: m.FindListPage }))), FoundPage = lazy(() => parts.discover().then((m) => ({ default: m.FoundPage }))), RequestsPage = lazy(() => parts.discover().then((m) => ({ default: m.RequestsPage })));

// The look of whoever was here last, so nothing changes color while the page opens.
wear(styleOf(prefs.get('look', null)));
const queries = newQueryClient();
const api = new Api({ base: '', ...who, onSignedOut: () => { if (queries.getQueryData(['', 'me'])) void queries.resetQueries({ queryKey: ['', 'me'] }); } });
/** Here and not in a page, so the music goes on from one page to the next. */
const music = createMusic(api);

/** Signed in or not decides everything, so it is settled before any page is drawn. */
function Gate() {
  const server = useServer(), me = useMe(), at = useLocation(), [, again] = useState(0), look = me.data?.look, out = me.error instanceof ApiError && me.error.status === 401;
  useEffect(() => { if (me.data) { wear(styleOf(look)); prefs.set('look', look ?? null); } else if (out) { music.leave(); forgetAll(queries); wear(STYLE); prefs.set('look', null); } }, [!!me.data, look, out]);
  if (server.error) return <Problem error={server.error} retry={() => void server.refetch()} />;
  if (!server.data || me.isLoading) return <Loading />;
  if (server.data.setup || prefs.get('setup', 0)) return <Setup server={server.data} done={() => again((n) => n + 1)} />;
  if (at.pathname.startsWith('/join/')) return <Join />;
  if (out) return <SignIn server={server.data} />;
  if (me.error) return <Problem error={me.error} retry={() => void me.refetch()} />;
  return <><MusicLife /><Outlet /><Reminders /></>;
}
/** The libraries belong to Browse, so it stays lit in all of them. A NavLink only knows its own address. */
function Tab({ to, className, children }: { to: string; className?: string; children: ReactNode }) {
  const inside = /^\/(browse|movies|shows|mixed|music|collections?|genre|coming|list|playlists?|history)(\/|$)/.test(useLocation().pathname);
  return to === '/browse' ? <Link to={to} className={className} aria-current={inside ? 'page' : undefined}>{children}</Link> : <NavLink to={to} end={to === '/'} className={className}>{children}</NavLink>;
}
function Shell() {
  const me = useMe().data!, tunes = useMusic(), go = useNavigate(), [over, setOver] = useState(false), [find, setFind] = useState(false), [keys, setKeys] = useState(false), at = useLocation(), { fresh } = useAct(), a = useApi();
  useEffect(() => { const f = () => setOver(scrollY > 12); f(); addEventListener('scroll', f, { passive: true }); return () => removeEventListener('scroll', f); }, []);
  // One after the other in quiet moments, so that the next page opens without waiting for its code.
  useEffect(() => { let off = false; const rest = () => new Promise<void>((r) => { if ('requestIdleCallback' in window) requestIdleCallback(() => r(), { timeout: 4000 }); else setTimeout(r, 200); }); const t = setTimeout(async () => { for (const p of Object.values(parts)) { await rest(); if (off) return; await p().catch(() => {}); } }, 4000); return () => { off = true; clearTimeout(t); }; }, []);
  useEffect(() => { const k = (e: KeyboardEvent) => { const t = e.target as HTMLElement; if (e.key === '?' && !/INPUT|TEXTAREA|SELECT/.test(t.tagName) && !document.querySelector('dialog[open]')) setKeys(true); if ((e.key === '/' && !/INPUT|TEXTAREA|SELECT/.test(t.tagName)) || (e.key === 'k' && (e.ctrlKey || e.metaKey))) { e.preventDefault(); setFind(true); } }; addEventListener('keydown', k); return () => removeEventListener('keydown', k); }, []);
  const able = me.findsSubs !== undefined, first = '/' + at.pathname.split('/')[1], wait = <Bones of={first === '/title' || first === '/person' || first === '/collection' ? 'title' : first === '/browse' || first === '/movies' || first === '/shows' || first === '/mixed' || first === '/music' || first === '/collections' || first === '/playlists' ? 'grid' : first === '/discover' ? 'home' : 'list'} />;
  const links = [['/', 'home', 'Home'], ['/browse', 'browse', 'Browse'], ...(me.hasLive || me.admin ? [['/live', 'guide', 'Live TV']] : []), ...(me.discover || me.admin ? [['/discover', 'compass', 'Discover']] : [])] as [string, 'home' | 'browse' | 'guide' | 'compass', string][];
  const count = (to: string) => to === '/discover' && me.waiting > 0 && <span className="count" title={`${me.waiting} waiting for your answer`}>{me.waiting}</span>;
  return <>
    <header className={over ? 'top over' : 'top'}>
      <Brand />
      <nav aria-label="Main">{links.map(([to, , name]) => <Tab key={to} to={to} className="chip">{name}{count(to)}</Tab>)}</nav>
      <div className="top-end">
        <button className="find" onClick={() => setFind(true)} aria-label="Search"><I n="search" /><span>Search</span><kbd>/</kbd></button>
        <Pop button={(p) => <button {...p} aria-label={`${me.name}, account menu`} style={{ borderRadius: 99, display: 'block' }}><Avatar name={me.name} hue={me.hue} face={me.face} /></button>}>{(close) => <>
          <h3>{me.name}</h3>
          <Link to="/settings/profile" onClick={close}><I n="user" />Profile and devices</Link>
          <Link to="/settings/look" onClick={close}><I n="brush" />Appearance</Link>
          <Link to="/list" onClick={close}><I n="heart" />My list</Link>
          {me.apart !== undefined && <Link to="/coming" onClick={close}><I n="calendar" />Coming up</Link>}
          {able && <Link to="/playlists" onClick={close}><I n="queue" />Playlists</Link>}
          {able && <Link to="/history" onClick={close}><I n="history" />History</Link>}
          <Link to="/recap" onClick={close}><I n="chart" />Your year</Link>
          {(me.discover || me.admin) && <Link to="/requests" onClick={close}><I n="list" />Requests{me.waiting > 0 && <span className="count">{me.waiting}</span>}</Link>}
          <Link to="/link" onClick={close}><I n="tv" />Sign in a TV</Link>
          {me.admin && <Link to="/settings" onClick={close}><I n="gear" />Server settings</Link>}
          <button className="mouse-only" onClick={() => { close(); setKeys(true); }}><I n="keyboard" />Keyboard shortcuts</button>
          <button onClick={() => { tunes.leave(); attempt(a.post('/logout').then(async () => { queries.clear(); go('/'); await fresh('me'); })); }}><I n="out" />Sign out</button>
        </>}</Pop>
      </div>
    </header>
    <main className="page"><Suspense fallback={wait}><Outlet /></Suspense></main>
    <nav className="tabs" aria-label="Main">{links.map(([to, icon, name]) => <Tab key={to} to={to}><I n={icon} />{name}{count(to)}</Tab>)}</nav>
    <MusicBar /><MiniPlayer /><UpdateNote /><CardMenu /><MusicMenu /><Preparing />
    {find && <Suspense><Search onClose={() => setFind(false)} /></Suspense>}{keys && <Keys onClose={() => setKeys(false)} />}
  </>;
}
/** Something in a page broke. A page that is not there any more means the server has a newer Mako, so this one is loaded again, once. */
function Broken() {
  const e = useRouteError(), gone = /dynamically imported|module script|Importing a module/i.test(String(e)), again = gone && Date.now() - Number(sessionStorage.getItem('mako.again') ?? 0) > 30_000;
  useEffect(() => { if (again) { sessionStorage.setItem('mako.again', String(Date.now())); location.reload(); } }, []);
  return again ? <Loading /> : <Empty title="This page stopped working"><p>Loading it again usually helps. If it does not, the owner of this server can look in its log.</p><div className="acts"><button className="btn main" onClick={() => location.reload()}>Load it again</button><Link className="btn" to="/" reloadDocument>Go home</Link></div></Empty>;
}
const router = createBrowserRouter([{ element: <><ScrollRestoration /><Door api={api}><Gate /></Door></>, errorElement: <Broken />, children: [
  { path: 'watch/:kind/:id', element: <Suspense fallback={<div className="watch" />}><Watch /></Suspense> },
  { element: <Shell />, children: [{ errorElement: <Broken />, children: [
    { index: true, element: <HomePage /> }, { path: 'browse', element: <BrowsePage /> }, { path: 'movies', element: <LibraryPage key="movie" kind="movie" /> }, { path: 'shows', element: <LibraryPage key="show" kind="show" /> }, { path: 'mixed', element: <LibraryPage key="mixed" kind="mixed" /> }, { path: 'list', element: <LibraryPage key="list" kind="" /> },
    { path: 'title/:id', element: <TitlePage /> }, { path: 'collections', element: <CollectionsPage /> }, { path: 'coming', element: <ComingPage /> }, { path: 'genre/:name', element: <GenreTitles /> }, { path: 'recap', element: <RecapPage /> }, { path: 'playlists', element: <PlaylistsPage /> }, { path: 'playlist/:id', element: <PlaylistPage /> }, { path: 'person/:name', element: <PersonPage /> }, { path: 'history', element: <SeenPage /> }, { path: 'collection/:id', element: <CollectionPage /> }, { path: 'live/:tab?', element: <Live /> },
    { path: 'music/now', element: <NowPlayingPage /> }, { path: 'music/album/:id', element: <AlbumPageView /> }, { path: 'music/artist/:id', element: <ArtistPageView /> }, { path: 'music/list/:id', element: <MusicListView /> }, { path: 'music/songs/:from', element: <AutoListView /> }, { path: 'music/genre/:name', element: <GenrePage /> }, { path: 'music/:tab?', element: <MusicPageView /> },
    { path: 'discover', element: <DiscoverPage /> }, { path: 'discover/list/:row', element: <FindListPage /> }, { path: 'discover/:kind/:id', element: <FoundPage /> }, { path: 'requests', element: <RequestsPage /> }, { path: 'settings/:tab?', element: <Settings /> }, { path: 'link', element: <Navigate to="/settings/link" replace /> },
    { path: '*', element: <Navigate to="/" replace /> },
  ] }] },
] }]);
createRoot(document.getElementById('root')!).render(<StrictMode><QueryClientProvider client={queries}><ApiProvider value={api}><MusicProvider value={music}><RouterProvider router={router} /><Toasts /></MusicProvider></ApiProvider></QueryClientProvider></StrictMode>);
