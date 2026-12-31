import { useMemo, useState } from 'react';
import { Link } from 'react-router';
import { airing, day, nowS, span, time, useMe, useRecordings, useTick, type Airtime, type Kind, type ShowRow } from '@mako/core';
import { RemindButton } from '../remind.tsx';
import { Bar, I, Logo } from '../ui.tsx';
import { RecordButton } from './live.tsx';

/** When this title is on Live TV, on its own page. */
export default function OnTv({ title, kind, all }: { title: string; kind: Kind; all: Airtime[] }) {
  useTick(30_000); const recs = useRecordings().data, me = useMe().data!, n = nowS(), [more, setMore] = useState(false), left = all.filter((x) => x.stop > n), list = more ? left : left.slice(0, 4);
  const recorded = useMemo(() => new Map(recs?.recordings.filter((r) => r.state !== 'failed').map((r) => [`${r.channelId}:${r.start}`, r.state])), [recs]);
  if (!left.length) return null;
  return <section className="row-sec"><header><h2>On TV</h2>{left.length > 4 && <button className="link-btn" onClick={() => setMore(!more)}>{more ? 'Show less' : `Show all ${left.length}`}</button>}</header>
    <ul className="showings">{list.map((x) => {
      const row: ShowRow = [x.id, x.start, x.stop, title, x.sub, '', x.season, x.episode, x.fresh === null ? null : x.fresh ? 1 : 0, kind === 'movie' ? 1 : 0], now = x.start <= n, a = airing(row);
      return <li key={x.id} className="showing"><Logo id={x.channelId} name={x.channel} has={x.logo} />
        <div className="grow"><b className="cut">{now ? 'On now' : `${day(x.start)}, ${time(x.start)}`}{a.tag && <span className="new">{a.tag}</span>}</b><small className="cut">{[x.channel, a.episode, x.sub].filter(Boolean).join(' · ')}</small>{now && <span className="showing-left"><Bar at={(n - x.start) / (x.stop - x.start)} />{span(x.stop - n)} left</span>}</div>
        <div className="acts">{now && <Link className="btn" to={`/live?ch=${encodeURIComponent(x.channelId)}`}><I n="play" />Watch</Link>}<RemindButton small channel={x.channelId} programme={x.id} start={x.start} title={title} />{(me.record || recorded.has(`${x.channelId}:${x.start}`)) && <RecordButton c={{ id: x.channelId, name: x.channel }} p={row} on={recorded.get(`${x.channelId}:${x.start}`)} />}</div></li>;
    })}</ul></section>;
}
