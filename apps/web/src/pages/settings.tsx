import { useEffect, useRef, useState } from 'react';
import { Link, Navigate, useParams } from 'react-router';
import { accentOf, ago, avatar, BACK_NAMES, BACKS, bytes, CORNER_NAMES, CORNERS, faces, GENRES, genreHex, HUE, HUE_NAMES, HUES, LOGO_NAMES, LOGOS, palette, STYLE, plural, SKIP_LINES, STILL, span, useAct, useApart, useApi, useApps, useDevices, useInvites, useLibraries, useMe, useRecordings, useSend, useServer, useSettings, useSignals, useSources, useStatus, useStyle, useUsers, type Access, type Alert, type AlertEvent, type AlertKind, type Asking, type GetApp, type IconName, type Library, type RemoteStatus, type Settings as Conf, type Step, type Style, type User } from '@mako/core';
import { attempt, Avatar, Bar, Confirm, Dialog, Field, I, Pop, prefs, Select, toast, useTitleTag, copy } from '../ui.tsx';
import { Activity, Devices, Log, Overview, Pane, Wait } from './admin.tsx';
import { SignalBars } from '../player.tsx';
import { AppPage, who } from '../platform.tsx';
import { SHELF_ICON } from './browse.tsx';
import { ArrForm, BackupsForm, FolderPicker, LibraryForm, SourceForm, TmdbForm } from './forms.tsx';

const PAGES: [string, IconName, string, () => React.ReactNode][] = [['overview', 'home', 'Overview', Overview], ['activity', 'chart', 'Activity', Activity], ['libraries', 'folder', 'Libraries', Libraries], ['live', 'guide', 'Live TV', LiveTv], ['family', 'people', 'Family', Family], ['requests', 'compass', 'Requests', Asks], ['devices', 'tv', 'Devices', Devices], ['remote', 'globe', 'Away from home', Remote], ['playback', 'sliders', 'Playback', Playing], ['alerts', 'bell', 'Notifications', Alerts], ['general', 'gear', 'General', General], ['log', 'list', 'Log', Log]];
const MINE: typeof PAGES = [['profile', 'user', 'Profile', Profile], ['look', 'brush', 'Appearance', Appearance], ['watching', 'play', 'Watching', OnThisDevice], ['link', 'plus', 'Sign in a TV', LinkTv], ...(AppPage ? [['app', 'refresh', 'This app', AppPage] as (typeof PAGES)[number]] : [])];
export default function Settings() {
  const me = useMe().data!, { tab = me.admin ? 'overview' : 'profile' } = useParams(), all = me.admin ? [...PAGES, ...MINE] : MINE, page = all.find((p) => p[0] === tab); useTitleTag(page?.[2] ?? 'Settings');
  const side = useRef<HTMLElement>(null); useEffect(() => { const n = side.current, on = n?.querySelector<HTMLElement>('[aria-current]'); if (n && on) n.scrollLeft = on.offsetLeft - (n.clientWidth - on.offsetWidth) / 2; }, [tab]);
  if (!page) return <Navigate to="/settings" replace />;
  const link = ([to, icon, name]: (typeof PAGES)[number]) => <Link key={to} to={`/settings/${to}`} aria-current={to === tab ? 'page' : undefined}><I n={icon} />{name}</Link>, Page = page[3];
  return <div className={tab === 'overview' || tab === 'activity' || tab === 'log' ? 'settings broad' : 'settings'}><nav className="side" ref={side} aria-label="Settings">{me.admin && <><h3>Server</h3>{PAGES.map(link)}</>}<h3>You</h3>{MINE.map(link)}</nav><Page key={tab} /></div>;
}
function useSave() { const api = useApi(), { fresh } = useAct(); return (b: Record<string, unknown>, ok?: string) => attempt(api.patch('/settings', b).finally(() => fresh('settings', 'status', 'server')), ok); }
const Switch = ({ title, hint, on, set }: { title: string; hint?: string; on: boolean; set: (v: boolean) => void }) => <label className="line"><span className="grow"><b>{title}</b>{hint && <p>{hint}</p>}</span><input type="checkbox" role="switch" className="switch" checked={on} onChange={(e) => set(e.target.checked)} /></label>;
/** A text setting that saves with its own button once it has changed. */
function Text({ label, hint, value, save, ...p }: { label: string; hint?: React.ReactNode; value: string; save: (v: string) => void } & Omit<React.InputHTMLAttributes<HTMLInputElement>, 'value'>) {
  const [v, set] = useState(value); useEffect(() => set(value), [value]);
  return <form onSubmit={(e) => { e.preventDefault(); save(v); }}><label className="field">{label}<span style={{ display: 'flex', gap: 8 }}><input className="input" value={v} onChange={(e) => set(e.target.value)} spellCheck={false} {...p} />{v !== value && <button className="btn main" style={{ height: 44 }}>Save</button>}</span>{hint && <small>{hint}</small>}</label></form>;
}

function Libraries() {
  const q = useLibraries(2000), conf = useSettings().data, api = useApi(), { fresh } = useAct(), save = useSave(), [open, setOpen] = useState<Library | 'new' | null>(null), [drop, setDrop] = useState<Library | null>(null), [key, setKey] = useState(false);
  if (!q.data) return <Wait q={q} />;
  return <Pane title="Libraries" lead="Folders are watched, so new files appear by themselves. Mako never changes your files. Only recordings are added, if you choose that under Live TV.">
    <section className="group"><ul className="list">{q.data.map((l) => <li key={l.id}><div className="line"><I n={SHELF_ICON[l.kind]} /><div className="grow"><b>{l.name}</b><p>{l.kind === 'mixed' ? `${plural(l.titles - (l.shows ?? 0), 'movie')} and ${plural(l.shows ?? 0, 'show')}` : plural(l.titles, { movie: 'movie', show: 'show', music: 'album' }[l.kind])} · {plural(l.files, l.kind === 'music' ? 'song' : 'file')} · {bytes(l.size)}{l.task?.running ? '' : ` · Checked ${ago(l.scanned).toLowerCase()}`}</p></div>
      <Pop button={(p) => <button className="icon-btn" aria-label={`Options for ${l.name}`} {...p}><I n="more" /></button>}>{(c) => <><button onClick={() => { c(); attempt(api.post(`/libraries/${l.id}/scan`).then(() => fresh('libraries'))); }}><I n="refresh" />Check for changes</button><button onClick={() => { c(); setOpen(l); }}><I n="folder" />Edit</button><button onClick={() => { c(); setDrop(l); }}><I n="trash" />Remove</button></>}</Pop></div>
      {l.task?.running && <div className="group" style={{ gap: 6 }}><p className="soft small">{l.task.stage}{l.task.total ? `, ${l.task.done} of ${l.task.total}` : ''}</p><Bar busy={!l.task.total} at={l.task.done / (l.task.total || 1)} /></div>}
      {l.ads && l.adsFound && conf?.findsAds && l.adsFound.done < l.files && <div className="group" style={{ gap: 6 }}><p className="soft small">Commercials: {l.adsFound.done.toLocaleString()} of {plural(l.files, 'file')} looked at{l.adsFound.now ? `. Now: ${l.adsFound.now}` : ''}</p><Bar at={l.adsFound.done / l.files} /></div>}
      {!!l.task?.problems.length && <details><summary className="small soft" style={{ cursor: 'pointer' }}>{plural(l.task.problems.length, 'file')} could not be read</summary><ul className="problems" style={{ marginTop: 8 }}>{l.task.problems.map((p) => <li key={p}>{p}</li>)}</ul></details>}</li>)}</ul>
      <div><button className="btn main" onClick={() => setOpen('new')}><I n="plus" />Add a library</button></div></section>
    {conf && <section className="group"><h2>Details and artwork</h2><p className="soft">{conf.tmdb && !conf.tmdbOwn ? 'Movies are looked up on TMDB and shows on TVmaze. There is nothing to set up.' : 'Shows use TVmaze and work without an account. Movies use TMDB, which needs a free key.'} NFO files and artwork next to your files always win. Music goes by the tags in the files. Missing covers, pictures and lyrics come from Deezer, Wikipedia and LRCLIB.</p>{conf.tmdb && !conf.tmdbOwn && !key ? <div><button className="btn quiet" style={{ marginLeft: -12 }} onClick={() => setKey(true)}>Use my own TMDB key</button></div> : conf.tmdb && !key ? <div className="line"><span className="dot ok" /><b className="grow">TMDB is connected</b><button className="btn" onClick={() => setKey(true)}>Change key</button><button className="btn quiet" onClick={() => save({ tmdbKey: '' }, 'TMDB key removed')}>Remove</button></div> : <TmdbForm done={() => setKey(false)} />}
      {conf.tmdb && <label className="line"><b className="grow">Language of descriptions</b><Select label="Language" value={conf.language} onChange={(e) => save({ language: e.target.value })}>{[['en-US', 'English'], ['fr-FR', 'French'], ['de-DE', 'German'], ['es-ES', 'Spanish'], ['it-IT', 'Italian'], ['nl-NL', 'Dutch'], ['pt-BR', 'Portuguese (Brazil)'], ['pl-PL', 'Polish'], ['sv-SE', 'Swedish'], ['da-DK', 'Danish'], ['ja-JP', 'Japanese']].map(([v, n]) => <option key={v} value={v}>{n}</option>)}</Select></label>}
      <p className="soft small">This product uses the TMDB API but is not endorsed or certified by TMDB. Show data comes from TVmaze.com under CC BY-SA.</p></section>}
    <PlexImport />
    {open && <Dialog title={open === 'new' ? 'Add a library' : `Edit ${open.name}`} onClose={() => setOpen(null)}><LibraryForm edit={open === 'new' ? undefined : open} ads={!!conf?.findsAds && q.data.every((l) => l.ads !== undefined)} done={() => setOpen(null)} /></Dialog>}
    {drop && <Confirm title={`Remove ${drop.name}?`} text={`It disappears from Mako for everyone, along with ${drop.kind === 'music' ? 'its places in playlists and what people have played' : 'what people have watched'} in it. Your files stay where they are.`} yes="Remove" run={() => api.delete(`/libraries/${drop.id}`).then(() => fresh('libraries', 'home', 'titles', 'status', 'music', 'me'))} onClose={() => setDrop(null)} />}
  </Pane>;
}
type PlexView = {
  id: string; stage: string; error: string; libraries: { id: number; name: string }[]; accounts: { id: number; name: string }[]; people: Record<number, number>;
  checked: number; movies: number; episodes: number; resumes: number; ratings: number; missing: number; examples: string[]; total: number; done: number; changed: number;
};
function PlexImport() {
  const api = useApi(), { fresh } = useAct(), [view, setView] = useState<PlexView>(), [busy, setBusy] = useState(false), [error, setError] = useState(''), [open, setOpen] = useState(false);
  const address = useRef<HTMLInputElement>(null), token = useRef<HTMLInputElement>(null), [picked, setPicked] = useState<Record<number, number>>({});
  const users = useUsers().data ?? [];
  useEffect(() => {
    if (busy) return;
    let gone = false, timer: ReturnType<typeof setTimeout>;
    const read = async () => {
      try {
        const v = await api.get<PlexView>('/plex');
        if (gone || !v) return;
        setView(v);
        if (v.done && v.stage !== 'importing') void fresh('home', 'titles', 'title', 'playlist', 'collection', 'seen');
        if (['looking', 'checking', 'importing', 'stopping', 'choose', 'preview'].includes(v.stage)) timer = setTimeout(read, ['choose', 'preview'].includes(v.stage) ? 5000 : 800);
      } catch (e) {
        // Older servers have no importer.
        if (!gone && (e as { status?: number }).status !== 404) timer = setTimeout(read, 5000);
      }
    };
    void read();
    return () => { gone = true; clearTimeout(timer); };
  }, [api, busy]);
  useEffect(() => { setPicked({}); }, [view?.id]);
  if (!view) return null;
  const v = view, active = ['looking', 'checking', 'importing', 'stopping', 'choose', 'preview'].includes(v.stage);
  const send = async (action: string, body = {}) => {
    setBusy(true); setError('');
    try { setView(await api.post<PlexView>('/plex', { id: v.id, action, ...body })); setOpen(false); }
    catch (e) { setError((e as Error).message); }
    finally { setBusy(false); }
  };
  const people: Record<number, number> = {};
  for (const a of v.accounts) {
    const matches = users.filter((u) => u.name.toLowerCase() === a.name.toLowerCase());
    const user = picked[a.id] ?? (matches.length === 1 ? matches[0].id : 0);
    if (user) people[a.id] = user;
  }
  const name = (a: PlexView['accounts'][number]) => (a.name || `Account ${a.id}`) + (a.id === 1 ? ' (owner)' : '');
  return <section className="group" style={{ overflowWrap: 'anywhere' }}><h2>Import from Plex</h2>
    <p className="soft">Bring over watched movies and episodes, where you left off and movie ratings. Add your folders to Mako first. Your files stay where they are.</p>
    {error && <p className="err" role="alert">{error}</p>}
    {!active && <>
      {v.error && <p className="err" role="alert">{v.error}</p>}
      {v.stage && <p role="status">{v.stage === 'done' ? 'Finished.' : 'Stopped.'} {plural(v.changed, 'item')} updated.</p>}
      {!open ? <div><button className="btn" onClick={() => setOpen(true)}>Connect to Plex</button></div> :
        <form className="group" autoComplete="off" onSubmit={(e) => { e.preventDefault(); void send('look', { address: address.current!.value.trim(), token: token.current!.value.trim() }); token.current!.value = ''; }}>
          <Field ref={address} label="Plex server address" type="url" required placeholder="http://plex.local:32400" spellCheck={false} />
          <Field ref={token} label="Owner’s Plex token" type="password" autoComplete="off" required maxLength={512} hint="In Plex Web, open a movie, choose Get Info → View XML and copy X-Plex-Token from the address." />
          <p className="small soft">Only connect to a server you trust. Mako uses the token for this import only.</p>
          <div className="acts"><button className="btn main" disabled={busy}>Find libraries and accounts</button><button type="button" className="btn quiet" onClick={() => setOpen(false)}>Cancel</button></div>
        </form>}
    </>}
    {v.stage === 'choose' && <><b>Libraries</b><p>{v.libraries.map((l) => l.name || `Library ${l.id}`).join(', ')}</p><b>Who watched what?</b>
      <p className="soft">Choose a Mako person for each Plex account. Only the owner’s resume positions and ratings are available. Other people’s watched history may be incomplete.</p>
      {v.accounts.map((a) => <div key={a.id} className="line"><span className="grow">{name(a)}</span><Select label={name(a)} value={people[a.id] ?? 0} onChange={(e) => setPicked({ ...picked, [a.id]: Number(e.target.value) })}><option value={0}>Nobody</option>{users.map((u) => <option key={u.id} value={u.id}>{u.name}</option>)}</Select></div>)}
    </>}
    {v.stage === 'preview' && <><b>Ready to import</b>
      <p>{v.accounts.filter((a) => v.people[a.id]).map((a) => `${name(a)} → ${users.find((u) => u.id === v.people[a.id])?.name ?? 'Unknown person'}`).join(', ')}</p>
      <p>Watched in Plex · {plural(v.movies, 'movie')} and {plural(v.episodes, 'episode')}<br />{plural(v.resumes, 'resume position')} · {plural(v.ratings, 'movie rating')}</p>
      <p className="soft">Mako keeps watched marks, newer positions and existing thumbs. Ratings of 6 or higher become thumbs up, 4 or lower thumbs down.</p>
      {v.missing > 0 && <details><summary style={{ cursor: 'pointer' }}>{v.missing} not found or unclear{v.missing > v.examples.length ? ' (first 100 shown)' : ''}</summary><ul className="problems">{v.examples.map((s, i) => <li key={i}>{s}</li>)}</ul></details>}
    </>}
    {active && <>
      {v.stage !== 'choose' && v.stage !== 'preview' && <><p role="status">{v.stage === 'looking' ? 'Finding libraries and accounts…' : v.stage === 'checking' ? `${plural(v.checked, 'entry', 'entries')} checked` : v.stage === 'stopping' ? 'Stopping…' : `Importing ${v.done} of ${v.total}. Cancelling keeps changes already made.`}</p><Bar busy={v.stage !== 'importing'} at={v.done / (v.total || 1)} /></>}
      <div className="acts">{v.stage === 'choose' && <button className="btn main" disabled={busy || !Object.keys(people).length} onClick={() => send('preview', { people })}>Preview</button>}
        {v.stage === 'preview' && <button className="btn main" disabled={busy || !v.total} onClick={() => send('import')}>Import</button>}
        <button className="btn quiet" disabled={busy || v.stage === 'stopping'} onClick={() => send('cancel')}>Cancel</button></div>
    </>}
  </section>;
}
/** Where recordings go unless someone picks another place, and whether to look for commercials. */
function Shelves({ conf, save }: { conf: Conf; save: ReturnType<typeof useSave> }) {
  const places = useRecordings().data?.places ?? [], shut = places.filter((p, i) => !p.ready && places.findIndex((x) => x.id === p.id) === i);
  const pick = (name: string, kind: 'movie' | 'show', now: number, key: 'recordShows' | 'recordMovies') => <label className="line"><b className="grow">{name}</b><Select label={name} value={now} onChange={(e) => save({ [key]: Number(e.target.value) })}><option value={0}>Recordings folder</option>{places.filter((p) => p.kind === kind).map((p) => <option key={p.id} value={p.id} disabled={!p.ready}>{p.ready ? p.name : `${p.name} (read only)`}</option>)}</Select></label>;
  return <>{pick('Save shows in', 'show', conf.recordShows, 'recordShows')}{pick('Save movies in', 'movie', conf.recordMovies, 'recordMovies')}
    {shut.length > 0 && <p className="soft small">Mako may only read the folders of {shut.map((p) => p.name).join(', ')}. In Docker, share them without <code>:ro</code> to record there.</p>}
    {conf.findsAds ? <Switch title="Find commercials" hint="Looks through each new recording for commercials and marks them, so players can skip them. Nothing is cut out. This keeps the processor busy for a while." on={conf.findAds} set={(v) => save({ findAds: v })} /> : <p className="soft small">Install comskip on the server and Mako can find commercials in recordings. The Docker image has it.</p>}</>;
}
/** Every antenna channel and how well it comes in, the weakest first. */
function Antenna() {
  const d = useSignals().data, api = useApi(), { fresh } = useAct(), [all, setAll] = useState(false), run = d?.measuring;
  return <>{d?.boxes.filter((b) => b.channels.length).map((b) => {
    const list = [...b.channels].sort((x, y) => (x.quality ?? -1) - (y.quality ?? -1) || x.num - y.num), weak = list.filter((c) => c.bars === 1).length;
    return <section key={b.host} className="group"><h2>Antenna signal</h2>
      <p className="soft">{b.name}, {b.used} of {plural(b.tuners, 'tuner')} in use. {weak ? `${plural(weak, 'channel')} ${weak === 1 ? 'comes' : 'come'} in weak and may break up.` : 'Every channel comes in well enough.'} To see what moving the antenna does, move it and measure again.</p>
      <ul className="list">{(all ? list : list.slice(0, 6)).map((c) => <li key={c.id} className="line"><div className="grow"><b className="cut" style={{ display: 'block' }}>{c.name}</b><p>{[c.antenna, c.quality !== null && `${c.quality}% quality`, c.strength !== null && `${c.strength}% strength`, c.live ? 'On right now' : c.at ? `Measured ${ago(c.at).toLowerCase()}` : c.quality !== null && 'From the last channel scan'].filter(Boolean).join(' · ')}</p></div><SignalBars x={c} /></li>)}</ul>
      <div className="acts"><button className="btn" disabled={!!run} onClick={() => attempt(api.post('/live/signals').then(() => fresh('signals')))}><I n="refresh" />{run ? run.all ? `Measuring ${Math.min(run.done + 1, run.all)} of ${run.all}` : 'Measuring' : 'Measure now'}</button>{list.length > 6 && <button className="btn quiet" onClick={() => setAll(!all)}>{all ? 'Show fewer' : `Show all ${list.length}`}</button>}</div></section>;
  })}</>;
}
function LiveTv() {
  const q = useSources(2000), conf = useSettings().data, api = useApi(), { fresh } = useAct(), save = useSave(), [add, setAdd] = useState(false), [drop, setDrop] = useState<{ id: number; name: string } | null>(null), [pick, setPick] = useState(false), [spare, setSpare] = useState<{ id: number; on: boolean } | null>(null), d = q.data;
  const busy = d?.sources.some((s) => s.busy !== null); useEffect(() => { if (!busy) void fresh('lineup', 'me', 'now'); }, [busy, d?.channels]);
  if (!d) return <Wait q={q} />;
  return <Pane title="Live TV" lead={d.channels ? `${plural(d.channels, 'channel')}, ${d.matched.toLocaleString()} with a schedule. Guides refresh by themselves.` : 'Connect a playlist, an Xtream account or an HDHomeRun tuner.'}>
    <section className="group"><ul className="list">{d.sources.map((s) => <li key={s.id} className="line feed" style={s.parent ? { paddingLeft: 30 } : undefined}><span className={`dot ${s.error ? 'problem' : s.busy !== null ? 'working' : 'ok'}`} /><div className="grow"><b>{s.name}</b><p>{s.error ? <span className="err">{s.error}</span> : s.busy !== null ? `Loading${s.busy ? `, ${bytes(s.busy)}` : ''}` : `${plural(s.count, s.kind === 'guide' ? 'programme' : 'channel')} · ${s.kind === 'guide' ? 'Guide' : { playlist: 'Playlist', xtream: 'Xtream', hdhomerun: 'HDHomeRun' }[s.kind]} · Updated ${ago(s.refreshed).toLowerCase()}${s.backups?.channels ? ` · ${s.backups.channels.toLocaleString()} with a backup` : ''}${s.used ? ` · ${s.used} in use` : ''}`}</p></div>
      {s.backups && <button className="btn quiet" onClick={() => setSpare({ id: s.id, on: s.backups!.key })}>{s.backups.key ? 'Backups' : 'Use backups'}</button>}
      {s.kind === 'guide' && <Select label="Time shift" value={s.shift} onChange={(e) => attempt(api.patch(`/live/sources/${s.id}`, { shift: Number(e.target.value) }).then(() => fresh('sources')), 'The guide is being moved')}>{Array.from({ length: 25 }, (_, i) => i - 12).map((h) => <option key={h} value={h}>{h === 0 ? 'No shift' : `${h > 0 ? '+' : '−'}${Math.abs(h)} h`}</option>)}</Select>}
      {s.kind !== 'guide' && <Select label="Channels at once" value={s.streamsSet ?? 0} onChange={(e) => attempt(api.patch(`/live/sources/${s.id}`, { streams: Number(e.target.value) }).then(() => fresh('sources')), 'Saved')}>{[0, 1, 2, 3, 4, 5, 6, 8, 10].map((n) => <option key={n} value={n}>{n ? `${n} at once` : s.streams ? `${s.streams} at once (automatic)` : 'Any number'}</option>)}</Select>}
      <button className="icon-btn" aria-label={`Refresh ${s.name}`} title="Refresh" disabled={s.busy !== null} onClick={() => attempt(api.post(`/live/sources/${s.id}/refresh`).then(() => fresh('sources')))}><I n="refresh" /></button><button className="icon-btn" aria-label={`Remove ${s.name}`} title="Remove" onClick={() => setDrop(s)}><I n="trash" /></button></li>)}</ul>
      <div><button className="btn main" onClick={() => setAdd(true)}><I n="plus" />Connect a source</button></div></section>
    <Antenna />
    {conf && conf.scores !== undefined && <section className="group"><h2>Sports</h2><Switch title="Scores and team logos" hint="The On now page gets them from ESPN, and people can follow teams. Mako asks for whole leagues, never for what anyone follows or watches. Without this, the page still lists the games in your guide." on={conf.scores} set={(v) => save({ scores: v })} /></section>}
    {conf && <section className="group"><h2>Rewinding</h2><label className="line"><div className="grow"><b>Keep the last</b><p>Everyone on a channel shares one connection to your provider and this buffer. A popular HD channel needs about 3 GB an hour while it is on.</p></div><Select label="Keep the last" value={conf.timeshift} onChange={(e) => save({ timeshift: Number(e.target.value) })}>{[...new Set([15, 30, 60, 90, 120, 180, 360, conf.timeshift])].sort((a, b) => a - b).map((m) => <option key={m} value={m}>{span(m * 60)}</option>)}</Select></label></section>}
    {conf && <section className="group"><h2>Recordings</h2><Shelves conf={conf} save={save} /><div className="line"><div className="grow"><b>Recordings folder</b><p style={{ overflowWrap: 'anywhere' }}>{conf.recordDir}</p></div><button className="btn" onClick={() => setPick(true)}>Change</button></div>
      <label className="line"><b className="grow">Start early</b><Select label="Start early" value={conf.padBefore} onChange={(e) => save({ padBefore: Number(e.target.value) })}>{[0, 60, 120, 300, 600].map((s) => <option key={s} value={s}>{s ? plural(s / 60, 'minute') : 'On time'}</option>)}</Select></label><label className="line"><b className="grow">Keep going after the end</b><Select label="Stop late" value={conf.padAfter} onChange={(e) => save({ padAfter: Number(e.target.value) })}>{[0, 60, 120, 180, 300, 600, 1800].map((s) => <option key={s} value={s}>{s ? plural(s / 60, 'minute') : 'On time'}</option>)}</Select></label>
      <label className="line"><div className="grow"><b>Delete recordings</b>{conf.keepDays > 0 && <p>Older ones in the recordings folder are removed for everyone, watched or not. Those in a library stay.</p>}</div><Select label="Delete recordings" value={conf.keepDays} onChange={(e) => save({ keepDays: Number(e.target.value) })}>{[...new Set([0, 7, 14, 30, 60, 90, 180, 365, conf.keepDays])].sort((a, b) => a - b).map((d) => <option key={d} value={d}>{d ? `After ${plural(d, 'day')}` : 'Never'}</option>)}</Select></label></section>}
    {conf && <section className="group"><h2>Guide</h2><label className="line"><b className="grow">Refresh channels and guide</b><Select label="Refresh channels and guide" value={conf.guideHours} onChange={(e) => save({ guideHours: Number(e.target.value) })}>{[...new Set([3, 6, 12, 24, 48, conf.guideHours])].sort((a, b) => a - b).map((h) => <option key={h} value={h}>{`Every ${h} hours`}</option>)}</Select></label></section>}
    {add && <Dialog title="Connect live TV" onClose={() => setAdd(false)}><SourceForm done={() => setAdd(false)} /></Dialog>}{spare && <Dialog title="Backup streams" onClose={() => setSpare(null)}><BackupsForm id={spare.id} on={spare.on} done={() => setSpare(null)} /></Dialog>}{pick && <FolderPicker start={conf?.recordDir} onPick={(p) => save({ recordDir: p }, 'New recordings go there')} onClose={() => setPick(false)} />}
    {drop && <Confirm title={`Remove ${drop.name}?`} text="Its channels and schedule disappear from the guide. Recordings are kept." yes="Remove" run={() => api.delete(`/live/sources/${drop.id}`).then(() => fresh('sources', 'lineup', 'me', 'now'))} onClose={() => setDrop(null)} />}
  </Pane>;
}
const AGES: [string, string][] = [['', 'Everything'], ['16', 'Up to age 16'], ['13', 'Up to age 13'], ['10', 'Up to age 10'], ['7', 'Up to age 7']];
const aged = (a: number | null) => AGES.find(([v]) => v === String(a ?? ''))?.[1] ?? `Up to age ${a}`;
function AccessFields({ v, set }: { v: Access; set: (a: Access) => void }) {
  const libs = useLibraries().data ?? [];
  return <><label className="line"><span className="grow"><b>May watch</b>{v.maxAge !== null && <p>Movies and shows without an age rating are hidden. Live TV is not filtered by age.</p>}</span><Select label="May watch" value={v.maxAge ?? ''} onChange={(e) => set({ ...v, maxAge: e.target.value ? Number(e.target.value) : null })}>{AGES.map(([a, n]) => <option key={a} value={a}>{n}</option>)}</Select></label>
    <Switch title="Live TV" on={v.live} set={(live) => set({ ...v, live })} />
    {v.live && <Switch title="Record TV" hint="Watching recordings is always possible." on={v.record} set={(record) => set({ ...v, record })} />}
    <label className="line"><span className="grow"><b>Discover and request</b><p>Browse what is not on this server and ask for it.</p></span><Select label="Discover and request" value={v.request} onChange={(e) => set({ ...v, request: Number(e.target.value) as Asking })}><option value={0}>Off</option><option value={1}>You approve</option><option value={2}>Starts straight away</option></Select></label>
    {v.download !== undefined && <Switch title="Download" hint="Keep copies of movies and episodes on their own devices." on={v.download} set={(download) => set({ ...v, download })} />}
    <Switch title="Watch away from home" on={v.remote} set={(remote) => set({ ...v, remote })} />
    <label className="line"><b className="grow">Devices at the same time</b><Select label="Devices at the same time" value={v.streams} onChange={(e) => set({ ...v, streams: Number(e.target.value) })}>{[0, 1, 2, 3, 4, 5].map((n) => <option key={n} value={n}>{n || 'Any number'}</option>)}</Select></label>
    {libs.length > 1 && <div className="group"><b>Libraries</b><div className="acts">{libs.map((l) => { const on = !v.libraries || v.libraries.includes(l.id); return <button type="button" key={l.id} className="chip" style={{ background: on ? undefined : 'var(--glass)' }} aria-pressed={on} onClick={() => { const n = libs.filter((x) => (x.id === l.id ? !on : !v.libraries || v.libraries.includes(x.id))).map((x) => x.id); set({ ...v, libraries: n.length === libs.length ? null : n }); }}>{l.name}</button>; })}</div></div>}</>;
}
function Family() {
  const q = useUsers(), inv = useInvites().data, me = useMe().data!, api = useApi(), { fresh } = useAct(), [open, setOpen] = useState<User | null>(null), [invite, setInvite] = useState(false);
  if (!q.data) return <Wait q={q} />;
  return <Pane title="Family" lead="Everyone gets their own list, history and favorites. Accounts exist only on this server.">
    <section className="group"><ul className="list">{q.data.map((u) => <li key={u.id} className="line"><Avatar name={u.name} hue={u.hue} face={u.face} /><div className="grow"><b>{u.name}</b><p>{[u.admin ? 'Owner' : aged(u.maxAge), u.paused && 'Paused', !u.live && !u.admin && 'No live TV', !u.remote && !u.admin && 'Only at home', u.seen ? `Seen ${ago(u.seen).toLowerCase()}` : 'Not signed in yet'].filter(Boolean).join(' · ')}</p></div>{u.id !== me.id && <button className="btn" onClick={() => setOpen(u)}>Edit</button>}</li>)}</ul><div><button className="btn main" onClick={() => setInvite(true)}><I n="plus" />Invite someone</button></div></section>
    {!!inv?.length && <section className="group"><h2>Open invites</h2><ul className="list">{inv.map((i) => <li key={i.code} className="line"><div className="grow"><b>{aged(i.maxAge)}</b><p>Works until {new Date(i.expires * 1000).toLocaleDateString(undefined, { weekday: 'long', month: 'long', day: 'numeric' })}</p></div><button className="btn quiet" onClick={() => attempt(api.delete(`/invites/${i.code}`).then(() => fresh('invites')))}>Cancel</button></li>)}</ul></section>}
    {invite && <Invite onClose={() => { setInvite(false); void fresh('invites'); }} />}{open && <Person u={open} onClose={() => setOpen(null)} />}
  </Pane>;
}
const Copyable = ({ text }: { text: string }) => <div style={{ display: 'flex', gap: 8, alignItems: 'center' }}><p className="code grow">{text}</p><button className="icon-btn solid" onClick={() => copy(text)} aria-label="Copy" title="Copy"><I n="copy" /></button></div>;
function Invite({ onClose }: { onClose: () => void }) {
  const api = useApi(), [a, setA] = useState<Access>({ maxAge: null, live: true, libraries: null, remote: true, record: true, download: true, request: 1, streams: 0 }), [got, setGot] = useState<{ code: string; addresses: { lan: string | null; remote: string | null } } | null>(null), go = useSend(() => api.post<NonNullable<typeof got>>('/invites', a), setGot);
  return <Dialog title="Invite someone" onClose={onClose}>{got ? <><p className="soft">Send this link. It works once, for 7 days, and lets them choose their own name and password.</p>
    {got.addresses.remote && <div className="group" style={{ gap: 6 }}><b className="small">From anywhere</b><Copyable text={`${got.addresses.remote}/join/${got.code}`} /></div>}<div className="group" style={{ gap: 6 }}><b className="small">On your home network</b><Copyable text={`${got.addresses.lan ?? location.origin}/join/${got.code}`} /></div>{!got.addresses.remote && <p className="soft small">Turn on Away from home to get a link that works everywhere.</p>}
    <div className="acts end"><button className="btn main" onClick={onClose}>Done</button></div></> : <><AccessFields v={a} set={setA} />{go.error && <p className="err">{go.error}</p>}<div className="acts end"><button className="btn main" disabled={go.busy} onClick={() => go.send()}>Create link</button></div></>}</Dialog>;
}
function Person({ u, onClose }: { u: User; onClose: () => void }) {
  const api = useApi(), { fresh } = useAct(), [a, setA] = useState<Access>({ maxAge: u.maxAge, live: u.live, libraries: u.libraries, remote: u.remote, record: u.record, download: u.download, request: u.request, streams: u.streams }), [admin, setAdmin] = useState(u.admin), [paused, setPaused] = useState(u.paused), [pass, setPass] = useState(''), [sure, setSure] = useState(false);
  const done = () => { void fresh('users'); onClose(); }, save = useSend(() => api.patch(`/users/${u.id}`, { access: a, admin, paused: admin ? false : paused, password: pass || undefined }), done), drop = useSend(() => api.delete(`/users/${u.id}`), done);
  return <Dialog title={u.name} onClose={onClose}>{!admin && <><Switch title="Pause this account" hint="Stops what they are watching, and nothing works until you turn this off." on={paused} set={setPaused} /><AccessFields v={a} set={setA} /></>}<Switch title="Owner" hint="Can change every setting on this server and sees everything." on={admin} set={setAdmin} />
    <Field label="New password" type="password" autoComplete="new-password" value={pass} onChange={(e) => setPass(e.target.value)} minLength={8} hint="Only if they forgot theirs. It signs them out everywhere." />{(save.error || drop.error) && <p className="err">{save.error || drop.error}</p>}
    <div className="acts foot"><button className="btn quiet danger" onClick={() => (sure ? drop.send() : setSure(true))}>{sure ? `Yes, remove ${u.name}` : 'Remove'}</button><span className="grow" /><button className="btn main" disabled={save.busy} onClick={() => save.send()}>Save</button></div></Dialog>;
}
function Asks() {
  const q = useApps(), conf = useSettings().data, save = useSave(), d = q.data, on = d && (d.radarr.on || d.sonarr.on || d.lidarr?.on);
  if (!d) return <Wait q={q} />;
  return <Pane title="Requests" lead="Let people discover movies, shows and music that are not on this server and ask for them. Radarr finds the movies, Sonarr the shows and Lidarr the music, and Mako follows each request until it is here.">
    <Arr name="radarr" title="Radarr" what="movies" c={d.radarr} /><Arr name="sonarr" title="Sonarr" what="shows" c={d.sonarr} />{d.lidarr && <Arr name="lidarr" title="Lidarr" what="music" c={d.lidarr} />}
    {on && conf && <section className="group"><h2>Limits</h2><label className="line"><span className="grow"><b>Requests per person</b><p>Owners have no limit. Who may request, and whether you approve it first, is set for each person in <Link to="/settings/family" style={{ textDecoration: 'underline' }}>Family</Link>.</p></span><Select label="Requests per person" value={conf.requestLimit} onChange={(e) => save({ requestLimit: Number(e.target.value) })}>{[...new Set([0, 1, 2, 3, 5, 10, 20, conf.requestLimit])].sort((a, b) => a - b).map((n) => <option key={n} value={n}>{n ? `${n} a week` : 'Any number'}</option>)}</Select></label></section>}
    {(d.radarr.on || d.sonarr.on) && conf && !conf.tmdb && <p className="soft">With a TMDB key, Discover has far more to browse: genres, new releases, best rated and what is coming soon. You can add one under <Link to="/settings/libraries" style={{ textDecoration: 'underline' }}>Libraries</Link>.</p>}
    {on && <p className="soft small">Downloads must end up in a folder that is also a library in Mako. Radarr, Sonarr and Lidarr move them there by themselves when they save in the same folders.</p>}
  </Pane>;
}
function Arr({ name, title, what, c }: { name: 'radarr' | 'sonarr' | 'lidarr'; title: string; what: string; c: GetApp }) {
  const api = useApi(), { fresh } = useAct(), [edit, setEdit] = useState(false), [drop, setDrop] = useState(false);
  const set = (b: object) => attempt(api.post(`/apps/${name}`, b).finally(() => fresh('apps')), 'Saved'), done = () => { setEdit(false); void fresh('apps', 'me', 'discover', 'found', 'settings'); }, kinds = c.on && c.releaseKinds && c.releaseKinds.length > 0 ? c.releaseKinds : null;
  return <section className="group"><h2>{title}</h2>
    {c.on && !edit ? <><div className="line"><span className={`dot ${c.error ? 'problem' : 'ok'}`} /><div className="grow"><b>{c.error ? 'Not working' : 'Connected'}</b><p style={{ overflowWrap: 'anywhere' }}>{c.error ? <span className="err">{c.error}</span> : c.url}</p></div><button className="btn" onClick={() => setEdit(true)}>Change</button><button className="btn quiet" onClick={() => setDrop(true)}>Disconnect</button></div>
      {!c.error && <><label className="line"><b className="grow">Quality</b><Select label="Quality" value={c.profile} onChange={(e) => set({ profile: Number(e.target.value) })}>{c.profiles.map((p) => <option key={p.id} value={p.id}>{p.name}</option>)}</Select></label>
        <label className="line"><b className="grow">Save {what} in</b><Select label={`Save ${what} in`} value={c.folder} onChange={(e) => set({ folder: e.target.value })}>{c.folders.map((f) => <option key={f.path} value={f.path}>{f.path}{f.free ? ` (${bytes(f.free)} free)` : ''}</option>)}</Select></label>
        {kinds && <label className="line"><span className="grow"><b>Kinds of releases</b><p>What Lidarr looks for by itself, for new artists. Whatever somebody asks for is always added.</p></span><Select label="Kinds of releases" value={c.releases ?? 0} onChange={(e) => set({ releases: Number(e.target.value) })}>{kinds.map((p) => <option key={p.id} value={p.id}>{p.name}</option>)}</Select></label>}</>}</>
      : <ArrForm name={name} title={title} what={what} url={c.on ? c.url : ''} done={done} cancel={c.on ? () => setEdit(false) : undefined} />}
    {drop && <Confirm title={`Disconnect ${title}?`} text={`People can no longer request ${what}. Nothing changes in ${title} itself.`} yes="Disconnect" run={() => api.delete(`/apps/${name}`).then(done)} onClose={() => setDrop(false)} />}
  </section>;
}
function Remote() {
  const q = useSettings(), st = useStatus(2000).data?.remote, save = useSave(), api = useApi(), c = q.data; if (!c || !st) return <Wait q={q} />;
  return <Pane title="Away from home" lead="Watch from anywhere, straight from this server. Mako opens a port on your router and gets a security certificate, both by itself.">
    <section className="group"><Switch title="Allow watching away from home" on={c.remote} set={(v) => save({ remote: v })} />{c.remote && <RemoteState s={st} c={c} retry={() => attempt(api.post('/remote/retry'), 'Trying again')} />}</section>
    {c.remote && <><section className="group"><h2>Speed</h2><label className="line"><span className="grow"><b>Highest quality away from home</b><p>Limited by the upload speed of your internet connection.</p></span><Select label="Limit" value={c.remoteKbps} onChange={(e) => save({ remoteKbps: Number(e.target.value) })}><option value={0}>Original</option><option value={12000}>12 Mbps</option><option value={8000}>8 Mbps</option><option value={4000}>4 Mbps</option><option value={2000}>2 Mbps</option></Select></label></section>
      <section className="group"><h2>Your own address (optional)</h2><p className="soft">Without one, Mako uses your internet address, which can change. A free DuckDNS name stays the same.</p><Text label="Domain" placeholder="myhome.duckdns.org" value={c.host} save={(v) => save({ host: v })} />{c.host.endsWith('.duckdns.org') && <Text label="DuckDNS token" value={c.duckdns ? '••••••••' : ''} save={(v) => save({ duckdnsToken: v })} hint="Lets Mako keep the name pointed at your home, and get a certificate even when port 443 is taken." />}</section>
      <details className="group"><summary style={{ cursor: 'pointer', fontWeight: 650 }}>Advanced</summary><div className="group" style={{ marginTop: 14, gap: 18 }}><Switch title="Open the port automatically" hint="Uses UPnP or your router's equivalent. Turn off if you forward ports yourself." on={c.upnp} set={(v) => save({ upnp: v })} /><Text label="Port on your router" inputMode="numeric" value={String(c.externalPort)} save={(v) => { const n = Number(v); if (!Number.isInteger(n) || n < 1 || n > 65535) { toast('Enter a port between 1 and 65535'); return; } void save({ externalPort: n }); }} hint={`Forward this port to port ${c.tlsPort} on this computer. It has to be 443 unless you use a DuckDNS name.`} /><Text label="Address behind a tunnel or proxy" placeholder="https://tv.example.com" value={c.publicUrl} save={(v) => save({ publicUrl: v })} hint="For Cloudflare Tunnel, Tailscale Funnel, Caddy and similar. Mako then skips the router and certificate." /></div></details></>}
  </Pane>;
}
function RemoteState({ s, c, retry }: { s: RemoteStatus; c: Conf; retry: () => void }) {
  const line = (name: string, x: Step) => x.state && <li className="line"><span className={`dot ${x.state === 'manual' ? 'working' : x.state}`} /><div className="grow"><b>{name}</b><p>{x.detail || { ok: 'Done', working: 'Working on it', manual: 'You need to do this', problem: 'Something is wrong' }[x.state]}</p></div></li>;
  return <><ul className="list">{!c.publicUrl && line('Router', s.router)}{!c.publicUrl && line('Security certificate', s.certificate)}</ul>{s.state === 'ready' && s.url ? <div className="group" style={{ gap: 8 }}><b>Your address</b><Copyable text={s.url} /></div> : null}{s.state === 'problem' && <div><button className="btn" onClick={retry}><I n="refresh" />Try again</button></div>}</>;
}
const Skip = ({ k, name, hint, or = false }: { k: string; name: string; hint?: string; or?: boolean }) => { const [on, set] = useState(() => prefs.get(k, or)); return <Switch title={name} hint={hint} on={on} set={(v) => { prefs.set(k, v); set(v); }} />; };
/** How playing goes here, for whoever uses this browser. */
function OnThisDevice() { return <Pane title="Watching" lead={who.platform === 'web' ? 'For this browser only. Your other devices have settings of their own.' : 'For this computer only. Your other devices have settings of their own.'}><section className="group"><Skip k="autoplay" name="Play the next episode automatically" or /><Skip k={STILL} name="Ask if you are still watching" hint="After a few episodes and an hour and a half without anybody touching anything." or />{SKIP_LINES.map(([k, name]) => <Skip key={k} k={k} name={name} />)}{who.platform === 'web' && <Skip k="mini" name="Keep Live TV on in the corner" hint="When you go to another page while a channel is on." or />}</section></Pane>; }
function Playing() {
  const q = useSettings(), save = useSave(), st = useStatus(4000).data, enc = st?.encoder, marks = st?.marks, shots = st?.previews, c = q.data; if (!c) return <Wait q={q} />;
  return <Pane title="Playback" lead="Mako sends the original file whenever a device can play it, and converts only when it cannot.">
    <section className="group"><label className="line"><span className="grow"><b>Convert video with</b><p>{enc === 'Processor only' ? 'Using the processor right now.' : enc ? `Using the graphics card right now (${enc}).` : ''}</p></span><Select label="Convert video with" value={c.hardware} onChange={(e) => save({ hardware: e.target.value })}><option value="auto">Best available</option><option value="off">Processor only</option><option value="nvenc">NVIDIA</option><option value="vaapi">AMD or Intel (VAAPI)</option><option value="qsv">Intel Quick Sync</option><option value="videotoolbox">Apple</option></Select></label></section>
    <section className="group"><h2>Intros and credits</h2><Switch title="Find intros and credits" hint="Players then offer to skip them. Mako listens to and looks at each file once, in quiet moments. Your files are not changed." on={c.findMarks} set={(v) => save({ findMarks: v })} />
      {c.findMarks && marks && marks.done < marks.all && <div className="group" style={{ gap: 6 }}><p className="soft small">{marks.done.toLocaleString()} of {plural(marks.all, 'file')} looked at{marks.now ? `. Now: ${marks.now}` : ''}</p><Bar at={marks.done / marks.all} /></div>}</section>
    {c.previews !== undefined && <section className="group"><h2>Pictures for scrubbing</h2><Switch title="Show pictures while scrubbing" hint="Moving along the timeline then shows where you would land, in every app. Mako makes a small picture every few seconds of each file, once, while nobody needs the processor. They take about 5 MB for a two-hour movie." on={c.previews} set={(v) => save({ previews: v })} />
      {c.previews && shots && shots.done < shots.all && <div className="group" style={{ gap: 6 }}><p className="soft small">{shots.done.toLocaleString()} of {plural(shots.all, 'file')} done{shots.now ? `. Now: ${shots.now}` : ''}</p><Bar at={shots.done / shots.all} /></div>}</section>}
    {c.subs !== undefined && <SubSource c={c} />}
    <section className="group"><h2>Limits</h2><p className="soft">For everyone but owners. Useful when the computer or the internet connection cannot keep up.</p>
      <label className="line"><b className="grow">Devices watching at once</b><Select label="Devices watching at once" value={c.maxStreams} onChange={(e) => save({ maxStreams: Number(e.target.value) })}>{[...new Set([0, 1, 2, 3, 4, 5, 6, 8, 10, 15, 20, c.maxStreams])].sort((a, b) => a - b).map((n) => <option key={n} value={n}>{n || 'Any number'}</option>)}</Select></label>
      <label className="line"><span className="grow"><b>Videos converted at once</b><p>Converting is the hard work. Playing originals never counts.</p></span><Select label="Videos converted at once" value={c.maxConverts} onChange={(e) => save({ maxConverts: Number(e.target.value) })}>{[...new Set([0, 1, 2, 3, 4, 5, 6, 8, 10, c.maxConverts])].sort((a, b) => a - b).map((n) => <option key={n} value={n}>{n || 'Any number'}</option>)}</Select></label></section>
  </Pane>;
}
/** The owner's key for OpenSubtitles, and their account there for more downloads a day. */
function SubSource({ c }: { c: Conf }) {
  const api = useApi(), { fresh } = useAct(), [edit, setEdit] = useState(false), [key, setKey] = useState(''), [user, setUser] = useState(c.subsUser ?? ''), [pass, setPass] = useState('');
  const save = useSend((k: string) => api.post('/subtitles/check', k ? { key: k, user: user.trim(), password: pass } : { key: '' }).finally(() => fresh('settings', 'me')), () => { toast(key ? 'Everyone can find subtitles now' : 'Turned off'); setEdit(false); setKey(''); setPass(''); });
  return <section className="group"><h2>Subtitles from the internet</h2><p className="soft">Everyone can then look for subtitles in their own language while watching. They come from OpenSubtitles and are kept on this server. Your files are not changed.</p>
    {c.subs && !edit ? <div className="line"><span className="dot ok" /><div className="grow"><b>OpenSubtitles is connected</b><p>{c.subsUser ? `With the account ${c.subsUser}` : 'Without an account, so five downloads a day'}</p></div><button className="btn" onClick={() => setEdit(true)}>Change</button><button className="btn quiet" onClick={() => save.send('')}>Disconnect</button></div>
      : !edit ? <div><button className="btn" onClick={() => setEdit(true)}><I n="plus" />Connect OpenSubtitles</button></div>
      : <form className="group" onSubmit={(e) => { e.preventDefault(); save.send(key.trim()); }}><Field label="API key" value={key} onChange={(e) => { setKey(e.target.value); save.clear(); }} required spellCheck={false} autoComplete="off" hint={<>Free. Sign in on opensubtitles.com, then make one under <a href="https://www.opensubtitles.com/en/consumers" target="_blank" rel="noreferrer" style={{ textDecoration: 'underline' }}>API consumers</a>.</>} />
        <div className="split"><Field label="User name (optional)" value={user} onChange={(e) => setUser(e.target.value)} autoComplete="off" hint="An account allows more downloads a day." /><Field label="Password" type="password" value={pass} onChange={(e) => setPass(e.target.value)} autoComplete="new-password" /></div>
        {save.error && <p className="err" role="alert">{save.error}</p>}<div className="acts"><button className="btn main" disabled={save.busy || !key.trim()}>{save.busy ? 'Checking' : 'Connect'}</button><button type="button" className="btn quiet" onClick={() => setEdit(false)}>Cancel</button></div></form>}
  </section>;
}
const EVENT_NAMES: [AlertEvent, string, string][] = [['added', 'New on the server', 'Movies and episodes, in one message once a copy has finished'], ['requests', 'Requests', 'Someone asks for something, and when it is ready'], ['recordings', 'Recordings', 'Each finished recording'], ['problems', 'Problems', 'Failed recordings, stuck requests, a nearly full disk']];
const KIND_NAMES: Record<AlertKind, [string, string, string]> = {
  discord: ['Discord', 'https://discord.com/api/webhooks/…', 'In Discord: the channel’s settings, Integrations, Webhooks, New Webhook, then Copy Webhook URL.'],
  ntfy: ['ntfy', 'https://ntfy.sh/your-topic', 'Phone notifications without an account: install the ntfy app, subscribe to a topic with a name nobody would guess, and enter its address. Your own ntfy server works too.'],
  webhook: ['Web hook', 'https://…', 'Mako sends a JSON POST with event, title, body, image, link and server. For Home Assistant, Gotify bridges, n8n and the like.'],
};
function Alerts() {
  const q = useSettings(), save = useSave(), c = q.data, [open, setOpen] = useState<Alert | 'new' | null>(null); if (!c) return <Wait q={q} />;
  if (!c.alerts) return <Pane title="Notifications"><p className="soft">This server is too old for notifications. Update it first.</p></Pane>;
  const list = c.alerts, put = (a: Alert) => save({ alerts: list.some((x) => x.id === a.id) ? list.map((x) => (x.id === a.id ? a : x)) : [...list, a] }, 'Saved');
  return <Pane title="Notifications" lead="Mako can tell you what happens on the server, in Discord, as a phone notification through ntfy, or to anything that takes a web hook. New episodes come as one message per batch, not one per file.">
    <section className="group">{list.length > 0 && <ul className="list">{list.map((a) => <li key={a.id}><div className="line"><I n="bell" /><div className="grow"><b>{a.name || KIND_NAMES[a.kind][0]}</b><p>{a.events.length ? a.events.map((e) => EVENT_NAMES.find((x) => x[0] === e)?.[1]).join(', ') : 'Nothing chosen yet'}</p></div>
      <Pop button={(p) => <button className="icon-btn" aria-label={`Options for ${a.name || KIND_NAMES[a.kind][0]}`} {...p}><I n="more" /></button>}>{(x) => <><button onClick={() => { x(); setOpen(a); }}><I n="sliders" />Change</button><button onClick={() => { x(); save({ alerts: list.filter((y) => y.id !== a.id) }, 'Removed'); }}><I n="trash" />Remove</button></>}</Pop></div></li>)}</ul>}
      <div><button className="btn main" onClick={() => setOpen('new')}><I n="plus" />Add a place</button></div></section>
    {open && <Dialog title={open === 'new' ? 'Send messages to' : `Change ${open.name || KIND_NAMES[open.kind][0]}`} onClose={() => setOpen(null)}><AlertForm a={open === 'new' ? undefined : open} done={(a) => { put(a); setOpen(null); }} /></Dialog>}
  </Pane>;
}
function AlertForm({ a, done }: { a?: Alert; done: (a: Alert) => void }) {
  const api = useApi(), [kind, setKind] = useState<AlertKind>(a?.kind ?? 'discord'), [url, setUrl] = useState(a?.url ?? ''), [name, setName] = useState(a?.name ?? ''), [events, setEvents] = useState<AlertEvent[]>(a?.events ?? ['added', 'requests', 'problems']);
  const test = useSend(() => api.post('/alerts/test', { kind, url: url.trim() }), () => toast('Sent. Have a look.')), [k, hint, how] = [KIND_NAMES[kind][0], KIND_NAMES[kind][1], KIND_NAMES[kind][2]];
  return <form className="group" onSubmit={(e) => { e.preventDefault(); done({ id: a?.id ?? '', kind, url: url.trim(), name: name.trim(), events }); }}>
    <div className="chips" role="group" aria-label="Where">{(Object.keys(KIND_NAMES) as AlertKind[]).map((x) => <button type="button" key={x} className="chip" aria-pressed={x === kind} onClick={() => setKind(x)}>{KIND_NAMES[x][0]}</button>)}</div>
    <label className="field">{k} address<input className="input" type="url" required value={url} placeholder={hint} onChange={(e) => { setUrl(e.target.value); test.clear(); }} spellCheck={false} /><small>{how}</small></label>
    <label className="field">Name<input className="input" value={name} maxLength={60} placeholder={k} onChange={(e) => setName(e.target.value)} /><small>Only for you, to tell them apart.</small></label>
    <fieldset className="group" style={{ gap: 10, border: 0, padding: 0 }}><legend className="small soft" style={{ marginBottom: 6 }}>What to send</legend>{EVENT_NAMES.map(([e, t, h]) => <label key={e} className="line"><span className="grow"><b>{t}</b><p>{h}</p></span><input type="checkbox" role="switch" className="switch" checked={events.includes(e)} onChange={(x) => setEvents(x.target.checked ? [...events, e] : events.filter((y) => y !== e))} /></label>)}</fieldset>
    {test.error && <p className="err">{test.error}</p>}
    <div className="acts end"><button type="button" className="btn" disabled={!url.trim() || test.busy} onClick={() => test.send()}><I n="bell" />Send a test</button><button className="btn main" disabled={!url.trim()}>Save</button></div>
  </form>;
}
function General() {
  const q = useSettings(), save = useSave(), c = q.data; if (!c) return <Wait q={q} />;
  const lan = c.addresses.lan ?? location.origin;
  const jfPortUrl = c.jellyfinPort ? lan.replace(/:\d+$/, `:${c.jellyfinPort}`) : null;
  return <Pane title="General"><section className="group"><Text label="Server name" value={c.name} maxLength={40} save={(v) => save({ name: v })} hint="Shown when people sign in." /></section><section className="group"><h2>Address at home</h2><p className="soft">Open this on any device on your network, or type it into the Mako app.</p><Copyable text={lan} /></section>
    <section className="group"><h2>At home</h2><Switch title="Show who has an account when signing in" hint="Only on your own network. Turn off to have people type their name." on={c.showNames} set={(v) => save({ showNames: v })} /><Switch title="Everyone can control every TV" hint="In the Mako app, everybody controls the TVs they are signed in on. With this on, that goes for all TVs, for people without an age limit." on={c.shareTvs} set={(v) => save({ shareTvs: v })} /></section>
    {c.jellyfin !== undefined && <section className="group"><h2>Jellyfin apps</h2>
      <Switch title="Let Jellyfin apps connect" hint="Makes this server compatible with Jellyfin clients and third-party apps such as Infuse, Swiftfin, Findroid, Finamp and Symfonium. People can sign in with their Mako name and password or use Jellyfin Quick Connect." on={c.jellyfin} set={(v) => save({ jellyfin: v }, v ? 'Jellyfin bridge turned on' : 'Jellyfin bridge turned off')} />
      {c.jellyfin && <>
        <Text label="Port" inputMode="numeric" value={String(c.jellyfinPort ?? 8096)} save={(v) => { const n = Number(v); if (!Number.isInteger(n) || n < 0 || n > 65535) { toast('Enter a port between 0 and 65535'); return; } void save({ jellyfinPort: n }, 'Saved'); }} hint="Standard Jellyfin port is 8096. Enter 0 to only serve at /jellyfin on Mako's own port." />
        {c.jellyfinError && <p className="err">{c.jellyfinError}</p>}
        {jfPortUrl && !c.jellyfinError && <div className="group" style={{ gap: 6 }}><b className="small">Address on your home network</b><Copyable text={jfPortUrl} /></div>}
        <div className="group" style={{ gap: 6 }}><b className="small">Address on Mako's port</b><Copyable text={`${lan}/jellyfin`} /></div>
        {c.addresses.remote && <div className="group" style={{ gap: 6 }}><b className="small">Away from home</b><Copyable text={`${c.addresses.remote}/jellyfin`} /></div>}
      </>}
    </section>}</Pane>;
}
/** The middle of a photo, made small here: phones take pictures of many megabytes. */
async function square(f: File) {
  const url = URL.createObjectURL(f), img = new Image(); img.src = url;
  try { await img.decode(); } catch { throw new Error('That picture could not be read. Try a JPEG or PNG.'); } finally { URL.revokeObjectURL(url); }
  const s = Math.min(img.naturalWidth, img.naturalHeight), c = Object.assign(document.createElement('canvas'), { width: 512, height: 512 }), x = c.getContext('2d')!;
  x.fillStyle = '#22283a'; x.fillRect(0, 0, 512, 512); x.drawImage(img, (img.naturalWidth - s) / 2, (img.naturalHeight - s) / 2, s, s, 0, 0, 512, 512);
  return c.toDataURL('image/jpeg', 0.9).split(',')[1];
}
/** One tile of a choice, drawn the way it would look. */
const lch = ([l, c]: readonly [number, number, ...unknown[]], h: number) => `oklch(${l} ${h < 0 ? 0 : c} ${h})`;
function Appearance() {
  const { style: s, able, change, reset } = useStyle(), split = useApart(), set = (b: Partial<Style>) => attempt(change(b)), h = s.hue ?? HUE, own = JSON.stringify(s) === JSON.stringify(STYLE);
  if (!able) return <Pane title="Appearance" ><p className="soft">This server is too old to remember how you like Mako to look. Ask its owner to update it.</p></Pane>;
  const swatches = (label: string, list: { v: unknown; color: string; name: string }[], now: unknown, pick: (v: any) => void, more?: React.ReactNode) => <section className="group"><h2>{label}</h2><div className="hues" role="group" aria-label={label}>{list.map((x) => <button key={String(x.v)} style={{ background: x.color }} aria-pressed={now === x.v} aria-label={x.name} title={x.name} onClick={() => pick(x.v)} />)}{more}</div></section>;
  return <Pane title="Appearance" lead="Only for you, and the same on every device you are signed in on.">
    {swatches('Color', [{ v: null, color: `oklch(.6 .13 ${HUE})`, name: 'Mako' }, ...[-1, ...HUES].map((v) => ({ v, color: v < 0 ? 'oklch(.6 0 0)' : `oklch(.6 .13 ${v})`, name: HUE_NAMES[v] }))], s.hue, (hue) => set({ hue }))}
    <section className="group"><h2>Background</h2><div className="looks">{BACK_NAMES.map(([k, name]) => { const c = { ...palette, ...BACKS[k] }; return <button key={k} aria-pressed={s.back === k} onClick={() => set({ back: k })}><span style={{ background: lch(c.bg, h) }}><i style={{ left: '12%', top: '18%', width: '42%', height: '9%', borderRadius: 9, background: 'var(--text)' }} /><i style={{ left: '12%', top: '40%', width: '22%', bottom: '16%', borderRadius: 4, background: lch(c.lift, h) }} /><i style={{ left: '39%', top: '40%', width: '22%', bottom: '16%', borderRadius: 4, background: lch(c.raise, h) }} /><i style={{ left: '66%', top: '40%', width: '22%', bottom: '16%', borderRadius: 4, background: lch(c.raise, h) }} /></span>{name}</button>; })}</div></section>
    <section className="group"><h2>Corners</h2><div className="looks">{CORNER_NAMES.map(([k, name]) => { const r = CORNERS[k]; return <button key={k} aria-pressed={s.corners === k} onClick={() => set({ corners: k })}><span style={{ background: 'var(--raise)' }}><i style={{ left: '14%', top: '18%', width: '30%', bottom: '18%', borderRadius: 8 * r.by, background: 'oklch(1 0 0 / .22)' }} /><i style={{ left: '54%', top: '30%', width: '32%', height: '20%', borderRadius: r.pill, background: 'var(--main)' }} /><i style={{ left: '54%', top: '60%', width: '22%', height: '9%', borderRadius: 9, background: 'oklch(1 0 0 / .22)' }} /></span>{name}</button>; })}</div></section>
    {swatches('Buttons and selection', [{ v: null, color: 'var(--text)', name: 'White' }, ...HUES.map((v) => { const [l, c] = accentOf(v).main; return { v, color: `oklch(${l} ${c} ${v})`, name: HUE_NAMES[v] }; })], s.accent, (accent) => set({ accent }))}
    {swatches('Logo', LOGOS.map((c, i) => ({ v: i ? c : null, color: c, name: LOGO_NAMES[i] })), s.logo, (logo) => set({ logo }), <Own value={s.logo ?? LOGOS[0]} on={!!s.logo && !LOGOS.includes(s.logo)} set={(logo) => set({ logo })} />)}
    <section className="group"><Switch title="Pages take on the color of their artwork" hint="A movie's page leans towards the colors of its picture, and Live TV towards those of the show you are watching." on={s.art} set={(art) => set({ art })} /><Switch title="Color the guide by kind of program" hint="Off, what is on now is a little lighter than what comes later." on={s.guide} set={(guide) => set({ guide })} />{s.guide && <p className="kinds">{GENRES.map(([g, name]) => <span key={g}><i style={{ background: genreHex(g)! }} />{name}</span>)}</p>}</section>
    {split.able && <section className="group"><h2>Browsing</h2><Switch title="Keep libraries separate" hint="Every library gets its own place in Browse and its own row on Home. Off, all your movies are together, and so are all your shows and all your music." on={split.apart} set={(v) => attempt(split.set(v))} /></section>}
    {!own && <div><button className="btn" onClick={() => attempt(reset())}><I n="replay" />Back to Mako's own look</button></div>}
  </Pane>;
}
/** Any color at all. It is sent once the picker is closed or stands still, not for every shade on the way. */
function Own({ value, on, set }: { value: string; on: boolean; set: (c: string) => void }) { const t = useRef<ReturnType<typeof setTimeout>>(undefined); return <label title="Any color" aria-label="Any color" style={on ? { background: value, outline: '3px solid var(--text)', outlineOffset: 2 } : undefined}><input type="color" defaultValue={value} onChange={(e) => { const c = e.target.value; clearTimeout(t.current); t.current = setTimeout(() => set(c), 250); }} /></label>; }
function Profile() {
  const me = useMe().data!, q = useDevices(), api = useApi(), { fresh } = useAct(), [cur, setCur] = useState(''), [pass, setPass] = useState(''), [open, setOpen] = useState(false);
  const edit = (b: Record<string, unknown>) => attempt(api.patch('/me', b).then(() => fresh('me'))), pw = useSend(() => api.patch('/me', { password: pass, current: cur }), () => { toast('Password changed. Other devices are signed out.'); setCur(''); setPass(''); setOpen(false); void fresh('devices'); });
  const { able, face, hue, photo } = useStyle(), file = useRef<HTMLInputElement>(null), [busy, setBusy] = useState(false);
  const take = (f?: File) => { if (!f) return; setBusy(true); attempt(square(f).then(photo).finally(() => setBusy(false))); };
  return <Pane title="Profile"><section className="group" style={{ gap: 18 }}><div className="me-face"><Avatar name={me.name} hue={me.hue} face={me.face} />{able && <div className="acts"><button className="btn" disabled={busy} onClick={() => file.current?.click()}><I n="image" />{busy ? 'Uploading' : me.face?.startsWith('photo:') ? 'Another photo' : 'Upload a photo'}</button>{me.face?.startsWith('photo:') && <button className="btn quiet" onClick={() => attempt(face(''))}>Remove photo</button>}<input ref={file} type="file" accept="image/*" hidden onChange={(e) => { take(e.target.files?.[0]); e.target.value = ''; }} /></div>}</div>
      {able && <div className="drawings" role="group" aria-label="Picture">{['', ...Object.keys(faces)].map((f) => <button key={f} aria-pressed={(me.face ?? '') === f} aria-label={f || 'First letters of your name'} title={f ? f[0].toUpperCase() + f.slice(1) : 'First letters'} onClick={() => attempt(face(f))}><Avatar name={me.name} hue={me.hue} face={f} /></button>)}</div>}
      <div className="hues" role="group" aria-label="Color">{HUES.map((h) => <button key={h} style={{ background: avatar(h).back }} aria-pressed={me.hue === h} aria-label={HUE_NAMES[h]} title={HUE_NAMES[h]} onClick={() => attempt(hue(h))} />)}</div><Text label="Name" value={me.name} maxLength={30} save={(v) => edit({ name: v })} /><div><button className="btn" onClick={() => setOpen(true)}><I n="key" />Change password</button></div></section>
    <section className="group"><h2>Signed-in devices</h2>{q.data && <ul className="list">{q.data.devices.map((d) => <li key={d.id} className="line"><I n={d.platform === 'tv' ? 'tv' : d.platform === 'web' ? 'globe' : d.platform === 'desktop' ? 'desktop' : 'phone'} /><div className="grow"><b>{d.device}</b><p>{d.id === q.data.current ? 'This device' : `${ago(d.seen)} · ${d.ip}`}</p></div>{d.id !== q.data.current && <button className="btn quiet" onClick={() => attempt(api.delete(`/devices/${d.id}`).then(() => fresh('devices')))}>Sign out</button>}</li>)}</ul>}</section>
    {open && <Dialog title="Change password" onClose={() => setOpen(false)}><form style={{ display: 'grid', gap: 16 }} onSubmit={(e) => { e.preventDefault(); pw.send(); }}><Field label="Current password" type="password" autoComplete="current-password" value={cur} onChange={(e) => setCur(e.target.value)} required /><Field label="New password" type="password" autoComplete="new-password" minLength={8} value={pass} onChange={(e) => setPass(e.target.value)} required />{pw.error && <p className="err">{pw.error}</p>}<div className="acts end"><button className="btn main" disabled={pw.busy}>Change password</button></div></form></Dialog>}
  </Pane>;
}
function LinkTv() {
  const api = useApi(), { fresh } = useAct(), me = useMe().data!, server = useServer().data, [code, setCode] = useState(''), go = useSend(() => api.post<{ device: string }>('/link/approve', { code }), (r) => { toast(`${r.device ?? 'The TV'} is signed in`); setCode(''); void fresh('devices'); });
  return <Pane title="Sign in a TV" lead={`Enter the six digits shown by Mako or Jellyfin Quick Connect on your TV. It will be signed in to ${server?.name ?? 'this server'} as ${me.name}. If your Roku shows no code, sign in there with your name and password.`}><form style={{ display: 'grid', gap: 16, maxWidth: 340 }} onSubmit={(e) => { e.preventDefault(); go.send(); }}><input className="input digits" value={code} onChange={(e) => setCode(e.target.value.replace(/\D/g, '').slice(0, 6))} inputMode="numeric" autoComplete="one-time-code" aria-label="Six digit code" placeholder="000000" autoFocus />{go.error && <p className="err" role="alert">{go.error}</p>}<button className="btn main" style={{ height: 46 }} disabled={code.length < 6 || go.busy}>Sign in the TV</button></form></Pane>;
}
