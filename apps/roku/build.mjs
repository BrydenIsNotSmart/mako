// Turns the shared colours, icons and fonts into files a Roku can read, compiles the app and packs it.
//   node build.mjs             release/mako-roku.zip
//   node build.mjs --check     only looks for mistakes
//   node build.mjs --install   also sends it to a Roku in developer mode: ROKU_HOST=192.168.1.30 ROKU_PASSWORD=… pnpm run install:tv
import { copyFileSync, cpSync, mkdirSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { execFileSync } from 'node:child_process';
import { createRequire } from 'node:module';
import path from 'node:path';
import { Resvg } from '@resvg/resvg-js';
import { BACK_NAMES, BACKS, CORNER_NAMES, CORNERS, GENRE, GENRES, HUE, HUE_NAMES, HUES, LOGO_NAMES, LOGOS, palette } from '../../packages/core/src/theme.ts';
import { icons, mark } from '../../packages/core/src/icons.ts';
import { faces } from '../../packages/core/src/faces.ts';
import { LANG } from '../../packages/core/src/format.ts';

const here = import.meta.dirname, out = `${here}/build/src`, images = `${out}/images`, fonts = `${here}/../native/assets/fonts`, version = JSON.parse(readFileSync(`${here}/../native/package.json`, 'utf8')).version ?? '0.1.0';
rmSync(`${here}/build`, { recursive: true, force: true });
cpSync(`${here}/src`, out, { recursive: true });
for (const d of [images, `${images}/icons`, `${images}/faces`, `${out}/fonts`]) mkdirSync(d, { recursive: true });
for (const w of ['400', '500', '600', '700', '800', 'Wide']) copyFileSync(`${fonts}/Archivo-${w}.ttf`, `${out}/fonts/Archivo-${w}.ttf`);

const draw = (file, svg, font) => writeFileSync(`${images}/${file}.png`, new Resvg(svg, { font: { loadSystemFonts: false, fontFiles: font ? [`${fonts}/Archivo-Wide.ttf`] : [] } }).render().asPng());
const svg = (w, h, body) => `<svg xmlns="http://www.w3.org/2000/svg" width="${w}" height="${h}" viewBox="0 0 ${w} ${h}">${body}</svg>`;

/* Everything is white: the app colours it with blendColor. Sizes are for a 1920 wide screen. */
for (const [name, paths] of Object.entries(icons)) draw(`icons/${name}`, `<svg xmlns="http://www.w3.org/2000/svg" width="80" height="80" viewBox="0 0 24 24">${paths.map((p) => (p.fill ? `<path d="${p.d}" fill="#fff"/>` : `<path d="${p.d}" fill="none" stroke="#fff" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"/>`)).join('')}</svg>`);
for (const [name, [solid, cut]] of Object.entries(faces)) draw(`faces/${name}`, `<svg xmlns="http://www.w3.org/2000/svg" width="144" height="144" viewBox="0 0 24 24"><mask id="m"><rect width="24" height="24" fill="#fff"/>${cut && `<path d="${cut}" fill="#000"/>`}</mask><path d="${solid}" fill="#fff" mask="url(#m)"/></svg>`);
/** The mark in a square of side s. Without its fin it is the first moment of the opening animation. */
const logo = (x, y, s, fin = true) => { const [a, b, w] = mark.box.split(' ').map(Number); return `<g transform="translate(${x} ${y}) scale(${s / w}) translate(${-a} ${-b})"><path d="${fin ? mark.glyph : mark.play}" fill-rule="evenodd" fill="${mark.white}"/><path d="${mark.water}" fill="${mark.blue}"/></g>`; };
draw('spinner', svg(80, 80, '<circle cx="40" cy="40" r="34" fill="none" stroke="#fff" stroke-opacity=".22" stroke-width="7"/><path d="M40 6a34 34 0 0 1 34 34" fill="none" stroke="#fff" stroke-width="7" stroke-linecap="round"/>'));
// Apart, because everybody picks their own colour for the water.
for (const [n, d, c] of [['mark', mark.glyph, mark.white], ['mark-water', mark.water, '#fff']]) draw(n, `<svg xmlns="http://www.w3.org/2000/svg" width="112" height="112" viewBox="${mark.box}"><path d="${d}" fill-rule="evenodd" fill="${c}"/></svg>`);
// The opening animation moves these over each other: the fin is the colour of the page, and the water hides it until it rises.
for (const [n, d, c] of [['play', mark.play, mark.white], ['fin', mark.fin, '#fff'], ['water', mark.water, '#fff']]) draw(`intro-${n}`, `<svg xmlns="http://www.w3.org/2000/svg" width="400" height="400" viewBox="${mark.box}"><path d="${d}" fill="${c}"/></svg>`);

/** Rounded shapes stretch from their middle pixel. The black dots on the edge say so (a "9-patch"). */
const patch = (file, r, body) => { const n = 2 * r + 2, e = n + 2, mid = r + 1, dot = (x, y, w, h) => `<rect x="${x}" y="${y}" width="${w}" height="${h}" fill="#000"/>`; draw(`${file}.9`, svg(e, e, `<g transform="translate(1 1)">${body(n)}</g><g shape-rendering="crispEdges">${dot(mid, 0, 2, 1)}${dot(0, mid, 1, 2)}${dot(1, e - 1, n, 1)}${dot(e - 1, 1, 1, n)}</g>`)); };
/* Every size, because everybody picks how round corners are. */
const sizes = (a, b) => Array.from({ length: b - a + 1 }, (_, i) => a + i);
for (const r of sizes(2, 96)) patch(`r${r}`, r, (n) => `<rect width="${n}" height="${n}" rx="${r}" fill="#fff"/>`);
/* A TV with a 720p screen of its own shrinks the app, but not the corners of these. The ones it gets are two thirds the size ("-hd").
   A line always keeps its hole: with square corners the line is thicker than the corner is round. */
for (const [name, w, all] of [['ring', 6, sizes(2, 104)], ['thin', 4, sizes(2, 34)], ['ring-hd', 4, sizes(2, 70)], ['thin-hd', 3, sizes(2, 23)]]) for (const r of all) patch(`${name}${r}`, Math.max(r, w), (n) => `<rect x="${w / 2}" y="${w / 2}" width="${n - w}" height="${n - w}" rx="${Math.max(0, r - w / 2)}" fill="none" stroke="#fff" stroke-width="${w}"/>`);
// Around the faces on "Who is watching?", which are bigger than the corners above go.
draw('circle', svg(212, 212, '<circle cx="106" cy="106" r="103" fill="none" stroke="#fff" stroke-width="6"/>'));
// Circles are whole pictures: the corners of a stretched one stay as they are when the remote makes it larger.
for (const d of [24, 48, 96, 200]) draw(`disc${d}`, svg(d, d, `<circle cx="${d / 2}" cy="${d / 2}" r="${d / 2}" fill="#fff"/>`));
for (const d of [88, 108]) draw(`hoop${d}`, svg(d, d, `<circle cx="${d / 2}" cy="${d / 2}" r="${d / 2 - 3}" fill="none" stroke="#fff" stroke-width="6"/>`));
// Rounds a portrait photo into a circle by painting over its outside in the page's colour.
draw('circle-cut', svg(304, 304, '<path fill-rule="evenodd" fill="#fff" d="M0 0H304V304H0ZM152 2A150 150 0 1 0 152 302A150 150 0 1 0 152 2Z"/>'));
/** What is outside a rounded picture, painted in the page's colour: a Roku cannot round a picture itself.
 *  It reaches 2 further out at the corners, because on a 720p screen the picture can end a pixel later than this does. */
for (const r of sizes(2, 96)) { const c = r + 2, one = `M0 0H${c}V2A${r} ${r} 0 0 0 2 ${c}H0Z`; patch(`corner${r}`, c, (n) => [[0, 0, 1, 1], [n, 0, -1, 1], [0, n, 1, -1], [n, n, -1, -1]].map(([x, y, a, b]) => `<path transform="translate(${x} ${y}) scale(${a} ${b})" fill="#fff" d="${one}"/>`).join('')); }

const fade = (file, w, h, stops, dir) => draw(file, svg(w, h, `<defs><linearGradient id="g" ${dir}>${stops.map(([o, a]) => `<stop offset="${o}" stop-color="#fff" stop-opacity="${a}"/>`).join('')}</linearGradient></defs><rect width="${w}" height="${h}" fill="url(#g)"/>`));
const down = 'x1="0" y1="0" x2="0" y2="1"', across = 'x1="0" y1="0" x2="1" y2="0"';
fade('fade-down', 8, 256, [[0, 0], [1, 1]], down); fade('fade-up', 8, 256, [[0, 1], [1, 0]], down);
fade('team-a', 232, 8, [[0, 1], [0.52, 0]], across); fade('team-b', 232, 8, [[0.48, 0], [1, 1]], across);
fade('home-side', 640, 8, [[0, 1], [0.4, 0.69], [0.8, 0]], across); fade('home-foot', 8, 360, [[0.3, 0], [0.78, 1]], down);
fade('title-side', 692, 8, [[0, 1], [0.324, 0.85], [0.72, 0]], across); fade('title-foot', 8, 390, [[0.45, 0], [1, 1]], down);

/* The app's tile on the Roku home screen, and the picture while it starts. */
const page = '#0f1626', name = (x, y, s, anchor = 'start') => `<text x="${x}" y="${y}" font-family="Archivo" font-size="${s}" font-weight="800" fill="#f4f6fb" text-anchor="${anchor}">Mako</text>`;
/** The water of the logo across a picture w wide, from (x, y) on in both directions: one wave is 17.2 of the logo's units, u pixels each. */
const sea = (w, h, x, y, u) => { const p = 17.2 * u, a = 2.4 * u, from = x - Math.ceil(x / p) * p; return `<path d="M${from} ${y}${`c${p * 0.225} 0 ${p * 0.275} ${a} ${p / 2} ${a}s${p * 0.275} ${-a} ${p / 2} ${-a}`.repeat(Math.ceil(w / p) + 1)}V${h}H${from}z" fill="#1a439c"/>`; };
// The poster in the Channel Store is the same picture, so people find Mako again.
for (const [file, w, h] of [['tile-fhd', 540, 405], ['tile-hd', 290, 218]]) { const m = h * 0.55, u = m / 46, x = (w - m) / 2 + m * 0.035, y = h * 0.06; draw(file, svg(w, h, `<rect width="${w}" height="${h}" fill="${mark.tile}"/>${sea(w, h, x + 2.7 * u, y + 32.6 * u, u)}${logo(x, y, m)}${name(w / 2, h * 0.87, h * 0.2, 'middle')}`), true); }
for (const [file, w, h] of [['splash-fhd', 1920, 1080], ['splash-hd', 1280, 720]]) { const m = h * 200 / 1080; draw(file, svg(w, h, `<rect width="${w}" height="${h}" fill="${page}"/>${logo((w - m) / 2, (h - m) / 2, m, false)}`)); }

const bs = (v) => (v === null ? 'invalid' : Array.isArray(v) ? `[${v.map(bs).join(', ')}]` : typeof v === 'object' ? `{ ${Object.entries(v).map(([k, x]) => `"${k}": ${bs(x)}`).join(', ')} }` : typeof v === 'string' ? `"${v}"` : String(v));
writeFileSync(`${out}/components/lib/tokens.bs`, `' Made by build.mjs from packages/core. Do not edit.\nfunction allTokens() as object\n    return { hue: ${HUE}, palette: ${bs(palette)}, genre: ${bs(GENRE)}, backs: ${bs(BACKS)}, corners: ${bs(CORNERS)} }\nend function\n' What the Appearance page offers.\nfunction choices() as object\n    return { hues: ${bs(HUES)}, hueNames: ${bs(HUE_NAMES)}, logos: ${bs(LOGOS)}, logoNames: ${bs(LOGO_NAMES)}, backs: ${bs(BACK_NAMES)}, corners: ${bs(CORNER_NAMES)}, faces: ${bs(Object.keys(faces))}, genres: ${bs(GENRES)} }\nend function\nfunction languages() as object\n    return ${bs(LANG)}\nend function\nfunction appVersion() as string\n    return "${version}"\nend function\n`);
const [major, minor, build] = version.split('.');
writeFileSync(`${out}/manifest`, readFileSync(`${here}/src/manifest`, 'utf8').replace('$MAJOR', major).replace('$MINOR', minor).replace('$BUILD', build));

const require = createRequire(import.meta.url), check = process.argv.includes('--check');
const bsc = path.join(path.dirname(require.resolve('brighterscript/package.json')), 'dist/cli.js');
try { execFileSync(process.execPath, [bsc, '--project', `${here}/bsconfig.json`, '--cwd', here], { stdio: 'inherit' }); execFileSync(process.execPath, [`${here}/lint.mjs`], { stdio: 'inherit' }); } catch { process.exit(1); }
if (!check) {
  const deploy = require('roku-deploy'), release = `${here}/../../release`, zip = `${release}/mako-roku.zip`;
  mkdirSync(release, { recursive: true }); await deploy.zipFolder(`${here}/build/out`, zip); console.log(`Packed ${path.resolve(zip)}`);
  if (process.argv.includes('--install')) { const { ROKU_HOST: host, ROKU_PASSWORD: password } = process.env; if (!host || !password) { console.error('Set ROKU_HOST and ROKU_PASSWORD first.'); process.exit(1); } await deploy.publish({ host, password, outDir: release, outFile: 'mako-roku.zip' }); console.log(`Installed on ${host}`); }
}
