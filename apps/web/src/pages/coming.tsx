import { Link } from 'react-router';
import { comingGroups, useComing, type Card } from '@mako/core';
import { PosterCard } from '../cards.tsx';
import { Art, Bones, Empty, Problem, useTitleTag } from '../ui.tsx';

/** What airs next of the shows here, and the films that are on their way in collections. */
export function ComingPage() {
  const q = useComing(); useTitleTag('Coming up');
  if (q.error) return <Problem error={q.error} retry={() => void q.refetch()} />; if (!q.data) return <Bones of="grid" />;
  if (!q.data.length) return <Empty title="Nothing announced"><p>Once a new episode of a show here, or the next film of a collection, has a date, you will find it on this page.</p><Link className="btn main" to="/browse">Browse the library</Link></Empty>;
  return <><div className="tools"><h1>Coming up</h1></div>{comingGroups(q.data).map(([name, l]) => <section key={name} className="row-sec coming"><header><h2>{name}</h2></header><ul className="grid">{l.map((x, i) => <li key={x.id ?? `f${i}`}>{x.id ? <PosterCard c={{ ...(x as Card), left: 0 }} /> : <Link className="card" to={`/collection/${x.collection}`}><Art title={x.title} src={x.poster} /><b className="cut">{x.title}</b><small className="cut">{x.note}</small></Link>}</li>)}</ul></section>)}</>;
}
