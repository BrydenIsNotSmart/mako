// Finds local variables that may be read before anything was put in them, and names two files use for different things. A Roku stops the app for that; compilers and simulators let it pass.
// build.mjs runs it on what it has just compiled.
import { readdirSync, readFileSync } from 'node:fs';
import { createRequire } from 'node:module';
const { Lexer, Parser } = createRequire(import.meta.url)('brighterscript');

const root = `${import.meta.dirname}/build/out`;
let found = 0;
const kind = (n) => n?.constructor?.name ?? '';
const both = (a, b) => (!a ? b : !b ? a : new Set([...a].filter((x) => b.has(x))));

function check(file, fn, name) {
  const locals = new Set(), said = new Set();
  const names = (n) => {
    if (!n || typeof n !== 'object') return;
    if (Array.isArray(n)) return n.forEach(names);
    const k = kind(n);
    if (k === 'FunctionExpression') return;
    if (k === 'AssignmentStatement') locals.add(n.name.text.toLowerCase());
    if (k === 'ForStatement') names(n.assignment ?? n.counterDeclaration);
    if (k === 'ForEachStatement') locals.add((n.item ?? n.tokens.item).text.toLowerCase());
    for (const c of ['statements', 'body', 'thenBranch', 'elseBranch', 'tryBranch', 'catchStatement', 'catchBranch']) names(n[c]);
  };
  names(fn.body);
  // have: what surely holds something here, or null when this place cannot be reached
  const read = (n, have) => {
    if (!n || typeof n !== 'object' || !have) return;
    if (Array.isArray(n)) return n.forEach((x) => read(x, have));
    const k = kind(n);
    if (k === 'FunctionExpression') return;
    if (k === 'VariableExpression') {
      const t = n.name ?? n.tokens.name, v = t.text.toLowerCase();
      if (locals.has(v) && !have.has(v) && !said.has(`${v}${t.range.start.line}`)) { said.add(`${v}${t.range.start.line}`); found++; console.log(`${file}:${t.range.start.line + 1} ${name}: "${t.text}" may be empty`); }
      return;
    }
    for (const [key, c] of Object.entries(n)) if (!['parent', 'symbolTable', 'tokens', 'range', 'location'].includes(key) && c && typeof c === 'object' && (Array.isArray(c) || /(Expression|Statement|Block|Member)/.test(kind(c)))) read(c, have);
  };
  const run = (list, have, loop) => { for (const s of list ?? []) have = step(s, have, loop); return have; };
  const body = (b, have, loop) => run(b?.statements ?? (b ? [b] : []), have, loop);
  const step = (s, have, loop) => {
    if (!have) return null;
    const k = kind(s);
    if (k === 'AssignmentStatement') { read(s.value, have); return new Set(have).add(s.name.text.toLowerCase()); }
    if (k === 'IfStatement') {
      read(s.condition, have);
      const yes = body(s.thenBranch, new Set(have), loop), no = s.elseBranch ? (kind(s.elseBranch) === 'IfStatement' ? step(s.elseBranch, new Set(have), loop) : body(s.elseBranch, new Set(have), loop)) : have;
      return both(yes, no);
    }
    if (k === 'ForStatement') {
      const at = step(s.assignment ?? s.counterDeclaration, have, loop); read(s.finalValue, at); read(s.increment, at);
      body(s.body, new Set(at), true); return at;
    }
    if (k === 'ForEachStatement') { read(s.target, have); body(s.body, new Set(have).add((s.item ?? s.tokens.item).text.toLowerCase()), true); return have; }
    if (k === 'WhileStatement') { read(s.condition, have); body(s.body, new Set(have), true); return have; }
    if (k === 'TryCatchStatement') { const a = body(s.tryBranch, new Set(have), loop), c = s.catchStatement; const h = new Set(have).add(c?.exceptionVariable?.text?.toLowerCase()); return both(a, body(c?.catchBranch, h, loop)); }
    if (k === 'ReturnStatement') { read(s.value, have); return null; }
    if (/^(Exit|ExitFor|ExitWhile|Continue|End|Throw|Goto)Statement$/.test(k)) { read(s.expression, have); return null; }
    read(s, have); return have;
  };
  run(fn.body?.statements, new Set(['m', 'global', ...fn.parameters.map((p) => (p.name ?? p.tokens.name).text.toLowerCase())]), false);
}

let files = 0, functions = 0;
for (const f of readdirSync(root, { recursive: true }).filter((x) => /\.brs$/.test(x) && !x.endsWith('bslib.brs'))) {
  const parser = Parser.parse(Lexer.scan(readFileSync(`${root}/${f}`, 'utf8')).tokens);
  files++;
  const seen = new Set();
  const all = (n, name = '') => {
    if (!n || typeof n !== 'object' || seen.has(n)) return; seen.add(n);
    if (Array.isArray(n)) return n.forEach((x) => all(x, name));
    if (kind(n) === 'FunctionStatement') name = n.name.text;
    if (kind(n) === 'FunctionExpression') { functions++; check(f, n, name); }
    for (const [key, c] of Object.entries(n)) if (!['parent', 'symbolTable', 'tokens', 'range'].includes(key)) all(c, name);
  };
  all(parser.ast?.statements ?? parser.statements);
}
// What a shared file keeps for itself (GetGlobalAA) lies in the same m as the page's own things. A page that uses such a name for something else gets the wrong value. Only the scene resets them, on purpose.
const text = (f) => readFileSync(`${root}/${f}`, 'utf8'), code = readdirSync(root, { recursive: true }).filter((x) => /\.brs$/.test(x)), taken = new Map();
for (const f of code) for (const [, v] of text(f).matchAll(/(\w+) = GetGlobalAA\(\)/gi)) for (const [, k] of text(f).matchAll(new RegExp(`\\b${v}\\.(\\w+) = `, 'gi'))) taken.set(k.toLowerCase(), f);
for (const f of code.filter((x) => !x.endsWith('MainScene.brs'))) text(f).split('\n').forEach((l, i) => { const k = /^\s*m\.(\w+)\s*=/.exec(l)?.[1]; if (k && taken.has(k.toLowerCase()) && taken.get(k.toLowerCase()) !== f) { found++; console.log(`${f}:${i + 1} "m.${k}" belongs to ${taken.get(k.toLowerCase())}`); } });
// A color is written as text, but a Roku gives it back as a number, and comparing the two stops the app. The simulator gives text.
for (const f of code) text(f).split('\n').forEach((l, i) => { const c = /\bif\b(.*?)(?:\bthen\b|$)/i.exec(l.replace(/"[^"]*"/g, '""').replace(/'.*/, ''))?.[1]; if (c && /\.\w*color\s*(?:<>|=)|(?:<>|=)\s*[\w.[\]]+\.\w*color\b/i.test(c)) { found++; console.log(`${f}:${i + 1} compares a color with text`); } });
console.log(`${functions} functions in ${files} files, ${found} problems`);
process.exit(found ? 1 : 0);
