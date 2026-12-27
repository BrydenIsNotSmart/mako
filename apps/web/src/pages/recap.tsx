import { Link, useSearchParams } from 'react-router';
import { date, plural, useApi, useRecap, type Recap, type RecapTop } from '@mako/core';
import { Bars, KINDS, Ranked } from '../charts.tsx';
import { Empty, Loading, Logo, Problem, useTitleTag } from '../ui.tsx';

const MONTHS = ['Jan', 'Feb', 'Mar', 'Apr', 'May', 'Jun', 'Jul', 'Aug', 'Sep', 'Oct', 'Nov', 'Dec'];
const LONG_MONTHS = ['January', 'February', 'March', 'April', 'May', 'June', 'July', 'August', 'September', 'October', 'November', 'December'];
const hrs = (h: number) => (h >= 10 ? `${Math.round(h).toLocaleString()} hours` : h >= 1 ? `${h.toFixed(1)} hours` : `${Math.round(h * 60)} minutes`);
/** The day it is where the browser is, as the server worked it out for this time zone. */
// The server counted the days with today's offset, so it is taken off the same way, also for days in the other half of the year.
const ymd = (t: number) => new Date((t - new Date().getTimezoneOffset() * 60) * 1000).toISOString().slice(0, 10);
const hourName = (h: number) => (h === 0 ? 'midnight' : h === 12 ? 'noon' : h < 12 ? `${h} AM` : `${h - 12} PM`);
/** What the one word means, in a sentence. */
const KIND_LINES: Record<string, string> = {
  'Binge watcher': 'Once a show has you, you watch it in long runs.',
  'Channel surfer': 'Live TV is where you spend most of your time.',
  'Night owl': 'Most of your watching happens late at night.',
  'Early bird': 'You like to watch in the morning.',
  'Weekend watcher': 'Saturdays and Sundays are when you watch.',
  'Film lover': 'Movies make up most of your time.',
  'Series devotee': 'TV shows make up most of your time.',
  'All-rounder': 'A bit of everything: movies, shows and more.',
  'Just getting started': 'Watch a little more and this page fills up.',
};

export function RecapPage() {
  const [q, setQ] = useSearchParams(), year = Number(q.get('year')) || undefined, r = useRecap(year);
  useTitleTag(r.data ? `Your ${r.data.year}` : 'Your year');
  if (r.error) return <Problem error={r.error} retry={() => void r.refetch()} />;
  if (!r.data) return <Loading />;
  const d = r.data;
  return <div className="recap" style={r.isPlaceholderData ? { opacity: 0.5 } : undefined}>
    {d.years.length > 1 && <div className="chips" role="group" aria-label="Year">{d.years.map((y) => <button key={y} className="chip" aria-pressed={y === d.year} onClick={() => setQ({ year: String(y) }, { replace: true })}>{y}</button>)}</div>}
    {d.sittings === 0 ? <Empty title={`Nothing watched in ${d.year}`}><p>Play something, and this page tells you about your year: what you watched most, when, and what kind of watcher you are.</p><Link className="btn main" to="/">Find something</Link></Empty> : <Body d={d} />}
  </div>;
}
function Body({ d }: { d: Recap }) {
  const change = d.lastYear ? (d.hours - d.lastYear) / d.lastYear : null, split = ([['movies', 'movie'], ['shows', 'episode'], ['live', 'channel'], ['recordings', 'recording']] as const).map(([k, kind]) => ({ k, share: d.split[k], kind: KINDS.find((x) => x[0] === kind)! })).filter((x) => x.share > 0.005);
  const topMonth = d.months.indexOf(Math.max(...d.months));
  return <>
    <section className="recap-hero">
      <p className="kicker">{d.name}, your {d.year}</p>
      <h1><b>{hrs(d.hours).split(' ')[0]}</b> {hrs(d.hours).split(' ')[1]} of watching</h1>
      <p className="recap-kind"><span>{d.kind}</span>{KIND_LINES[d.kind]}</p>
      <div className="split" role="img" aria-label={split.map((x) => `${x.kind[1]} ${Math.round(x.share * 100)}%`).join(', ')}>{split.map((x) => <i key={x.k} style={{ flexGrow: x.share, background: x.kind[2] }} />)}</div>
      <ul className="split-keys">{split.map((x) => <li key={x.k}><i style={{ background: x.kind[2] }} />{x.kind[1]} <b>{Math.round(x.share * 100)}%</b></li>)}</ul>
    </section>
    <ul className="tiles">
      {d.movies > 0 && <li><b>{d.movies.toLocaleString()}</b><span>{d.movies === 1 ? 'movie' : 'movies'}</span></li>}
      {d.episodes > 0 && <li><b>{d.episodes.toLocaleString()}</b><span>{d.episodes === 1 ? 'episode' : 'episodes'}{d.shows ? ` of ${plural(d.shows, 'show')}` : ''}</span></li>}
      <li><b>{d.days.toLocaleString()}</b><span>days with something on</span></li>
      {d.streak > 1 && <li><b>{d.streak.toLocaleString()}</b><span>days in a row, your longest run</span></li>}
    </ul>
    <section className="facts-grid">
      {d.busiest && <p><small>Biggest day</small><b>{date(ymd(d.busiest.day))}</b><span>{hrs(d.busiest.hours)}</span></p>}
      {d.binge && <p><small>Longest run</small><b>{d.binge.episodes} episodes of {d.binge.title}</b><span>in one day</span></p>}
      <p><small>Favorite time</small><b>Around {hourName(d.peak)}</b><span>{LONG_MONTHS[topMonth]} was your busiest month</span></p>
      {change !== null && <p><small>Against {d.year - 1}</small><b>{Math.abs(change) < 0.05 ? 'About the same' : `${Math.round(Math.abs(change) * 100)}% ${change > 0 ? 'more' : 'less'}`}</b><span>{hrs(d.lastYear!)} the year before</span></p>}
    </section>
    <div className="recap-ranks">
      {d.topShows.length > 0 && <Ranked title="Your shows" items={d.topShows.map((t, i) => rank(t, i, `${plural(t.times, 'episode')}`))} none="" />}
      {d.topMovies.length > 0 && <Ranked title="Your movies" items={d.topMovies.map((t, i) => rank(t, i, t.times > 1 ? `watched ${t.times} times` : ''))} none="" />}
      {d.topChannels.length > 0 && <Ranked title="Your channels" items={d.topChannels.map((t, i) => rank(t, i, `${plural(t.times, 'visit')}`))} none="" />}
      {d.genres.length > 0 && <Ranked title="Your genres" items={d.genres.map((g) => ({ key: g.name, name: g.name, value: g.hours, text: hrs(g.hours) }))} none="" />}
    </div>
    <Bars unit=" h" title="Month by month" head="Watched" show={hrs} marks={d.months.map((h, i) => ({ label: MONTHS[i], long: `${LONG_MONTHS[i]} ${d.year}`, value: h || null, note: '' }))} />
    <Bars unit=" h" title="Time of day" head="Watched" show={hrs} marks={d.hoursOfDay.map((h, i) => ({ label: hourName(i), long: `${hourName(i)} to ${hourName((i + 1) % 24)}`, value: h || null, note: '' }))} />
    <p className="soft small" style={{ paddingBottom: 40 }}>Only you see this page. It is made on your own server from what you played here, and nothing leaves it.</p>
  </>;
}
function rank(t: RecapTop, i: number, note: string) {
  return { key: `${t.kind}${t.id ?? t.title}${i}`, name: t.title, value: t.hours, text: hrs(t.hours), note: note || undefined, pic: <Pic t={t} /> };
}
function Pic({ t }: { t: RecapTop }) {
  if (t.kind === 'channel') return <Logo id={(t.art ?? '').replace('logo:', '')} name={t.title} has={!!t.art} />;
  const api = useApi(), src = t.kind === 'channel' || !t.art || t.art.startsWith('frame:') || t.art.startsWith('logo:') || t.art.startsWith('rec:') ? null : api.image(t.art, 120);
  const body = src ? <img src={src} alt="" loading="lazy" /> : <span aria-hidden="true">{t.title.slice(0, 1)}</span>;
  return t.id && t.kind !== 'channel' ? <Link className="recap-pic" to={`/title/${t.id}`} aria-label={t.title}>{body}</Link> : <span className="recap-pic">{body}</span>;
}
