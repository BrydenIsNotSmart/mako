export interface Cue { start: number; end: number; lines: { text: string; italic: boolean }[]; top: boolean }

const at = (s: string) => { const p = s.trim().split(':').map(Number); return p.reduce((a, b) => a * 60 + b, 0); };
const ENT: Record<string, string> = { '&amp;': '&', '&lt;': '<', '&gt;': '>', '&nbsp;': ' ', '&lrm;': '', '&rlm;': '' };

/** Mako draws captions itself, so they look the same everywhere and survive a seek that starts a new stream. */
export function parseVtt(text: string): Cue[] {
  const out: Cue[] = [];
  for (const block of text.replace(/\r/g, '').split(/\n{2,}/)) {
    const lines = block.split('\n'); const i = lines.findIndex((l) => l.includes('-->'));
    if (i < 0) continue;
    const [a, rest] = lines[i].split('-->'); const [b, ...opts] = rest.trim().split(/\s+/);
    const body = lines.slice(i + 1).join('\n'); if (!body.trim()) continue;
    const an = /\{\\an([789])\}/.test(body); const line = opts.find((o) => o.startsWith('line:'));
    let italic = false;
    const rows = body.replace(/\{[^}]*\}/g, '').split('\n').map((raw) => {
      const here = italic || /<i[.>\s]/.test(raw);
      if (/<i[.>\s]/.test(raw)) italic = true; if (raw.includes('</i>')) italic = false;
      return { italic: here, text: raw.replace(/<[^>]+>/g, '').replace(/&\w+;/g, (m) => ENT[m] ?? m).trim() };
    }).filter((l) => l.text);
    if (rows.length) out.push({ start: at(a.replace(',', '.')), end: at(b.replace(',', '.')), lines: rows, top: an || (!!line && parseFloat(line.slice(5)) < 40 && line.includes('%')) });
  }
  return out.sort((x, y) => x.start - y.start);
}
/** Cues on screen at a moment. Binary search, because this runs several times a second. */
export function cuesAt(cues: Cue[], t: number): Cue[] {
  let lo = 0, hi = cues.length;
  while (lo < hi) { const m = (lo + hi) >> 1; if (cues[m].start <= t) lo = m + 1; else hi = m; }
  const out: Cue[] = [];
  for (let i = lo - 1; i >= 0 && i > lo - 8; i--) if (cues[i].end > t) out.unshift(cues[i]);
  return out;
}
