import type { CSSProperties } from 'react';
import { Link } from 'react-router';
import { shelfLine, shelfPath, useApart, useCollections, useMe, useShelves, type Shelf } from '@mako/core';
import { attempt, Bones, Empty, I, Img, Problem, useTitleTag } from '../ui.tsx';

export const SHELF_ICON = { movie: 'film', show: 'shows', music: 'music' } as const;
/** Every library in one place. */
export function BrowsePage() {
  const me = useMe().data!, q = useShelves(), sets = useCollections(), split = useApart(), able = me.findsSubs !== undefined; useTitleTag('Browse');
  if (q.error) return <Problem error={q.error} retry={() => void q.refetch()} />;
  if (!q.data) return <Bones of="grid" />;
  if (!q.data.items.length) return <Empty title="No libraries yet"><p>{me.admin ? 'Add a folder of movies, shows or music, and it will appear here.' : 'The owner of this server has not added any that you can open.'}</p>{me.admin && <Link className="btn main" to="/settings/libraries"><I n="plus" />Add a library</Link>}</Empty>;
  return <>
    <div className="tools"><h1>Browse</h1></div>
    <ul className="shelves">{q.data.items.map((s) => <li key={`${s.kind}${s.library}`}><Tile s={s} /></li>)}</ul>
    <nav className="shelf-more" aria-label="More">
      {!!sets.data?.length && <Link className="btn" to="/collections"><I n="film" />Collections</Link>}
      <Link className="btn" to="/list"><I n="heart" />My list</Link>
      {able && <Link className="btn" to="/playlists"><I n="queue" />Playlists</Link>}
      {q.data.several && <button className="btn quiet" onClick={() => attempt(split.set(!split.apart))}>{split.apart ? 'Combine libraries' : 'Keep libraries separate'}</button>}
    </nav>
  </>;
}
const Tile = ({ s }: { s: Shelf }) => <Link className={s.kind === 'music' ? 'shelf square' : 'shelf'} to={shelfPath(s)} style={s.hue === null ? undefined : { '--c': s.hue } as CSSProperties}>
  <span className="says"><I n={SHELF_ICON[s.kind]} /><b>{s.name}</b><small>{shelfLine(s)}</small></span>
  <span className="fan" aria-hidden="true">{s.art.slice(0, 3).map((a) => <Img key={a} src={a} w={320} />)}</span></Link>;
