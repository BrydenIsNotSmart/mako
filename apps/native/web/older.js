// What the browsers of older TVs do not know yet.
(() => {
  const add = (o, k, f) => { if (!o[k]) Object.defineProperty(o, k, { value: f, writable: true, configurable: true }); };
  for (const p of [Array.prototype, String.prototype, Object.getPrototypeOf(Int8Array.prototype)]) add(p, 'at', function (n) { n = Math.trunc(n) || 0; return this[n < 0 ? this.length + n : n]; });
  add(Array.prototype, 'findLast', function (f, t) { for (let i = this.length - 1; i >= 0; i--) if (f.call(t, this[i], i, this)) return this[i]; });
  add(Array.prototype, 'findLastIndex', function (f, t) { for (let i = this.length - 1; i >= 0; i--) if (f.call(t, this[i], i, this)) return i; return -1; });
  add(Array.prototype, 'toSorted', function (f) { return [...this].sort(f); }); add(Array.prototype, 'toReversed', function () { return [...this].reverse(); }); add(Array.prototype, 'with', function (i, v) { const l = [...this]; l[i < 0 ? l.length + i : i] = v; return l; });
  add(Array.prototype, 'toSpliced', function (...a) { const l = [...this]; l.splice(...a); return l; });
  add(Object, 'hasOwn', (o, k) => Object.prototype.hasOwnProperty.call(o, k)); add(Object, 'groupBy', (l, f) => { const o = Object.create(null); let i = 0; for (const x of l) (o[f(x, i++)] ??= []).push(x); return o; });
  add(globalThis, 'structuredClone', (x) => JSON.parse(JSON.stringify(x)));
  add(Promise, 'withResolvers', function () { let resolve, reject; const promise = new this((a, b) => { resolve = a; reject = b; }); return { promise, resolve, reject }; });
  if (!('allSettled' in Promise)) Promise.allSettled = (l) => Promise.all([...l].map((p) => Promise.resolve(p).then((value) => ({ status: 'fulfilled', value }), (reason) => ({ status: 'rejected', reason }))));
  if (globalThis.crypto && !crypto.randomUUID) crypto.randomUUID = () => '10000000-1000-4000-8000-100000000000'.replace(/[018]/g, (c) => (c ^ (crypto.getRandomValues(new Uint8Array(1))[0] & (15 >> (c / 4)))).toString(16));
})();
