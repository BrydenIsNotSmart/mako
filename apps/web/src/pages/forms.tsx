import { useEffect, useState } from 'react';
import { useQuery } from '@tanstack/react-query';
import { query, useAct, useApi, useGet, useSend, type Folder, type Library, type LibraryKind } from '@mako/core';
import { Dialog, Field, I, toast } from '../ui.tsx';

export function FolderPicker({ start, onPick, onClose }: { start?: string; onPick: (p: string) => void; onClose: () => void }) {
  const api = useApi(), [path, setPath] = useState(start ?? ''), [typed, setTyped] = useState(start ?? '');
  const f = useQuery({ queryKey: ['', 'folders', path], queryFn: () => api.get<Folder>(`/folders${query({ path })}`), placeholderData: (x) => x, retry: false }), d = f.data;
  useEffect(() => { if (d) setTyped(d.path); }, [d?.path]);
  const into = (name: string) => setPath(`${d!.path.replace(/\/$/, '')}/${name}`);
  return <Dialog title="Choose a folder" onClose={onClose}>
    <p className="soft" style={{ marginTop: -8 }}>These are the folders on the computer that runs Mako.</p>
    <form onSubmit={(e) => { e.preventDefault(); setPath(typed.trim()); }}><input className="input" value={typed} onChange={(e) => setTyped(e.target.value)} aria-label="Folder path" spellCheck={false} /></form>
    {f.error && <p className="err">{f.error.message}</p>}
    <div className="folders">{d?.parent && <button onClick={() => setPath(d.parent!)}><I n="up" />Up one level</button>}{d?.dirs.map((n) => <button key={n} onClick={() => into(n)}><I n="folder" />{n}</button>)}{d && !d.dirs.length && <p className="soft" style={{ padding: 10 }}>No folders inside this one.</p>}</div>
    <div className="acts end"><button className="btn main" disabled={!d || !!f.error} onClick={() => { onPick(d!.path); onClose(); }}>Use this folder</button></div>
  </Dialog>;
}
const KINDS = [['movie', 'Movies', 'One file or folder per movie'], ['show', 'TV shows', 'A folder per show, with seasons inside'], ['mixed', 'Movies and shows', 'Both in the same folder. Mako tells them apart'], ['music', 'Music', 'A folder per artist or album']] as const;
export function LibraryForm({ edit, ads: can, done }: { edit?: Library; /** The server can look for commercials */ ads?: boolean; done: () => void }) {
  const api = useApi(), { fresh } = useAct(), [kind, setKind] = useState<LibraryKind>(edit?.kind ?? 'movie'), [name, setName] = useState(edit?.name ?? ''), [paths, setPaths] = useState<string[]>(edit?.paths ?? []), [pick, setPick] = useState(false), [ads, setAds] = useState(!!edit?.ads), std = { movie: 'Movies', show: 'TV shows', mixed: 'Movies and shows', music: 'Music' }[kind];
  // One that is there can take the other kind as well. It goes back only while there is nothing of that kind in it.
  const was = edit?.kind, kinds = KINDS.filter(([k]) => !was || k === was || (was === 'mixed' ? (k === 'movie' && !edit.shows) || (k === 'show' && edit.shows === edit.titles) : k === 'mixed' && was !== 'music'));
  const save = useSend(() => { const b = { name: name.trim() || std, kind, paths, ads: can && kind !== 'music' ? ads : undefined }; return edit ? api.patch(`/libraries/${edit.id}`, b) : api.post('/libraries', b); }, () => { void fresh('libraries', 'home', 'titles', 'status', 'music', 'me'); done(); });
  return <><form style={{ display: 'grid', gap: 16 }} onSubmit={(e) => { e.preventDefault(); save.send(); }}>
    {kinds.length > 1 && <div className="choice">{kinds.map(([k, n, d]) => <button key={k} type="button" aria-pressed={kind === k} onClick={() => setKind(k)}><b>{n}</b><small>{d}</small></button>)}</div>}
    <div className="field"><span>Folders</span>{paths.map((p) => <div key={p} className="path"><span className="grow" style={{ fontWeight: 400 }}>{p}</span><button type="button" className="icon-btn" aria-label={`Remove ${p}`} onClick={() => setPaths(paths.filter((x) => x !== p))}><I n="close" /></button></div>)}<div><button type="button" className="btn" onClick={() => setPick(true)}><I n="folder" />{paths.length ? 'Add another folder' : 'Choose a folder'}</button></div></div>
    <Field label="Name" value={name} placeholder={std} onChange={(e) => setName(e.target.value)} maxLength={40} />
    {can && kind !== 'music' && <label className="line"><span className="grow"><b>Find commercials</b><p>For shows and movies recorded from TV. Mako looks through each file once, in the background, and players offer to skip what it finds. It is a guess, so leave this off for discs and downloads. Your files are not changed.</p></span><input type="checkbox" role="switch" className="switch" checked={ads} onChange={(e) => setAds(e.target.checked)} /></label>}
    {save.error && <p className="err" role="alert">{save.error}</p>}
    <div className="acts end"><button className="btn main" disabled={!paths.length || save.busy}>{edit ? 'Save' : 'Add library'}</button></div>
    </form>{pick && <FolderPicker start={paths.at(-1)} onPick={(p) => setPaths([...new Set([...paths, p])])} onClose={() => setPick(false)} />}</>;
}
/** Dispatcharr knows more than one stream for many channels, but its playlist only has the first. */
export function BackupsForm({ id, on, done }: { id: number; /** There is a key already */ on: boolean; done: () => void }) {
  const api = useApi(), { fresh } = useAct(), [key, setKey] = useState('');
  const save = useSend(async (k: string) => ({ k, ...await api.patch<{ channels: number }>(`/live/sources/${id}`, { key: k }) }), ({ k, ...r }) => { void fresh('sources'); toast(!k ? 'Backups are off' : r.channels ? `${r.channels.toLocaleString()} ${r.channels === 1 ? 'channel has' : 'channels have'} a backup` : 'Connected, but no channel has a second stream'); done(); });
  return <form style={{ display: 'grid', gap: 16 }} onSubmit={(e) => { e.preventDefault(); save.send(key); }}>
    <p className="soft">When a channel does not answer, Mako can go on with the other streams it has in Dispatcharr, in the same order. For that it needs an API key.</p>
    <Field label="API key" type="password" value={key} onChange={(e) => setKey(e.target.value)} autoComplete="new-password" spellCheck={false} required placeholder={on ? 'Saved. Enter another to replace it' : undefined} hint="In Dispatcharr, open your own user and generate one there. It has to be an admin." />
    {save.error && <p className="err" role="alert">{save.error}</p>}
    <div className="acts end">{on && <button type="button" className="btn" disabled={save.busy} onClick={() => save.send('')}>Turn off</button>}<button className="btn main" disabled={!key.trim() || save.busy}>{save.busy ? 'Connecting' : 'Connect'}</button></div>
  </form>;
}
type SourceKind = '' | 'xtream' | 'hdhomerun' | 'file';
export function SourceForm({ done }: { done: () => void }) {
  const api = useApi(), { fresh } = useAct(), [kind, setKind] = useState<SourceKind>(''), [f, setF] = useState({ url: '', username: '', password: '', name: '' }), [file, setFile] = useState<File | null>(null);
  const on = (k: keyof typeof f) => ({ value: f[k], onChange: (e: React.ChangeEvent<HTMLInputElement>) => setF({ ...f, [k]: e.target.value }) });
  // Guides are often packed.
  const read = async (x: File) => { const b = new Uint8Array(await x.slice(0, 2).arrayBuffer()); return new Response(b[0] === 0x1f && b[1] === 0x8b ? x.stream().pipeThrough(new DecompressionStream('gzip')) : x).text(); };
  const save = useSend(async () => api.post('/live/sources', { kind: kind === 'file' ? '' : kind, name: f.name, url: f.url, username: f.username || undefined, password: f.password || undefined, text: kind === 'file' ? await read(file!) : undefined }), () => { void fresh('sources', 'me', 'lineup'); toast('Connecting. Large lists can take a minute.'); done(); });
  return <form style={{ display: 'grid', gap: 16 }} onSubmit={(e) => { e.preventDefault(); save.send(); }}>
    <div className="choice">{([['', 'Playlist or guide link', 'M3U or XMLTV address'], ['xtream', 'Xtream account', 'Server, username, password'], ['hdhomerun', 'HDHomeRun', 'An antenna tuner at home'], ['file', 'File', 'M3U or XMLTV from this device']] as const).map(([k, n, d]) => <button key={k} type="button" aria-pressed={kind === k} onClick={() => setKind(k)}><b>{n}</b><small>{d}</small></button>)}</div>
    {kind === 'file' ? <label className="field">File<input type="file" accept=".m3u,.m3u8,.xml,.xmltv,.gz,text/*" className="input" style={{ paddingTop: 9 }} onChange={(e) => setFile(e.target.files?.[0] ?? null)} /></label>
      : <Field label={kind === 'hdhomerun' ? 'Tuner address' : kind === 'xtream' ? 'Server address' : 'Link'} required placeholder={kind === 'hdhomerun' ? '192.168.1.50' : kind === 'xtream' ? 'http://provider.example:8080' : 'http://…/playlist.m3u'} hint={kind === '' ? 'If the playlist names its own guide, Mako adds that too.' : undefined} spellCheck={false} {...on('url')} />}
    {kind === 'xtream' && <div className="split"><Field label="Username" required autoComplete="off" {...on('username')} /><Field label="Password" type="password" autoComplete="new-password" {...on('password')} /></div>}
    <Field label="Name (optional)" {...on('name')} maxLength={40} />
    {save.error && <p className="err" role="alert">{save.error}</p>}
    <div className="acts end"><button className="btn main" disabled={save.busy || (kind === 'file' && !file)}>{save.busy ? 'Connecting' : 'Connect'}</button></div>
  </form>;
}
export function TmdbForm({ done, label = 'Save key' }: { done?: () => void; label?: string }) {
  const api = useApi(), { fresh } = useAct(), [key, setKey] = useState(''), save = useSend(() => api.patch('/settings', { tmdbKey: key }), () => { void fresh('settings', 'libraries'); toast('Details and artwork are on their way'); setKey(''); done?.(); });
  return <form style={{ display: 'grid', gap: 14 }} onSubmit={(e) => { e.preventDefault(); save.send(); }}>
    <Field label="TMDB key" value={key} onChange={(e) => setKey(e.target.value)} spellCheck={false} autoComplete="off" hint={<>Free for personal use. Create an account at <a href="https://www.themoviedb.org/settings/api" target="_blank" rel="noreferrer" style={{ textDecoration: 'underline', color: 'var(--text)' }}>themoviedb.org</a> and copy the API key or the read access token.</>} />
    {save.error && <p className="err" role="alert">{save.error}</p>}<div className="acts"><button className="btn main" disabled={!key.trim() || save.busy}>{save.busy ? 'Checking' : label}</button></div>
  </form>;
}
/** Connects Radarr or Sonarr. When one runs next to Mako, its address is filled in already. */
export function ArrForm({ name, title, what, url, done, cancel }: { name: 'radarr' | 'sonarr' | 'lidarr'; title: string; what: string; url: string; done: () => void; cancel?: () => void }) {
  const api = useApi(), [f, setF] = useState({ url, key: '' }), near = useGet<Record<string, string | null>>(['nearby'], url ? null : '/apps/find', { stale: 60_000 }).data?.[name];
  useEffect(() => { if (near) setF((x) => (x.url ? x : { ...x, url: near })); }, [near]);
  const save = useSend(() => api.post(`/apps/${name}`, { url: f.url, key: f.key || undefined }), () => { toast(`${title} is connected`); done(); });
  return <form style={{ display: 'grid', gap: 14 }} onSubmit={(e) => { e.preventDefault(); save.send(); }}>
    <p className="soft">{near && f.url === near ? `${title} is running next to Mako. Only its API key is missing.` : `Finds and downloads ${what} that people request.`}</p>
    <div className="split"><Field label="Address" value={f.url} onChange={(e) => setF({ ...f, url: e.target.value })} placeholder={`http://192.168.1.20:${{ radarr: 7878, sonarr: 8989, lidarr: 8686 }[name]}`} spellCheck={false} autoComplete="off" required /><Field label="API key" type="password" value={f.key} onChange={(e) => setF({ ...f, key: e.target.value })} autoComplete="new-password" required={!url || f.url !== url} hint={`In ${title} under Settings, General.`} /></div>
    {save.error && <p className="err" role="alert">{save.error}</p>}<div className="acts"><button className="btn main" disabled={save.busy}>{save.busy ? 'Connecting' : `Connect ${title}`}</button>{cancel && <button type="button" className="btn quiet" onClick={cancel}>Cancel</button>}</div>
  </form>;
}
