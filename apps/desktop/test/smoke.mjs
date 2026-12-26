// Opens the app, lets it play a clip from a pretend server, and takes pictures of the screen.
//   cargo build --features drive && node test/smoke.mjs <program> <folder for the pictures>
// It writes the app's settings, so it only runs where there are none yet.
import { spawn, execFileSync } from 'node:child_process';
import { existsSync, mkdirSync, readFileSync, statSync, writeFileSync, createReadStream } from 'node:fs';
import { createServer } from 'node:http';
import { homedir } from 'node:os';
import { join, resolve } from 'node:path';
import { createInterface } from 'node:readline';

const [program, out = '.'] = process.argv.slice(2), clip = join(import.meta.dirname, 'clip'), win = process.platform === 'win32', mac = process.platform === 'darwin'; mkdirSync(out, { recursive: true });
const wait = (ms) => new Promise((r) => setTimeout(r, ms)), bad = [];
const check = (what, ok, more = '') => { console.log(`${ok ? 'ok  ' : 'FAIL'} ${what}: ${more}`); if (!ok) bad.push(what); };

/* The pretend server */
let mode = ''; const told = [];
const film = { id: 1, kind: 'movie', title: 'Green', year: 2026, overview: '', genres: [], people: [], similar: [], files: [], hue: 150, state: 'local', position: 0, progress: null, runtime: 1, backdrop: null, poster: null, logo: null, left: 0, listed: false, watched: false, tagline: '', certificate: null, rating: null };
const me = { id: 1, name: 'Sam', admin: false, live: false, record: false, remote: true, hue: 246, libraries: null, maxAge: null, streams: 0, request: 0, asks: {}, discover: false, hasLive: false, local: true, paused: false, waiting: 0, addresses: { lan: null, remote: null } };
const server = createServer(async (q, a) => {
  const path = q.url.split('?')[0], say = (o, s = 200) => { a.writeHead(s, { 'content-type': 'application/json' }); a.end(JSON.stringify(o)); }; let body = ''; for await (const c of q) body += c;
  if (path === '/api/server') return say({ app: 'mako', id: 'smoke', name: 'Smoke', local: true, setup: false, users: [], version: '0' });
  if (path.startsWith('/api/stream/')) {
    const f = join(clip, path.split('/').pop()), size = statSync(f, { throwIfNoEntry: false })?.size; if (!size) return say({}, 404);
    const m = /bytes=(\d+)-(\d*)/.exec(q.headers.range ?? ''), from = m ? +m[1] : 0, to = m?.[2] ? Math.min(+m[2], size - 1) : size - 1;
    a.writeHead(m ? 206 : 200, { 'content-type': f.endsWith('m3u8') ? 'application/vnd.apple.mpegurl' : f.endsWith('mkv') ? 'video/x-matroska' : 'video/mp4', 'content-length': to - from + 1, 'accept-ranges': 'bytes', ...(m && { 'content-range': `bytes ${from}-${to}/${size}` }) });
    return createReadStream(f, { start: from, end: to }).pipe(a);
  }
  if (q.headers.authorization !== 'Bearer smoke-key') return say({ error: 'Who is this?' }, 401);
  if (path === '/api/me') return say(me);
  if (path === '/api/play' && q.method === 'POST') {
    const whole = JSON.parse(body).caps.containers.includes('mkv'); mode = whole ? 'the file itself' : 'in pieces';
    return say({ id: 's', mode: whole ? 'direct' : 'remux', url: `/api/stream/s/${whole ? 'clip.mkv' : 'index.m3u8'}`, hls: !whole, offset: 0, start: 0, duration: 24, title: 'Green', subtitle: '', art: null, titleId: 1, height: 720, audio: [{ index: 0, lang: 'eng', title: '', codec: 'aac', channels: 1, default: true }], audioIndex: 0, subs: [], markers: [], chapters: [], next: null });
  }
  if (path.startsWith('/api/play/')) { if (body) told.push(JSON.parse(body)); return say({}); }
  say(path === '/api/titles/1' ? film : path === '/api/home' ? { continue: [], empty: false, hero: [], rows: [] } : path === '/api/together' ? [] : { items: [], total: 0 });
}).listen(0, '127.0.0.1'); await new Promise((r) => server.once('listening', r));

/* The app */
const home = win ? process.env.APPDATA : mac ? join(homedir(), 'Library/Application Support') : process.env.XDG_CONFIG_HOME ?? join(homedir(), '.config'), dir = join(home, 'app.mako.desktop'), file = join(dir, 'server.json');
if (existsSync(file)) { console.error(`${file} is there already. This is for a computer where nobody uses Mako.`); process.exit(2); }
mkdirSync(dir, { recursive: true }); writeFileSync(file, JSON.stringify({ id: 'smoke', name: 'Smoke', addresses: [`http://127.0.0.1:${server.address().port}`], token: 'smoke-key' }));
const app = spawn(resolve(program), { stdio: ['pipe', 'pipe', 'inherit'] }), asked = new Map(); let n = 0, ended; app.on('exit', (c) => { ended = c ?? 'killed'; });
createInterface(app.stdout).on('line', (l) => { const m = /^@(\d+) (.*)/.exec(l); if (m) asked.get(+m[1])?.(m[2]); else console.log('app:', l); });
/** Runs code in the page and gives back what it returns. */
const page = (code, ms = 15_000) => new Promise((r) => { const id = ++n, t = setTimeout(() => r('(no answer)'), ms); asked.set(id, (x) => { clearTimeout(t); r(x); }); app.stdin.write(`(async()=>{let r;try{r=await(async()=>{${code}})()}catch(e){r='ERR '+e}window.__TAURI_INTERNALS__.invoke('said',{text:('@${id} '+r).replace(/\\n/g,' / ')})})()\n`); });
const shot = (name) => {
  const to = resolve(out, `${name}.png`);
  try {
    if (win) execFileSync('powershell', ['-NoProfile', '-Command', `Add-Type -AssemblyName System.Windows.Forms,System.Drawing; $b=[System.Windows.Forms.Screen]::PrimaryScreen.Bounds; $i=New-Object System.Drawing.Bitmap $b.Width,$b.Height; $g=[System.Drawing.Graphics]::FromImage($i); $g.CopyFromScreen(0,0,0,0,$i.Size); $i.Save('${to}')`]);
    else if (mac) execFileSync('screencapture', ['-x', to]);
  } catch (e) { console.log('no picture:', e.message); }
};

const times = `document.querySelector('.times')?.textContent`, wake = `document.querySelector('.watch')?.dispatchEvent(new PointerEvent('pointermove',{bubbles:true}));`, key = (k) => `document.body.dispatchEvent(new KeyboardEvent('keydown',{key:'${k}',bubbles:true,cancelable:true}));`, sec = (x) => +(/0:(\d+)/.exec(x)?.[1] ?? -1);
await wait(12_000); shot('1-home');
const first = await page(`return location.href+' '+document.body.innerText.slice(0,80)`); check('the page is there and signed in', /Home/.test(first), first);
check('the page does not know the key', !(await page('return JSON.stringify({...localStorage})+document.cookie')).includes('smoke-key') && readFileSync(file, 'utf8').includes('smoke-key'));
await page(`history.pushState({},'','/watch/movie/1');dispatchEvent(new PopStateEvent('popstate',{state:{}}));`);
// The first video on a borrowed computer can take a while.
let a = ''; for (let i = 0; i < 45 && !(sec(a) > 0); i++) { await wait(1000); a = await page(`${wake}return ${times}`); }
await wait(300); shot('2-playing'); await wait(2500); const b = await page(`return ${times}`); check('it plays', sec(a) > 0 && sec(b) > sec(a), `${a}, then ${b}, ${mode}`);
await page(`${key(' ')}await new Promise(r=>setTimeout(r,800))`); const c = await page(`return ${times}`); await wait(1500); check('it pauses', sec(c) > 0 && (await page(`return ${times}`)) === c, c);
await page(`${key('ArrowLeft')}await new Promise(r=>setTimeout(r,1500))`); const d = await page(`return ${times}`); check('it jumps back', sec(d) >= 0 && sec(d) < sec(c), d);
await page(`${key(' ')}${key('f')}await new Promise(r=>setTimeout(r,2500))`); const w = await page(`return innerWidth+' of '+screen.width`); await page(wake); await wait(300); shot('3-full'); check('full screen', /^(\d+) of \1$/.test(w), w);
await page(key('Escape')); await wait(1500); shot('4-window'); await wait(3000); console.log('the player says:', JSON.stringify(told.at(-1)));
check('nothing fell over', ended === undefined, ended ?? 'still running');
app.kill(); server.close(); console.log(bad.length ? `${bad.length} failed` : 'all well'); process.exit(bad.length ? 1 : 0);
