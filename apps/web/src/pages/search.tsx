import { useEffect, useMemo, useRef, useState, type ReactNode } from 'react';
import { useNavigate } from 'react-router';
import { day, episodeCode, nowS, time, useMe, useSearch } from '@mako/core';
import { Art, Dialog, I, Logo, Spinner } from '../ui.tsx';

export function Search({ onClose }: { onClose: () => void }) {
  const [q, setQ] = useState(''), r = useSearch(q), d = q.trim() ? r.data : undefined, me = useMe().data!, go = useNavigate(), [sel, setSel] = useState(0), box = useRef<HTMLDivElement>(null);
  const rows = useMemo(() => {
    const out: { group: string; key: string; to: string; art: ReactNode; name: string; more: string }[] = []; if (!d) return out;
    for (const t of d.titles) out.push({ group: 'Movies and shows', key: `t${t.id}`, to: `/title/${t.id}`, art: <Art title={t.title} src={t.poster} w={120} />, name: t.title, more: [t.kind === 'movie' ? 'Movie' : 'Show', t.year, t.genres[0]].filter(Boolean).join(' · ') });
    for (const c of d.channels) out.push({ group: 'Channels', key: `c${c.id}`, to: `/live?ch=${c.id}`, art: <Logo id={c.id} name={c.name} has={c.logo} />, name: c.name, more: `Channel ${c.num}` });
    for (const p of d.programmes) { const on = p.start <= nowS(); out.push({ group: 'On TV', key: `p${p.id}${p.channelId}`, to: `/live?ch=${p.channelId}`, art: <Logo id={p.channelId} name={p.channel} has={p.logo} />, name: p.title, more: `${on ? 'On now' : `${day(p.start)}, ${time(p.start)}`} · ${p.channel}` }); }
    for (const e of d.episodes) out.push({ group: 'Episodes', key: `e${e.id}`, to: `/watch/episode/${e.id}`, art: <Art title={e.show} src={e.still} wide w={200} />, name: e.name, more: `${e.show} · ${episodeCode(e)}` });
    return out;
  }, [d]);
  useEffect(() => setSel(0), [d]); useEffect(() => { box.current?.querySelector('.sel')?.scrollIntoView({ block: 'nearest' }); }, [sel]);
  const open = (i: number) => { const x = rows[i]; if (x) { onClose(); go(x.to); } };
  return <Dialog title="Search" className="palette" onClose={onClose} bare>
    <div className="palette-in"><I n="search" /><input autoFocus value={q} onChange={(e) => setQ(e.target.value)} placeholder={me.hasLive ? 'Movies, shows, channels, what is on' : 'Movies, shows, episodes, people'} aria-label="Search" role="combobox" aria-expanded={rows.length > 0} aria-controls="hits" onKeyDown={(e) => { const n = e.key === 'ArrowDown' ? 1 : e.key === 'ArrowUp' ? -1 : 0; if (n) { e.preventDefault(); setSel((s) => (s + n + rows.length) % Math.max(1, rows.length)); } else if (e.key === 'Enter') open(sel); }} />{r.isFetching && <Spinner s />}<button className="icon-btn" onClick={onClose} aria-label="Close"><I n="close" /></button></div>
    <div className="hits" id="hits" role="listbox" ref={box}>{rows.map((x, i) => <div key={x.key}>{x.group !== rows[i - 1]?.group && <h3>{x.group}</h3>}<button className={i === sel ? 'hit sel' : 'hit'} role="option" aria-selected={i === sel} tabIndex={-1} onPointerMove={() => setSel(i)} onClick={() => open(i)}>{x.art}<span className="grow"><b className="cut">{x.name}</b><small>{x.more}</small></span></button></div>)}
      {d && !rows.length && !r.isFetching && <p className="soft" style={{ padding: '18px 12px' }}>Nothing matches “{q.trim()}”.</p>}</div>
  </Dialog>;
}
