// Packs the small app for Samsung (.wgt) and LG (.ipk) TVs into release/. It finds the server and opens the page the server has for TVs.
import { mkdirSync, readFileSync, writeFileSync } from 'node:fs';
import { crc32, gzipSync } from 'node:zlib';
import { Resvg } from '@resvg/resvg-js';
import { mark } from '../../packages/core/src/icons.ts';

const here = import.meta.dirname, out = `${here}/../../release`, fonts = `${here}/../native/assets/fonts`, { version } = JSON.parse(readFileSync(`${here}/package.json`, 'utf8')), page = '#0f1626', [bx, by, bw] = mark.box.split(' ').map(Number);
const logo = (x, y, s) => `<g transform="translate(${x} ${y}) scale(${s / bw}) translate(${-bx} ${-by})"><path d="${mark.glyph}" fill-rule="evenodd" fill="${mark.white}"/><path d="${mark.water}" fill="${mark.blue}"/></g>`, svg = (w, h, body) => `<svg xmlns="http://www.w3.org/2000/svg" width="${w}" height="${h}" viewBox="0 0 ${w} ${h}">${body}</svg>`;
const png = (w, h, s, back) => new Resvg(svg(w, h, `<rect width="${w}" height="${h}" fill="${back}"/>${logo((w - s) / 2, (h - s) / 2, s)}`)).render().asPng();
const app = { ...Object.fromEntries(['index.html', 'find.css', 'find.js'].map((f) => [f, readFileSync(`${here}/src/${f}`)])), 'mark.svg': Buffer.from(svg(100, 100, logo(0, 0, 100))), ...Object.fromEntries(['500', '700', '800', 'Wide'].map((w) => [`Archivo-${w}.ttf`, readFileSync(`${fonts}/Archivo-${w}.ttf`)])) };

/** A zip without compression. */
function zip(files) {
  const parts = [], list = []; let at = 0;
  for (const [name, data] of Object.entries(files)) {
    const n = Buffer.from(name), h = Buffer.alloc(30), c = Buffer.alloc(46), sum = crc32(data); h.writeUInt32LE(0x04034b50); h.writeUInt16LE(20, 4); h.writeUInt16LE(0x21, 12); h.writeUInt32LE(sum, 14); h.writeUInt32LE(data.length, 18); h.writeUInt32LE(data.length, 22); h.writeUInt16LE(n.length, 26);
    c.writeUInt32LE(0x02014b50); c.writeUInt16LE(20, 4); h.copy(c, 6, 4, 28); c.writeUInt16LE(n.length, 28); c.writeUInt32LE(at, 42); parts.push(h, n, data); list.push(c, n); at += 30 + n.length + data.length;
  }
  const dir = Buffer.concat(list), end = Buffer.alloc(22); end.writeUInt32LE(0x06054b50); end.writeUInt16LE(list.length / 2, 8); end.writeUInt16LE(list.length / 2, 10); end.writeUInt32LE(dir.length, 12); end.writeUInt32LE(at, 16); return Buffer.concat([...parts, dir, end]);
}
/** A tar with the folders its files lie in. */
function tar(files) {
  const all = new Map(); for (const [name, data] of Object.entries(files)) { const p = name.split('/').slice(0, -1); p.forEach((_, i) => all.set(`${p.slice(0, i + 1).join('/')}/`, null)); all.set(name, data); }
  const parts = []; for (const [name, data] of all) { const h = Buffer.alloc(512), put = (s, at) => h.write(s, at, 'ascii'); put(name, 0); put(data ? '0000644\0' : '0000755\0', 100); put('0000000\0', 108); put('0000000\0', 116); put(`${(data?.length ?? 0).toString(8).padStart(11, '0')}\0`, 124); put('00000000000\0', 136); put('        ', 148); put(data ? '0' : '5', 156); put('ustar\x0000', 257); put(`${h.reduce((a, b) => a + b, 0).toString(8).padStart(6, '0')}\0 `, 148); parts.push(h); if (data) parts.push(data, Buffer.alloc((512 - (data.length % 512)) % 512)); }
  return gzipSync(Buffer.concat([...parts, Buffer.alloc(1024)]), { level: 9 });
}
/** The container LG's packages come in, the same as Debian's. */
const ar = (files) => Buffer.concat([Buffer.from('!<arch>\n'), ...Object.entries(files).flatMap(([n, d]) => [Buffer.from(`${n.padEnd(16)}${'0'.padEnd(12)}${'0'.padEnd(6)}${'0'.padEnd(6)}${'100644'.padEnd(8)}${String(d.length).padEnd(10)}\`\n`), d, Buffer.alloc(d.length % 2, '\n')])]);

mkdirSync(out, { recursive: true }); const text = (s) => Buffer.from(s);
const lg = 'app.mako.tv', info = { id: lg, version, vendor: 'Mako', type: 'web', main: 'index.html', title: 'Mako', icon: 'icon.png', largeIcon: 'large.png', bgColor: page, iconColor: page, resolution: '1920x1080', disableBackHistoryAPI: true, requiredPermissions: ['networkconnection.query'] };
const at = `usr/palm/applications/${lg}`, data = Object.fromEntries(Object.entries({ ...app, 'appinfo.json': text(JSON.stringify(info, null, 2)), 'icon.png': png(80, 80, 58, mark.tile), 'large.png': png(130, 130, 94, mark.tile) }).map(([n, d]) => [`${at}/${n}`, d]));
data[`usr/palm/packages/${lg}/packageinfo.json`] = text(JSON.stringify({ id: lg, version, app: lg }, null, 2));
writeFileSync(`${out}/mako-lg.ipk`, ar({ 'debian-binary': text('2.0\n'), 'control.tar.gz': tar({ control: text(`Package: ${lg}\nVersion: ${version}\nSection: misc\nPriority: optional\nArchitecture: all\nInstalled-Size: ${Object.values(data).reduce((n, d) => n + d.length, 0)}\nMaintainer: Mako\nDescription: Mako for LG TVs\nwebOS-Package-Format-Version: 2\nwebOS-Packager-Version: x.y.x\n`) }), 'data.tar.gz': tar(data) }));

const config = `<?xml version="1.0" encoding="UTF-8"?>
<widget xmlns="http://www.w3.org/ns/widgets" xmlns:tizen="http://tizen.org/ns/widgets" id="http://mako.app/tv" version="${version}" viewmodes="maximized">
  <tizen:application id="MakoTVapp1.Mako" package="MakoTVapp1" required_version="6.5"/>
  <content src="index.html"/>
  <feature name="http://tizen.org/feature/screen.size.normal.1080.1920"/>
  <icon src="icon.png"/>
  <name>Mako</name>
  <access origin="*" subdomains="true"/>
  <tizen:allow-navigation>*</tizen:allow-navigation>
  <tizen:privilege name="http://tizen.org/privilege/internet"/>
  <tizen:privilege name="http://tizen.org/privilege/tv.inputdevice"/>
  <tizen:privilege name="http://developer.samsung.com/privilege/network.public"/>
  <tizen:privilege name="http://developer.samsung.com/privilege/avplay"/>
  <tizen:profile name="tv-samsung"/>
  <tizen:setting screen-orientation="landscape" context-menu="disable" background-support="disable" encryption="disable" install-location="auto" hwkey-event="enable"/>
</widget>
`;
const samsung = { ...app, 'config.xml': text(config), 'icon.png': png(512, 423, 230, page), 'index.html': text(app['index.html'].toString().replace('<script src="find.js">', '<script src="$WEBAPIS/webapis/webapis.js"></script>\n<script src="find.js">')) };
writeFileSync(`${out}/mako-samsung.wgt`, zip(samsung));
console.log(`release/mako-lg.ipk and release/mako-samsung.wgt, version ${version}`);
