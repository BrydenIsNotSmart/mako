import { useEffect, useMemo, useRef, useState, type CSSProperties, type ReactNode, type RefObject } from 'react';
import { Link, NavLink, useLocation, useNavigate, useParams, useSearchParams } from 'react-router';
import { bytes, discs, hueOf, initials, lineAt, plural, query, SLEEPS, SOUND_QUALITIES, soundOf, span, useAlbum, useApi, useArtist, useLyrics, useMe, useMusic, useMusicAct, useMusicFront, useMusicList, useMusicLists, useMusicPages, useMusicQueue, useMusicState, useOnAir, useSend, useShelf, type Album, type AlbumPage, type Artist, type ArtistPage, type Genre, type MusicBrowse, type MusicListPage, type MusicPage, type Queued, type Track } from '@mako/core';
import { Mosaic } from '../cards.tsx';
import { AlbumCard, ArtistCard, asks, Heart, ListCard, MusicKeys, MusicRail, MusicScrub, PutSongs, Songs, usePlay, useSound, whereFrom } from '../music.tsx';
import { Art, attempt, Bones, Chips, Confirm, Dialog, Empty, Field, I, Img, Pop, prefs, Problem, Rail, Select, toast, useHue, useReorder, useTitleTag, Volume } from '../ui.tsx';
import { Letters } from './library.tsx';
import { Named } from './playlists.tsx';

const TABS = [['', 'For you'], ['albums', 'Albums'], ['artists', 'Artists'], ['songs', 'Songs'], ['playlists', 'Playlists'], ['genres', 'Genres']] as const;
/** The library this page stays in, for those who keep theirs separate: its number, and what follows an address or the name of a queue. */
function useInside() { const [q] = useSearchParams(), { library, name } = useShelf('music', Number(q.get('in')) || 0); return { library, name, to: (path: string) => (library ? `${path}${path.includes('?') ? '&' : '?'}in=${library}` : path), at: library ? `@${library}` : '' }; }
/** The music library, one tab at a time. */
export function MusicPageView() {
  const tab = useParams().tab ?? '', me = useMe().data!, lib = useInside(), front = useMusicFront(lib.library), play = usePlay(), f = front.data; useTitleTag(TABS.find((t) => t[0] === tab)?.[1] === 'For you' ? lib.name : TABS.find((t) => t[0] === tab)?.[1]);
  if (front.error) return <Problem error={front.error} retry={() => void front.refetch()} />;
  if (!f) return <Bones of="grid" />;
  if (!f.counts.tracks) return <Empty title="No music yet"><p>{me.admin ? 'Point Mako at the folder where your music is kept. MP3, FLAC, AAC, Opus and more all work.' : 'The owner of this server has not added any.'}</p>{me.admin && <Link className="btn main" to="/settings/libraries"><I n="plus" />Add a library</Link>}</Empty>;
  return <>
    <div className="tools music-top"><h1>{lib.name}</h1><Chips nav label="Music">{TABS.map(([k, n]) => <NavLink key={k} end to={lib.to(k ? `/music/${k}` : '/music')} className="chip" replace>{n}</NavLink>)}</Chips><button className="btn slim" title="Play everything in any order" onClick={() => play(`all${lib.at}`, { shuffle: true })}><I n="shuffle" /><span className="wide">Shuffle all</span></button></div>
    {tab === 'albums' ? <Albums /> : tab === 'artists' ? <Artists /> : tab === 'songs' ? <AllSongs /> : tab === 'playlists' ? <Lists /> : tab === 'genres' ? <Genres all={f.genres} /> : <>
      {f.rows.map((r) => <MusicRail key={r.id} r={r} more={{ new: lib.to('/music/albums?sort=added'), top: '/music/songs/top', artists: lib.to('/music/artists') }[r.id]} />)}
      {f.genres.length > 1 && <Rail title="Genres" more={lib.to('/music/genres')} width="clamp(150px, 15vw, 220px)" mid="50%">{f.genres.slice(0, 20).map((g) => <li key={g.name}><GenreTile g={g} /></li>)}</Rail>}
      <p className="soft small music-count">{[plural(f.counts.artists, 'artist'), plural(f.counts.albums, 'album'), plural(f.counts.tracks, 'song')].join(' · ')}</p></>}
  </>;
}
const GenreTile = ({ g }: { g: Genre }) => <Link className="genre-tile" to={useInside().to(`/music/genre/${encodeURIComponent(g.name)}`)} style={{ '--c': g.hue ?? hueOf(g.name) } as CSSProperties}><b>{g.name}</b>{g.cover && <Img src={g.cover} w={200} />}</Link>;
const Genres = ({ all }: { all: Genre[] }) => <ul className="genre-grid">{all.map((g) => <li key={g.name}><GenreTile g={g} /></li>)}</ul>;

/** Loads the next part once the end comes near. */
function More({ q }: { q: { hasNextPage: boolean; isFetchingNextPage: boolean; fetchNextPage: () => unknown; items: unknown[] } }) {
  const end = useRef<HTMLDivElement>(null);
  useEffect(() => { if (!q.hasNextPage || !end.current) return; const o = new IntersectionObserver((e) => { if (e[0].isIntersecting && !q.isFetchingNextPage) void q.fetchNextPage(); }, { rootMargin: '1200px' }); o.observe(end.current); return () => o.disconnect(); }, [q.hasNextPage, q.isFetchingNextPage, q.items.length]);
  return <div ref={end} />;
}
const SORTS = { albums: [['title', 'By name'], ['artist', 'By artist'], ['added', 'Newest first'], ['year', 'By year'], ['played', 'Most played']], artists: [['title', 'By name'], ['added', 'Newest first'], ['played', 'Most played']], tracks: [['title', 'By name'], ['artist', 'By artist'], ['album', 'By album'], ['added', 'Newest first'], ['played', 'Most played'], ['duration', 'Shortest first']] } as const;
function useBrowse(what: keyof typeof SORTS, genre?: string) {
  const [q, setQ] = useSearchParams(), sort = q.get('sort') ?? prefs.get(`music.sort.${what}`, 'title'), liked = q.has('liked'), decade = Number(q.get('decade')) || undefined, { library } = useInside(), inside = genre ?? q.get('genre') ?? '';
  const set = (k: string, v: string) => setQ((p) => { const n = new URLSearchParams(p); if (v) n.set(k, v); else n.delete(k); return n; }, { replace: true, preventScrollReset: true });
  const want: MusicBrowse = { sort, genre: inside || undefined, liked: liked || undefined, decade, library: library || undefined }, picked = [liked, decade, !genre && inside].filter(Boolean).length;
  const bar = (total: number, one: string, top?: MusicPage<unknown>): ReactNode => <div className="tools lib music-lib"><span className="soft total">{plural(total, one)}</span><span className="grow" />
    <Pop button={(p) => <button className="btn slim" {...p}><I n="filter" />Filter{picked > 0 && <span className="count plain">{picked}</span>}</button>}>{() => <div className="filter-pop">
      <label className="line"><b className="grow">Only what I like</b><input type="checkbox" role="switch" className="switch" checked={liked} onChange={(e) => set('liked', e.target.checked ? '1' : '')} /></label>
      {!!top?.decades?.length && <><h3>From the</h3><div className="wraps">{top.decades.map((d) => <button key={d} className="chip" aria-pressed={d === decade} onClick={() => set('decade', d === decade ? '' : String(d))}>{d}s</button>)}</div></>}
      {!genre && !!top?.genres?.length && <><h3>Genre</h3><div className="wraps">{top.genres.slice(0, 40).map((g) => <button key={g} className="chip" aria-pressed={g === inside} onClick={() => set('genre', g === inside ? '' : g)}>{g}</button>)}</div></>}
      {picked > 0 && <button onClick={() => setQ((p) => { const n = new URLSearchParams(p); for (const k of ['liked', 'decade', 'genre']) n.delete(k); return n; }, { replace: true, preventScrollReset: true })}><I n="close" />Clear these filters</button>}</div>}</Pop>
    <Select label="Sort by" value={sort} onChange={(e) => { prefs.set(`music.sort.${what}`, e.target.value); set('sort', e.target.value); }}>{SORTS[what].map(([k, n]) => <option key={k} value={k}>{n}</option>)}</Select></div>;
  const none = <Empty title="Nothing matches"><p>{liked ? 'Press the heart on what you like, and it is kept here.' : 'Try fewer filters.'}</p>{picked > 0 && <button className="btn" onClick={() => setQ(new URLSearchParams(library ? { in: String(library) } : {}), { replace: true })}>Clear filters</button>}</Empty>;
  return { want, bar, none };
}
function Albums({ genre }: { genre?: string }) {
  const b = useBrowse('albums', genre), q = useMusicPages<Album>('albums', b.want);
  if (q.error) return <Problem error={q.error} retry={() => void q.refetch()} />;
  if (!q.top) return <Bones of="grid" />;
  return <>{b.bar(q.top.total, 'album', q.top)}{q.items.length ? <ul className="grid square" style={q.isPlaceholderData ? { opacity: 0.5 } : undefined}>{q.items.map((a) => <li key={a.id}><AlbumCard a={a} /></li>)}</ul> : b.none}{!!q.top.letters.length && <Letters at={q.top.letters} more={async () => { const n = await q.fetchNextPage(); return !n.error && n.hasNextPage; }} />}<More q={q} /></>;
}
function Artists() {
  const b = useBrowse('artists'), q = useMusicPages<Artist>('artists', b.want);
  if (q.error) return <Problem error={q.error} retry={() => void q.refetch()} />;
  if (!q.top) return <Bones of="grid" />;
  return <>{b.bar(q.top.total, 'artist', q.top)}{q.items.length ? <ul className="grid artists" style={q.isPlaceholderData ? { opacity: 0.5 } : undefined}>{q.items.map((a) => <li key={a.id}><ArtistCard a={a} /></li>)}</ul> : b.none}{!!q.top.letters.length && <Letters at={q.top.letters} more={async () => { const n = await q.fetchNextPage(); return !n.error && n.hasNextPage; }} />}<More q={q} /></>;
}
function AllSongs() {
  const b = useBrowse('tracks'), q = useMusicPages<Track>('tracks', b.want), api = useApi(), m = useMusic();
  if (q.error) return <Problem error={q.error} retry={() => void q.refetch()} />;
  if (!q.top) return <Bones of="list" />;
  // What comes after it in the list plays after it, also when that part is not on the page yet.
  const play = (t: Track) => { const i = q.items.indexOf(t), a = Math.max(0, i - 50); attempt(api.get<MusicPage<Track>>(`/music/tracks${query({ ...b.want, offset: a, limit: 500 })}`).then((p) => { const at = p.items.findIndex((x) => x.id === t.id); m.playList(at < 0 ? [t] : p.items, { at: Math.max(0, at), title: 'Songs', from: 'songs' }); })); };
  return <>{b.bar(q.top.total, 'song', q.top)}<div className="song-page" style={q.isPlaceholderData ? { opacity: 0.5 } : undefined}>{q.items.length ? <Songs tracks={q.items} from="songs" cover album play={play} /> : b.none}</div>{!!q.top.letters.length && <Letters rows=".songs > li" at={q.top.letters} more={async () => { const n = await q.fetchNextPage(); return !n.error && n.hasNextPage; }} />}<More q={q} /></>;
}
export function GenrePage() { const name = useParams().name!, lib = useInside(), play = usePlay(); useTitleTag(name); return <><div className="tools"><h1>{name}</h1><span className="grow" /><button className="btn main slim" onClick={() => play(`genre${lib.at}:${name}`, { shuffle: true })}><I n="shuffle" />Shuffle</button></div><Albums genre={name} /></>; }

function Lists() {
  const q = useMusicLists(), [make, setMake] = useState(false), act = useMusicAct(), go = useNavigate();
  if (q.error) return <Problem error={q.error} retry={() => void q.refetch()} />;
  if (!q.data) return <Bones of="grid" />;
  const mine = q.data.lists.filter((l) => l.mine), rest = q.data.lists.filter((l) => !l.mine), own = (to: string, icon: 'heart' | 'chart' | 'history', name: string, note: string, hue: number) => <li><Link className="card" to={to}><span className="art s auto" style={{ '--c': hue } as CSSProperties}><I n={icon} /></span><b className="cut">{name}</b><small className="cut">{note}</small></Link></li>;
  return <>
    <div className="tools lib music-lib"><span className="soft total">{plural(mine.length, 'playlist')} of yours</span><span className="grow" /><button className="btn slim" onClick={() => setMake(true)}><I n="plus" />New playlist</button></div>
    <ul className="grid square">
      {own('/music/songs/liked', 'heart', 'Songs you like', q.data.liked ? plural(q.data.liked, 'song') : 'Press the heart on a song', 12)}
      {q.data.heard > 0 && own('/music/songs/top', 'chart', 'Most played', 'What you play the most', 150)}{q.data.heard > 0 && own('/music/songs/recent', 'history', 'Played recently', 'In the order you heard it', 264)}
      {mine.map((l) => <li key={l.id}><ListCard l={l} /></li>)}</ul>
    {rest.length > 0 && <section className="row-sec"><header><h2>Shared with you</h2></header><ul className="grid square">{rest.map((l) => <li key={l.id}><ListCard l={l} /></li>)}</ul></section>}
    {make && <Named title="New playlist" yes="Create" onClose={() => setMake(false)} run={async (name) => { go(`/music/list/${await act.makeList(name)}`); }} />}
  </>;
}

/* ---------- One album, artist or playlist ---------- */

/** The large buttons. When it is on already, the first one pauses it. */
function Start({ from, shuffle = true, children }: { from: string; shuffle?: boolean; children?: ReactNode }) {
  const air = useOnAir(), m = useMusic(), play = usePlay(), mine = air?.from === from, on = mine && air.playing;
  return <div className="acts" style={{ marginTop: 18 }}><button className="btn main" onClick={() => (mine ? m.toggle() : play(from))}><I n={on ? 'pause' : 'play'} />{on ? 'Pause' : 'Play'}</button>{shuffle && <button className="btn" onClick={() => play(from, { shuffle: true })}><I n="shuffle" />Shuffle</button>}{children}</div>;
}
export function AlbumPageView() {
  const q = useAlbum(Number(useParams().id)), a = q.data, me = useMe().data!, act = useMusicAct(), play = usePlay(), [edit, setEdit] = useState(false), [put, setPut] = useState(false); useHue(a?.hue); useTitleTag(a?.title);
  if (q.error) return <Problem error={q.error} retry={() => void q.refetch()} />;
  if (!a) return <Bones of="list" />;
  const parts = discs(a.tracks), sound = [...new Set(a.tracks.map(soundOf))], from = `album:${a.id}`;
  return <>
    <div className="glow" aria-hidden="true">{a.cover && <Img key={a.id} src={a.cover} w={320} eager />}</div>
    <div className="narrow wide-list">
      <section className="list-head"><Art title={a.title} src={a.cover} square w={780} /><div className="grow"><p className="kicker">{{ album: 'Album', ep: 'EP', single: 'Single', live: 'Live album', compilation: 'Compilation', '': 'Album' }[a.kind]}</p><h1 className="head">{a.title}</h1>
        <p className="facts"><Link to={`/music/artist/${a.artistId}`}><b>{a.artist}</b></Link>{a.year && <span>{a.year}</span>}<span>{plural(a.tracks.length, 'song')}</span><span>{span(a.duration)}</span></p>
        <Start from={from} shuffle={a.tracks.length > 1}><Heart as="solid" kind="album" x={a} /><Pop button={(b) => <button className="icon-btn solid" aria-label="More" {...b}><I n="more" /></button>}>{(c) => <>
          <button onClick={() => { c(); play(`radio-album:${a.id}`); }}><I n="radio" />Start a mix</button><button onClick={() => { c(); setPut(true); }}><I n="plus" />Add to a playlist</button>
          {me.admin && <><button onClick={() => { c(); setEdit(true); }}><I n="pencil" />Edit</button><button onClick={() => { c(); attempt(act.again('albums', a.id), 'Looked up again'); }}><I n="refresh" />Look it up again</button></>}</>}</Pop></Start></div></section>
      {parts.map((p) => <section key={p.disc}>{parts.length > 1 && <h2 className="disc"><I n="disc" />Disc {p.disc}</h2>}<Songs className="album" tracks={p.tracks} from={from} title={a.title} artist={(t) => t.artist !== a.artist} play={(t) => play(from, { at: t.id, title: a.title })} /></section>)}
      <p className="soft small album-end">{[a.genres.join(', '), a.label, sound.length === 1 ? sound[0] : `${plural(sound.length, 'kind')} of file`].filter(Boolean).join(' · ')}{a.path && <><br />{a.path}</>}</p>
    </div>
    {a.more.length > 0 && <Rail title={`More by ${a.artist}`} more={`/music/artist/${a.artistId}`} width="clamp(128px, 12.6vw, 196px)" mid="38%">{a.more.map((x) => <li key={x.id}><AlbumCard a={x} by={false} /></li>)}</Rail>}
    {edit && <EditAlbum a={a} onClose={() => setEdit(false)} />}{put && <PutSongs from={from} name={a.title} onClose={() => setPut(false)} />}
  </>;
}
const SHELVES: [string, Album['kind'][]][] = [['Albums', ['album', '']], ['Singles and EPs', ['single', 'ep']], ['Live albums', ['live']], ['Compilations', ['compilation']]];
export function ArtistPageView() {
  const q = useArtist(Number(useParams().id)), a = q.data, me = useMe().data!, act = useMusicAct(), play = usePlay(), [edit, setEdit] = useState(false), [all, setAll] = useState(false), [long, setLong] = useState(false); useHue(a?.hue); useTitleTag(a?.name);
  useEffect(() => { setAll(false); setLong(false); }, [a?.id]);
  if (q.error) return <Problem error={q.error} retry={() => void q.refetch()} />;
  if (!a) return <Bones of="title" />;
  const w = 'clamp(128px, 12.6vw, 196px)';
  return <>
    <div className="glow" aria-hidden="true">{a.image && <Img key={a.id} src={a.image} w={320} eager />}</div>
    <section className="who-page"><span className="face">{a.image ? <Img src={a.image} w={780} eager /> : initials(a.name)}</span><div className="grow"><h1 className="head">{a.name}</h1><p className="facts"><span>{plural(a.albums, 'album')}</span><span>{plural(a.songs, 'song')}</span><span>{span(a.duration)}</span></p>
      {a.bio && <p className={long ? 'desc' : 'desc clamp'} style={{ marginTop: 10 }}>{a.bio}</p>}{a.bio.length > 260 && <button className="link small" onClick={() => setLong(!long)}>{long ? 'Show less' : 'Read more'}</button>}
      <Start from={`artist:${a.id}`}><button className="btn" onClick={() => play(`radio-artist:${a.id}`)}><I n="radio" />Mix</button>{a.find && <Link className="btn" to={`/discover/artist/${a.find}`}><I n="plus" />More albums</Link>}<Heart as="solid" kind="artist" x={a} />{me.admin && <Pop button={(b) => <button className="icon-btn solid" aria-label="More" {...b}><I n="more" /></button>}>{(c) => <><button onClick={() => { c(); setEdit(true); }}><I n="pencil" />Edit</button><button onClick={() => { c(); attempt(act.again('artists', a.id), 'Looked up again'); }}><I n="refresh" />Look them up again</button></>}</Pop>}</Start></div></section>
    {a.popular.length > 0 && <section className="row-sec"><header><h2>Popular</h2>{a.popular.length > 5 && <button className="more-link" onClick={() => setAll(!all)}>{all ? 'Show fewer' : 'Show more'}</button>}</header><Songs tracks={all ? a.popular : a.popular.slice(0, 5)} from={`popular:${a.id}`} title={a.name} cover album artist={(t) => t.artist !== a.name} className="pad" play={(t) => play(`popular:${a.id}`, { at: t.id, title: a.name })} /></section>}
    {SHELVES.map(([name, kinds]) => { const l = a.discography.filter((x) => kinds.includes(x.kind)); return l.length > 0 && <Rail key={name} title={name} width={w} mid="38%">{l.map((x) => <li key={x.id}><AlbumCard a={x} by={false} /></li>)}</Rail>; })}
    {a.appears.length > 0 && <Rail title="Appears on" width={w} mid="38%">{a.appears.map((x) => <li key={x.id}><AlbumCard a={x} /></li>)}</Rail>}
    {a.similar.length > 0 && <Rail title="Others like this" width="clamp(104px, 10.4vw, 158px)" mid="38%">{a.similar.map((x) => <li key={x.id}><ArtistCard a={x} /></li>)}</Rail>}
    {edit && <EditArtist a={a} onClose={() => setEdit(false)} />}
  </>;
}
export function MusicListView() {
  const id = Number(useParams().id), q = useMusicList(id), l = q.data; useHue(l ? hueOf(l.name) : null); useTitleTag(l?.name);
  if (q.error) return <Problem error={q.error} retry={() => void q.refetch()} />;
  return l ? <OneList key={id} l={l} /> : <Bones of="list" />;
}
function OneList({ l }: { l: MusicListPage }) {
  const act = useMusicAct(), go = useNavigate(), play = usePlay(), [name, setName] = useState(false), [drop, setDrop] = useState(false), from = `playlist:${l.id}`;
  const order = useReorder<Track>(l.tracks, (t) => t.entry!, (x) => attempt(act.orderList(l.id, x.map((t) => t.entry!))));
  return <div className="narrow wide-list">
    <section className="list-head"><Mosaic art={l.art} icon="music" big /><div className="grow"><p className="kicker">{l.mine ? (l.shared ? 'Playlist, shared with everyone here' : 'Playlist') : `Playlist by ${l.by}`}</p><h1 className="head">{l.name}</h1><p className="facts"><span>{l.songs ? plural(l.songs, 'song') : 'Empty'}</span>{l.songs > 0 && <span>{span(l.duration)}</span>}</p>
      {(l.songs > 0 || l.mine) && <div className="with-menu">{l.songs > 0 && <Start from={from} shuffle={l.songs > 1} />}{l.mine && <Pop button={(b) => <button className="icon-btn solid" aria-label="More" {...b}><I n="more" /></button>}>{(c) => <>
        <button onClick={() => { c(); setName(true); }}><I n="pencil" />Rename</button><button onClick={() => { c(); attempt(act.editList(l.id, { shared: !l.shared }), l.shared ? 'Only you see it now' : 'Everyone on this server sees it now'); }}><I n={l.shared ? 'lock' : 'people'} />{l.shared ? 'Keep it to myself' : 'Share with everyone here'}</button><button onClick={() => { c(); setDrop(true); }}><I n="trash" />Delete</button></>}</Pop>}</div>}</div></section>
    {l.tracks.length ? <Songs tracks={l.tracks} from={from} title={l.name} cover album order={l.mine && l.tracks.length > 1 ? order : undefined} out={l.mine ? (t) => attempt(act.takeOut(l.id, t.entry!)) : undefined} play={(t) => play(from, { at: t.id, title: l.name })} /> : <Empty title="Nothing in it yet"><p>{l.mine ? 'Open the menu of any song, album or artist and choose “Add to a playlist”.' : 'Whoever made it has not added anything, or nothing you may hear.'}</p>{l.mine && <Link className="btn main" to="/music/albums">Browse albums</Link>}</Empty>}
    {name && <Named title="Rename playlist" start={l.name} yes="Save" onClose={() => setName(false)} run={(name) => act.editList(l.id, { name })} />}
    {drop && <Confirm title={`Delete ${l.name}?`} text="Only the playlist goes away. The songs stay on the server." yes="Delete" run={async () => { await act.dropList(l.id); go('/music/playlists', { replace: true }); }} onClose={() => setDrop(false)} />}
  </div>;
}
const AUTO: Record<string, [string, 'heart' | 'chart' | 'history', number, string]> = { liked: ['Songs you like', 'heart', 12, 'Press the heart on a song, and it is kept here on every device.'], top: ['Most played', 'chart', 150, 'It fills up while you listen.'], recent: ['Played recently', 'history', 264, 'It fills up while you listen.'] };
/** Lists that make themselves. */
export function AutoListView() {
  const from = useParams().from ?? '', [title, icon, hue, none] = AUTO[from] ?? AUTO.liked, q = useMusicQueue(from), l = q.data?.tracks ?? []; useHue(hue); useTitleTag(title);
  if (!q.data && !q.error) return <Bones of="list" />;
  return <div className="narrow wide-list"><section className="list-head"><span className="art s auto big" style={{ '--c': hue } as CSSProperties}><I n={icon} /></span><div className="grow"><p className="kicker">Made for you</p><h1 className="head">{title}</h1>{l.length > 0 && <><p className="facts"><span>{plural(l.length, 'song')}</span><span>{span(l.reduce((n, t) => n + t.duration, 0))}</span></p><Start from={from} /></>}</div></section>
    {l.length ? <Songs tracks={l} from={from} title={title} cover album /> : <Empty title="Nothing here yet"><p>{none}</p></Empty>}</div>;
}

/* ---------- Changed by the owner ---------- */

const MOST = 12_000_000;
function Picture({ value, now, round, onPick }: { value: string | null; now: string | null; round?: boolean; onPick: (v: string) => void }) {
  const file = useRef<HTMLInputElement>(null);
  const take = (f?: File) => { if (!f) return; if (f.size > MOST) { toast(`That picture is ${bytes(f.size)}. The most is ${bytes(MOST)}.`); return; } const r = new FileReader(); r.onload = () => onPick(String(r.result)); r.readAsDataURL(f); };
  return <div className="edit-pic"><span className={round ? 'art s round' : 'art s'}>{value ? <img src={value} alt="" /> : now && <Img src={now} w={400} />}</span><button type="button" className="btn" onClick={() => file.current?.click()}><I n="image" />Choose a picture</button><input ref={file} type="file" accept="image/*" hidden onChange={(e) => { take(e.target.files?.[0]); e.target.value = ''; }} /></div>;
}
function EditAlbum({ a, onClose }: { a: AlbumPage; onClose: () => void }) {
  const act = useMusicAct(), [title, setTitle] = useState(a.title), [year, setYear] = useState(a.year ? String(a.year) : ''), [pic, setPic] = useState<string | null>(null);
  const save = useSend(() => act.edit('albums', a.id, { ...(title.trim() !== a.title && { title: title.trim() }), ...(year.trim() !== String(a.year ?? '') && { year: year.trim() ? Number(year) : null }), ...(pic && { upload: pic }) }), () => { toast('Saved'); onClose(); }), back = useSend(() => act.edit('albums', a.id, { title: null, year: null, cover: null }), () => { toast('Back to what the files say'); onClose(); });
  return <Dialog title="Edit album" onClose={onClose}><form style={{ display: 'grid', gap: 16 }} onSubmit={(e) => { e.preventDefault(); save.send(); }}><Picture value={pic} now={a.cover} onPick={setPic} /><Field label="Title" value={title} required maxLength={300} onChange={(e) => setTitle(e.target.value)} /><Field label="Year" value={year} inputMode="numeric" maxLength={4} onChange={(e) => setYear(e.target.value)} />
    {(save.error || back.error) && <p className="err" role="alert">{save.error || back.error}</p>}<div className="acts foot"><button type="button" className="btn quiet" disabled={back.busy} onClick={() => back.send()}>Use what the files say</button><span className="grow" /><button className="btn main" disabled={save.busy}>{save.busy ? 'Saving' : 'Save'}</button></div></form></Dialog>;
}
function EditArtist({ a, onClose }: { a: ArtistPage; onClose: () => void }) {
  const act = useMusicAct(), [bio, setBio] = useState(a.bio), [pic, setPic] = useState<string | null>(null);
  const save = useSend(() => act.edit('artists', a.id, { ...(bio.trim() !== a.bio && { bio: bio.trim() }), ...(pic && { upload: pic }) }), () => { toast('Saved'); onClose(); }), back = useSend(() => act.edit('artists', a.id, { bio: null, image: null }), () => { toast('Back to what was found'); onClose(); });
  return <Dialog title={`Edit ${a.name}`} onClose={onClose}><form style={{ display: 'grid', gap: 16 }} onSubmit={(e) => { e.preventDefault(); save.send(); }}><Picture round value={pic} now={a.image} onPick={setPic} /><label className="field">About<textarea className="input" rows={7} maxLength={5000} value={bio} onChange={(e) => setBio(e.target.value)} /></label>
    {(save.error || back.error) && <p className="err" role="alert">{save.error || back.error}</p>}<div className="acts foot"><button type="button" className="btn quiet" disabled={back.busy} onClick={() => back.send()}>Go back to what was found</button><span className="grow" /><button className="btn main" disabled={save.busy}>{save.busy ? 'Saving' : 'Save'}</button></div></form></Dialog>;
}

/* ---------- The open player ---------- */

export function NowPlayingPage() {
  const m = useMusic(), s = useMusicState(), at = useLocation(), go = useNavigate(), sound = useSound(), t = s.queue[s.index]?.track, first = (at.state as { panel?: string } | null)?.panel ?? '', [panel, setPanel] = useState(first), [put, setPut] = useState(false); useHue(t?.hue); useTitleTag(t ? `${t.title} · ${t.artist}` : 'Music');
  const close = () => (at.key === 'default' ? go('/music', { replace: true }) : go(-1)), last = useRef(close); last.current = close;
  useEffect(() => { const k = (e: KeyboardEvent) => { if (e.defaultPrevented || document.querySelector('dialog[open], .pop') || /INPUT|TEXTAREA/.test((e.target as HTMLElement).tagName)) return; const by = { ArrowLeft: -10, ArrowRight: 10 }[e.key]; if (e.key === 'Escape') last.current(); else if (by && !e.shiftKey) { e.preventDefault(); m.skip(by); } }; addEventListener('keydown', k); return () => removeEventListener('keydown', k); }, [m]);
  useEffect(() => { document.documentElement.style.overflow = 'hidden'; return () => { document.documentElement.style.overflow = ''; }; }, []);
  useEffect(() => { if (!t) go('/music', { replace: true }); }, [!t]);
  if (!t) return null; const source = whereFrom(s.from), side = panel || 'queue';
  return <div className={panel ? 'now-page panel-open' : 'now-page'}>
    <div className="now-back" aria-hidden="true">{t.cover && <Img key={t.cover} src={t.cover} w={320} eager />}</div>
    <header><button className="icon-btn" aria-label="Close" title="Close (Esc)" onClick={close}><I n="down" /></button><span className="grow">{s.title && <><small>Playing from</small>{source ? <Link className="cut" to={source}>{s.title}</Link> : <b className="cut">{s.title}</b>}</>}</span><button className="icon-btn" aria-label={`Options for ${t.title}`} aria-haspopup="menu" onClick={asks({ kind: 'track', t })}><I n="more" /></button></header>
    <section className="now-main"><div className="now-art"><Art key={t.albumId} title={t.album} src={t.cover} square w={1280} /></div>
      <div className="now-name"><div className="grow"><h1 className="cut">{t.title}</h1><p className="cut">{t.artistId ? <Link to={`/music/artist/${t.artistId}`}>{t.artist}</Link> : t.artist}<span className="soft"> · <Link to={`/music/album/${t.albumId}`}>{t.album}</Link></span></p></div><button className="icon-btn" aria-label="Add to a playlist" title="Add to a playlist" onClick={() => setPut(true)}><I n="plus" /></button><Heart kind="track" x={t} /></div>
      <MusicScrub times /><MusicKeys big />
      <div className="now-foot"><button className="ctl" aria-pressed={panel === 'lyrics'} aria-label="Lyrics" title="Lyrics" onClick={() => setPanel(panel === 'lyrics' ? '' : 'lyrics')}><I n="lyrics" /></button><button className="ctl" aria-pressed={panel === 'queue'} aria-label="Queue" title="Queue" onClick={() => setPanel(panel === 'queue' ? '' : 'queue')}><I n="queue" /></button><Sleep /><SoundMenu t={t} /><span className="grow" /><Volume player={sound} /></div></section>
    <aside className="now-side"><div className="chips" role="tablist">{([['queue', 'Up next'], ['lyrics', 'Lyrics']] as const).map(([k, n]) => <button key={k} className="chip" role="tab" aria-selected={side === k} aria-pressed={side === k} onClick={() => setPanel(k)}>{n}</button>)}<span className="grow" /><button className="icon-btn shut" aria-label="Back to the cover" onClick={() => setPanel('')}><I n="close" /></button></div>{side === 'queue' ? <Queue /> : <Words t={t} />}</aside>
    {put && <PutSongs from={`track:${t.id}`} ids={[t.id]} name={t.title} onClose={() => setPut(false)} />}
  </div>;
}
const SHOWN = 200;
function Queue() {
  const m = useMusic(), s = useMusicState(), next = useMemo(() => s.queue.slice(s.index + 1, s.index + 1 + SHOWN), [s.queue, s.index]), first = s.index + 1, rest = s.queue.length - first - next.length;
  const { list, drag, box, grip } = useReorder<Queued>(next, (q) => q.uid, (_, a, b) => m.move(first + a, first + b)), added = list.findIndex((q) => q.added);
  return <div className="now-scroll">
    {list.length ? <ol className="songs queue-songs" ref={box}>{list.map((q, i) => <li key={q.uid} className={`song${drag === q.uid ? ' held' : ''}${i === added ? ' first-added' : ''}`} onContextMenu={asks({ kind: 'track', t: q.track })}>{grip(q, i, q.track.title)}<button className="open" onClick={() => m.jump(s.queue.findIndex((x) => x.uid === q.uid))} aria-label={`Play ${q.track.title}`}><span className="lead"><Art title="" src={q.track.cover} square w={120} /><I n="play" /></span><span className="grow"><b className="cut">{q.track.title}</b><small className="cut">{q.track.artist}</small></span></button><button className="icon-btn" aria-label={`Remove ${q.track.title}`} title="Remove" onClick={() => m.remove(s.queue.findIndex((x) => x.uid === q.uid))}><I n="close" /></button></li>)}</ol> : <p className="soft none-next">{s.more ? 'This is the last song. Mako goes on with music like it.' : 'This is the last song.'}</p>}
    {rest > 0 && <p className="soft small" style={{ padding: '10px 0' }}>And {plural(rest, 'more song')}</p>}
    <label className="line keep-going"><span className="grow"><b>Keep the music going</b><p>When the queue ends, songs like the last one follow.</p></span><input type="checkbox" role="switch" className="switch" checked={s.more} onChange={(e) => m.setMore(e.target.checked)} /></label>
    {list.length > 0 && <div className="acts"><button className="btn" onClick={() => m.clearNext()}>Clear what is next</button></div>}
  </div>;
}
function Words({ t }: { t: Track }) {
  const q = useLyrics(t.id), l = q.data, m = useMusic(), box = useRef<HTMLDivElement>(null), free = useRef(0), at = useLine(l);
  // It follows the song, unless somebody scrolls by themselves.
  useEffect(() => { if (at < 0 || Date.now() - free.current < 4000) return; const b = box.current, e = b?.querySelectorAll<HTMLElement>('.sung, .to-sing')[at]; if (b && e) b.scrollTo({ top: e.offsetTop - b.clientHeight * 0.38, behavior: 'smooth' }); }, [at]);
  useEffect(() => { box.current?.scrollTo(0, 0); free.current = 0; }, [t.id]);
  const mine = () => { free.current = Date.now(); };
  if (!l) return <div className="now-scroll">{q.error ? <p className="soft none-next">There are no lyrics for this song.</p> : <p className="soft none-next">Looking for the lyrics</p>}</div>;
  if (!l.lines.length) return <div className="now-scroll"><p className="soft none-next">There are no lyrics for this song.</p></div>;
  return <div className={l.synced ? 'now-scroll words synced' : 'now-scroll words'} ref={box} onWheel={mine} onTouchMove={mine}>{l.lines.map((x, i) => (l.synced ? <button key={i} className={i === at ? 'sung' : 'to-sing'} aria-current={i === at || undefined} onClick={() => { free.current = 0; m.seek(x.at ?? 0); }}>{x.text || '♪'}</button> : <p key={i}>{x.text || '\u00a0'}</p>))}<small className="soft">Lyrics from {l.from}</small></div>;
}
function useLine(l: Parameters<typeof lineAt>[0] | undefined) { const m = useMusic(), [at, set] = useState(-1); useEffect(() => { const f = () => set(l ? lineAt(l, m.position) : -1); f(); return m.onClock(f); }, [m, l]); return at; }
function Sleep() {
  const m = useMusic(), s = useMusicState(), left = typeof s.sleep === 'number' ? Math.max(1, Math.round((s.sleep - Date.now()) / 60_000)) : 0;
  return <Pop button={(b) => <button className="ctl" aria-pressed={s.sleep !== null} aria-label="Sleep timer" title={left ? `Stops in ${left} min` : 'Sleep timer'} {...b}><I n="moon" /></button>}>{(c) => <><h3>{left ? `Stops in ${left} min` : 'Stop the music'}</h3>{SLEEPS.map((x) => <button key={x} role="menuitem" onClick={() => { c(); m.setSleep(x); toast(`The music stops in ${x} min`); }}>In {span(x * 60)}</button>)}<button role="menuitemradio" aria-checked={s.sleep === 'song'} onClick={() => { c(); m.setSleep('song'); }}>After this song</button>{s.sleep !== null && <button role="menuitem" onClick={() => { c(); m.setSleep(null); }}>Turn the timer off</button>}</>}</Pop>;
}
function SoundMenu({ t }: { t: Track }) {
  const m = useMusic(), [, again] = useState(0), on = (f: () => void) => () => { f(); again((n) => n + 1); };
  return <Pop button={(b) => <button className="ctl" aria-label="Sound" title="Sound" {...b}><I n="sliders" /></button>}>{() => <><h3>{soundOf(t)}</h3>{SOUND_QUALITIES.map(([k, n]) => <button key={k} role="menuitemradio" aria-checked={m.quality === k} onClick={on(() => m.setQuality(k))}>{n}</button>)}<label className="line"><b className="grow">Same loudness for all songs</b><input type="checkbox" role="switch" className="switch" checked={m.level} onChange={on(() => m.setLevel(!m.level))} /></label></>}</Pop>;
}
