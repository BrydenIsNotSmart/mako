import assert from 'node:assert/strict';
import { test } from 'node:test';
import type { Api } from '../src/api.ts';
import { airline } from '../src/live.ts';
import { clock, facts, span } from '../src/format.ts';
import { details, dropped } from '../src/details.ts';
import type { Look } from '../src/types.ts';
import { Playback, type Engine } from '../src/playback.ts';
import { TvLink } from '../src/tvs.ts';
import { requestLine, seasonsLine } from '../src/requests.ts';
import { cuesAt, parseVtt } from '../src/subtitles.ts';
import { hex } from '../src/theme.ts';

test('subtitles', () => {
  const c = parseVtt('WEBVTT\n\n1\n00:01.000 --> 00:04.000\n<i>Hello &amp; bye</i>\nplain\n\n00:03.000 --> 01:00:05.500 line:10%\ntop\n');
  assert.equal(c.length, 2); assert.deepEqual(c[0].lines, [{ text: 'Hello & bye', italic: true }, { text: 'plain', italic: false }]);
  assert.equal(c[1].end, 3605.5); assert.ok(c[1].top);
  assert.equal(cuesAt(c, 3.5).length, 2); assert.equal(cuesAt(c, 0.5).length, 0); assert.equal(cuesAt(c, 100).length, 1);
});
test('formats', () => {
  assert.equal(clock(3849), '1:04:09'); assert.equal(clock(65), '1:05'); assert.equal(span(7560), '2 h 6 min');
  assert.deepEqual(facts({ kind: 'movie', year: 1999, runtime: 136, certificate: 'R', genres: ['Action'] } as never), ['1999', '2 h 16 min', 'R', 'Action']);
});
test('colours match CSS oklch', () => { assert.equal(hex(1, 0, 0), '#ffffff'); assert.equal(hex(0.628, 0.2577, 29.23), '#ff0000'); });

function rig(session: object) {
  const plays: any[] = [], engine = { loads: [] as any[], seeks: [] as number[], load(s: any) { this.loads.push(s); }, play() {}, pause() {}, rate() {}, stop() {}, seek(t: number) { this.seeks.push(t); } };
  const api = { url: (p: string) => p, delete: async () => ({}), post: async () => ({}), play: async (b: any) => { plays.push(b); return { id: 's', mode: 'direct', url: '/f', hls: false, offset: 0, start: b.start ?? 0, duration: 1000, audio: [], audioIndex: 0, subs: [], markers: [], chapters: [], ...session, ...(b.mode && { mode: b.mode, hls: true, offset: b.start ?? 0 }) }; } } as unknown as Api;
  const p = new Playback(api, {} as never, { get: (_, d) => d, set() {} }); p.engine = engine as unknown as Engine;
  return { p, plays, engine };
}
const wait = (ms: number) => new Promise((r) => setTimeout(r, ms));
test('falls back from file to copy to conversion, keeping the position', async () => {
  const { p, plays } = rig({}); await p.open({ kind: 'movie', id: 1 }, 50); p.playing(); p.time(60, 70, 1000);
  p.failed(false); await wait(5); assert.deepEqual([plays[1].mode, plays[1].start], ['remux', 60]);
  p.failed(false); await wait(5); assert.equal(plays[2].mode, 'transcode');
  p.failed(false); assert.equal(p.state.status, 'error'); p.close();
});
test('counts waits, but not the start, jumps or pauses', async () => {
  const { p, engine } = rig({ mode: 'transcode', hls: true }); const said: any[] = []; (p as any).api.post = async (_: string, b: any) => { said.push(b.stats); return {}; };
  (engine as any).stats = () => ({ dropped: 3, frames: 900, recovered: 1 });
  await p.open({ kind: 'movie', id: 1 }, 0); p.waiting(); await wait(20); p.playing(); p.time(5, 20, 300);
  assert.ok(p.measured.startup! >= 0.01 && p.measured.startup! < 1); assert.equal(p.measured.stalls, 0);
  p.seek(50); p.waiting(); await wait(300); p.playing(); assert.equal(p.measured.stalls, 0);
  (p as any).moved = 0; p.waiting(); await wait(100); p.playing(); assert.equal(p.measured.stalls, 0, 'too short to see');
  p.waiting(); await wait(300); const m = p.measured; assert.equal(m.stalls, 1, 'counts while it lasts'); p.playing();
  assert.ok(p.measured.stalled >= 0.3 && p.measured.stalled < 0.5); assert.deepEqual([p.measured.dropped, p.measured.errors], [3, 1]);
  // Starting again is a new count, which begins with what went wrong. The old one is handed in first.
  p.failed(true); await wait(20); assert.deepEqual([said.length, said[0].stalls], [1, 1]);
  assert.deepEqual([p.measured.stalls, p.measured.errors], [0, 2]); p.close(); assert.equal(said.length, 2);
});
test('describes a stream', () => {
  const look = { why: 'The device cannot show HDR', kbps: 7900, bytes: 5e8, ahead: 1.2, channel: null, past: [], events: [{ t: 1000, at: 5, kind: 'wait', n: 2.4 }, { t: 1060, at: 65, kind: 'drop', n: 36 }], source: { container: 'MKV', video: 'HEVC Main 10', picture: '3840 × 1600', kbps: 18400, audio: 'DTS 5.1' }, sent: { container: 'HLS, MP4', video: 'H.264', audio: 'AAC stereo', encoder: 'VAAPI' } } as unknown as Look;
  const all = details('transcode', { stalls: 2, stalled: 75, errors: 0, startup: 0.84, dropped: 40, frames: 2000, buffer: 31.4 }, look), rows = Object.fromEntries(all.flatMap((g) => g.rows.map((r) => [`${g.title}/${r.label}`, [r.value, !!r.bad]])));
  assert.deepEqual([rows['Playback/Had to wait'], rows['Playback/Dropped frames'], rows['Playback/Started after'], rows['Playback/Problems']], [['2 times, 75 s in all', true], ['40 of 2,000 (2.0%)', true], ['0.8 s', false], undefined]);
  assert.deepEqual([rows['Source/Bit rate'], rows['Sent by the server/Made in advance'], rows['Sent by the server/Sending at']], [['18.4 Mbps', false], ['1.2 s', true], ['7.9 Mbps', false]]);
  assert.deepEqual(all.find((g) => g.title === 'Lately')?.rows.map((r) => r.value), ['Dropped 36 frames', 'Waited 2.4 s for more video']);
  assert.deepEqual(details('direct', null, null).map((g) => g.rows.length), [1]);
  assert.equal(dropped({ dropped: 1, frames: 90_000 }), '1 of 90,000 (under 0.1%)'); assert.equal(dropped({}), 'Not known');
});
test('seeks inside the stream, and asks for a new one outside it', async () => {
  const { p, plays, engine } = rig({ mode: 'transcode', hls: true, offset: 100 }); await p.open({ kind: 'movie', id: 1 }, 100); p.playing(); p.time(5, 20, 30);
  assert.equal(p.state.position, 105);
  p.seek(120); assert.deepEqual(engine.seeks, [20]); assert.equal(plays.length, 1);
  p.seek(600); assert.equal(p.state.seeking, 600); await wait(400); assert.equal(plays[1].start, 600);
  p.seek(10); p.seek(20); await wait(400); assert.equal(plays.length, 3); assert.equal(plays[2].start, 20); p.close();
});

test('a run of quick steps adds up and moves the player once at the end', async () => {
  const { p, engine } = rig({}); await p.open({ kind: 'movie', id: 1 }, 200); p.playing(); p.time(200, 300, 1000);
  for (let i = 0; i < 5; i++) { p.skip(-10); p.time(200, 300, 1000); }
  assert.equal(p.state.position, 150); assert.deepEqual(engine.seeks, [190]); await wait(320);
  assert.deepEqual(engine.seeks, [190, 150]); assert.equal(p.state.seeking, null); p.close();
});
test('live: rewinds inside the stream, further back through the server, and returns to live', async () => {
  const t0 = 1_800_000_000, now = Date.now() / 1000;
  const { p, plays, engine } = rig({ mode: 'remux', hls: true, live: true, start: t0 - 10, window: { from: t0 - 3000, edge: t0, now } });
  await p.open({ kind: 'channel', id: 'a' }); assert.equal(plays[0].start, undefined);
  p.playing(); p.time(t0 - 9, t0 - 2, t0 - 2, t0 - 300);
  assert.ok(p.state.behind < 1, 'the usual delay is not "behind"'); assert.ok(Math.abs(p.clock(p.state.edge) - (now - 9)) < 0.5);
  p.skip(-60); assert.equal(engine.seeks.length, 1); assert.ok(Math.abs(p.state.behind - 60) < 1); assert.equal(plays.length, 1);
  p.time(t0 - 68, t0 - 2, t0 - 2, t0 - 300);
  p.goLive(); assert.equal(engine.seeks.length, 2); assert.ok(p.state.behind < 1);
  p.seek(t0 - 2000); await wait(400); assert.equal(plays[1].start, t0 - 2000);
  p.playing(); p.time(t0 - 2000, t0 - 1950, t0 - 1880, t0 - 2002); assert.ok(p.state.behind > 1900);
  p.goLive(); await wait(5); assert.equal(plays[2].start, undefined, 'live is not in this stream any more');
  p.playing(); p.time(t0 - 9, t0 - 2, t0 - 2, t0 - 20);
  p.seek(0); await wait(400); assert.equal(plays[3].start, t0 - 2999, 'no further than the buffer');
  p.playing(); p.time(t0 - 2990, t0 - 2900, t0 - 2900, t0 - 3000); p.ended(); await wait(5); assert.equal(plays[4].start, t0 - 2990, 'carries on after the stream ends');
  p.close();
});
test('live: the bar covers the shows that can still be watched', () => {
  const shows: any = [[1, 0, 1800, 'A', '', ''], [2, 1800, 3600, 'B', '', ''], [3, 3600, 5400, 'C', '', '']], pick = (a: number, b: number) => shows.filter((x: any) => x[2] > a && x[1] < b);
  const at = (position: number, behind = 4000 - position, from = 1000) => airline({ position, from, edge: 4000, behind }, (t) => t, pick);
  const a = at(2500); assert.deepEqual([a.start, a.end, a.here![3], a.live![3], a.restart, a.behind], [0, 5400, 'B', 'C', 1800, 1500]);
  assert.equal(at(1200).restart, 1000, 'only as far as the buffer goes'); assert.equal(at(3999, 1).behind, 0); assert.equal(at(3610, 390, 3600).restart, null);
  const none = airline({ position: 3990, from: 3900, edge: 4000, behind: 0 }, (t) => t, () => []); assert.deepEqual([none.start, none.end, none.here], [3900, 5700, undefined]);
});
test('jumping while paused stays paused, also when it needs a new stream', async () => {
  const { p, plays } = rig({ mode: 'remux', hls: true, offset: 0 }); await p.open({ kind: 'movie', id: 1 }, 0); p.playing(); p.time(5, 20, 30); p.pause();
  p.skip(300); await wait(400); assert.equal(plays[1].start, 305); assert.equal(p.state.status, 'loading'); p.paused(); assert.equal(p.state.status, 'paused'); await p.close();
});
test('a TV does what a phone asks, once, and reports what matters', async () => {
  const { p } = rig({ title: 'Heat' }), sent: any[] = [], did: string[] = []; let give: ((v: unknown) => void) | undefined, asked: any;
  const api = { call: (_m: string, _p: string, b: unknown) => { asked = b; return new Promise((r) => { give = r; }); }, post: async (_p: string, b: unknown) => { sent.push(b); return {}; } };
  const link = new TvLink(api as never, { can: { keys: true, volume: true }, page: () => '/', open: (o) => did.push(`open ${o.id}`), key: (k) => did.push(k), volume() {}, search() {}, say() {} });
  link.start(); assert.equal(sent.at(-1).play, null);
  await p.open({ kind: 'movie', id: 1 }, 50); const off = link.enter({ playback: p, stop: () => did.push('stop') }); p.playing(); p.time(50, 60, 60); await wait(200);
  assert.deepEqual([sent.at(-1).play.title, sent.at(-1).play.status, sent.at(-1).play.next], ['Heat', 'playing', false]);
  const n = sent.length; p.time(50.2, 60, 60); await wait(200); assert.equal(sent.length, n, 'time passing is not news');
  give!({ after: 7, orders: [{ do: 'key', key: 'up' }, { do: 'pause' }, { do: 'stop' }, { do: 'open', kind: 'movie', id: 3 }] }); await wait(200);
  assert.deepEqual(did, ['up', 'stop', 'open 3']); assert.equal(p.state.status, 'paused'); assert.deepEqual(asked, { after: 7 }); assert.equal(sent.at(-1).play.status, 'paused');
  off(); await wait(200); assert.equal(sent.at(-1).play, null); link.stop(); await p.close();
});

test('requests are described in words everybody knows', () => {
  const r = { state: 'approved', stage: 'looking', detail: '', progress: null, note: '' } as const;
  assert.equal(requestLine({ ...r, state: 'waiting' }), 'Waiting for approval');
  assert.equal(requestLine({ ...r, state: 'declined', note: 'Too long' }), 'Declined: Too long');
  assert.equal(requestLine({ ...r, stage: 'downloading', progress: 0.456, detail: '12 min left' }), 'Downloading, 46%, 12 min left');
  assert.equal(requestLine({ ...r, stage: 'problem' }), 'Something went wrong. The owner can see why.');
  assert.equal(seasonsLine([2]), 'Season 2');
  assert.equal(seasonsLine([1, 2]), 'Seasons 1 and 2');
  assert.equal(seasonsLine([1, 2, 3, 4]), 'Seasons 1 to 4');
  assert.equal(seasonsLine([1, 3, 5]), 'Seasons 1, 3 and 5');
});
