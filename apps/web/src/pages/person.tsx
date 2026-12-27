import { useState } from 'react';
import { useParams } from 'react-router';
import { date, hueOf, initials, plural, useMe, usePerson, type PersonPage as Page } from '@mako/core';
import { PosterCard, POSTERS } from '../cards.tsx';
import { Bones, Img, Problem, Rail, useHue, useTitleTag } from '../ui.tsx';
import { FindCard } from './discover.tsx';

export function PersonPage() {
  const name = useParams().name!, q = usePerson(name); useTitleTag(name); useHue(hueOf(name));
  if (q.error) return <Problem error={q.error} retry={() => void q.refetch()} />;
  return q.data ? <Whole key={name} p={q.data} /> : <Bones of="title" />;
}
const years = (from: string, to: string | null) => { const a = new Date(`${from}T12:00`), b = to ? new Date(`${to}T12:00`) : new Date(), n = b.getFullYear() - a.getFullYear() - (b.getMonth() < a.getMonth() || (b.getMonth() === a.getMonth() && b.getDate() < a.getDate()) ? 1 : 0); return Number.isFinite(n) ? n : null; };
function Whole({ p }: { p: Page }) {
  const me = useMe().data!, [all, setAll] = useState(false), age = p.born ? years(p.born, p.died) : null, long = p.bio.length > 520;
  const work = p.work && ({ Acting: 'Actor', Directing: 'Director', Writing: 'Writer', Production: 'Producer', Sound: 'Composer', Camera: 'Cinematographer', Editing: 'Editor' }[p.work] ?? p.work);
  return <>
    <section className="who-page"><span className="face">{p.image ? <Img src={p.image} w={400} eager /> : initials(p.name)}</span>
      <div className="grow">{work && <p className="kicker">{work}</p>}<h1 className="head">{p.name}</h1>
        <p className="facts">{p.born && <span>Born {date(p.born)}{age !== null && !p.died ? `, ${age} years old` : ''}</span>}{p.died && <span>Died {date(p.died)}{age !== null ? `, aged ${age}` : ''}</span>}{p.place && <span>{p.place}</span>}</p>
        {p.bio && <p className={long && !all ? 'desc clamp six' : 'desc'}>{p.bio}</p>}{long && <button className="btn quiet" style={{ marginLeft: -12 }} onClick={() => setAll(!all)}>{all ? 'Show less' : 'Read more'}</button>}</div></section>
    <section className="row-sec"><header><h2>In your library</h2><span className="soft small">{plural(p.here.length, 'title')}</span></header><ul className="grid">{p.here.map((c) => <li key={c.id}><PosterCard c={c} note={c.role || undefined} /></li>)}</ul></section>
    {me.discover && p.away.length > 0 && <Rail title="Also known for" width={POSTERS}>{p.away.map((f) => <li key={f.kind + f.id}><FindCard f={f} /></li>)}</Rail>}
  </>;
}
