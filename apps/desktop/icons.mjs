// Draws the app's icon from the shared mark and has Tauri make every size of it.
import { mkdirSync, rmSync, writeFileSync } from 'node:fs';
import { execFileSync } from 'node:child_process';
import { Resvg } from '@resvg/resvg-js';
import { mark } from '../../packages/core/src/icons.ts';

const here = import.meta.dirname, [a, b, w, h] = mark.box.split(' ').map(Number), size = 1024, m = 560, k = m / Math.max(w, h);
const svg = `<svg xmlns="http://www.w3.org/2000/svg" width="${size}" height="${size}" viewBox="0 0 ${size} ${size}"><rect x="62" y="62" width="900" height="900" rx="204" fill="#0f1626"/><g transform="translate(${(size - w * k) / 2} ${(size - h * k) / 2}) scale(${k}) translate(${-a} ${-b})"><path d="${mark.glyph}" fill-rule="evenodd" fill="${mark.white}"/><path d="${mark.water}" fill="${mark.blue}"/></g></svg>`;
mkdirSync(`${here}/src-tauri/icons`, { recursive: true }); writeFileSync(`${here}/src-tauri/icons/app.png`, new Resvg(svg).render().asPng());
execFileSync('pnpm', ['tauri', 'icon', 'src-tauri/icons/app.png', '-o', 'src-tauri/icons'], { cwd: here, stdio: 'inherit', shell: process.platform === 'win32' });
for (const x of ['android', 'ios', '64x64.png', 'StoreLogo.png', ...[30, 44, 71, 89, 107, 142, 150, 284, 310].map((n) => `Square${n}x${n}Logo.png`)]) rmSync(`${here}/src-tauri/icons/${x}`, { recursive: true, force: true });
