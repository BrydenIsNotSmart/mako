/**
 * One palette for every screen. Colours are OKLCH at a given hue, so the same page can lean
 * towards the artwork on it without losing contrast. Web uses the CSS form, native the hex form.
 */
export const HUE = 264;
export const FONT = 'Archivo';
type Lch = [l: number, c: number, h: number | null, a?: number];
export const palette = {
  bg: [0.2, 0.032, null], raise: [0.255, 0.034, null], lift: [0.31, 0.036, null], line: [0.36, 0.036, null], deep: [0.13, 0.024, null],
  text: [0.965, 0.008, null], soft: [0.78, 0.025, null], live: [0.68, 0.205, 25], onLive: [0.17, 0.04, 25], good: [0.76, 0.14, 155], warn: [0.82, 0.13, 80],
} satisfies Record<string, Lch>;
export type Colors = Record<keyof typeof palette, string> & { tint: string; glass: string; glassUp: string; shade: string; glow: string };

/** Same lightness, different hue, so the guide reads by colour. */
export const GENRE: Record<string, [number, number, number]> = { movies: [0.36, 0.088, 318], series: [0.36, 0.075, 282], news: [0.37, 0.078, 246], sports: [0.37, 0.066, 162], kids: [0.4, 0.075, 78], music: [0.37, 0.09, 358], factual: [0.37, 0.056, 205] };

const srgb = (x: number) => { const v = x <= 0.0031308 ? 12.92 * x : 1.055 * x ** (1 / 2.4) - 0.055; return Math.round(Math.min(1, Math.max(0, v)) * 255); };
/** OKLCH to #rrggbb(aa), for React Native, which has no oklch(). */
export function hex(l: number, c: number, h: number, a = 1): string {
  const r = (h * Math.PI) / 180, A = c * Math.cos(r), B = c * Math.sin(r);
  const L = (l + 0.3963377774 * A + 0.2158037573 * B) ** 3, M = (l - 0.1055613458 * A - 0.0638541728 * B) ** 3, S = (l - 0.0894841775 * A - 1.291485548 * B) ** 3;
  const p = [4.0767416621 * L - 3.3077115913 * M + 0.2309699292 * S, -1.2684380046 * L + 2.6097574011 * M - 0.3413193965 * S, -0.0041960863 * L - 0.7034186147 * M + 1.707614701 * S].map(srgb);
  if (a < 1) p.push(Math.round(a * 255));
  return `#${p.map((x) => x.toString(16).padStart(2, '0')).join('')}`;
}
const css = (l: number, c: number | string, h: number | string, a = 1) => `oklch(${l} ${c} ${h}${a < 1 ? ` / ${a}` : ''})`;

/** Dark oranges read as mud, so warm hues get less colour. */
export const calm = (hue: number) => 1 - 0.5 * Math.max(0, Math.cos(((hue - 65) * Math.PI) / 180));

export function colors(hue: number | null = HUE): Colors {
  const H = hue ?? HUE;
  const out: Record<string, string> = {};
  for (const [k, [l, c, h, a]] of Object.entries(palette) as [string, Lch][]) out[k] = hex(l, h === null ? c * calm(H) : c, h ?? H, a);
  return { ...out, tint: hex(0.42, 0.09, H), glass: '#ffffff1a', glassUp: '#ffffff2b', shade: hex(0.13, 0.024, H, 0.86), glow: hex(0.42, 0.1, H, 0.55) } as Colors;
}
/** The same palette as CSS variables that follow `--hue`. */
export function cssVars(): string {
  const v = Object.entries(palette).map(([k, [l, c, h, a]]: [string, any]) => `--${k}:${h === null ? css(l, `calc(${c} * var(--calm, 1))`, 'var(--hue)', a) : css(l, c, h, a)}`);
  for (const g of [...Object.keys(GENRE), 'other']) v.push(`--g-${g}:${genreCss(g)}`);
  return `:root{${v.join(';')}}`;
}
const genreCss = (g: string) => { const x = GENRE[g]; return x ? css(...x) : css(0.305, 0.034, 'var(--hue)'); };
export const genreHex = (g: string, hue: number = HUE) => { const x = GENRE[g]; return x ? hex(...x) : hex(0.305, 0.034, hue); };

/** A steady hue for things without artwork, taken from their name. */
export function hueOf(name: string): number { let h = 7; for (const c of name) h = (h * 31 + c.codePointAt(0)!) >>> 0; return (h % 24) * 15; }
/** The typographic poster shown when a title has no artwork. */
export function posterColors(title: string) { const h = hueOf(title); return { from: hex(0.46, 0.105, h), to: hex(0.27, 0.07, (h + 28) % 360), ink: hex(0.96, 0.02, h) }; }
export const avatar = (hue: number) => ({ back: hex(0.55, 0.115, hue), ink: hex(0.98, 0.01, hue) });
export const HUES = [25, 55, 80, 130, 162, 195, 220, 246, 282, 318, 345];
