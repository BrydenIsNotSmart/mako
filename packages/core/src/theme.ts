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
/** `main` is what is selected, played or has the remote on it, `onMain` the text on that. White unless somebody picked a colour. */
export type Colors = Record<keyof typeof palette, string> & { tint: string; glass: string; glassUp: string; shade: string; glow: string; main: string; onMain: string; logo: string };

/** What a person chose for themselves. The server keeps it, so it is the same on all their devices. */
export interface Style { /** The colour of the app, null for Mako's own blue and -1 for grey */ hue: number | null; /** Buttons and what is selected, null for white */ accent: number | null; /** The water in the logo */ logo: string | null; back: 'deep' | 'soft' | 'black'; corners: 'square' | 'soft' | 'round' | 'extra'; /** Pages take on the colour of their artwork */ art: boolean; /** The guide in colours by kind of programme */ guide: boolean }
export const STYLE: Style = { hue: null, accent: null, logo: null, back: 'deep', corners: 'round', art: true, guide: false };
/** What an older server leaves out is Mako's own. */
export const styleOf = (l: Partial<Style> | null | undefined): Style => ({ ...STYLE, ...l });
type Surface = 'bg' | 'raise' | 'lift' | 'line' | 'deep';
export const BACKS: Record<Style['back'], Partial<Record<Surface, Lch>>> = {
  deep: {}, soft: { bg: [0.262, 0.032, null], raise: [0.312, 0.034, null], lift: [0.365, 0.036, null], line: [0.415, 0.036, null], deep: [0.2, 0.028, null] },
  black: { bg: [0, 0, null], raise: [0.19, 0.022, null], lift: [0.262, 0.028, null], line: [0.325, 0.03, null], deep: [0.1, 0.012, null] },
};
/** How much every corner is rounded, and the corners of what is a pill in Mako's own look. Avatars, dots and sliders stay round. */
export const CORNERS: Record<Style['corners'], { by: number; pill: number }> = { square: { by: 0.15, pill: 2 }, soft: { by: 0.6, pill: 9 }, round: { by: 1, pill: 999 }, extra: { by: 1.7, pill: 999 } };
/** What can be chosen, in the words every app uses. */
export const BACK_NAMES: [Style['back'], string][] = [['deep', 'Deep'], ['soft', 'Soft'], ['black', 'Black']], CORNER_NAMES: [Style['corners'], string][] = [['square', 'Square'], ['soft', 'Soft'], ['round', 'Round'], ['extra', 'Extra round']];
export const HUE_NAMES: Record<number, string> = { [-1]: 'Gray', 25: 'Red', 55: 'Orange', 80: 'Gold', 130: 'Lime', 162: 'Green', 195: 'Teal', 220: 'Sky', 246: 'Blue', 282: 'Violet', 318: 'Purple', 345: 'Pink' };
export const LOGO_NAMES = ['Mako blue', 'Sky', 'Teal', 'Green', 'Gold', 'Orange', 'Red', 'Pink', 'Violet', 'Gray'];
/** Colours for the logo. The first is its own. */
export const LOGOS = ['#3f86f2', '#27b6d8', '#1fbf9c', '#58b95a', '#e0b02e', '#f0842f', '#ef5350', '#ec5fa3', '#a06cf0', '#98a3b8'];
export const accentOf = (hue: number): { main: [number, number, number]; on: [number, number, number] } => ({ main: [0.83, 0.125 * calm(hue), hue], on: [0.2, 0.045, hue] });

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
export const calm = (hue: number) => hue < 0 ? 0 : 1 - 0.5 * Math.max(0, Math.cos(((hue - 65) * Math.PI) / 180));

/** Which hue a page has: that of its artwork, unless the person does not want that. */
export const pageHue = (look: Style, art?: number | null) => (look.art ? art : null) ?? look.hue ?? HUE;
export function colors(art?: number | null, look: Style = STYLE): Colors {
  const H = pageHue(look, art), grey = H < 0 ? 0 : 1, k = calm(H), out: Record<string, string> = {}, m = look.accent === null ? null : accentOf(look.accent);
  for (const [n, [l, c, h, a]] of Object.entries({ ...palette, ...BACKS[look.back] }) as [string, Lch][]) out[n] = hex(l, h === null ? c * k : c, h ?? H, a);
  return { ...out, tint: hex(0.42, 0.09 * grey, H), glass: '#ffffff1a', glassUp: '#ffffff2b', shade: hex(look.back === 'black' ? 0 : 0.13, 0.024 * k, H, 0.86), glow: hex(0.42, 0.1 * grey, H, 0.55), main: m ? hex(...m.main) : out.text, onMain: m ? hex(...m.on) : out.bg === '#000000' ? '#0a0c12' : out.bg, logo: look.logo ?? LOGOS[0] } as Colors;
}
/** The same palette as CSS variables that follow `--hue`. */
export function cssVars(look: Style = STYLE): string {
  const v = Object.entries({ ...palette, ...BACKS[look.back] }).map(([k, [l, c, h, a]]: [string, any]) => `--${k}:${h === null ? css(l, `calc(${c} * var(--calm, 1))`, 'var(--hue)', a) : css(l, c, h, a)}`), m = look.accent === null ? null : accentOf(look.accent), r = CORNERS[look.corners];
  for (const g of Object.keys(GENRE)) v.push(`--g-${g}:${genreCss(g)}`);
  v.push(`--main:${m ? css(...m.main) : 'var(--text)'}`, `--onMain:${m ? css(...m.on) : look.back === 'black' ? '#0a0c12' : 'var(--bg)'}`, `--logo:${look.logo ?? LOGOS[0]}`, `--by:${r.by}`, `--pill:${r.pill}px`);
  return `:root{${v.join(';')}}`;
}
const genreCss = (g: string) => css(...GENRE[g]);
/** The colour of a kind of programme, for whoever wants the guide in colours. */
export const genreHex = (g: string) => (GENRE[g] ? hex(...GENRE[g]) : null);
/** What those colours stand for. */
export const GENRES: [string, string][] = [['movies', 'Movies'], ['series', 'Series'], ['news', 'News'], ['sports', 'Sports'], ['kids', 'Kids'], ['music', 'Music'], ['factual', 'Factual']];

/** A steady hue for things without artwork, taken from their name. */
export function hueOf(name: string): number { let h = 7; for (const c of name) h = (h * 31 + c.codePointAt(0)!) >>> 0; return (h % 24) * 15; }
/** The typographic poster shown when a title has no artwork. */
export function posterColors(title: string) { const h = hueOf(title); return { from: hex(0.46, 0.105, h), to: hex(0.27, 0.07, (h + 28) % 360), ink: hex(0.96, 0.02, h) }; }
/** What stands for a person: a photo, a drawing, or the first letters of their name. */
export interface Who { name: string; hue: number; face?: string }
export const avatar = (hue: number) => ({ back: hex(0.55, 0.115, hue), ink: hex(0.98, 0.01, hue) });
export const HUES = [25, 55, 80, 130, 162, 195, 220, 246, 282, 318, 345];
