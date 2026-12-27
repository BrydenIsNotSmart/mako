import { useEffect, useRef, useState } from 'react';
import { Link, useNavigate, useParams } from 'react-router';
import { hueOf, nextLine, plural, span, useAct, usePlaylist, usePlaylists, useSend, type PlaylistPage, type QueueItem } from '@mako/core';
import { Mosaic } from '../cards.tsx';
import { Art, attempt, Bar, Bones, Confirm, Dialog, Empty, Field, I, Pop, Problem, useHue, useTitleTag } from '../ui.tsx';

const told = (p: { count: number; minutes: number }) => (p.count ? `${plural(p.count, 'video')} · ${span(p.minutes * 60)}` : 'Empty');
export function PlaylistsPage() {
  const q = usePlaylists(), [make, setMake] = useState(false), act = useAct(), go = useNavigate(); useTitleTag('Playlists');
  if (q.error) return <Problem error={q.error} retry={() => void q.refetch()} />;
  if (!q.data) return <Bones of="grid" />;
  const mine = q.data.filter((p) => p.mine), rest = q.data.filter((p) => !p.mine);
  const grid = (l: typeof mine) => <ul className="grid lists">{l.map((p) => <li key={p.id}><Link className="card" to={`/playlist/${p.id}`}><span className="art"><Mosaic art={p.art} big /></span><b className="cut">{p.name}</b><small className="cut">{p.mine ? told(p) : `${p.by} · ${told(p)}`}</small></Link></li>)}</ul>;
  return <>
    <div className="tools"><h1>Playlists</h1><span className="grow" />{q.data.length > 0 && <button className="btn" onClick={() => setMake(true)}><I n="plus" />New playlist</button>}</div>
    {mine.length > 0 ? grid(mine) : <Empty title={rest.length ? 'You have no playlists yet' : 'No playlists yet'}><p>Put films and episodes together in any order: a movie marathon, the good episodes, something for the kids. They play one after the other.</p><button className="btn main" onClick={() => setMake(true)}><I n="plus" />New playlist</button></Empty>}
    {rest.length > 0 && <section className="row-sec"><header><h2>Shared with you</h2></header>{grid(rest)}</section>}
    {make && <Named title="New playlist" yes="Create" onClose={() => setMake(false)} run={async (name) => { go(`/playlist/${await act.makePlaylist(name)}`); }} />}
  </>;
}
function Named({ title, start = '', yes, run, onClose }: { title: string; start?: string; yes: string; run: (name: string) => Promise<unknown>; onClose: () => void }) {
  const [v, set] = useState(start), s = useSend(() => run(v.trim()), onClose);
  return <Dialog title={title} onClose={onClose}><form style={{ display: 'grid', gap: 16 }} onSubmit={(e) => { e.preventDefault(); if (v.trim()) s.send(); }}><Field label="Name" value={v} maxLength={80} autoFocus onChange={(e) => set(e.target.value)} />{s.error && <p className="err" role="alert">{s.error}</p>}<div className="acts end"><button type="button" className="btn" onClick={onClose}>Cancel</button><button className="btn main" disabled={!v.trim() || s.busy}>{yes}</button></div></form></Dialog>;
}

export function PlaylistPageView() {
  const id = Number(useParams().id), q = usePlaylist(id), p = q.data; useHue(p ? hueOf(p.name) : null); useTitleTag(p?.name);
  if (q.error) return <Problem error={q.error} retry={() => void q.refetch()} />;
  return p ? <Whole key={id} p={p} /> : <Bones of="list" />;
}
function Whole({ p }: { p: PlaylistPage }) {
  const act = useAct(), go = useNavigate(), [name, setName] = useState(false), [drop, setDrop] = useState(false), n = p.next, begun = p.items.some((x) => x.watched || x.progress);
  const art = [...new Set(p.items.flatMap((x) => x.poster ?? []))], play = (seed: boolean) => attempt(act.shuffle(`p${p.id}`, !seed).then((to) => go(seed ? to : `${to}&from=0`)));
  return <div className="narrow">
    <section className="list-head"><Mosaic art={art} big /><div className="grow"><p className="kicker">{p.mine ? (p.shared ? 'Playlist, shared with everyone here' : 'Playlist') : `Playlist by ${p.by}`}</p><h1 className="head">{p.name}</h1><p className="facts"><span>{told(p)}</span></p>
      <div className="acts" style={{ marginTop: 18 }}>
        {n && <Link className="btn main" to={`/watch/${n.kind}/${n.id}?queue=p${p.id}`}><I n="play" />{begun && n !== p.items[0] ? 'Carry on' : 'Play'}</Link>}
        {p.items.length > 1 && <button className="btn" onClick={() => play(true)}><I n="shuffle" />Shuffle</button>}
        {p.items.length > 1 && begun && <button className="btn" onClick={() => play(false)}><I n="replay" />From the start</button>}
        {p.mine && <Pop button={(b) => <button className="icon-btn solid" aria-label="More" {...b}><I n="more" /></button>}>{(c) => <>
          <button onClick={() => { c(); setName(true); }}><I n="pencil" />Rename</button>
          <button onClick={() => { c(); attempt(act.editList(p.id, { shared: !p.shared }), p.shared ? 'Only you see it now' : 'Everyone on this server sees it now'); }}><I n={p.shared ? 'lock' : 'people'} />{p.shared ? 'Keep it to myself' : 'Share with everyone here'}</button>
          <button onClick={() => { c(); setDrop(true); }}><I n="trash" />Delete</button></>}</Pop>}
      </div></div></section>
    {p.items.length ? <Items p={p} /> : <Empty title="Nothing in it yet"><p>{p.mine ? 'Open the menu of any film, show or episode and choose “Add to a playlist”.' : 'Whoever made it has not added anything, or nothing you may watch.'}</p>{p.mine && <Link className="btn main" to="/movies">Browse movies</Link>}</Empty>}
    {name && <Named title="Rename playlist" start={p.name} yes="Save" onClose={() => setName(false)} run={(name) => act.editList(p.id, { name })} />}
    {drop && <Confirm title={`Delete ${p.name}?`} text="Only the playlist goes away. Everything in it stays on the server." yes="Delete" run={async () => { await act.dropList(p.id); go('/playlists', { replace: true }); }} onClose={() => setDrop(false)} />}
  </div>;
}
function Items({ p }: { p: PlaylistPage }) {
  const act = useAct(), go = useNavigate(), [list, setList] = useState(p.items), held = useRef<number | null>(null), [drag, setDrag] = useState<number | null>(null), box = useRef<HTMLOListElement>(null);
  useEffect(() => { if (held.current === null) setList(p.items); }, [p.items]);
  const put = (l: QueueItem[]) => attempt(act.orderList(p.id, l.map((x) => x.entry)));
  const move = (from: number, to: number) => { const l = [...list]; l.splice(Math.max(0, Math.min(l.length - 1, to)), 0, ...l.splice(from, 1)); setList(l); return l; };
  // The row goes where the pointer is, and is sent once it is let go.
  const over = (y: number) => { const rows = [...box.current!.children], at = list.findIndex((x) => x.entry === held.current), to = rows.findIndex((r) => { const b = r.getBoundingClientRect(); return y < b.top + b.height / 2; }), want = to < 0 ? rows.length - 1 : to > at ? to - 1 : to; if (want !== at) move(at, want); };
  return <ol className="queue-list" ref={box}>{list.map((x, i) => <li key={x.entry} className={drag === x.entry ? 'held' : undefined}>
    {p.mine && list.length > 1 ? <button className="grip" aria-label={`Move ${x.name}. Place ${i + 1} of ${list.length}. Use the arrow keys.`} title="Drag to move" onPointerDown={(e) => { e.preventDefault(); e.currentTarget.setPointerCapture(e.pointerId); held.current = x.entry; setDrag(x.entry); e.currentTarget.focus(); }} onPointerMove={(e) => { if (held.current === x.entry) over(e.clientY); }} onLostPointerCapture={() => { if (held.current === null) return; held.current = null; setDrag(null); if (list.some((y, n) => y.entry !== p.items[n]?.entry)) put(list); }}
      onKeyDown={(e) => { const d = { ArrowUp: -1, ArrowDown: 1 }[e.key]; if (d && list[i + d]) { e.preventDefault(); put(move(i, i + d)); } }}><I n="grip" /></button> : <span className="rank">{i + 1}</span>}
    <button className="open" onClick={() => go(`/watch/${x.kind}/${x.id}?queue=p${p.id}`)}><Art title={x.title} src={x.kind === 'movie' ? x.backdrop : x.still} wide w={300}><span className="hover-play"><I n="play" /></span>{x.watched && <span className="badge seen"><I n="check" /></span>}{x.progress ? <Bar at={x.progress} /> : null}</Art>
      <span className="grow"><b className="cut">{x.title}</b><small className="cut">{x.kind === 'movie' ? [x.year, x.runtime ? span(x.runtime * 60) : ''].filter(Boolean).join(' · ') : [nextLine(x), x.runtime ? span(x.runtime * 60) : ''].filter(Boolean).join(' · ')}</small></span></button>
    <Pop button={(b) => <button className="icon-btn" aria-label={`Options for ${x.name}`} {...b}><I n="more" /></button>}>{(c) => <><Link to={`/title/${x.titleId}`} onClick={c}><I n={x.kind === 'movie' ? 'film' : 'shows'} />{x.kind === 'movie' ? 'Details' : 'Go to the show'}</Link>{p.mine && <button onClick={() => { c(); attempt(act.takeOut(p.id, x.entry)); }}><I n="trash" />Remove from this playlist</button>}</>}</Pop>
  </li>)}</ol>;
}
