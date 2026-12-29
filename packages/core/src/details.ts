import { bytes, clock, count, plural, time } from './format.ts';
import type { Look, Measured, PlaySession } from './types.ts';

/** "8.4 Mbps" */
export const mbps = (kbps: number) => (kbps < 1000 ? `${Math.round(kbps)} kbps` : `${(kbps / 1000).toFixed(kbps < 99_500 ? 1 : 0)} Mbps`);
/** "0.4 s", "12 s", "2:05 min" */
export const secs = (s: number) => (s < 9.95 ? `${s.toFixed(1)} s` : s < 120 ? `${Math.round(s)} s` : `${clock(s)} min`);
export const WAY: Record<PlaySession['mode'], string> = { direct: 'Original file', remux: 'Original picture, new packaging', transcode: 'Converted' };
/** Whether anyone would have noticed: more than one picture in a hundred gone. */
export const choppy = (m: { dropped?: number | null; frames?: number | null }) => !!m.dropped && !!m.frames && m.frames > 200 && m.dropped / m.frames > 0.01;
export const waits = (m: { stalls: number; stalled: number }) => (m.stalls ? `${plural(m.stalls, 'time')}, ${secs(m.stalled)} in all` : 'Never');
export function dropped(m: { dropped?: number | null; frames?: number | null }): string {
  if (m.dropped == null) return 'Not known';
  if (!m.dropped) return 'None';
  const p = m.frames ? (m.dropped / m.frames) * 100 : 0;
  return `${count(m.dropped)}${m.frames ? ` of ${count(m.frames)} (${p < 0.1 ? 'under 0.1' : p.toFixed(1)}%)` : ''}`;
}

/** Said once when a channel from an antenna starts to break up, so nobody looks for the trouble in the server or the network. */
export const WEAK = 'The antenna signal is weak, so the picture may break up';
/** One line of the panel. `bad` marks what explains a stutter. */
export interface Fact { label: string; value: string; bad?: boolean }
export interface Facts { title: string; rows: Fact[] }
/** Everything worth knowing about a stream, in the order the panel shows it. `m` is what the player counted, `look` what the server knows. */
export function details(mode: PlaySession['mode'], m: Measured | null, look: Look | null, behind?: number | null): Facts[] {
  const out: Facts[] = [], group = (title: string, rows: (Fact | false | null | undefined | '')[]) => { const r = rows.filter((x): x is Fact => !!x && !!x.value); if (r.length) out.push({ title, rows: r }); };
  const row = (label: string, value: string | null | undefined | false, bad = false): Fact | null => (value ? { label, value, bad } : null);
  group('Playback', [
    row('Playing', WAY[mode]), row('Why', look?.why),
    ...(m ? [
      row('Ready to play', m.buffer != null && secs(m.buffer), m.buffer != null && m.buffer < 2),
      row('Had to wait', waits(m), m.stalls > 0), row('Dropped frames', dropped(m), choppy(m)),
      row('Started after', m.startup != null && secs(m.startup), (m.startup ?? 0) > 10),
      row('Problems', m.errors > 0 && `${plural(m.errors, 'error')}, started again`, true),
      row('Picture now', !!m.width && !!m.height && `${m.width} × ${m.height}${m.fps ? `, ${+m.fps.toFixed(3)} fps` : ''}`),
      row('Decoder', m.decoder), row('Connection', !!m.bandwidth && `${mbps(m.bandwidth)}`),
    ] : []),
    behind != null && row('Behind live', behind < 6 ? 'No, this is live' : secs(behind)),
  ]);
  if (!look) return out;
  const { source: s, sent, channel: c } = look;
  group('Source', [row('Video', s.video), row('Picture', s.picture), row('Sound', s.audio), row('Container', s.container), row('Bit rate', s.kbps > 0 && mbps(s.kbps))]);
  group('Sent by the server', [
    row('Video', sent.video), row('Sound', sent.audio), row('Container', sent.container), row('Converted by', sent.encoder),
    row('Sending at', look.kbps > 0 && mbps(look.kbps)), row('So far', look.bytes > 0 && bytes(look.bytes)),
    row('Made in advance', look.ahead != null && mode === 'transcode' && secs(look.ahead), look.ahead != null && look.ahead < 2),
  ]);
  if (c) group('Channel', [
    row('Antenna signal', c.signal && `${c.signal.word}, ${c.signal.quality}% quality`, c.signal?.bars === 1), row('Signal strength', c.signal && `${c.signal.strength}%`), row('Picture lost', !!c.signal && c.signal.clean < 100 && `${100 - c.signal.clean}%`, true),
    row('Coming in at', c.kbps > 0 && mbps(c.kbps)), row('Connection lost', c.drops ? plural(c.drops, 'time') : 'Never', c.drops > 0),
    row('Longest silence', c.silence != null && (c.silence < 1 ? 'None' : secs(c.silence)), (c.silence ?? 0) > 20), row('Watching', plural(c.viewers, 'viewer')), row('Can rewind', c.buffered > 0 && secs(c.buffered)),
  ]);
  group('Lately', look.events.slice(-4).reverse().map((e) => row(time(Math.floor(e.t / 60) * 60), happened(e))));
  return out;
}
/** The same in a few words, for a list of streams. Empty for an app that does not count. */
export function health(m: { stalls: number | null; stalled?: number | null; errors: number | null; dropped?: number | null; frames?: number | null } | null): { text: string; bad: boolean } | null {
  if (!m || m.stalls === null) return null;
  const said = [m.stalls > 0 && `waited ${plural(m.stalls, 'time')}`, choppy(m) && `${((m.dropped! / m.frames!) * 100).toFixed(1)}% of frames dropped`, !!m.errors && plural(m.errors, 'error')].filter(Boolean).join(', ');
  return said ? { text: said[0].toUpperCase() + said.slice(1), bad: true } : { text: 'Smooth', bad: false };
}
/** What happened, for a list of moments. */
export function happened(e: { kind: string; n: number }): string {
  return e.kind === 'wait' ? `Waited ${secs(e.n)} for more video` : e.kind === 'drop' ? `Dropped ${plural(Math.round(e.n), 'frame')}` : e.kind === 'source' ? 'The channel’s connection broke and came back' : 'Playback failed and started again';
}
