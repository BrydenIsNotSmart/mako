import { useRef, useState } from 'react';
import { bytes, useAct, useArtChoice, useSend, type ArtChoice, type Title } from '@mako/core';
import { Dialog, Field, I, Img, Spinner, toast } from '../ui.tsx';

const FIELDS = ['title', 'sort', 'year', 'certificate', 'tagline', 'overview', 'genres'] as const;
type Key = (typeof FIELDS)[number];
const NAMES: Record<Key | 'poster' | 'backdrop' | 'logo', string> = { title: 'title', sort: 'sort name', year: 'year', certificate: 'age rating', tagline: 'tagline', overview: 'description', genres: 'genres', poster: 'poster', backdrop: 'background', logo: 'logo' };
const TABS = [['words', 'Details'], ['poster', 'Poster'], ['backdrop', 'Background'], ['logo', 'Logo']] as const;

/** The owner's own details and pictures. Mako keeps them, also when it looks a title up again. */
export function EditTitle({ t, onClose }: { t: Title; onClose: () => void }) {
  const q = useArtChoice(t.id), d = q.data, [tab, setTab] = useState<(typeof TABS)[number][0]>('words');
  return <Dialog title={`Edit ${t.title}`} className="edit" onClose={onClose}>
    <div className="chips" role="tablist">{TABS.map(([k, n]) => <button key={k} className="chip" role="tab" aria-selected={k === tab} aria-pressed={k === tab} onClick={() => setTab(k)}>{n}</button>)}</div>
    {q.error ? <p className="err">{q.error.message}</p> : !d ? <div className="center" style={{ minHeight: 260 }}><Spinner /></div> : tab === 'words' ? <Words t={t} d={d} onClose={onClose} /> : <Pictures key={tab} t={t} d={d} what={tab} />}
  </Dialog>;
}
function Words({ t, d, onClose }: { t: Title; d: ArtChoice; onClose: () => void }) {
  const act = useAct(), was: Record<Key, string> = { title: t.title, sort: d.sort, year: t.year ? String(t.year) : '', certificate: t.certificate ?? '', tagline: t.tagline ?? '', overview: t.overview ?? '', genres: t.genres.join(', ') };
  const [v, set] = useState(was), changed = FIELDS.filter((k) => v[k].trim() !== was[k]), edited = FIELDS.filter((k) => d.edited.includes(k));
  const save = useSend(() => act.editTitle(t.id, Object.fromEntries(changed.map((k) => [k, k === 'year' ? (v.year.trim() ? Number(v.year) : null) : k === 'genres' ? v.genres.split(',').map((g) => g.trim()).filter(Boolean) : v[k].trim()]))), () => { toast('Saved'); onClose(); });
  const back = useSend(() => act.editTitle(t.id, Object.fromEntries(edited.map((k) => [k, null]))), () => { toast('Back to what was found'); onClose(); });
  const f = (k: Key, label: string, hint?: string, more: object = {}) => <Field label={label} value={v[k]} hint={hint} onChange={(e) => set({ ...v, [k]: e.target.value })} {...more} />;
  return <form style={{ display: 'grid', gap: 16 }} onSubmit={(e) => { e.preventDefault(); if (changed.length) save.send(); else onClose(); }}>
    <div className="split">{f('title', 'Title', undefined, { required: true, maxLength: 300 })}{f('sort', 'Sort as', undefined, { maxLength: 300 })}</div>
    <div className="split">{f('year', 'Year', undefined, { inputMode: 'numeric', pattern: '[0-9]{4}', title: 'Four digits, like 1999', maxLength: 4 })}{f('certificate', 'Age rating', undefined, { maxLength: 20, placeholder: 'PG-13' })}</div>
    {f('genres', 'Genres', 'With a comma between them.')}{f('tagline', 'Tagline', undefined, { maxLength: 300 })}
    <label className="field">Description<textarea className="input" rows={5} maxLength={5000} value={v.overview} onChange={(e) => set({ ...v, overview: e.target.value })} /></label>
    {edited.length > 0 && <p className="soft small">Changed by hand: {edited.map((k) => NAMES[k]).join(', ')}. <button type="button" className="link" disabled={back.busy} onClick={() => back.send()}>{back.busy ? 'Looking it up again' : 'Go back to what was found'}</button></p>}
    {(save.error || back.error) && <p className="err" role="alert">{save.error || back.error}</p>}
    <div className="acts end"><button type="button" className="btn" onClick={onClose}>Cancel</button><button className="btn main" disabled={save.busy || !changed.length}>{save.busy ? 'Saving' : 'Save'}</button></div>
  </form>;
}
const MOST = 12_000_000;
function Pictures({ t, d, what }: { t: Title; d: ArtChoice; what: 'poster' | 'backdrop' | 'logo' }) {
  const act = useAct(), file = useRef<HTMLInputElement>(null), now = t[what], put = useSend((b: Record<string, unknown>) => act.editTitle(t.id, b), () => toast('Saved')), list = d[what];
  const take = (f?: File) => { if (!f) return; if (f.size > MOST) { toast(`That picture is ${bytes(f.size)}. The most is ${bytes(MOST)}.`); return; } const r = new FileReader(); r.onload = () => put.send({ upload: { what, picture: String(r.result).split(',')[1] } }); r.readAsDataURL(f); };
  const all = now && !list.some((x) => x.src === now) ? [{ src: now, small: now }, ...list] : list;
  return <><div className="acts"><button className="btn" disabled={put.busy} onClick={() => file.current?.click()}><I n="image" />{put.busy ? 'Saving' : 'Upload a picture'}</button>{d.edited.includes(what) && <button className="btn quiet" disabled={put.busy} onClick={() => put.send({ [what]: null })}>Go back to what was found</button>}{what === 'logo' && now && <button className="btn quiet" disabled={put.busy} onClick={() => put.send({ logo: '' })}>Show the title in letters</button>}<input ref={file} type="file" accept="image/*" hidden onChange={(e) => { take(e.target.files?.[0]); e.target.value = ''; }} /></div>
    {put.error && <p className="err" role="alert">{put.error}</p>}
    {all.length ? <ul className={`pictures ${what}`}>{all.map((x) => <li key={x.src}><button aria-pressed={x.src === now} aria-label={x.src === now ? `The ${NAMES[what]} it has` : `Use this ${NAMES[what]}`} disabled={put.busy} onClick={() => x.src !== now && put.send({ [what]: x.src })}><Img src={x.small} w={what === 'backdrop' ? 400 : 200} />{x.src === now && <span className="badge"><I n="check" /></span>}</button></li>)}</ul> : <p className="soft">There are no others to choose from. You can upload one of your own.</p>}</>;
}
