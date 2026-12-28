import { useEffect, useMemo, useRef, useState, type ReactNode } from 'react';
import { useNavigate } from 'react-router';
import { albumLine, awayOf, day, episodeLine, findKind, findWord, nowS, time, useFind, useMe, useMusic, useSearch } from '@mako/core';
import { findPath } from './discover.tsx';
import { Art, Dialog, I, Logo, Spinner } from '../ui.tsx';

export function Search({ onClose }: { onClose: () => void }) {
  const [q, setQ] = useState(''), r = useSearch(q), d = q.trim() ? r.data : undefined, me = useMe().data!, x = useFind(q, me.discover), away = q.trim().length > 1 ? x.data : undefined, go = useNavigate(), m = useMusic(), [sel, setSel] = useState(0), box = useRef<HTMLDivElement>(null);
  const rows = useMemo(() => {
    const out: { group: string; key: string; to: string; run?: () => void; art: ReactNode; name: string; more: string }[] = [];
    if (d) for (const t of d.titles) out.push({ group: 'Movies and shows', key: `t${t.id}`, to: `/title/${t.id}`, art: <Art title={t.title} src={t.poster} w={120} />, name: t.title, more: [t.kind === 'movie' ? 'Movie' : 'Show', t.year, t.genres[0]].filter(Boolean).join(' · ') });
    for (const f of awayOf(away)) out.push({ group: 'Not on this server', key: `f${f.kind}${f.id}`, to: findPath(f), art: f.kind === 'artist' ? <span className="round-pic"><Art title={f.title} src={f.poster} square w={120} /></span> : <Art title={f.title} src={f.poster} square={f.kind === 'album'} w={120} />, name: f.title, more: [findKind(f), f.kind === 'album' ? f.artist : f.year, findWord(f)].filter(Boolean).join(' · ') });
    const tune = d?.music;
    if (tune) { for (const a of tune.artists.slice(0, 4)) out.push({ group: 'Music', key: `ma${a.id}`, to: `/music/artist/${a.id}`, art: <span className="round-pic"><Art title={a.name} src={a.image} square w={120} /></span>, name: a.name, more: 'Artist' }); for (const a of tune.albums.slice(0, 6)) out.push({ group: 'Music', key: `mb${a.id}`, to: `/music/album/${a.id}`, art: <Art title={a.title} src={a.cover} square w={120} />, name: a.title, more: ['Album', albumLine(a)].join(' · ') }); for (const t of tune.tracks.slice(0, 10)) out.push({ group: 'Songs', key: `mt${t.id}`, run: () => m.playList([t], { title: 'Search' }), to: '', art: <Art title={t.title} src={t.cover} square w={120} />, name: t.title, more: `${t.artist} · ${t.album}` }); }
    if (d) for (const c of d.channels) out.push({ group: 'Channels', key: `c${c.id}`, to: `/live?ch=${c.id}`, art: <Logo id={c.id} name={c.name} has={c.logo} />, name: c.name, more: `Channel ${c.num}` });
    if (d) for (const p of d.programmes) { const on = p.start <= nowS(); out.push({ group: 'On TV', key: `p${p.id}${p.channelId}`, to: `/live?ch=${p.channelId}`, art: <Logo id={p.channelId} name={p.channel} has={p.logo} />, name: p.title, more: `${on ? 'On now' : `${day(p.start)}, ${time(p.start)}`} · ${p.channel}` }); }
    if (d) for (const e of d.episodes) out.push({ group: 'Episodes', key: `e${e.id}`, to: `/watch/episode/${e.id}`, art: <Art title={e.show} src={e.still} wide w={200} />, name: e.name, more: episodeLine(e) === e.name ? e.show : `${e.show} · ${episodeLine(e).split(' · ')[0]}` });
    return out;
  }, [d, away, m]);
  useEffect(() => setSel(0), [d]); useEffect(() => { box.current?.querySelector('.sel')?.scrollIntoView({ block: 'nearest' }); }, [sel]);
  const open = (i: number) => { const x = rows[i]; if (x) { onClose(); if (x.run) x.run(); else go(x.to); } };
  return <Dialog title="Search" className="palette" onClose={onClose} bare>
    <div className="palette-in"><I n="search" /><input autoFocus value={q} onChange={(e) => setQ(e.target.value)} placeholder={me.hasLive ? `Movies, shows, ${me.hasMusic ? 'music, ' : ''}channels, what is on` : me.hasMusic ? 'Movies, shows, artists, albums, songs' : 'Movies, shows, episodes, people'} aria-label="Search" role="combobox" aria-expanded={rows.length > 0} aria-controls="hits" onKeyDown={(e) => { const n = e.key === 'ArrowDown' ? 1 : e.key === 'ArrowUp' ? -1 : 0; if (n) { e.preventDefault(); setSel((s) => (s + n + rows.length) % Math.max(1, rows.length)); } else if (e.key === 'Enter') open(sel); }} />{(r.isFetching || x.isFetching) && <Spinner s />}<button className="icon-btn" onClick={onClose} aria-label="Close"><I n="close" /></button></div>
    <div className="hits" id="hits" role="listbox" ref={box}>{rows.map((x, i) => <div key={x.key}>{x.group !== rows[i - 1]?.group && <h3>{x.group}</h3>}<button className={i === sel ? 'hit sel' : 'hit'} role="option" aria-selected={i === sel} tabIndex={-1} onPointerMove={() => setSel(i)} onClick={() => open(i)}>{x.art}<span className="grow"><b className="cut">{x.name}</b><small>{x.more}</small></span></button></div>)}
      {d && !rows.length && !r.isFetching && !x.isFetching && <p className="soft" style={{ padding: '18px 12px' }}>Nothing matches “{q.trim()}”.</p>}</div>
  </Dialog>;
}
