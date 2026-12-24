// Draws the app's icon, TV banner and opening picture from the shared mark: node art.mjs
import { writeFileSync } from 'node:fs';
import { Resvg } from '@resvg/resvg-js';
import { mark } from '../../packages/core/src/icons.ts';

const here = import.meta.dirname, page = '#0f1626', [bx, by, bw] = mark.box.split(' ').map(Number);
const logo = (x, y, s, fin = true) => `<g transform="translate(${x} ${y}) scale(${s / bw}) translate(${-bx} ${-by})"><path d="${fin ? mark.glyph : mark.play}" fill-rule="evenodd" fill="${mark.white}"/><path d="${mark.water}" fill="${mark.blue}"/></g>`;
const draw = (file, w, h, body) => writeFileSync(`${here}/assets/${file}.png`, new Resvg(`<svg xmlns="http://www.w3.org/2000/svg" width="${w}" height="${h}">${body}</svg>`, { font: { loadSystemFonts: false, fontFiles: [`${here}/assets/fonts/Archivo-Wide.ttf`] } }).render().asPng());

draw('icon', 1024, 1024, `<rect width="1024" height="1024" fill="${mark.tile}"/>${logo(144, 144, 736)}`);
draw('icon-front', 1024, 1024, logo(266, 266, 492)); // Android crops this to whatever shape the phone uses
draw('splash', 720, 720, logo(0, 0, 720, false)); // the first moment of the opening animation in src/intro.tsx
draw('banner', 640, 360, `<rect width="640" height="360" fill="${page}"/>${logo(92, 108, 144)}<text x="262" y="209" font-family="Archivo" font-size="84" font-weight="800" fill="${mark.white}" letter-spacing="-2">Mako</text>`);
