import { useState, useSyncExternalStore } from 'react';
import { bytes, useApi, useSend, type Api, type Download } from '@mako/core';
import { Bar, Dialog, I, toast } from './ui.tsx';

/* Copies the server is making for this browser. They go on while people look at other pages. */
let going: Download[] = []; const ears = new Set<() => void>(), set = (l: Download[]) => { going = l; ears.forEach((f) => f()); };
/** Hands a finished one to the browser, which saves it like any other file. */
function save(api: Api, d: Download) { const a = Object.assign(document.createElement('a'), { href: api.url(d.url), download: '' }); a.hidden = true; document.body.append(a); a.click(); a.remove(); }
async function follow(api: Api, d: Download) {
  set([...going, d]); let bad = 0;
  while (going.some((x) => x.id === d.id)) {
    await new Promise((r) => setTimeout(r, 1500));
    const on = () => going.some((x) => x.id === d.id); if (!on()) break;
    try { const n = await api.get<Download>(`/downloads/${d.id}`); bad = 0; if (!on()) break; if (n.state === 'ready') { save(api, n); toast(`${d.title} is downloading`); break; } if (n.state === 'failed') { toast(n.error || `${d.title} could not be prepared`); break; } set(going.map((x) => (x.id === d.id ? n : x))); }
    catch { if (on() && ++bad > 8) { toast(`${d.title} could not be prepared`); break; } }
  }
  set(going.filter((x) => x.id !== d.id));
}
export function Preparing() {
  const api = useApi(), l = useSyncExternalStore((f) => { ears.add(f); return () => { ears.delete(f); }; }, () => going);
  return l.length > 0 && <ul className="preparing" aria-label="Downloads being prepared">{l.map((d) => <li key={d.id}><div className="grow"><b className="cut">{d.name && d.kind === 'episode' ? `${d.title} · ${d.name}` : d.title}</b><small>{d.state === 'waiting' ? 'Waiting for its turn' : `Preparing, ${Math.round(d.progress * 100)}%`}</small><Bar at={d.progress} busy={d.state === 'waiting'} /></div><button className="icon-btn" aria-label="Cancel" title="Cancel" onClick={() => { set(going.filter((x) => x.id !== d.id)); void api.delete(`/downloads/${d.id}`).catch(() => {}); }}><I n="close" /></button></li>)}</ul>;
}
const SIZES = [[1080, '1080p', 'Good on any screen'], [720, '720p', 'Fine on phones and tablets'], [480, '480p', 'Smallest']] as const;
export function DownloadDialog({ kind, id, file, name, height, onClose }: { kind: 'movie' | 'episode'; id: number; file?: number; name: string; height?: number; onClose: () => void }) {
  const api = useApi(), [q, setQ] = useState(0), go = useSend(() => api.post<Download>('/downloads', { kind, id, file, quality: q }), (d) => { if (d.state === 'ready') { save(api, d); toast(`${d.title} is downloading, ${bytes(d.size)}`); } else { toast('The server prepares it. It downloads by itself when it is ready.'); void follow(api, d); } onClose(); });
  return <Dialog title={`Download ${name}`} onClose={onClose}><p className="soft" style={{ marginTop: -8 }}>To watch without a connection. The Mako app on phones and tablets can keep downloads too, and remembers where you stopped.</p>
    <div className="choices" role="radiogroup" aria-label="Quality"><button role="radio" aria-checked={q === 0} onClick={() => setQ(0)}><span className="grow"><b>Original</b><small>The file as it is, at once. Not every device plays every file.</small></span></button>
      {SIZES.filter(([h]) => !height || h <= height + 80).map(([h, n, why]) => <button key={h} role="radio" aria-checked={q === h} onClick={() => setQ(h)}><span className="grow"><b>{n}</b><small>{why}. An MP4 that plays everywhere. The server makes it first.</small></span></button>)}</div>
    {go.error && <p className="err" role="alert">{go.error}</p>}
    <div className="acts end"><button className="btn" onClick={onClose}>Cancel</button><button className="btn main" disabled={go.busy} onClick={() => go.send()}><I n="save" />Download</button></div></Dialog>;
}
