import assert from 'node:assert/strict';
import { test } from 'node:test';
import { ApiError, type Api } from '../src/api.ts';
import { airline, around, Epg, lineup, stepAir } from '../src/live.ts';
import { airedOn, chosenFile, clock, date, facts, fileEdition, midnight, quality, savedVersion, saveVersion, span, versionLabels } from '../src/format.ts';
import { episodeOf, finished, moved, playOf, recordForm, ruleLine, schedule, startWith, tagOf, turn } from '../src/recording.ts';
import { findTeams, onSections, teamBack, onViews } from '../src/onnow.ts';
import { details, dropped } from '../src/details.ts';
import type { Airing, Game, MediaFile, OnPage, Player, Find, FindFull, Look, Recording, Recordings, Rule, Signal } from '../src/types.ts';
import { Playback, type Engine } from '../src/playback.ts';
import { TvLink } from '../src/tvs.ts';
import { Together } from '../src/together.ts';
import { albumGroups, askAlbums, awayOf, canAsk, discoverKinds, finderOf, findFacts, findKind, findLine, findWord, hereLine, openAlbums, requestLine, requestTitle, seasonLine, seasonsLine } from '../src/requests.ts';
import { newer, readRelease, serverBehind, updateNote, Updates, whatsNew } from '../src/updates.ts';
import { cuesAt, parseVtt } from '../src/subtitles.ts';
import { calm, colors, cssVars, hex, styleOf } from '../src/theme.ts';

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
  const prefs = new Map<string, any>(), p = new Playback(api, {} as never, { get: (k, d) => prefs.get(k) ?? d, set: (k, v) => void prefs.set(k, v) }); p.engine = engine as unknown as Engine;
  return { p, plays, engine, prefs, seeks: engine.seeks };
}
const wait = (ms: number) => new Promise((r) => setTimeout(r, ms));
test('falls back from file to copy to conversion, keeping the position', async () => {
  const { p, plays } = rig({}); await p.open({ kind: 'movie', id: 1 }, 50); p.playing(); p.time(60, 70, 1000);
  p.failed(false); await wait(5); assert.deepEqual([plays[1].mode, plays[1].start], ['remux', 60]);
  p.failed(false); await wait(5); assert.equal(plays[2].mode, 'transcode');
  p.failed(false); assert.equal(p.state.status, 'error'); p.close();
});
test('a player that reads whole files switches sound and draws picture subtitles by itself', async () => {
  const { p, plays, engine } = rig({ audio: [{ index: 0, lang: 'eng' }, { index: 1, lang: 'spa' }], subs: [{ id: 'b2', index: 2, lang: 'eng', text: false }] }), said: unknown[] = [];
  Object.assign(engine, { sound: (t: number) => said.push(['sound', t]), picture: (t: number | null) => said.push(['picture', t]) });
  await p.open({ kind: 'movie', id: 1 }); p.playing(); assert.equal(engine.loads[0].track, 0);
  p.setAudio(1); await p.setSubtitle('b2'); assert.deepEqual(said, [['sound', 1], ['picture', 2]]); assert.equal(plays.length, 1);
  await p.setSubtitle(null); assert.deepEqual(said[2], ['picture', null]); await p.setSubtitle('b2');
  // A converted stream has no such track any more, so the server draws it in.
  p.failed(false); await wait(10); p.failed(false); await wait(10); const last = plays.at(-1); assert.deepEqual([last.mode, last.burn, last.audio], ['transcode', 2, 1]); p.close();
});
test('the sleep timer keeps the next one from starting when this one is over', async () => {
  const { p } = rig({ next: { id: 2 } }); p.next = () => {}; await p.open({ kind: 'episode', id: 1 }); p.setSleep('end'); p.playing(); p.time(990, 1000, 1000); assert.equal(p.upNext, null);
  p.ended(); assert.equal(p.state.status, 'ended'); assert.equal(p.upNext, null);
  await p.open({ kind: 'episode', id: 2 }); assert.equal(p.state.sleep, null, 'whoever goes on is awake'); p.close();
});
test('subtitles come from the stream that is on, and only the last ones that were asked for count', async () => {
  const { p } = rig({ mode: 'remux', hls: true, subs: [{ id: 'b', index: 2, lang: 'eng', text: false }, { id: '0', index: 3, lang: 'eng', text: true, url: '/OLD' }] }); let n = 0;
  const asked: [string, (t: string | null) => void][] = [], was = globalThis.fetch, play = (p as any).api.play; const vtt = (t: string) => `WEBVTT\n\n00:00.000 --> 10:00.000\n${t}\n`;
  (p as any).api.play = async (b: any) => { const s = await play(b); n++; return { ...s, id: `s${n}`, subs: s.subs.map((x: any) => (x.url ? { ...x, url: `/s${n}` } : x)) }; };
  globalThis.fetch = ((u: string) => new Promise((ok) => asked.push([u, (t) => ok({ ok: t !== null, text: async () => t } as Response)]))) as never;
  try {
    await p.open({ kind: 'movie', id: 1 }, 50); void p.setSubtitle('b'); await wait(5); assert.equal(n, 2, 'drawn in by the server');
    void p.setSubtitle('0'); await wait(5); assert.equal(n, 3); assert.deepEqual(asked.map((x) => x[0]), ['/s3'], 'not from the stream that is gone');
    await p.open({ kind: 'episode', id: 2 }, 50); await wait(5); assert.equal(asked.at(-1)![0], '/s4'); asked[0][1](null); await wait(5); assert.equal(p.state.subtitle, '0', 'the last episode has no say any more'); assert.equal(p.state.loadingSubs, true);
    asked[1][1](vtt('new')); await wait(5); assert.equal(p.state.loadingSubs, false); assert.equal(p.captions[0].lines[0].text, 'new');
  } finally { globalThis.fetch = was; void p.close(); }
});
test('trying again goes on where somebody stopped, and nothing keeps running after a failure', async () => {
  const { p, plays } = rig({}); const api = (p as any).api, play = api.play; api.play = async (b: any) => { plays.push(b); throw new ApiError('busy', 503); };
  await p.open({ kind: 'movie', id: 1 }); assert.equal(p.state.status, 'error'); api.play = play; p.toggle(); await wait(5); assert.equal(plays[1].start, undefined, 'the server knows where that was');
  p.playing(); p.time(70, 80, 1000); api.play = async () => { throw new ApiError('busy', 503); }; p.setQuality(720); await wait(5); assert.equal(p.state.status, 'error');
  for (const t of ['pinger', 'watcher', 'ticker', 'guard']) assert.ok(!(p as any)[t] || (p as any)[t]._destroyed, `${t} stopped`);
  api.play = play; p.toggle(); await wait(5); assert.equal(plays.at(-1).start, 70); await p.close();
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
test('goes on when the server is reached another way', async () => {
  const moved: (() => void)[] = [], roam = (r: ReturnType<typeof rig>, more: object) => Object.assign((r.p as any).api, { find: async () => true, get: async () => ({}), onMove: (f: () => void) => { moved.push(f); return () => { moved.length = 0; }; }, ...more });
  // A player that finds the way itself is left alone; another one gets the same moment again.
  let r = rig({ mode: 'remux', hls: true }); roam(r, {}); (r.engine as any).roams = true; await r.p.open({ kind: 'movie', id: 1 }, 50); r.p.playing(); r.p.time(60, 90, 100); moved[0](); await wait(5); assert.equal(r.plays.length, 1); r.p.close(); assert.equal(moved.length, 0);
  r = rig({}); roam(r, {}); await r.p.open({ kind: 'movie', id: 1 }, 50); r.p.playing(); r.p.time(60, 90, 100); moved[0](); await wait(5); assert.deepEqual([r.plays.length, r.plays[1].start, r.plays[1].mode], [2, 60, '']); r.p.close();
  // Without a server a file only looks broken: no conversion, and on with it once there is an answer.
  r = rig({}); roam(r, {}); await r.p.open({ kind: 'movie', id: 1 }, 50); r.p.playing(); r.p.time(70, 90, 100); const plain = (r.p as any).api.play;
  Object.assign((r.p as any).api, { get: async () => { throw new ApiError('away', 0); }, play: async () => { throw new ApiError('away', 0); } }); r.p.failed(false); await wait(20); assert.equal(r.p.state.status, 'loading'); assert.equal(r.plays.length, 1);
  Object.assign((r.p as any).api, { play: plain }); moved[0](); await wait(20); assert.deepEqual([r.plays.length, r.plays[1].start, r.plays[1].mode], [2, 70, '']); assert.ok(r.p.state.session); r.p.close();
  // With a server that answers, the file really is the trouble.
  r = rig({}); roam(r, {}); await r.p.open({ kind: 'movie', id: 1 }, 50); r.p.playing(); r.p.failed(false); await wait(20); assert.equal(r.plays[1].mode, 'remux'); r.p.close();
});
test('says when an episode was on, in words while it is recent', () => {
  const iso = (add: number) => { const d = new Date(); d.setDate(d.getDate() + add); return `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, '0')}-${String(d.getDate()).padStart(2, '0')}`; };
  assert.equal(airedOn(iso(0)), 'Today'); assert.equal(airedOn(iso(-1)), 'Yesterday'); assert.equal(airedOn(iso(-3)), date(iso(-3))); assert.equal(airedOn('nonsense'), '');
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
test('starts again when the picture stands still, in stereo when 5.1 never began', async () => {
  const tick = (p: Playback, n: number) => { for (let i = 0; i < n; i++) (p as any).watch(); };
  const { p, plays, prefs } = rig({ mode: 'remux', hls: true, live: true, start: 990, window: { from: 100, edge: 1000, now: 1 }, audio: [{ index: 0, lang: 'eng', codec: 'ac3', channels: 6 }] }); (p as any).caps = { surround: true, audio: ['aac', 'ac3'] };
  await p.open({ kind: 'channel', id: 'a' }); p.playing(); p.time(990, 995, 1000, 900); tick(p, 7); assert.equal(plays.length, 1); tick(p, 2); await wait(5);
  assert.deepEqual([plays.length, plays[0].caps.surround, plays[1].caps.surround, plays[1].mode], [2, true, false, '']);
  p.playing(); for (let i = 0; i < 15; i++) p.time(990 + i / 4, 1000, 1000, 900); assert.equal(prefs.get('stereo'), true, 'remembers what helped');
  tick(p, 9); await wait(5); assert.deepEqual([plays.length, plays[2].mode, plays[2].caps.surround], [3, '', false], 'the same again after a stop in the middle');
  p.playing(); p.time(994, 1000, 1000, 900); p.pause(); tick(p, 20); assert.equal(plays.length, 3); p.close();
});
test('live: rewinds inside the stream, further back through the server, and returns to live', async () => {
  const t0 = 1_800_000_000, now = Date.now() / 1000;
  const { p, plays, engine } = rig({ mode: 'remux', hls: true, live: true, start: t0 - 10, window: { from: t0 - 3000, edge: t0, now } });
  await p.open({ kind: 'channel', id: 'a' }); assert.equal(plays[0].start, undefined);
  p.playing(); p.time(t0 - 9, t0 - 2, t0 - 2, t0 - 300);
  assert.ok(p.state.behind < 1, 'the usual delay is not "behind"'); assert.ok(Math.abs(p.clock(p.state.edge) - (now - 9)) < 0.5);
  const held = p.clock(t0), heard = (edge: number, at: number) => (p as any).heard({ from: t0 - 3000, edge, now: at });
  heard(t0, now + 4); assert.equal(p.clock(t0), held, 'a lump does not move the clock'); heard(t0, t0 + 6); assert.equal(p.clock(t0), t0, 'no drift, so the clock is the timeline'); heard(t0, now); assert.equal(p.clock(t0), held);
  p.skip(-60); assert.equal(engine.seeks.length, 1); assert.ok(Math.abs(p.state.behind - 60) < 1); assert.equal(plays.length, 1);
  p.time(t0 - 68, t0 - 2, t0 - 2, t0 - 300);
  p.goLive(); assert.equal(engine.seeks.length, 2); assert.ok(p.state.behind < 1);
  p.seek(t0 - 2000); await wait(400); assert.equal(plays[1].start, t0 - 2000);
  p.playing(); p.time(t0 - 2000, t0 - 1950, t0 - 1880, t0 - 2002); assert.ok(p.state.behind > 1900);
  p.goLive(); await wait(5); assert.equal(plays[2].start, undefined, 'live is not in this stream any more');
  p.playing(); p.time(t0 - 9, t0 - 2, t0 - 2, t0 - 20);
  p.seek(0); await wait(400); assert.equal(plays[3].start, t0 - 2999, 'no further than the buffer');
  p.playing(); p.time(t0 - 2990, t0 - 2900, t0 - 2900, t0 - 3000); p.ended(); await wait(5); assert.equal(plays[4].start, t0 - 2990, 'carries on after the stream ends');
  for (let i = 0; i < 7; i++) { p.ended(); await wait(5); } assert.equal(p.state.status, 'loading', 'patient with a channel that fell silent'); assert.equal(plays[4].seen, t0 - 2990, 'and repeats nothing');
  p.ended(); await wait(5); assert.equal(plays.at(-1).mode, 'transcode'); p.ended(); assert.equal(p.state.status, 'error');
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
test('going to a spot plays from there, also after a pause', async () => {
  const { p, plays, seeks, engine } = rig({ mode: 'remux', hls: true, offset: 0 }), calls: string[] = []; engine.play = () => void calls.push('play'); await p.open({ kind: 'movie', id: 1 }, 0); p.playing(); p.time(5, 20, 30); p.pause(); p.paused();
  calls.length = 0; p.goTo(12); assert.equal(seeks.at(-1), 12); assert.deepEqual(calls, ['play'], 'within what is there it plays at once');
  p.playing(); p.time(12, 20, 30); p.pause(); p.paused(); calls.length = 0; p.goTo(400); assert.deepEqual(calls, [], 'the old stream is not heard while the new one is made');
  await wait(400); assert.equal(plays[1].start, 400); p.playing(); assert.equal(p.state.status, 'playing'); await p.close();
});
test('a TV does what a phone asks, once, and reports what matters', async () => {
  const { p } = rig({ title: 'Heat' }), sent: any[] = [], did: string[] = []; let give: ((v: unknown) => void) | undefined, asked: any;
  const api = { call: (_m: string, _p: string, b: unknown) => { asked = b; return new Promise((r) => { give = r; }); }, post: async (_p: string, b: unknown) => { sent.push(b); return {}; } };
  const link = new TvLink(api as never, { can: { keys: true, volume: true }, page: () => '/', open: (o) => did.push(`open ${o.id}`), key: (k) => did.push(k), volume() {}, search() {}, say() {}, renew() {} });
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
test('looking around on a channel goes from picture to picture, and live is the end of it', async () => {
  assert.equal(stepAir(null, -1, 1000, 4004), 3995); assert.equal(stepAir(3995, -3, 1000, 4004), 3965); assert.equal(stepAir(3965, 1, 1000, 4004), 3975);
  assert.equal(stepAir(3995, 1, 1000, 4004), Infinity); assert.equal(stepAir(Infinity, -1, 1000, 4004), 3995); assert.equal(stepAir(1020, -6, 1000, 4004), 1001, 'the oldest moment there is');
  const now = Date.now() / 1000, t0 = 5000, { p, plays, engine } = rig({ mode: 'remux', hls: true, live: true, start: t0 - 10, window: { from: t0 - 3000, edge: t0, now } });
  await p.open({ kind: 'channel', id: 'a' }); p.playing(); p.time(t0 - 10, t0, t0, t0 - 200);
  // Paused to look around, then a place this stream has: it goes there and plays.
  p.pause(); p.goTo(t0 - 105); assert.deepEqual(engine.seeks, [t0 - 105]); assert.equal(p.wants, true); p.playing();
  // One it does not have is a new stream, which plays by itself.
  p.pause(); p.goTo(t0 - 2005); await wait(420); assert.equal(plays.length, 2); assert.equal(plays[1].start, t0 - 2005); assert.equal(p.wants, true); p.playing(); p.time(t0 - 2005, t0 - 1995, t0 - 1990, t0 - 2010);
  p.pause(); p.goTo(Infinity); await wait(20); assert.equal(plays.length, 3); assert.equal(plays[2].start, undefined, 'live again'); assert.equal(p.wants, true); void p.close();
});
test('requests for music: what is asked for, what is left, and how it is called', () => {
  const album = (id: string, title: string, more: object = {}) => ({ kind: 'album', id, title, state: '', year: 1994, artist: 'Portishead', ...more }) as unknown as Find;
  const all = [album('1', 'Third'), album('2', 'Dummy', { state: 'here' }), album('3', 'Glory Box', { what: 'single' }), album('4', 'Roseland', { what: 'live', state: 'partly' }), album('5', 'Numb', { what: 'ep', state: 'coming', progress: 0.4 })];
  const artist = { kind: 'artist', id: 'a', title: 'Portishead', state: '', may: true, genres: ['Trip Hop'], seasons: [], albums: all } as unknown as FindFull;
  assert.deepEqual(openAlbums(artist).map((a) => a.id), ['1', '3', '4']); assert.equal(canAsk(artist), true); assert.equal(canAsk({ ...artist, may: false }), false); assert.equal(canAsk({ ...artist, albums: [all[1]] }), false);
  assert.deepEqual(albumGroups(all).map((g) => [g.name, g.items.length]), [['Albums', 2], ['Singles and EPs', 2], ['Live albums', 1]]); assert.deepEqual(findFacts(artist), ['Trip Hop', '2 albums']);
  assert.deepEqual([all[0], all[2], all[3]].map(findKind), ['Album', 'Single', 'Live album']); assert.equal(findLine(all[0]), 'Portishead'); assert.deepEqual(all.map(findWord), ['', 'On this server', '', 'Partly here', '40%']);
  assert.deepEqual([[], [all[0]], all.slice(0, 2)].map(askAlbums), ['Choose albums', 'Request Third', 'Request 2 albums']);
  const r = { title: 'Portishead', artist: 'Portishead', seasons: [], albums: [{ id: '1', title: 'Third' }, { id: '2', title: 'Dummy' }] };
  assert.equal(requestTitle({ ...r, kind: 'artist' }), 'Portishead, Third and Dummy'); assert.equal(requestTitle({ ...r, kind: 'album', title: 'Third' }), 'Third by Portishead'); assert.equal(requestTitle({ title: 'Show', seasons: [1, 2] }), 'Show, seasons 1 and 2');
  assert.equal(requestLine({ kind: 'album', state: 'done', stage: '', detail: '', progress: null, note: '' }), 'Ready to play');
  assert.deepEqual([finderOf('movie'), finderOf('show'), finderOf('artist')], ['Radarr', 'Sonarr', 'Lidarr']);
  assert.deepEqual(discoverKinds(['music']), []); assert.deepEqual(discoverKinds(['show', 'music']).map((k) => k[1]), ['All', 'TV shows', 'Music']); assert.deepEqual(discoverKinds().map((k) => k[1]), ['All', 'Movies', 'TV shows']);
  assert.deepEqual(awayOf([...all, { kind: 'movie', id: 'm', state: '' } as unknown as Find], 2).map((f) => f.id), ['1', '3', 'm'], 'music does not push the films out');
});
test('recordings: the form, the schedule and the order', () => {
  const rec = (id: number, start: number, more: object = {}) => ({ id, start, stop: start + 3600, state: 'scheduled', title: `T${id}`, sub: '', channel: 'WPIX', season: null, episode: null, date: '', play: null, ...more }) as unknown as Recording;
  const rule = (id: number, more: object = {}) => ({ id, title: `R${id}`, channel: 'WPIX', onlyNew: true, anywhere: false, library: 3, early: 60, late: 150, keep: 0, ads: false, recorded: 0, ...more }) as unknown as Rule;
  const noon = midnight(Date.now() / 1000, 1) + 43200, d = { recordings: [rec(2, noon + 86400), rec(1, noon), rec(3, noon + 60), rec(4, noon - 86400 * 3, { state: 'done' })], rules: [rule(1), rule(2), rule(3)], places: [{ id: 3, name: 'DVR', kind: 'show', ready: true }, { id: 4, name: 'Films', kind: 'movie', ready: true }, { id: 5, name: 'Shut', kind: 'show', ready: false }], defaults: { shows: 3, movies: 0, early: 60, late: 180, ads: true }, findsAds: true } as Recordings;
  assert.deepEqual(schedule(d).map((g) => [g.day, g.list.map((r) => r.id)]), [['Tomorrow', [1, 3]], [schedule(d)[1].day, [2]]]); assert.deepEqual(finished(d).map((r) => r.id), [4]);
  const f = recordForm(d, { series: true, movie: false, channel: 'WPIX' }, rule(1)); assert.deepEqual(f.map((a) => `${a.label}: ${a.text}`), ['Episodes: New ones only', 'Channel: Only WPIX', 'Save in: DVR', 'Start: 1 min early', 'Stop: 2.5 min late', 'Keep: Every episode', 'Commercials: Leave them alone']);
  assert.deepEqual(f[2].choices.map((c) => c.label), ['DVR', 'Recordings folder'], 'only places it can go'); assert.equal(turn(f[2]), 0); assert.equal(turn(f[0]), false);
  const one = startWith(d, true, true); assert.deepEqual([one.library, one.late, one.ads], [0, 180, true]); assert.deepEqual(recordForm(d, { series: false, movie: true, channel: '' }, one).map((a) => a.id), ['library', 'early', 'late', 'ads']);
  assert.deepEqual(moved(d.rules, 3, -1), [1, 3, 2]); assert.deepEqual(moved(d.rules, 1, -1), [1, 2, 3]);
  assert.equal(ruleLine(d, rule(1, { keep: 5, recorded: 2, anywhere: true })), 'New episodes · any channel · DVR · keeps the latest 5 · 2 recordings so far');
  assert.equal(episodeOf({ season: 14, episode: 9 }), 'S14 E9'); assert.equal(episodeOf({ season: 2026, episode: 255, date: '2026-12-25' }), date('2026-12-25')); assert.equal(episodeOf({}), '');
  assert.deepEqual(playOf(rec(9, 0)), { kind: 'recording', id: 9 }); assert.deepEqual(playOf(rec(9, 0, { play: { kind: 'episode', id: 4 } })), { kind: 'episode', id: 4 });
});
test('skipping by itself: once, only from the beginning, and credits lead on', async () => {
  const markers = [{ kind: 'intro', start: 10, end: 70 }, { kind: 'credits', start: 900, end: 1000 }], next = { id: 2, season: 1, number: 2, name: 'B', still: '' };
  const { p, prefs, seeks } = rig({ duration: 1000, markers, next }); let on = 0; p.next = () => { on++; };
  await p.open({ kind: 'episode', id: 1 }, 0); p.playing(); p.time(11, 20, 20); assert.equal(p.marker?.kind, 'intro'); assert.equal(p.state.position, 11, 'nobody asked for it');
  prefs.set('skipIntros', true); prefs.set('skipCredits', true);
  p.time(40, 50, 50); assert.equal(p.state.position, 40, 'someone went into the middle of it on purpose');
  p.time(12, 20, 20); assert.equal(p.state.position, 70); assert.equal(seeks.at(-1), 70); await wait(1600);
  p.time(12, 20, 20); assert.equal(p.state.position, 12, 'going back plays it');
  assert.equal(p.upNext, null); p.time(901, 950, 950); assert.equal(p.upNext, 99); assert.equal(on, 1); p.time(902, 950, 950); assert.equal(on, 1); await p.close();
});
test('a look follows the person, and artwork only where they want it', () => {
  const own = colors(); assert.equal(own.bg, hex(0.2, 0.032 * calm(264), 264)); assert.equal(own.main, own.text); assert.equal(own.onMain, own.bg);
  const mine = styleOf({ hue: 162, accent: 25, corners: 'square' }); assert.equal(mine.back, 'deep'); assert.equal(mine.art, true);
  assert.equal(colors(null, mine).bg, colors(162).bg); assert.equal(colors(25, mine).bg, colors(25).bg); assert.equal(colors(25, { ...mine, art: false }).bg, colors(162).bg); assert.notEqual(colors(null, mine).main, own.main);
  const grey = colors(null, styleOf({ hue: -1 })).bg; assert.equal(grey.slice(1, 3), grey.slice(3, 5)); assert.equal(colors(null, styleOf({ back: 'black' })).bg, '#000000');
  assert.match(cssVars(mine), /--by:0\.15;--pill:2px/); assert.match(cssVars(), /--main:var\(--text\)/);
});

test('scrub pictures come out of a BIF file one by one', async () => {
  const { bifPictures, previewIndex, stepTo } = await import('../src/previews.ts');
  const pics = [[0xff, 0xd8, 1], [0xff, 0xd8, 2, 3]], n = pics.length, head = 64 + (n + 1) * 8, b = new Uint8Array(head + 7), v = new DataView(b.buffer);
  b.set([0x89, 0x42, 0x49, 0x46, 0x0d, 0x0a, 0x1a, 0x0a]); v.setUint32(12, n, true); v.setUint32(16, 10_000, true);
  let at = head; pics.forEach((p, i) => { v.setUint32(64 + i * 8, i, true); v.setUint32(68 + i * 8, at, true); b.set(p, at); at += p.length; });
  v.setUint32(64 + n * 8, 0xffffffff, true); v.setUint32(68 + n * 8, at, true);
  const got = bifPictures(b.buffer)!;
  assert.deepEqual(got.map((x) => [...x]), pics);
  assert.equal(bifPictures(new ArrayBuffer(80)), null);
  const p = { every: 10, count: 2, width: 320, height: 180, url: '', bif: '' };
  assert.equal(previewIndex(p, 4), 0); assert.equal(previewIndex(p, 9.9), 0); assert.equal(previewIndex(p, 11), 1); assert.equal(previewIndex(p, 999), 1);
  // Steps land in the middle of a picture's stretch, which is where that picture is from.
  assert.equal(stepTo(p, 123, 1, 600), 135); assert.equal(stepTo(p, 135, -1, 600), 125); assert.equal(stepTo(p, 3, -1, 600), 0); assert.equal(stepTo(p, 590, 3, 600), 599);
  assert.equal(stepTo({ ...p, every: 5 }, 62, 1, 600), 72.5); assert.equal(stepTo(null, 62, 1, 600), 75);
});

test('watching together', async () => {
  const { p, engine } = rig({}) as any, sent: any[] = [], wait = (ms: number) => new Promise((r) => setTimeout(r, ms));
  let view: any = { code: 'c', rev: 5, kind: 'movie', id: 1, playing: true, moving: true, position: 100, moved: 3, you: 1, people: [{ n: 1, name: 'Ann', device: 'TV' }, { n: 2, name: 'Ben', device: 'Phone' }], waiting: [], note: null }, answer: any;
  const api: any = { call: (_m: string, _p: string, b: any) => (b.rev === undefined ? Promise.resolve(view) : new Promise((r) => { answer = r; })), post: async (path: string, b: any) => { sent.push({ path, ...b }); return view; } }, gone: string[] = [], went: (number | string)[] = [];
  const t = new Together(api, p, 'c', { go: (_k, i) => went.push(i), gone: (x) => gone.push(x) });
  t.start(); await wait(30);
  assert.deepEqual(went, [1]); assert.ok(Math.abs(engine.loads.at(-1).start - 100) < 0.5, 'starts where the others are');
  p.playing(); p.time(100.1, 120, 1000); await wait(700);
  assert.equal(sent.at(-1).ready, true); assert.equal(sent.at(-1).seen, 3);
  const n = engine.seeks.length; view = { ...view, rev: 7, moved: 7, moving: false, position: 500, waiting: [2], note: { n: 9, by: 2, who: 'Ben', what: 'seek', to: 500 } }; answer(view); await wait(20);
  assert.deepEqual(engine.seeks.slice(n), [500]); assert.ok(!sent.some((x) => x.do), 'what the group did is not sent back');
  assert.equal(t.state.line, 'Ben went to 8:20');
  p.time(500, 520, 1000); await wait(300); assert.equal(p.state.status, 'paused', 'waits for Ben');
  p.toggle(); await wait(20); assert.ok(sent.some((x) => x.do === 'play'));
  p.seek(300); p.seek(310); await wait(420); assert.deepEqual(sent.filter((x) => x.do === 'seek').map((x) => x.to), [310], 'quick steps are one jump');
  t.stop(); assert.equal(p.party, null); assert.ok(sent.at(-1).path.endsWith('/leave')); void p.close();
});

test('SyncPlay keeps channel IDs and absolute live times across jumps', async () => {
  const from = 1_800_000_000, id = '00abc1234567';
  const { p, plays, seeks } = rig({ live: true, duration: 0, window: { from, edge: from + 100, now: from + 100 } });
  let view: any = { code: 'live', rev: 1, kind: 'channel', id, playing: true, moving: true, position: from + 20, moved: 1, you: 1, people: [{ n: 1, name: 'Ann' }, { n: 2, name: 'Ben' }], waiting: [], note: null };
  const sent: any[] = [];
  let answer: any;
  const api: any = { call: (_: string, _path: string, b: any) => b.rev === undefined ? Promise.resolve(view) : new Promise((r) => { answer = r; }), post: async (_path: string, b: any) => { sent.push(b); return view; } };
  const t = new Together(api, p, 'live', { go: () => {}, gone: () => {} });
  try {
    t.start(); await wait(20);
    assert.equal(plays[0].id, id);
    assert.ok(Math.abs(plays[0].start - from - 20) < 1);
    p.playing(); p.time(from + 20, from + 80, from + 90, from);
    view = { ...view, rev: 2, moved: 2, moving: false, position: from + 40 };
    answer(view); await wait(30);
    assert.equal(seeks.at(-1), from + 40);
    assert.ok(!sent.some((x) => x.do));
    p.seek(from + 12); await wait(410);
    assert.equal(sent.find((x) => x.do === 'seek')?.to, from + 12);
    p.goLive(); await wait(400);
    assert.ok(sent.filter((x) => x.do === 'seek').at(-1).to > from + 60);
  } finally { t.stop(false); await p.close(); }
});

test('a SyncPlay jump near live keeps the group timestamp instead of going to the local live edge', async () => {
  const from = 1_800_000_000;
  const { p, plays } = rig({ live: true, duration: 0, window: { from, edge: from + 100, now: from + 100 } });
  try {
    await p.open({ kind: 'channel', id: '00abc1234567' }, from + 20);
    p.playing(); p.time(from + 20, from + 50, from + 60, from);
    const target = from + 94.125;
    p.quietly(() => p.seek(target)); await wait(420);
    assert.equal(plays[1].start, target);
  } finally { await p.close(); }
});

test('which update to offer, and what to say about it', () => {
  assert.ok(newer('0.10.0', '0.9.9') && newer('v1.0.0', '0.99.0') && !newer('0.3.1', '0.3.1') && !newer('0.3.0', '0.3.1'));
  assert.ok(serverBehind('0.3.1', '0.4.0') && !serverBehind('0.3.0', '0.3.2') && !serverBehind('0.4.0', '0.3.2') && !serverBehind(undefined, '9.0.0'));
  assert.throws(() => readRelease({ tag_name: 'nightly' }, true)); assert.deepEqual(readRelease({ tag_name: 'v0.4.0', body: null }, false), { version: '0.4.0', notes: '', self: false });
  const notes = 'Some words first.\n\n- **Android TV and Roku: Back goes up.** One step\n  at a time.\n- **Roku: only there.** Yes.\n- **A channel: carries on.** See [this](https://x.y) and `that`.\n- Web: small things.\n\n**Good to know**\n\n- Plain.\n';
  assert.deepEqual(whatsNew(notes, ['Android TV']).map((x) => x.lead || x.text), ['Android TV and Roku: Back goes up.', 'A channel: carries on.', 'Plain.']);
  assert.deepEqual(whatsNew(notes, ['Desktop', 'Web']), [{ lead: 'A channel: carries on.', text: ' See this and that.' }, { lead: '', text: 'Web: small things.' }, { lead: '', text: 'Plain.' }]);
});
test('an update waits for the end of what plays, and "not now" is remembered', async () => {
  const kept = new Map<string, unknown>(), did: string[] = []; let busy = true, fail = '';
  const prefs = { get: <T,>(k: string, or: T) => (kept.has(k) ? kept.get(k) as T : or), set: (k: string, v: unknown) => void kept.set(k, v) };
  const make = () => new Updates({ current: '0.3.1', prefs, busy: () => busy, find: async () => { if (fail) throw new Error(fail); return { version: '0.4.0', notes: '', self: true }; }, get: async (v, at) => { if (fail) throw fail; at(0.5); did.push(`get ${v}`); }, install: async () => { did.push('install'); } });
  const u = make(); fail = 'offline'; await u.check(true); assert.equal(u.state.error, ''); await u.check(); assert.equal(u.state.error, 'offline'); fail = '';
  await u.check(); assert.equal(updateNote(u.state, '0.4.0', false), 'offer'); assert.equal(updateNote(u.state, '0.3.1', false), null); assert.equal(updateNote(u.state, '0.3.1', true), 'server');
  fail = 'broken'; await u.get(); assert.deepEqual([u.state.step, u.state.error], ['idle', 'broken']); fail = '';
  await u.get(); assert.equal(u.state.step, 'ready'); assert.deepEqual(did, ['get 0.4.0']); busy = false; await u.install(); assert.deepEqual(did, ['get 0.4.0', 'install']);
  const v = make(); await v.check(); v.later(); assert.equal(updateNote(v.state, '0.4.0', true), null); const w = make(); await w.check(); assert.equal(updateNote(w.state, '0.4.0', true), null, 'also after a new start'); w.turn(false); assert.equal(make().state.on, false);
});
test('the word a guide puts with a show', () => {
  const row = (fresh: number | null, tag?: number): Parameters<typeof tagOf>[0] => [1, 0, 1, 'A', '', '', null, null, fresh, 0, tag];
  assert.deepEqual([row(1, 1), row(1, 2), row(1, 0), row(0, 0), row(null, 0), row(1), row(0)].map(tagOf), ['Live', 'Premiere', 'New', '', '', 'New', '']);
});
test('what of a show is here', () => {
  const s = (number: number, state: FindFull['seasons'][0]['state'], have = 0, episodes: number | null = 8) => ({ number, state, have, episodes, aired: '2024-01-01' }), show = (...seasons: FindFull['seasons']) => hereLine({ kind: 'show', state: 'here', seasons });
  assert.equal(show(s(1, 'here', 8), s(2, 'here', 8)), 'On this server'); assert.equal(show(s(1, 'here', 8), s(2, 'coming', 6)), 'Season 1 is on this server'); assert.equal(show(s(1, 'here', 8), s(2, 'here', 8), s(3, 'here', 8), s(4, '')), 'Seasons 1 to 3 are on this server');
  assert.equal(show(s(1, 'partly', 1)), 'Some episodes are on this server'); assert.equal(hereLine({ kind: 'movie', state: 'here', seasons: [] }), 'On this server'); assert.equal(hereLine({ kind: 'show', state: 'coming', seasons: [s(1, 'coming')] }), '');
  assert.equal(seasonLine(s(2, 'coming', 6)), '6 of 8, more on the way'); assert.equal(seasonLine(s(2, 'coming', 6, null)), '6 here, more on the way'); assert.equal(seasonLine(s(2, 'coming')), 'On its way');
});
test('antenna signal in the details', () => {
  const row = (signal: Signal | null) => details('remux', null, { source: {}, sent: {}, kbps: 0, bytes: 0, ahead: null, events: [], channel: { kbps: 0, drops: 0, silence: null, viewers: 1, buffered: 0, signal } } as unknown as Look).find((g) => g.title === 'Channel')!.rows.filter((r) => /signal|Picture/i.test(r.label)).map((r) => [r.label, r.value, !!r.bad]);
  assert.deepEqual(row(null), []);
  assert.deepEqual(row({ strength: 74, quality: 71, clean: 100, bars: 3, word: 'Good' }), [['Antenna signal', 'Good, 71% quality', false], ['Signal strength', '74%', false]]);
  assert.deepEqual(row({ strength: 60, quality: 40, clean: 62, bars: 1, word: 'Breaking up' }), [['Antenna signal', 'Breaking up, 40% quality', true], ['Signal strength', '60%', false], ['Picture lost', '38%', true]]);
});
test('what the On now page shows', () => {
  const team = (id: string, mine = false): Player => ({ id, league: 'nba', name: `${id} town`, short: id, abbr: id.slice(0, 3), color: id === 'x' ? '' : 'ff0000', logo: null, score: null, rank: 0, won: false, mine });
  const game = (id: string, league: string, state: Game['state'], mine = false, far = false): Game => ({ id, league, state, start: 0, stop: 1, detail: '', note: '', away: team('a', mine), home: team('b'), on: [], far });
  const air = { title: 'A' } as Airing, d: OnPage = { scores: true, teams: [], leagues: [{ id: 'nfl', name: 'NFL' }, { id: 'nba', name: 'NBA' }], games: [game('1', 'nba', 'live'), game('2', 'nba', 'live', true), game('3', 'nfl', 'next'), game('4', 'nfl', 'next', true, true)], rows: [{ id: 'sports', title: 'More sports', items: [air] }, { id: 'movies', title: 'Movies', items: [air] }, { id: 'factual', title: 'Documentaries', items: [air] }] };
  const look = (view: string) => onSections(d, view).map((s) => `${s.id}:${s.kind === 'games' ? s.items.map((g) => g.id).join('') : s.items.length}`);
  assert.deepEqual(look(''), ['mine:24', 'live:1', 'movies:1', 'next:3', 'sports:1', 'factual:1']); assert.deepEqual(look('sports'), ['mine:24', 'nfl:3', 'nba:12', 'sports:1']); assert.deepEqual(look('movies'), ['movies:1']);
  assert.deepEqual(onViews(d).map((v) => v.id), ['', 'sports', 'movies', 'factual']); assert.deepEqual(onViews({ ...d, games: [], rows: [] }).map((v) => v.id), ['']);
  assert.deepEqual(findTeams([team('ab'), team('cd')], ' AB ').map((t) => t.id), ['ab']); assert.equal(teamBack({ ...team('ab'), color: 'ff0000', back: '102030' }), '#102030'); assert.equal(teamBack({ ...team('ab'), color: 'ffffff' }), '#606060'); assert.equal(teamBack({ ...team('ab'), color: '' }), '#2c3242');
});

test('asks whether anybody is still there, but only after a long time alone', async () => {
  const api = { url: (u: string) => u, play: async () => ({ id: 's', url: 'u', hls: false, start: 0, offset: 0, duration: 1000, mode: 'direct', audio: [], subs: [], markers: [], chapters: [] }), delete: async () => {}, post: async () => ({}) } as never;
  const prefs = new Map<string, unknown>(), p = new Playback(api, {} as never, { get: (k, d) => (prefs.get(k) as typeof d) ?? d, set: (k, v) => void prefs.set(k, v) });
  p.engine = { load() {}, play() {}, pause() {}, seek() {}, rate() {}, stop() {} };
  let at = 0; const open = () => p.open({ kind: 'episode', id: ++at }); p.next = () => void open();
  const real = Date.now; let later = 0; Date.now = () => real() + later;
  try {
    await open();
    for (let i = 0; i < 3; i++) { later += 40 * 60_000; p.carryOn(); }
    assert.equal(at, 4); assert.equal(p.state.asking, false);
    p.carryOn(); assert.equal(at, 4, 'it does not go on by itself'); assert.equal(p.state.asking, true);
    p.stir(); assert.equal(p.state.asking, true, 'a moved mouse is no answer'); p.next!(); assert.equal(at, 5); assert.equal(p.state.asking, false, 'somebody answered');
    for (let i = 0; i < 6; i++) p.carryOn(); assert.equal(at, 11, 'short ones in a row are fine for an hour and a half');
    prefs.set('still', false); later += 9 * 3600_000; p.carryOn(); assert.equal(at, 12, 'whoever turned it off is never asked');
  } finally { Date.now = real; await p.close(); }
});

test('the guide asks for the rows that come next', async () => {
  const l = lineup({ channels: Array.from({ length: 100 }, (_, i) => [`c${i}`, i, `C${i}`, '', 0, '', i % 10 === 9 ? 0 : i + 1, 0]), groups: ['A'], favorites: [], horizon: 0 } as never).channels;
  const g = around(l, 20, 24); assert.equal(g[0], 11); assert.equal(g.at(-1), 65); assert.ok(!g.includes(0));
  assert.deepEqual(around(l, 97, 98, 0, 40), [98, 99]);
});
test('one block of the guide', async () => {
  let asked = 0, broken = false; const api = { get: async (path: string) => { asked++; if (broken) throw new Error('away'); return Object.fromEntries(path.split('ch=')[1].split(',').map((g) => [g, [[Number(g), 0, 60, `Show ${g}`]]])); } } as unknown as Api, e = new Epg(api);
  assert.equal((await e.block(0, [1, 2]))[2][0][3], 'Show 2'); await e.block(0, [2, 1]); assert.equal(asked, 1);
  broken = true; assert.deepEqual(Object.keys(await e.block(0, [2, 3])), ['2']); // what did not arrive is not there, so it can be asked for again
  broken = false; assert.deepEqual(Object.keys(await e.block(0, [2, 3])), ['2', '3']);
});

test('version labels show only what differs', () => {
  const mf = (id: number, o: { w?: number; codec?: string; hdr?: boolean; dolby?: number; size?: number; ch?: number; edition?: string; path?: string } = {}): MediaFile => ({
    id, size: o.size ?? 8e9, duration: 7200, edition: o.edition, path: o.path,
    video: { codec: o.codec ?? 'hevc', width: o.w ?? 3840, height: (o.w ?? 3840) > 2600 ? 2160 : 1080, hdr: !!o.hdr, dolby: o.dolby ?? 0, bits: o.hdr || o.dolby ? 10 : 8 },
    audio: [{ codec: 'eac3', channels: o.ch ?? 6, lang: 'en', title: '' }], subs: [],
  });
  assert.deepEqual(versionLabels([mf(1, { w: 3840, hdr: true, size: 24e9 }), mf(2, { w: 1920, codec: 'h264', size: 6e9 })]), ['4K · HDR', '1080p']);
  assert.deepEqual(versionLabels([mf(1, { w: 3840, dolby: 8 }), mf(2, { w: 3840, hdr: true }), mf(3, { w: 3840 })]), ['4K · Dolby Vision', '4K · HDR', '4K · SDR']);
  assert.deepEqual(versionLabels([mf(1, { w: 1920, codec: 'hevc', size: 4e9 }), mf(2, { w: 1920, codec: 'h264', size: 9e9 })]), ['1080p · HEVC', '1080p · H.264']);
  assert.deepEqual(versionLabels([mf(1, { w: 3840, hdr: true, size: 52e9 }), mf(2, { w: 3840, hdr: true, size: 14e9 })]), ['4K · 52 GB', '4K · 14 GB']);
  assert.deepEqual(versionLabels([mf(1, { w: 1920, edition: "Director's Cut" }), mf(2, { w: 1920, edition: 'Extended' })]), ["Director's Cut", 'Extended']);
  assert.deepEqual(versionLabels([mf(1, { w: 3840, edition: "Director's Cut" }), mf(2, { w: 1920, edition: 'Theatrical' })]), ["Director's Cut · 4K", 'Theatrical · 1080p']);
  assert.deepEqual(versionLabels([mf(1, { w: 1920, path: '/movies/Alien.1979.Directors.Cut.1080p.mkv' }), mf(2, { w: 1920, path: '/movies/Alien.1979.1080p.mkv' })]), ["Director's Cut · 1080p", '1080p']);
  assert.deepEqual(versionLabels([mf(1, { w: 1920, size: 4e9 }), mf(2, { w: 1920, size: 4e9 })]), ['1080p · #1', '1080p · #2']);
  assert.equal(fileEdition({ path: '/private/extended/Dune.2021.mkv' }), '');
  assert.equal(fileEdition({ path: '/private/Dune (2021) {edition-IMAX}.mkv' }), 'IMAX');
  assert.deepEqual(quality(mf(1, { w: 3840, hdr: true, dolby: 8 })), ['4K', 'Dolby Vision', '5.1']);

  const bag = new Map<string, unknown>(), store = { get: <T,>(k: string, d: T) => (bag.has(k) ? (bag.get(k) as T) : d), set: (k: string, v: unknown) => void bag.set(k, v) };
  const pair = [mf(10, { w: 3840 }), mf(20, { w: 1920 })];
  assert.equal(chosenFile(store, 1, 'movie', 99, pair)?.id, 10);
  saveVersion(store, 1, 'movie', 99, 20, 10);
  assert.equal(chosenFile(store, 1, 'movie', 99, pair)?.id, 20);
  assert.equal(chosenFile(store, 2, 'movie', 99, pair)?.id, 10, 'choices are per person');
  assert.equal(savedVersion(store, 1, 'movie', 99), 20);
  assert.equal(chosenFile(store, 1, 'movie', 99, [mf(10), mf(30)])?.id, 10, 'missing file falls back to default');
  saveVersion(store, 1, 'movie', 99, 10, 10);
  assert.equal(savedVersion(store, 1, 'movie', 99), undefined, 'picking the default clears the override');
});
