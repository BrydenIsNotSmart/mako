import { useEffect, useRef, useState, type ReactNode } from 'react';
import { useNavigate, useParams } from 'react-router';
import { useQuery, useQueryClient } from '@tanstack/react-query';
import { ApiError, forgetAll, plural, useAct, useApi, useLibraries, useMe, useSend, useSettings, useSources, type ServerInfo } from '@mako/core';
import { Avatar, Bar, Brand, Empty, Field, I, Loading, prefs, Problem } from '../ui.tsx';
import { Elsewhere } from '../platform.tsx';
import { LibraryForm, SourceForm, TmdbForm } from './forms.tsx';

export const Frame = ({ children }: { children: ReactNode }) => <div className="gate"><Brand /><main>{children}</main></div>;

export function SignIn({ server }: { server: ServerInfo }) {
  const api = useApi(), { fresh } = useAct(), [who, setWho] = useState<string | null>(server.users.length === 1 ? server.users[0].name : server.users.length ? null : ''), [name, setName] = useState(''), [pass, setPass] = useState('');
  const go = useSend(() => api.login(who || name, pass), () => void fresh('me')), user = server.users.find((u) => u.name === who);
  if (who === null) return <Frame><h1>Who is watching?</h1><div className="faces">{server.users.map((u) => <button key={u.name} onClick={() => setWho(u.name)}><Avatar name={u.name} hue={u.hue} face={u.face} />{u.name}</button>)}</div><button className="btn quiet" onClick={() => setWho('')}>Someone else</button><Elsewhere /></Frame>;
  return <Frame>
    {user ? <div className="faces"><button onClick={() => server.users.length > 1 && setWho(null)} aria-label={`${user.name}. Choose someone else`}><Avatar name={user.name} hue={user.hue} face={user.face} />{user.name}</button></div> : <h1>Sign in to {server.name}</h1>}
    <form onSubmit={(e) => { e.preventDefault(); go.send(); }}>
      {user ? <input type="text" autoComplete="username" value={user.name} readOnly hidden /> : <Field label="Name" value={name} onChange={(e) => setName(e.target.value)} autoComplete="username" autoCapitalize="none" autoFocus required />}
      <Field label="Password" type="password" value={pass} onChange={(e) => setPass(e.target.value)} autoComplete="current-password" autoFocus={!!user} required />
      {go.error && <p className="err" role="alert">{go.error}</p>}
      <button className="btn main" disabled={go.busy}>Sign in</button>
      {user && <button type="button" className="btn quiet" onClick={() => { go.clear(); setPass(''); setWho(server.users.length > 1 ? null : ''); }}>Not {user.name}?</button>}
      <Elsewhere />
    </form>
  </Frame>;
}
export function Join() {
  const { '*': rest, code = rest?.split('/').pop() ?? location.pathname.split('/')[2] } = useParams(), api = useApi(), cache = useQueryClient(), { fresh } = useAct(), nav = useNavigate(), [name, setName] = useState(''), [pass, setPass] = useState('');
  const inv = useQuery({ queryKey: ['', 'invite', code], queryFn: () => api.get<{ server: string }>(`/invite/${code}`), retry: false, staleTime: Infinity });
  const go = useSend(() => api.join(code, name, pass), async () => { /* Somebody else may have been signed in here. */ forgetAll(cache); await fresh('me', 'server'); nav('/', { replace: true }); });
  if (inv.error) return <Frame><Empty title="This invite no longer works"><p>{inv.error.message}</p><a className="btn" href="/">Go to sign in</a></Empty></Frame>;
  if (!inv.data) return <Loading />;
  return <Frame><h1>Welcome to {inv.data.server}</h1><p className="lead">You have been invited to watch. Choose a name and a password for this server.</p>
    <form onSubmit={(e) => { e.preventDefault(); go.send(); }}><Field label="Your name" value={name} onChange={(e) => setName(e.target.value)} autoComplete="username" autoFocus required maxLength={30} /><Field label="Password" type="password" value={pass} onChange={(e) => setPass(e.target.value)} autoComplete="new-password" required minLength={8} hint="At least 8 characters." />{go.error && <p className="err" role="alert">{go.error}</p>}<button className="btn main" disabled={go.busy}>Start watching</button></form></Frame>;
}

/** First run: an account, then folders, then the optional extras. Every step after the first can wait. */
export function Setup({ server, done }: { server: ServerInfo; done: () => void }) {
  const [step, setStep] = useState(server.setup ? 0 : prefs.get('setup', 0)), { fresh } = useAct(), me = useMe(), conf = useSettings();
  const to = (n: number) => { prefs.set('setup', n > 3 ? 0 : n); if (n > 3) void fresh('server', 'me', 'home').then(done); else setStep(n); };
  useEffect(() => { if (!server.setup && me.error instanceof ApiError && me.error.status === 401) to(4); }, [me.error]);
  return <Frame><div className="steps" role="img" aria-label={`Step ${step + 1} of 4`}>{[0, 1, 2, 3].map((i) => <i key={i} className={i <= step ? 'on' : ''} />)}</div>
    {step === 0 ? <Owner server={server} next={() => to(1)} /> : step === 1 ? <Folders next={() => to(2)} /> : step === 2 ? conf.data?.tmdb ? <Skip next={() => to(3)} /> : <><h1>Posters and details</h1><p className="lead">TV shows are looked up without any setup. For movies, Mako needs a free key from TMDB.</p><div className="box"><TmdbForm label="Save and continue" done={() => to(3)} /><button className="btn quiet" onClick={() => to(3)}>Not now</button></div></> : <Tv next={() => to(4)} />}
  </Frame>;
}
/** Mako came with a key for movie details, so there is nothing to ask. */
function Skip({ next }: { next: () => void }) { useEffect(next, []); return null; }
function Owner({ server, next }: { server: ServerInfo; next: () => void }) {
  const api = useApi(), { fresh } = useAct(), [f, setF] = useState({ name: '', pass: '', server: 'Mako' }), on = (k: keyof typeof f) => ({ value: f[k], onChange: (e: React.ChangeEvent<HTMLInputElement>) => setF({ ...f, [k]: e.target.value }) });
  const go = useSend(() => api.setup(f.name, f.pass, f.server), async () => { next(); await fresh('server', 'me', 'settings'); });
  if (!server.local) return <><h1>Finish setup at home</h1><p className="lead">For safety, the first account can only be made from the same network as the server.</p></>;
  return <><h1>Set up your server</h1><p className="lead">Make the owner account. It lives only on this computer, and nothing is sent anywhere else.</p>
    <form onSubmit={(e) => { e.preventDefault(); go.send(); }}><Field label="Your name" autoComplete="username" autoFocus required maxLength={30} {...on('name')} /><Field label="Password" type="password" autoComplete="new-password" required minLength={8} hint="At least 8 characters. There is no reset by email, so keep it somewhere safe." {...on('pass')} /><Field label="Name of this server" required maxLength={40} hint="Your family sees this when they sign in." {...on('server')} />{go.error && <p className="err" role="alert">{go.error}</p>}<button className="btn main" disabled={go.busy}>{go.busy ? 'Creating' : 'Continue'}</button></form></>;
}
function Folders({ next }: { next: () => void }) {
  const l = useLibraries(1500), has = !!l.data?.length, [add, setAdd] = useState(false);
  return <><h1>Add your movies and shows</h1><p className="lead">Mako watches these folders, so anything you add later appears by itself. Your files are never changed.</p>
    <div className="box wide">{l.data?.map((x) => <div key={x.id} className="path" style={{ padding: 14 }}><I n={x.kind === 'movie' ? 'film' : 'shows'} /><div className="grow"><b>{x.name}</b><p className="soft small">{x.task?.running ? x.task.stage : plural(x.titles, 'title')}</p>{x.task?.running && <Bar busy={!x.task.total} at={x.task.done / (x.task.total || 1)} />}</div></div>)}
      {!has || add ? <LibraryForm key={l.data?.length ?? 0} done={() => setAdd(false)} /> : <div className="acts" style={{ justifyContent: 'center' }}><button className="btn" onClick={() => setAdd(true)}><I n="plus" />Add another</button><button className="btn main" onClick={next}>Continue</button></div>}
      {!has && <button className="btn quiet" onClick={next}>Not now</button>}</div></>;
}
function Tv({ next }: { next: () => void }) {
  const s = useSources(1500), top = s.data?.sources.filter((x) => !x.parent) ?? [];
  return <><h1>Live TV</h1><p className="lead">Have an IPTV subscription or an antenna tuner? Connect it to get channels and a full guide.</p>
    <div className="box wide">{top.map((x) => <div key={x.id} className="path" style={{ padding: 14 }}><I n="tv" /><div className="grow"><b>{x.name}</b><p className={x.error ? 'err' : 'soft small'}>{x.error ?? (x.busy !== null ? 'Loading' : plural(x.count, 'channel'))}</p></div></div>)}
      {top.length ? <button className="btn main" onClick={next}>Start watching</button> : <><SourceForm done={() => {}} /><button className="btn quiet" onClick={next}>I do not need this</button></>}</div></>;
}
