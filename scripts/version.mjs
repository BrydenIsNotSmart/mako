// Sets the version of every app at once: node scripts/version.mjs 0.3.0
// Without a number it says which one is set, and fails when they are not all the same.
import { readFileSync, writeFileSync } from 'node:fs';
const root = `${import.meta.dirname}/..`, to = process.argv[2];
if (to && !/^\d+\.\d{1,2}\.\d{1,2}$/.test(to)) { console.error('A version looks like 1.2.3.'); process.exit(1); }
const json = /("version": ")([^"]+)/, toml = /(\nversion = ")([^"]+)/, lock = (name) => new RegExp(`(name = "${name}"\\nversion = ")([^"]+)`);
const places = [
  ...['web', 'native', 'desktop', 'tv'].map((a) => [`apps/${a}/package.json`, json]), ['packages/core/package.json', json], ['apps/desktop/src-tauri/tauri.conf.json', json],
  ['server/Cargo.toml', toml], ['server/Cargo.lock', lock('mako-server')], ['apps/desktop/src-tauri/Cargo.toml', toml], ['apps/desktop/src-tauri/Cargo.lock', lock('mako-desktop')], ['apps/desktop/arch/PKGBUILD', /(\npkgver=)(\S+)/],
];
const found = new Set();
for (const [file, re] of places) {
  const text = readFileSync(`${root}/${file}`, 'utf8'), m = re.exec(text); if (!m) { console.error(`No version in ${file}`); process.exit(1); }
  found.add(to ?? m[2]); if (to) writeFileSync(`${root}/${file}`, text.replace(re, `$1${to}`));
}
if (found.size > 1) { console.error(`Different versions: ${[...found].join(', ')}`); process.exit(1); }
console.log([...found][0]);
