// Builds the app for TVs with a browser into dist, which the server hands out under /tv.
import { cpSync, mkdirSync, readFileSync, rmSync, writeFileSync, readdirSync, statSync } from 'node:fs';
import { execFileSync } from 'node:child_process';
import path from 'node:path';
import { transformSync } from 'esbuild';

const here = import.meta.dirname, out = `${here}/dist`, dev = process.argv.includes('--dev');
rmSync(out, { recursive: true, force: true });
execFileSync('pnpm', ['exec', 'expo', 'export', '--platform', 'web', '--output-dir', 'dist', ...(dev ? ['--dev'] : [])], { cwd: here, stdio: 'inherit', env: { ...process.env, MAKO_TV: '1', CI: '1', EXPO_NO_TELEMETRY: '1' } });
const files = (d) => readdirSync(d).flatMap((f) => (statSync(`${d}/${f}`).isDirectory() ? files(`${d}/${f}`) : [`${d}/${f}`]));
// The oldest browser this runs in is the one in Samsung's TVs of 2022. A TV never gets a newer one.
const older = readFileSync(`${here}/web/older.js`, 'utf8');
let size = 0;
for (const f of files(out).filter((f) => f.endsWith('.js'))) { const js = transformSync(readFileSync(f, 'utf8'), { target: 'chrome85', minify: !dev, legalComments: 'none' }).code; size += js.length; writeFileSync(f, js); }
const scripts = [...readFileSync(`${out}/index.html`, 'utf8').matchAll(/<script src="([^"]+)" defer><\/script>/g)].map((m) => `<script src="${m[1]}" defer></script>`); if (!scripts.length) throw new Error('No scripts in the page.');
writeFileSync(`${out}/older.js`, transformSync(older, { target: 'chrome85', minify: true }).code);
writeFileSync(`${out}/index.html`, readFileSync(`${here}/web/index.html`, 'utf8').replace('<!-- scripts -->', `<script src="/tv/older.js" defer></script>${scripts.join('')}`));
cpSync(`${here}/web/tv.css`, `${out}/tv.css`); mkdirSync(`${out}/fonts`); for (const w of ['400', '500', '600', '700', '800', 'Wide']) cpSync(`${here}/assets/fonts/Archivo-${w}.ttf`, `${out}/fonts/Archivo-${w}.ttf`);
// The small app on the TV looks for this picture to know that a server has this page.
writeFileSync(`${out}/here.png`, Buffer.from('iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mNkYAAAAAYAAjCB0C8AAAAASUVORK5CYII=', 'base64'));
for (const f of files(out)) if (f.endsWith('.map') || path.basename(f) === 'metadata.json') rmSync(f);
console.log(`TV app: ${Math.round(size / 1024)} KB of code`);
