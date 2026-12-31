import * as Network from 'expo-network';
import type { ServerInfo } from '@mako/core';

/** On a TV with a browser the server brings the app along, so there is nothing to look for: this is its address, and `another` goes back to where servers are chosen. */
export const own: string | null = null, another = () => {};
export const PORT = 8470;
export interface Found { base: string; info: ServerInfo }
export async function ask(base: string, ms = 1500): Promise<Found | null> {
  const stop = new AbortController(), t = setTimeout(() => stop.abort(), ms);
  try { const r = await fetch(`${base}/api/server`, { signal: stop.signal }); const info = await r.json(); return info?.app === 'mako' ? { base, info } : null; } catch { return null; } finally { clearTimeout(t); }
}
/** Whether an address only works on the network at home. */
export const home = (a: string) => /^https?:\/\/(10\.|192\.168\.|172\.(1[6-9]|2\d|3[01])\.|169\.254\.|[^/]*\.(local|lan|home)(:|\/|$)|[^./:]+(:|\/|$))/i.test(a);
/** Asks every address on the home network. There is no central service that knows where servers are. */
export async function scan(found: (f: Found) => void, stopped: () => boolean) {
  const ip = await Network.getIpAddressAsync().catch(() => ''), parts = ip.split('.');
  if (parts.length !== 4 || ip === '0.0.0.0') return;
  const net = parts.slice(0, 3).join('.'), own = Number(parts[3]);
  const order = Array.from({ length: 254 }, (_, i) => i + 1).filter((n) => n !== own).sort((a, b) => Math.abs(a - own) - Math.abs(b - own)); order.unshift(2);
  let next = 0; const seen = new Set<string>();
  await Promise.all(Array.from({ length: 40 }, async () => { while (next < order.length && !stopped()) { const f = await ask(`http://${net}.${order[next++]}:${PORT}`, 1200); if (f && !seen.has(f.info.id) && !stopped()) { seen.add(f.info.id); found(f); } } }));
}
/** "tv.example.com", "192.168.1.5" or a full address, tried the ways people mean it. */
export async function reach(text: string): Promise<Found | null> {
  const t = text.trim().replace(/\/+$/, ''); if (!t) return null;
  if (/^https?:\/\//i.test(t)) return ask(t, 6000);
  // Out on the internet the safe way is the one to take, and at home there usually is only the other. All are asked at once, and the first in this order that answers is taken.
  const host = t.split('/')[0], plain = `http://${host}${host.includes(':') ? '' : `:${PORT}`}`, tries = home(`http://${host}`) ? [plain, `https://${t}`] : [`https://${t}`, plain];
  for (const r of tries.map((b) => ask(b, 6000))) { const f = await r; if (f) return f; }
  return null;
}
