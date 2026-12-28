import assert from 'node:assert/strict';
import { test } from 'node:test';
import type { Api } from '../src/api.ts';
import { ApiError } from '../src/api.ts';
import { discs, lineAt, MusicPlayer, soundOf, type Song, type Track } from '../src/music.ts';

const track = (id: number, o: Partial<Track> = {}): Track => ({ id, title: `Song ${id}`, artist: `Artist ${id % 3}`, artistId: null, album: 'A', albumId: 1, by: 'B', cover: null, hue: null, disc: 1, number: id, duration: 200, format: 'mp3', kbps: 320, rate: 44100, bits: 0, gain: 0, explicit: false, liked: false, plays: 0, entry: null, ...o });
const rest = () => new Promise((r) => setTimeout(r, 5));
function made(o: { can?: string[]; limit?: number; kept?: Record<string, unknown>; mix?: Track[] } = {}) {
  const store: Record<string, unknown> = { 'music.more': false, ...o.kept }, did: string[] = [], sent: { path: string; body: any }[] = []; let keys = 0, fail: ApiError | null = null;
  const api = { url: (p: string) => p, image: (r: string) => r, onMove: () => () => {}, get: async () => ({ title: 'Mix', tracks: o.mix ?? [] }), delete: async () => ({}), post: async (path: string, body: any) => { sent.push({ path, body }); if (path === '/music/play') return { key: `k${++keys}`, limit: o.limit ?? 0 }; if (fail) { const f = fail; fail = null; throw f; } return { again: false }; } } as unknown as Api;
  const m = new MusicPlayer(api, o.can ?? ['mp3', 'flac'], { get: (k: string, or: any) => (k in store ? store[k] : or) as any, set: (k, v) => { store[k] = v; } });
  let now: Song | null = null, next: Song | null = null; const id = (s: Song | null) => s?.url.split('/').pop() ?? '-';
  m.deck = { load: (a, b, start, play) => { now = a; next = b; did.push(`load ${id(a)} then ${id(b)} at ${start}${play ? '' : ' paused'}`); if (play) m.playing(); }, next: (b) => { next = b; did.push(`next ${id(b)}`); }, play: () => { did.push('play'); m.playing(); }, pause: () => { did.push('pause'); }, seek: (t) => { did.push(`seek ${t}`); }, stop: () => { did.push('stop'); } };
  return { m, did, sent, store, fail: (e: ApiError) => { fail = e; }, get now() { return now!; }, get next() { return next; }, roll() { m.moved(next!.n); now = next; } };
}

test('plays a list from front to back', async () => {
  const x = made(), l = [track(1), track(2), track(3)]; x.m.playList(l, { at: 1, title: 'A' }); await rest();
  assert.deepEqual(x.did, ['load 2.mp3 then 3.mp3 at 0']); assert.equal(x.m.state.status, 'playing'); assert.equal(x.m.track!.id, 2);
  x.roll(); await rest(); assert.equal(x.m.state.index, 2); assert.equal(x.m.track!.id, 3); assert.equal(x.did.length, 1);
  x.m.ended(); assert.equal(x.m.state.status, 'paused'); assert.equal(x.m.state.index, 2); x.m.play(); await rest(); assert.equal(x.did.at(-1), 'load 3.mp3 then - at 0');
  x.m.time(2); x.m.previous(); await rest(); assert.equal(x.m.track!.id, 2); x.m.time(30); x.m.previous(); assert.equal(x.did.at(-1), 'seek 0');
});
test('repeats and shuffles', async () => {
  const x = made(), l = Array.from({ length: 30 }, (_, i) => track(i + 1)); x.m.playList(l, { at: 4 }); await rest();
  x.m.setRepeat('one'); await rest(); assert.equal(x.did.at(-1), 'next 5.mp3'); x.roll(); assert.equal(x.m.track!.id, 5); await rest(); assert.equal(x.did.at(-1), 'next 5.mp3');
  x.m.next(); await rest(); assert.equal(x.m.track!.id, 6);
  x.m.setRepeat('off'); x.m.setShuffle(true); await rest(); assert.equal(x.m.track!.id, 6); assert.equal(x.m.state.index, 0); assert.notDeepEqual(x.m.state.queue.map((q) => q.track.id), l.map((t) => t.id)); assert.equal(x.m.state.queue.length, 30);
  assert.ok(x.m.state.queue.slice(0, 20).every((q, i, a) => i < 2 || q.track.artist !== a[i - 1].track.artist)); assert.equal(x.next!.url.split('/').pop(), `${x.m.state.queue[1].track.id}.mp3`);
  x.m.setShuffle(false); assert.deepEqual(x.m.state.queue.map((q) => q.track.id), l.map((t) => t.id)); assert.equal(x.m.state.index, 5);
  x.m.jump(29); await rest(); assert.equal(x.next, null); x.m.setRepeat('all'); await rest(); assert.equal(x.did.at(-1), 'next 1.mp3');
});
test('changes the queue', async () => {
  const x = made(); x.m.playList([track(1), track(2), track(3)]); await rest(); await x.m.add([track(9)], 'next'); await x.m.add([track(8)], 'end'); await rest();
  const ids = () => x.m.state.queue.map((q) => q.track.id); assert.deepEqual(ids(), [1, 9, 2, 3, 8]); assert.equal(x.did.at(-1), 'next 9.mp3');
  x.m.move(4, 1); await rest(); assert.deepEqual(ids(), [1, 8, 9, 2, 3]); assert.equal(x.did.at(-1), 'next 8.mp3');
  x.m.move(0, 4); assert.equal(x.m.state.index, 4); x.m.remove(0); assert.equal(x.m.state.index, 3); assert.equal(x.m.track!.id, 1); x.m.remove(3); await rest(); assert.equal(x.m.track!.id, 3); x.m.clear(); assert.equal(x.m.state.status, 'idle'); assert.equal(x.store['music.queue'], null);
});
test('asks for what the device plays', async () => {
  const x = made({ can: ['mp3'] }); x.m.playList([track(1, { format: 'wma', kbps: 128 }), track(2, { kbps: 320 })]); await rest(); assert.equal(x.did[0], 'load 1-320.mp3 then 2.mp3 at 0');
  x.m.setQuality(192); await rest(); assert.equal(x.did.at(-1), 'load 1-192.mp3 then 2-192.mp3 at 0');
  const far = made({ limit: 1000 }); far.m.playList([track(1, { format: 'flac', kbps: 900 }), track(2, { format: 'flac', kbps: 2400 })]); await rest(); assert.equal(far.did[0], 'load 1.flac then 2-320.mp3 at 0');
  assert.equal(made().m.level, true); const loud = made(); loud.m.playList([track(1, { gain: -6 }), track(2, { gain: 3 })]); await rest(); assert.ok(Math.abs(loud.now.level - 0.501) < 0.001); assert.equal(loud.next!.level, 1);
});
test('gets over trouble', async () => {
  const x = made(); x.m.playList([track(1), track(2)]); await rest(); x.m.time(40); x.m.failed(x.now.n); await rest(); assert.equal(x.did.at(-1), 'load 1.mp3 then 2.mp3 at 40'); assert.ok(x.now.url.includes('/k2/'));
  x.m.failed(x.now.n); await rest(); assert.equal(x.m.track!.id, 2); assert.match(x.m.state.error, /Song 1/); x.m.failed(x.now.n); await rest(); x.m.failed(x.now.n); await rest(); assert.equal(x.m.state.status, 'paused'); assert.match(x.m.state.error, /stopped/);
  const y = made(); y.m.playList([track(1), track(2)]); await rest(); y.fail(new ApiError('gone', 410)); y.m.seek(9); await rest(); assert.equal(y.did.at(-1), 'next 2.mp3'); assert.ok(y.next!.url.includes('/k2/')); y.fail(new ApiError('Stopped by the owner', 403)); y.m.seek(9); await rest(); assert.equal(y.m.state.status, 'paused'); assert.equal(y.m.state.error, 'Stopped by the owner');
});
test('goes on with music like it, and goes to sleep', async () => {
  const x = made({ mix: [track(1), track(50), track(51)] }); x.m.setMore(true); x.m.playList([track(1)]); await rest(); assert.deepEqual(x.m.state.queue.map((q) => [q.track.id, !!q.added]), [[1, false], [50, true], [51, true]]); assert.equal(x.next!.url.split('/').pop(), '50.mp3');
  await x.m.add([track(7)], 'end'); assert.deepEqual(x.m.state.queue.map((q) => q.track.id), [1, 7, 50, 51]); x.m.setMore(false); assert.deepEqual(x.m.state.queue.map((q) => q.track.id), [1, 7]);
  x.m.setSleep('song'); await rest(); assert.equal(x.next, null); x.m.ended(); assert.equal(x.m.state.status, 'paused'); assert.equal(x.m.track!.id, 7); x.m.play(); await rest(); assert.equal(x.did.at(-1), 'load 7.mp3 then - at 0');
});
test('remembers the queue', async () => {
  const x = made(); x.m.playList([track(1), track(2)], { at: 1, title: 'Album' }); await rest(); x.m.time(33.7); x.m.pause();
  const y = made({ kept: { 'music.queue': JSON.parse(JSON.stringify(x.store['music.queue'])) } }); assert.equal(y.m.state.status, 'paused'); assert.equal(y.m.track!.id, 2); assert.equal(y.m.state.title, 'Album'); y.m.toggle(); await rest(); assert.equal(y.did[0], 'load 2.mp3 then - at 33');
});
test('words of songs', () => {
  assert.equal(soundOf(track(1, { format: 'flac', bits: 24, rate: 96000 })), 'FLAC 24-bit, 96 kHz'); assert.equal(soundOf(track(1)), 'MP3, 320 kbps');
  const l = { synced: true, from: '', lines: [{ at: 5, text: 'a' }, { at: 9, text: 'b' }] }; assert.deepEqual([lineAt(l, 0), lineAt(l, 5), lineAt(l, 8.5), lineAt(l, 60)], [-1, 0, 0, 1]);
  assert.deepEqual(discs([track(1), track(2, { disc: 2 }), track(3, { disc: 2 })]).map((d) => [d.disc, d.tracks.length]), [[1, 1], [2, 2]]);
});
