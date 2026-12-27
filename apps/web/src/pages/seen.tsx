import { useEffect, useMemo, useRef } from 'react';
import { Link } from 'react-router';
import { ago, day, midnight, span, time, useSeen, type Seen } from '@mako/core';
import { Art, Bar, Bones, Empty, Logo, Problem, useTitleTag } from '../ui.tsx';

/** What this person watched, newest first, by day. */
export function SeenPage() {
  const q = useSeen(), end = useRef<HTMLDivElement>(null); useTitleTag('History');
  const days = useMemo(() => { const out = new Map<number, Seen[]>(); for (const s of q.data?.pages.flatMap((p) => p.items) ?? []) { const d = midnight(s.ended); out.set(d, [...(out.get(d) ?? []), s]); } return [...out]; }, [q.data]);
  useEffect(() => { if (!q.hasNextPage || !end.current) return; const o = new IntersectionObserver((e) => { if (e[0].isIntersecting && !q.isFetchingNextPage) void q.fetchNextPage(); }, { rootMargin: '800px' }); o.observe(end.current); return () => o.disconnect(); }, [q.hasNextPage, !!q.error, q.isFetchingNextPage, days.length]);
  if (q.error && !q.data) return <Problem error={q.error} retry={() => void q.refetch()} />;
  if (!q.data) return <Bones of="list" />;
  if (!days.length) return <Empty title="Nothing here yet"><p>What you watch is kept here for you: movies, episodes, channels and recordings.</p><Link className="btn main" to="/">Find something</Link></Empty>;
  const to = (s: Seen) => (s.titleId ? `/title/${s.titleId}` : s.kind === 'channel' ? `/live?ch=${s.item}` : '/live/recordings');
  return <div className="narrow"><div className="tools" style={{ paddingInline: 0 }}><h1>History</h1></div>
    {days.map(([d, list]) => <section key={d} className="group req-group"><h2>{day(d)}</h2><ul>{list.map((s) => <li key={s.id}><Link className="seen-row" to={to(s)}>{s.kind === 'channel' ? <Logo id={s.item} name={s.title} has /> : <Art title={s.title} src={s.art} w={120} />}<span className="grow"><b className="cut">{s.title}</b><small className="cut">{[s.sub, s.kind === 'channel' ? 'Live TV' : s.kind === 'recording' ? 'Recording' : ''].filter(Boolean).join(' · ') || 'Movie'}</small>{s.kind !== 'channel' && s.duration > 0 && s.secs / s.duration < 0.9 && <Bar at={Math.min(1, s.secs / s.duration)} />}</span><span className="when-row"><b>{span(s.secs)}</b><small title={ago(s.ended)}>{time(s.ended)}<span className="dev"> · {s.device}</span></small></span></Link></li>)}</ul></section>)}
    <div ref={end} /><p className="soft small" style={{ paddingTop: 24 }}>Only you and the owner of this server can see this.</p></div>;
}
