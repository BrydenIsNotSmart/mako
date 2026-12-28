import type { Previews } from './types.ts';

/** Which picture shows the moment `t`, in seconds. Each one is from the middle of its stretch: the first of a film with one every 10 seconds is from second 5. */
export const previewIndex = (p: Previews, t: number) => Math.max(0, Math.min(p.count - 1, Math.floor(t / p.every)));
/** One step along the bar with a remote: from picture to picture, so that what is shown is where it goes. `by` counts steps of about 10 seconds. */
export function stepTo(p: Previews | null | undefined, t: number, by: number, duration: number): number {
  const every = p && p.every > 0 ? p.every : 10;
  return Math.max(0, Math.min(Math.max(0, duration - 1), (Math.floor(t / every) + by * Math.max(1, Math.round(10 / every)) + 0.5) * every));
}

/** Where each picture starts and ends in a BIF file, so all of them come in one request. Null when it is not one. */
export function bifPictures(buf: ArrayBuffer): Uint8Array[] | null {
  const v = new DataView(buf), magic = [0x89, 0x42, 0x49, 0x46, 0x0d, 0x0a, 0x1a, 0x0a];
  if (buf.byteLength < 64 || magic.some((b, i) => v.getUint8(i) !== b)) return null;
  const n = v.getUint32(12, true), out: Uint8Array[] = [];
  if (64 + (n + 1) * 8 > buf.byteLength) return null;
  for (let i = 0; i < n; i++) {
    const from = v.getUint32(64 + i * 8 + 4, true), to = v.getUint32(64 + (i + 1) * 8 + 4, true);
    if (to < from || to > buf.byteLength) return null;
    out.push(new Uint8Array(buf, from, to - from));
  }
  return out;
}
