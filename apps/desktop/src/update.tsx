import { useEffect, useState } from 'react';
import { useLocation } from 'react-router';
import { Channel, invoke } from '@tauri-apps/api/core';
import { ago, readRelease, RELEASES, serverBehind, updateNote, Updates, useMe, useServer, useUpdates, whatsNew, type Release } from '@mako/core';
import { Bar, Dialog, I, prefs } from '../../web/src/ui.tsx';
import { Pane } from '../../web/src/pages/admin.tsx';
import { version } from '../package.json';

/** Set by the platform file, which knows the players. */
export const playing = { now: () => false };
const updates = new Updates({
  current: version, prefs, busy: () => playing.now(),
  find: async () => { const r = await invoke<{ tag_name?: string; body?: string; self: boolean }>('latest'); return readRelease(r, r.self); },
  get: (v, at) => { const c = new Channel<number>(); c.onmessage = at; return invoke('fetch_update', { version: v, at: c }); },
  install: () => invoke('install_update'),
});
const linux = /Linux/.test(navigator.userAgent), page = (r: Release) => open(`${RELEASES}/tag/v${r.version}`);

function News({ r, go, onClose }: { r: Release; go?: () => void; onClose: () => void }) {
  const list = whatsNew(r.notes, ['Desktop', 'Web', 'Windows', 'macOS', 'Mac', 'Linux']);
  return <Dialog title={`New in Mako ${r.version}`} onClose={onClose}>{list.length ? <ul className="whats-new">{list.map((x, i) => <li key={i}>{x.lead && <b>{x.lead}</b>}{x.text}</li>)}</ul> : <p className="soft">Small fixes.</p>}
    <div className="acts end"><button className="btn quiet" onClick={() => page(r)}>All changes</button>{go && <button className="btn main" onClick={() => { onClose(); go(); }}>{r.self ? 'Update' : 'Download'}</button>}</div></Dialog>;
}
/** What the update is doing, in words, and the button that comes next. */
function useSteps() {
  const s = useUpdates(updates), r = s.release, go = () => { if (r) { if (s.step === 'ready') void updates.install(); else if (r.self) void updates.get(); else page(r); } };
  const line = s.error || (s.step === 'getting' ? `Downloading, ${Math.floor(s.at * 100)}%` : s.step === 'installing' ? (linux ? 'Installing. Your system asks for your password.' : 'Installing. Mako starts again by itself.') : s.step === 'ready' ? 'Downloaded. Installing it starts Mako again.' : '');
  return { s, r, go, line, busy: s.step === 'getting' || s.step === 'installing', label: s.step === 'ready' ? 'Install' : s.error ? 'Try again' : r?.self === false ? 'Download' : 'Update' };
}
/** Sits in a corner of the pages, never over a video. */
export function UpdateNote() {
  const { s, r, go, line, busy, label } = useSteps(), at = useLocation().pathname, me = useMe().data, server = useServer().data, what = updateNote(s, server?.version, !!me?.admin), [news, setNews] = useState(false);
  useEffect(() => updates.start(), []);
  if (!r || !what || at.startsWith('/live') || at === '/settings/app') return null;
  return <><aside className="update" aria-label="Update" aria-live="polite">
    <header><b>{s.step === 'getting' || s.step === 'installing' ? `Mako ${r.version}` : s.step === 'ready' ? `Mako ${r.version} is ready` : `Mako ${r.version} is available`}</b>{!busy && s.step !== 'ready' && <button className="icon-btn" onClick={() => updates.later()} aria-label="Not now" title="Not now"><I n="close" /></button>}</header>
    <p className={s.error ? 'err' : 'soft'}>{line || (what === 'server' ? `Update your server first. It still runs ${server?.version}.` : `You have ${version}.`)}</p>
    {s.step === 'getting' && <Bar at={s.at} />}
    {!busy && <div className="acts">{what === 'offer' && <button className="btn main" onClick={go}>{label}</button>}<button className="btn quiet" onClick={() => setNews(true)}>What's new</button></div>}
  </aside>{news && <News r={r} go={what === 'offer' ? go : undefined} onClose={() => setNews(false)} />}</>;
}
/** The page under Settings. */
export function AppPage() {
  const { s, r, go, line, busy, label } = useSteps(), server = useServer().data?.version, behind = !!r && serverBehind(server, r.version), [news, setNews] = useState(false);
  return <Pane title="This app" lead={`Mako ${version} for ${linux ? 'Linux' : /Mac/.test(navigator.userAgent) ? 'Mac' : 'Windows'}.`}><section className="group"><h2>Updates</h2>
    <label className="line"><span className="grow"><b>Tell me about new versions</b><p>Mako asks GitHub when it opens and once a day. Nothing is installed until you say so.</p></span><input type="checkbox" role="switch" className="switch" checked={s.on} onChange={(e) => updates.turn(e.target.checked)} /></label>
    <div className="line"><div className="grow"><b>{r ? `Mako ${r.version} is available` : s.step === 'checking' ? 'Looking for a new version' : s.checked ? 'You have the latest version' : 'Not checked yet'}</b><p className={s.error ? 'err' : undefined}>{line || (behind ? `The server still runs ${server}. It has to be updated first.` : r && !r.self ? 'This copy cannot replace itself, so it opens the page to download from.' : s.checked ? `Checked ${ago(s.checked / 1000).toLowerCase()}` : '')}</p>{s.step === 'getting' && <Bar at={s.at} />}</div>
      {r && !busy && <button className="btn quiet" onClick={() => setNews(true)}>What's new</button>}{r && !behind ? !busy && <button className="btn main" onClick={go}>{label}</button> : <button className="btn" disabled={s.step !== 'idle'} onClick={() => void updates.check()}><I n="refresh" />Check now</button>}</div>
  </section>{r && news && <News r={r} go={behind ? undefined : go} onClose={() => setNews(false)} />}</Pane>;
}
