/** Path data on a 24 unit grid. `fill` paths are solid, the rest are 1.8 wide strokes with round ends. */
type Icon = { d: string; fill?: true }[];
const s = (...d: string[]): Icon => d.map((d) => ({ d }));
const f = (...d: string[]): Icon => d.map((d) => ({ d, fill: true }));
const circle = (x: number, y: number, r: number) => `M${x - r} ${y}a${r} ${r} 0 1 0 ${2 * r} 0a${r} ${r} 0 1 0 ${-2 * r} 0`;
const box = (x: number, y: number, w: number, h: number, r: number) => `M${x + r} ${y}h${w - 2 * r}a${r} ${r} 0 0 1 ${r} ${r}v${h - 2 * r}a${r} ${r} 0 0 1 ${-r} ${r}h${2 * r - w}a${r} ${r} 0 0 1 ${-r} ${-r}v${2 * r - h}a${r} ${r} 0 0 1 ${r} ${-r}z`;
export const icons = {
  play: f('M7 4.600v14.800a.8.8 0 0 0 1.200.7l12-7.400a.8.8 0 0 0 0-1.400l-12-7.400a.8.8 0 0 0-1.200.7z'),
  pause: f('M6 4.500h4v15H6zM14 4.500h4v15h-4z'),
  up: s('m5 15 7-7 7 7'), down: s('m5 9 7 7 7-7'), left: s('m15 5-7 7 7 7'), right: s('m9 5 7 7-7 7'),
  back10: s('M4 5v5h5', 'M4.600 10A8 8 0 1 1 4 13', 'M10 11v5M13 12.500a1.500 1.500 0 0 1 3 0v2a1.500 1.500 0 0 1-3 0z'),
  forward30: s('M20 5v5h-5', 'M19.400 10A8 8 0 1 0 20 13', 'M8.500 11.300a1.300 1.300 0 1 1 1.300 2.200 1.300 1.300 0 1 1-1.300 2.200', 'M13 12.500a1.500 1.500 0 0 1 3 0v2a1.500 1.500 0 0 1-3 0z'),
  volume: s('M4 9.500v5h3.500L12 18.500V5.500L7.500 9.500z', 'M15.500 9a4 4 0 0 1 0 6M18 6.500a8 8 0 0 1 0 11'),
  mute: s('M4 9.500v5h3.500L12 18.500V5.500L7.500 9.500zM16 9.500l5 5M21 9.500l-5 5'),
  captions: s(box(3, 5, 18, 14, 2.5), 'M10.500 10.500a2 2 0 1 0 0 3M17 10.500a2 2 0 1 0 0 3'),
  sliders: s('M4 7h9M17 7h3M4 17h3M11 17h9', circle(15, 7, 2), circle(9, 17, 2)),
  pip: [{ d: box(3, 5, 18, 14, 2.5) }, { d: box(12, 11.5, 6.5, 5, 1), fill: true }] as Icon,
  theater: s(box(2.5, 6, 19, 12, 2.5), 'M7 15v-6M17 15V9'),
  full: s('M4 9V5.500A1.500 1.500 0 0 1 5.500 4H9M15 4h3.500A1.500 1.500 0 0 1 20 5.500V9M20 15v3.500a1.500 1.500 0 0 1-1.500 1.500H15M9 20H5.500A1.500 1.500 0 0 1 4 18.500V15'),
  guide: s('M4 6h5M12 6h8M4 12h9M16 12h4M4 18h3M10 18h10'),
  heart: s('M12 20s-7.500-4.600-7.500-10.200A4.300 4.300 0 0 1 12 7.300a4.300 4.300 0 0 1 7.500 2.500C19.500 15.400 12 20 12 20z'),
  search: s(circle(11, 11, 6.5), 'm16 16 4.500 4.500'),
  close: s('m6 6 12 12M18 6 6 18'), check: s('m5 12.500 4.500 4.500L19 7.500'), plus: s('M12 5v14M5 12h14'), minus: s('M5 12h14'),
  bell: s('M6 16.500V11a6 6 0 1 1 12 0v5.500l1.500 1.500h-15zM10 20.500h4'),
  swap: s('M4 9h14l-4-4M20 15H6l4 4'), expand: s('M4 4h16M12 20V9M7.500 13 12 8.500 16.500 13'),
  tv: s(box(3, 7, 18, 12, 2.5), 'm8 3 4 4 4-4'),
  refresh: s('M20 5v5h-5M4 19v-5h5', 'M19 10a7.500 7.500 0 0 0-13.500-1.500M5 14a7.500 7.500 0 0 0 13.500 1.500'),
  trash: s('M4 7h16M9 7V4.500h6V7M6 7l1 13h10l1-13'),
  record: [{ d: circle(12, 12, 8.5) }, { d: circle(12, 12, 4), fill: true }] as Icon,
  compass: [{ d: circle(12, 12, 8.5) }, { d: 'M15.800 8.200 13.600 13.600 8.200 15.800 10.400 10.400z', fill: true }] as Icon,
  clock: s(circle(12, 12, 8.5), 'M12 7.200V12l3.200 2'), warn: s('M12 4 2.800 19.500h18.400zM12 10v4.500M12 17h.01'),
  home: s('M4 11.500 12 4.500l8 7M6 10v9.500h12V10M10 19.500V14h4v5.500'),
  film: s(box(3.5, 4.5, 17, 15, 2.5), 'M8 4.500v15M16 4.500v15M3.500 9.500H8M3.500 14.500H8M16 9.500h4.500M16 14.500h4.500'),
  shows: s(box(3, 8, 18, 12, 2.5), 'M5.500 5h13M8 2.500h8'),
  gear: s(circle(12, 12, 3), 'M12 3v2.500M12 18.500V21M3 12h2.500M18.500 12H21M5.600 5.600l1.800 1.800M16.600 16.600l1.800 1.800M18.400 5.600l-1.800 1.800M7.400 16.600l-1.800 1.800'),
  people: s(circle(9, 8.5, 3.5), 'M3 19.500c0-3.600 2.600-6 6-6s6 2.400 6 6', 'M15.500 5.300a3.500 3.500 0 0 1 0 6.400M17 13.900c2.400.7 4 2.800 4 5.600'),
  folder: s('M3.500 7.500A2 2 0 0 1 5.500 5.500h4l2 2.500h7a2 2 0 0 1 2 2v7a2 2 0 0 1-2 2h-13a2 2 0 0 1-2-2z'),
  globe: s(circle(12, 12, 8.5), 'M3.500 12h17M12 3.500c2.500 2.500 3.600 5.300 3.600 8.500s-1.100 6-3.600 8.500M12 3.500C9.500 6 8.400 8.800 8.400 12s1.100 6 3.600 8.500'),
  chart: s('M4 20h16M7 16v-4M12 16V6M17 16V9'), user: s(circle(12, 8.5, 4), 'M4.500 20c0-4 3.200-6.500 7.500-6.500s7.500 2.500 7.500 6.500'),
  remote: s(box(7.5, 2.5, 9, 19, 3), 'M11 17h2', circle(12, 8.5, 2.2)), monitor: s(box(3, 4.5, 18, 12, 2.5), 'M12 16.500V20M8 20h8'), send: s('M20.500 3.500 3.500 10.500l6.500 3 3 6.500z', 'M20.500 3.500 10 13.500'), stop: s(box(6, 6, 12, 12, 2)), save: s('M12 4v11M7.500 11 12 15.500 16.500 11M4.500 19.500h15'), list: s('M8 6h12M8 12h12M8 18h12M4 6h.01M4 12h.01M4 18h.01'), power: s('M12 3.500v8', 'M7 6.500a7.500 7.500 0 1 0 10 0'),
  phone: s(box(7, 3, 10, 18, 2.5), 'M11 18h2'), desktop: s(box(3, 4, 18, 12.5, 2.5), 'M8.500 20.500h7M12 16.500v4'), link: s('M10 14a4 4 0 0 0 5.700 0l3-3A4 4 0 0 0 13 5.300l-1 1M14 10a4 4 0 0 0-5.700 0l-3 3A4 4 0 0 0 11 18.700l1-1'),
  copy: s(box(8.5, 8.5, 11.5, 11.5, 2.5), 'M15.500 8.500V6.500a2.500 2.500 0 0 0-2.500-2.500H6.500A2.500 2.500 0 0 0 4 6.500V13a2.500 2.500 0 0 0 2.500 2.500h2'),
  more: f(circle(5.5, 12, 1.6), circle(12, 12, 1.6), circle(18.5, 12, 1.6)), next: [{ d: 'M5 5.200v13.600a.7.7 0 0 0 1.100.6L16 12.600a.7.7 0 0 0 0-1.200L6.100 4.600a.7.7 0 0 0-1.100.6z', fill: true }, { d: 'M19 5v14' }] as Icon,
  replay: s('M4 5v5h5', 'M4.600 10A8 8 0 1 1 4 13'), out: s('M10 4.500H6.500a2 2 0 0 0-2 2v11a2 2 0 0 0 2 2H10M15 8l4 4-4 4M19 12H9.500'), key: s(circle(8, 15.5, 4), 'm11 12.500 8-8M16 7.500l2.500 2.500'), bolt: s('M13 3 5.500 13.500H12L11 21l7.500-10.500H12z'),
} satisfies Record<string, Icon>;
export type IconName = keyof typeof icons;

/**
 * The Mako mark: a play button with a dorsal fin cut out of it, cruising through the water at its foot.
 * On a 64 unit grid. `glyph` and `water` draw it anywhere; `play`, `fin` and `water` stacked, the fin in
 * the colour of what is behind, let the fin move in the opening animation without any clipping.
 */
const play = 'M12 16.970A7 7 0 0 1 22.430 10.870L49.150 25.900A7 7 0 0 1 49.150 38.100L22.430 53.130A7 7 0 0 1 12 47.030z';
const fin = 'M15.300 45.500C17.600 34.800 23 25.800 34.300 22.600c1.100-.3 1.800.9 1 1.700C31.200 28.800 30.300 37 34 45.500z';
const water = 'M12 41.600C15.870 41.600 16.730 44 20.600 44C24.470 44 25.330 41.600 29.200 41.600C33.070 41.600 33.930 44 37.800 44C38.140 44 38.460 43.980 38.760 43.950L22.430 53.130A7 7 0 0 1 12 47.030z';
export const mark = {
  /** The part of the grid the mark fills, for when there is no tile around it. */
  box: '9.3 9 46 46', play, fin, water, glyph: play + fin,
  tile: '#101b36', white: '#f4f6fb', blue: '#3f86f2',
};
