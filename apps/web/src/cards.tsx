import { memo, useEffect, useLayoutEffect, useRef, useState, useSyncExternalStore, type MouseEvent } from 'react';
import { Link, useNavigate } from 'react-router';
import { useQueryClient } from '@tanstack/react-query';
import { episodeCode, initials, plural, useAct, useApi, useMe, usePlaylists, useSend, type Card, type Person } from '@mako/core';
import { Art, attempt, Bar, Dialog, I, Img, Rail, Spinner, toast } from './ui.tsx';

export const POSTERS = 'clamp(116px, 11.4vw, 178px)';
export const watchPath = (c: Card) => (c.kind === 'movie' ? `/watch/movie/${c.id}` : c.episode ? `/watch/episode/${c.episode.id}` : `/title/${c.id}`);

/* The menu of a card. There is one for the whole page, so that thousands of posters stay light. */
interface Asked { c: Card; x: number; y: number; /** From Continue watching, so it can be taken out of there */ going?: boolean }
let asked: Asked | null = null; const ears = new Set<() => void>();
const ask = (a: Asked | null) => { asked = a; ears.forEach((f) => f()); };
export const opens = (c: Card, going?: boolean) => (e: MouseEvent) => { e.preventDefault(); e.stopPropagation(); const b = e.currentTarget.tagName === 'BUTTON' && e.currentTarget.getBoundingClientRect(); ask({ c, going, ...(b ? { x: b.left, y: b.bottom + 6 } : { x: e.clientX, y: e.clientY }) }); };
const More = ({ c, going }: { c: Card; going?: boolean }) => <button className="card-more" aria-label={`Options for ${c.title}`} title="Options" aria-haspopup="menu" onClick={opens(c, going)}><I n="more" /></button>;

/** Has a title's page ready by the time somebody clicks on it. Set by the menu below, so the cards themselves need nothing. */
let fetchAhead: ((id: number) => void) | null = null, soon: ReturnType<typeof setTimeout> | undefined;
/** The options button only exists once somebody comes near: a big library has thousands of cards. */
function useNear(id?: number) {
  const [near, set] = useState(false);
  return [near, { onPointerEnter: () => { set(true); clearTimeout(soon); if (id) soon = setTimeout(() => fetchAhead?.(id), 90); }, onPointerLeave: () => clearTimeout(soon), onFocus: () => set(true) }] as const;
}
export const PosterCard = memo(function PosterCard({ c, note }: { c: Card; note?: string }) {
  const t = c.together, [near, come] = useNear(c.id);
  return <><Link className="card" to={t ? `/watch/${t.kind}/${t.id}?with=${t.code}` : `/title/${c.id}`} aria-label={t ? `Watch ${c.title} with ${t.who.join(' and ')}` : undefined} onContextMenu={opens(c)} {...come}>
    <Art title={c.title} src={c.poster}>{c.watched ? <span className="badge seen" title="Watched"><I n="check" /></span> : c.kind === 'show' && c.left > 0 ? <span className="badge" title={`${c.left} to watch`}>{c.left}</span> : null}{c.progress ? <Bar at={c.progress} /> : null}</Art>
    <b className="cut">{c.title}</b><small className="cut">{t ? `With ${t.who.join(', ')}` : note ?? c.note ?? c.year ?? '\u00a0'}</small>
  </Link>{near && <More c={c} />}</>;
});
/** A wide card for something that is being watched. */
export function GoingCard({ c, sub }: { c: Card; sub: React.ReactNode }) {
  const [near, come] = useNear();
  return <><Link className="card" to={watchPath(c)} onContextMenu={opens(c, true)} {...come}>
    <Art title={c.title} src={c.episode?.still ?? c.backdrop} wide w={560}><span className="hover-play"><I n="play" /></span>{c.progress ? <Bar at={c.progress} /> : null}</Art>
    <b className="cut">{c.title}</b><small className="cut">{sub}</small>
  </Link>{near && <More c={c} going />}</>;
}
export function CardMenu() {
  const a = useSyncExternalStore((f) => { ears.add(f); return () => { ears.delete(f); }; }, () => asked), box = useRef<HTMLDivElement>(null), act = useAct(), go = useNavigate(), me = useMe().data!, [put, setPut] = useState<Card | null>(null), qc = useQueryClient(), api = useApi();
  useEffect(() => { fetchAhead = (id) => void qc.prefetchQuery({ queryKey: [api.key, 'title', id], queryFn: () => api.get(`/titles/${id}`), staleTime: 20_000 }); return () => { fetchAhead = null; }; }, [qc, api]);
  useLayoutEffect(() => {
    const m = box.current; if (!a || !m) return; m.showPopover?.(); const from = document.activeElement as HTMLElement | null;
    const w = m.offsetWidth, h = m.offsetHeight; m.style.left = `${Math.max(8, Math.min(a.x, innerWidth - w - 8))}px`; m.style.top = `${a.y + h > innerHeight - 8 ? Math.max(8, a.y - h - 12) : a.y}px`;
    m.querySelector<HTMLElement>('a, button')?.focus({ preventScroll: true }); return () => from?.focus?.({ preventScroll: true });
  }, [a]);
  useEffect(() => {
    if (!a) return; const shut = () => ask(null), down = (e: Event) => { if (!box.current?.contains(e.target as Node)) shut(); };
    const key = (e: KeyboardEvent) => { const n = { ArrowDown: 1, ArrowUp: -1 }[e.key]; if (e.key === 'Escape' || e.key === 'Tab') { e.preventDefault(); e.stopPropagation(); shut(); } else if (n) { e.preventDefault(); const l = [...box.current!.querySelectorAll<HTMLElement>('a, button')]; l[(l.indexOf(document.activeElement as HTMLElement) + n + l.length) % l.length].focus(); } };
    document.addEventListener('pointerdown', down); document.addEventListener('keydown', key, true); addEventListener('scroll', shut, { passive: true, capture: true }); addEventListener('resize', shut); return () => { document.removeEventListener('pointerdown', down); document.removeEventListener('keydown', key, true); removeEventListener('scroll', shut, true); removeEventListener('resize', shut); };
  }, [a]);
  const c = a?.c, done = (f: () => void) => () => { ask(null); f(); }, movie = c?.kind === 'movie';
  return <>{a && c && <div className="pop" role="menu" popover="manual" ref={box} style={{ minWidth: 240 }}><h3 className="cut" style={{ maxWidth: 260 }}>{c.title}</h3>
    {(movie || c.episode) && <Link role="menuitem" to={watchPath(c)} onClick={() => ask(null)}><I n="play" />{c.progress ? 'Resume' : c.episode ? `Play ${episodeCode(c.episode)}` : 'Play'}</Link>}
    <Link role="menuitem" to={`/title/${c.id}`} onClick={() => ask(null)}><I n={movie ? 'film' : 'shows'} />{movie ? 'Details' : 'All episodes'}</Link>
    {!movie && me.findsSubs !== undefined && <button role="menuitem" onClick={done(() => attempt(act.shuffle(`t${c.id}`).then((p) => go(p))))}><I n="shuffle" />Shuffle episodes</button>}
    <button role="menuitem" onClick={done(() => attempt(act.watched(movie ? 'movie' : 'show', c.id, !c.watched), c.watched ? 'Marked as not watched' : 'Marked as watched'))}><I n="check" />{c.watched ? 'Mark as not watched' : 'Mark as watched'}</button>
    <button role="menuitem" onClick={done(() => attempt(act.listed(c.id, true), 'Added to your list'))}><I n="heart" />Add to my list</button>
    {me.findsSubs !== undefined && <button role="menuitem" onClick={done(() => setPut(c))}><I n="queue" />Add to a playlist</button>}
    {a.going && me.findsSubs !== undefined && <button role="menuitem" onClick={done(() => attempt(act.pass(c.id), 'Removed. It comes back when you play it again.'))}><I n="close" />Remove from this row</button>}
  </div>}{put && <PutIn kind={put.kind} id={put.id} name={put.title} onClose={() => setPut(null)} />}</>;
}

/** Puts a film, an episode, a season or a whole show in a playlist, or in a new one. */
export function PutIn({ kind, id, season, name, onClose }: { kind: 'movie' | 'episode' | 'show'; id: number; season?: number; name: string; onClose: () => void }) {
  const q = usePlaylists({ kind, id }), act = useAct(), [text, setText] = useState(''), mine = q.data?.filter((p) => p.mine) ?? [];
  const said = (n: number, to: string) => { toast(n ? `${kind === 'show' ? plural(n, 'episode') : name} added to ${to}` : `Already in ${to}`); onClose(); };
  const put = useSend((p: { id: number; name: string }) => act.putIn(p.id, kind, id, season).then((n) => said(n, p.name)));
  const make = useSend(async () => { const n = text.trim(), p = await act.makePlaylist(n); said(await act.putIn(p, kind, id, season), n); });
  return <Dialog title="Add to a playlist" onClose={onClose}>
    {!q.data ? <div className="center" style={{ minHeight: 90 }}><Spinner /></div> : mine.length > 0 && <ul className="pick-list">{mine.map((p) => <li key={p.id}><button disabled={put.busy} onClick={() => put.send(p)}><Mosaic art={p.art} /><span className="grow"><b className="cut">{p.name}</b><small>{p.count ? plural(p.count, 'video') : 'Empty'}</small></span><I n={p.holds ? 'check' : 'plus'} /></button></li>)}</ul>}
    <form className="acts" style={{ flexWrap: 'nowrap' }} onSubmit={(e) => { e.preventDefault(); if (text.trim()) make.send(); }}><input className="input" placeholder="New playlist" aria-label="Name of a new playlist" maxLength={80} value={text} onChange={(e) => setText(e.target.value)} autoFocus={!!q.data && !mine.length} /><button className="btn main" style={{ height: 44 }} disabled={!text.trim() || make.busy}>Create</button></form>
    {(put.error || make.error) && <p className="err" role="alert">{put.error || make.error}</p>}
  </Dialog>;
}
/** What a playlist looks like: four of its posters, or one. */
export const Mosaic = ({ art, big }: { art: string[]; big?: boolean }) => <span className={big ? 'mosaic big' : 'mosaic'} data-n={art.length > 3 ? 4 : art.length ? 1 : 0}>{art.length ? art.slice(0, art.length > 3 ? 4 : 1).map((a) => <Img key={a} src={a} w={big ? 400 : 120} />) : <I n="queue" />}</span>;

/** Actors and makers. Each leads to what else they are in, where the server knows that. */
export function CastRail({ people, open }: { people: Person[]; open: boolean }) {
  const face = (p: Person) => <><span className="face">{p.image ? <Img src={p.image} w={200} /> : initials(p.name)}</span><b>{p.name}</b><small>{p.role}</small></>;
  return <Rail title="Cast and crew" width="clamp(92px, 9vw, 128px)" mid="40%">{people.map((p, i) => <li key={i}>{open ? <Link className="person" to={`/person/${encodeURIComponent(p.name)}`}>{face(p)}</Link> : <span className="person">{face(p)}</span>}</li>)}</Rail>;
}
