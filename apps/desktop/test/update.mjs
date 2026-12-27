// Lets an installed app update itself from a pretend release, and looks whether the new one is there and running.
//   cargo build --features drive && node test/update.mjs <program> <the new installer or package> [an older one]
//   apt and dnf do nothing when the same version is there already, so they need the older one.
// It installs Mako on this computer, so it only runs where that is not there yet.
import { execFileSync, spawn } from 'node:child_process';
import { createHash, generateKeyPairSync, sign } from 'node:crypto';
import { copyFileSync, existsSync, mkdirSync, readFileSync, rmSync } from 'node:fs';
import { createServer } from 'node:http';
import { homedir } from 'node:os';
import { basename, join, resolve } from 'node:path';
import { createInterface } from 'node:readline';

const [program, file, first = file] = process.argv.slice(2).map((x) => resolve(x)), win = process.platform === 'win32', mac = process.platform === 'darwin', wait = (ms) => new Promise((r) => setTimeout(r, ms)), bad = [];
const check = (what, ok, more = '') => { console.log(`${ok ? 'ok  ' : 'FAIL'} ${what}: ${more}`); if (!ok) bad.push(what); };
const run = (c, ...a) => execFileSync(c, a, { encoding: 'utf8' }), hash = (b) => createHash('sha256').update(b).digest('hex'), version = /\d+\.\d+\.\d+/.exec(basename(file))[0];

/* What is installed, with the program for tests in its place */
const at = win ? join(process.env.LOCALAPPDATA, 'Mako', 'mako-desktop.exe') : mac ? join(homedir(), 'Applications/Mako.app/Contents/MacOS/mako-desktop') : '/usr/bin/mako-desktop';
if (existsSync(at)) { console.error(`${at} is there already. This is for a computer where nobody uses Mako.`); process.exit(2); }
if (win) run(first, '/S');
else if (mac) { mkdirSync(join(homedir(), 'Applications'), { recursive: true }); mkdirSync('/tmp/mako-disk', { recursive: true }); run('hdiutil', 'attach', '-nobrowse', '-readonly', '-mountpoint', '/tmp/mako-disk', first); run('ditto', '/tmp/mako-disk/Mako.app', join(homedir(), 'Applications/Mako.app')); run('hdiutil', 'detach', '/tmp/mako-disk'); }
else run(...(file.endsWith('.deb') ? ['apt-get', 'install', '-y'] : file.endsWith('.rpm') ? ['dnf', 'install', '-y', '--nogpgcheck'] : ['pacman', '-U', '--noconfirm']), first);
check('the first one is installed', existsSync(at), at); const before = hash(readFileSync(at));
copyFileSync(program, at); if (mac) run('codesign', '--force', '--deep', '-s', '-', join(homedir(), 'Applications/Mako.app'));
const old = hash(readFileSync(at)); check('the one for tests took its place', old !== before);

/* The pretend release */
const { publicKey, privateKey } = generateKeyPairSync('ed25519'), name = basename(file), body = readFileSync(file); let list = `${hash(body)}  ${name}\n`, forged = true;
const server = createServer((q, a) => {
  const f = q.url.split('/').pop(), say = (b) => { a.writeHead(200, { 'content-length': b.length }); a.end(b); };
  if (f === 'latest') say(Buffer.from(JSON.stringify({ tag_name: `v${version}`, body: '- **New:** everything.' }))); else if (f === 'SHA256SUMS') say(Buffer.from(list));
  else if (f === 'SHA256SUMS.sig') say(Buffer.from(sign(null, Buffer.from(forged ? 'something else' : list), privateKey).toString('hex'))); else if (f === name) say(body); else { a.writeHead(404); a.end(); }
}).listen(0, '127.0.0.1'); await new Promise((r) => server.once('listening', r)); const here = `http://127.0.0.1:${server.address().port}`;

const app = spawn(at, { stdio: ['pipe', 'pipe', 'inherit'], env: { ...process.env, MAKO_VERSION: '0.0.1', MAKO_LATEST: `${here}/latest`, MAKO_FILES: here, MAKO_UPDATE_KEY: publicKey.export({ type: 'spki', format: 'der' }).subarray(-32).toString('hex') } }), asked = new Map(); let n = 0, ended = false; app.on('exit', () => { ended = true; }); app.stdin.on('error', () => {});
createInterface(app.stdout).on('line', (l) => { const m = /^@(\d+) (.*)/.exec(l); if (m) asked.get(+m[1])?.(m[2]); });
const page = (code, ms = 180_000) => new Promise((r) => { const id = ++n, t = setTimeout(() => r('(no answer)'), ms); asked.set(id, (x) => { clearTimeout(t); r(x); }); app.stdin.write(`(async()=>{const go=window.__TAURI_INTERNALS__.invoke;let r;try{r=await(async()=>{${code}})()}catch(e){r='ERR '+e}go('said',{text:'@${id} '+String(r).replace(/\\s+/g,' ')})})()\n`); });
const get = () => page(`let most=0;await go('fetch_update',{version:'${version}',at:'__CHANNEL__:'+window.__TAURI_INTERNALS__.transformCallback((m)=>{most=Math.max(most,m.message??0)})});return 'got '+most`);
await wait(10_000);
const latest = await page(`return JSON.stringify(await go('latest'))`); check('it sees the new version and can replace itself', latest.includes(`v${version}`) && latest.includes('"self":true'), latest);
const no = await get(); check('it refuses what somebody else signed', /not signed by Mako/.test(no), no); forged = false;
const right = list; list = `${hash('x')}  ${name}\n`; const broken = await get(); check('it refuses a damaged download', /damaged/.test(broken), broken); list = right;
check('nothing has changed so far', hash(readFileSync(at)) === old);
const got = await get(); check('it downloads', /^got/.test(got), got);
void page(`await go('install_update')`).then((x) => { if (x.startsWith('ERR')) console.log('app:', x); });
for (let i = 0; i < 90 && !(ended && existsSync(at)); i++) await wait(1000);
const now = () => { try { return hash(readFileSync(at)); } catch { return old; } }; for (let i = 0; i < 60 && now() === old; i++) await wait(1000); await wait(2000);
check('the old one has gone', ended); check('the new one is in its place', first === file ? now() === before : ![old, before].includes(now()));
const look = () => (win ? run('tasklist', '/FI', 'IMAGENAME eq mako-desktop.exe') : run('ps', 'ax', '-o', 'command')).split('\n').filter((l) => l.trim().startsWith(win ? 'mako-desktop' : at)); let running = [], took = 0;
// It has to stay open too, not just start.
for (; took < 90 && !running.length; took++) { await wait(1000); running = look(); } await wait(5000); running = look(); check('and it runs', running.length > 0, `after ${took} s, ${running.join(' | ')}`);
if (win && !running.length) console.log(run('tasklist', '/V').split('\n').filter((l) => /mako|setup|explorer|webview/i.test(l)).join('\n'));
try { if (win) run('taskkill', '/F', '/IM', 'mako-desktop.exe'); else run('pkill', '-f', `^${at}`); } catch { /* it was not running */ }
if (mac) rmSync(join(homedir(), 'Applications/Mako.app'), { recursive: true, force: true });
server.close(); console.log(bad.length ? `${bad.length} failed` : 'all well'); process.exit(bad.length ? 1 : 0);
