import { test } from 'node:test'; import assert from 'node:assert/strict';
import { Api, ApiError } from '../src/api.ts';

const answer = (body: BodyInit | null, type?: string, status = 200) => { globalThis.fetch = async () => new Response(body, { status, headers: type ? { 'content-type': type } : {} }); return new Api({ base: 'http://x', device: '', platform: 'web' }).get<unknown>('/titles'); };
test('an answer that breaks off is an error, and an empty one is not', async () => {
  const gone = (e: unknown) => e instanceof ApiError && e.status === 0, json = 'application/json';
  assert.deepEqual(await answer('{"total":3}', json), { total: 3 }); assert.equal(await answer('null', json), null); assert.equal(await answer(null, undefined, 204), null); assert.equal(await answer('fine', 'text/plain'), null);
  await assert.rejects(answer('{"total":3,"it', json), gone); await assert.rejects(answer('', json), gone);
  await assert.rejects(answer(new ReadableStream({ start(c) { c.enqueue(new TextEncoder().encode('{"to')); c.error(new Error('cut')); } }), json), gone);
  await assert.rejects(answer('{"error":"No"}', json, 404), (e) => e instanceof ApiError && e.status === 404 && e.message === 'No');
});
