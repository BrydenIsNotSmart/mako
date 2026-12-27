import './app.css';
import { lazy, StrictMode, Suspense, useEffect, useState } from 'react';
import { createRoot } from 'react-dom/client';
import { QueryClientProvider } from '@tanstack/react-query';
import { createBrowserRouter, NavLink, Navigate, Outlet, ScrollRestoration, useLocation, useNavigate, Link } from 'react-router';
import { RouterProvider } from 'react-router/dom';
import { Api, ApiError, ApiProvider, newQueryClient, STYLE, styleOf, useAct, useApi, useMe, useServer } from '@mako/core';
import { Avatar, Brand, I, Loading, Pop, prefs, Problem, Toasts, attempt, wear } from './ui.tsx';
import { Join, Setup, SignIn } from './pages/gate.tsx';
import { Door, UpdateNote, who } from './platform.tsx';
import { HomePage } from './pages/home.tsx';
import { LibraryPage } from './pages/library.tsx';
import { TitlePage } from './pages/title.tsx';
import { CollectionPage, CollectionsPage } from './pages/collections.tsx';
import { RecapPage } from './pages/recap.tsx';
import { DiscoverPage, FindListPage, FoundPage, RequestsPage } from './pages/discover.tsx';
import { Search } from './pages/search.tsx';
const Watch = lazy(() => import('./pages/watch.tsx')), Live = lazy(() => import('./pages/live.tsx')), Settings = lazy(() => import('./pages/settings.tsx'));

// The look of whoever was here last, so nothing changes colour while the page opens.
wear(styleOf(prefs.get('look', null)));
const queries = newQueryClient();
const api = new Api({ base: '', ...who, onSignedOut: () => { if (queries.getQueryData(['', 'me'])) void queries.resetQueries({ queryKey: ['', 'me'] }); } });

/** Signed in or not decides everything, so it is settled before any page is drawn. */
function Gate() {
  const server = useServer(), me = useMe(), at = useLocation(), [, again] = useState(0), look = me.data?.look, out = me.error instanceof ApiError && me.error.status === 401;
  useEffect(() => { if (me.data) { wear(styleOf(look)); prefs.set('look', look ?? null); } else if (out) { wear(STYLE); prefs.set('look', null); } }, [!!me.data, look, out]);
  if (server.error) return <Problem error={server.error} retry={() => void server.refetch()} />;
  if (!server.data || me.isLoading) return <Loading />;
  if (server.data.setup || prefs.get('setup', 0)) return <Setup server={server.data} done={() => again((n) => n + 1)} />;
  if (at.pathname.startsWith('/join/')) return <Join />;
  if (out) return <SignIn server={server.data} />;
  if (me.error) return <Problem error={me.error} retry={() => void me.refetch()} />;
  return <Outlet />;
}
function Shell() {
  const me = useMe().data!, go = useNavigate(), [over, setOver] = useState(false), [find, setFind] = useState(false), { fresh } = useAct(), a = useApi();
  useEffect(() => { const f = () => setOver(scrollY > 12); f(); addEventListener('scroll', f, { passive: true }); return () => removeEventListener('scroll', f); }, []);
  useEffect(() => { const k = (e: KeyboardEvent) => { const t = e.target as HTMLElement; if ((e.key === '/' && !/INPUT|TEXTAREA|SELECT/.test(t.tagName)) || (e.key === 'k' && (e.ctrlKey || e.metaKey))) { e.preventDefault(); setFind(true); } }; addEventListener('keydown', k); return () => removeEventListener('keydown', k); }, []);
  const links = [['/', 'home', 'Home'], ['/movies', 'film', 'Movies'], ['/shows', 'shows', 'TV shows'], ...(me.hasLive || me.admin ? [['/live', 'guide', 'Live TV']] : []), ...(me.discover || me.admin ? [['/discover', 'compass', 'Discover']] : [])] as [string, 'home' | 'film' | 'shows' | 'guide' | 'compass', string][];
  const count = (to: string) => to === '/discover' && me.waiting > 0 && <span className="count" title={`${me.waiting} waiting for your answer`}>{me.waiting}</span>;
  return <>
    <header className={over ? 'top over' : 'top'}>
      <Brand />
      <nav aria-label="Main">{links.map(([to, , name]) => <NavLink key={to} to={to} end={to === '/'} className="chip">{name}{count(to)}</NavLink>)}</nav>
      <div className="top-end">
        <button className="find" onClick={() => setFind(true)} aria-label="Search"><I n="search" /><span>Search</span><kbd>/</kbd></button>
        <Pop button={(p) => <button {...p} aria-label={`${me.name}, account menu`} style={{ borderRadius: 99, display: 'block' }}><Avatar name={me.name} hue={me.hue} face={me.face} /></button>}>{(close) => <>
          <h3>{me.name}</h3>
          <Link to="/settings/profile" onClick={close}><I n="user" />Profile and devices</Link>
          <Link to="/settings/look" onClick={close}><I n="brush" />Appearance</Link>
          <Link to="/list" onClick={close}><I n="heart" />My list</Link>
          <Link to="/recap" onClick={close}><I n="chart" />Your year</Link>
          {(me.discover || me.admin) && <Link to="/requests" onClick={close}><I n="list" />Requests{me.waiting > 0 && <span className="count">{me.waiting}</span>}</Link>}
          <Link to="/link" onClick={close}><I n="tv" />Sign in a TV</Link>
          {me.admin && <Link to="/settings" onClick={close}><I n="gear" />Server settings</Link>}
          <button onClick={() => attempt(a.post('/logout').then(async () => { queries.clear(); go('/'); await fresh('me'); }))}><I n="out" />Sign out</button>
        </>}</Pop>
      </div>
    </header>
    <main className="page"><Suspense fallback={<Loading />}><Outlet /></Suspense></main>
    <nav className="tabs" aria-label="Main">{links.map(([to, icon, name]) => <NavLink key={to} to={to} end><I n={icon} />{name}{count(to)}</NavLink>)}</nav>
    <UpdateNote />
    {find && <Search onClose={() => setFind(false)} />}
  </>;
}
const router = createBrowserRouter([{ element: <><ScrollRestoration /><Door api={api}><Gate /></Door></>, children: [
  { path: 'watch/:kind/:id', element: <Suspense fallback={<div className="watch" />}><Watch /></Suspense> },
  { element: <Shell />, children: [
    { index: true, element: <HomePage /> }, { path: 'movies', element: <LibraryPage key="movie" kind="movie" /> }, { path: 'shows', element: <LibraryPage key="show" kind="show" /> }, { path: 'list', element: <LibraryPage key="list" kind="" /> },
    { path: 'title/:id', element: <TitlePage /> }, { path: 'collections', element: <CollectionsPage /> }, { path: 'recap', element: <RecapPage /> }, { path: 'collection/:id', element: <CollectionPage /> }, { path: 'live/:tab?', element: <Live /> },
    { path: 'discover', element: <DiscoverPage /> }, { path: 'discover/list/:row', element: <FindListPage /> }, { path: 'discover/:kind/:id', element: <FoundPage /> }, { path: 'requests', element: <RequestsPage /> }, { path: 'settings/:tab?', element: <Settings /> }, { path: 'link', element: <Navigate to="/settings/link" replace /> },
    { path: '*', element: <Navigate to="/" replace /> },
  ] },
] }]);
createRoot(document.getElementById('root')!).render(<StrictMode><QueryClientProvider client={queries}><ApiProvider value={api}><RouterProvider router={router} /><Toasts /></ApiProvider></QueryClientProvider></StrictMode>);
