import { useRef, useState } from 'react';
import { keepPreviousData, useQueries, useQuery } from '@tanstack/react-query';
import { query } from './api.ts';
import { useApi, type Browse } from './hooks.ts';
import type { MusicBrowse, MusicPage } from './music.ts';
import type { Card, Page } from './types.ts';

const PART = 120;
/** A list of any length. Only the parts somebody looks at are asked for, in any order, so the end of it is as near as the beginning. */
export interface Long<T, P = unknown> {
  /** The first part, with what the server says about the whole list */ top: P | undefined; total: number; at(i: number): T | undefined; /** The place of something that is here */ where(x: T): number;
  /** What is on the screen now, from here up to there */ see(from: number, to: number): void; isPlaceholderData: boolean; error: Error | null; refetch(): unknown;
}
function useLong<T, P extends { total: number; items: T[] }>(key: readonly unknown[], path: string, b: object, stale?: number): Long<T, P> {
  const api = useApi(), want = { key: [api.key, ...key, b, 'part'] as const, b }, part = (w: typeof want, n: number) => ({ queryKey: [...w.key, n], queryFn: () => api.get<P>(path + query({ ...w.b, offset: n * PART, limit: PART })), ...(stale !== undefined && { staleTime: stale }) });
  const q = useQuery<P, Error>({ ...part(want, 0), placeholderData: keepPreviousData }), [[a, z], see] = useState([0, 0]);
  // While other filters are on their way, the whole old list stays, and not only its beginning.
  const held = useRef(want); if (!q.isPlaceholderData) held.current = want;
  const total = q.data?.total ?? 0, more: number[] = []; for (let n = Math.max(1, a); n <= z && n * PART < total; n++) more.push(n);
  const rest = useQueries({ queries: more.map((n) => part(held.current, n)) }), get = (n: number) => (n ? rest[more.indexOf(n)]?.data : q.data)?.items;
  return {
    top: q.data, total, isPlaceholderData: q.isPlaceholderData, error: q.error, refetch: q.refetch,
    at: (i) => get(Math.floor(i / PART))?.[i % PART], where: (x) => { for (const n of [0, ...more]) { const i = get(n)?.indexOf(x) ?? -1; if (i >= 0) return n * PART + i; } return -1; },
    see: (from, to) => { const x = Math.floor(from / PART), y = Math.floor(Math.max(from, to - 1) / PART); if (x !== a || y !== z) see([x, y]); },
  };
}
export const useLongTitles = (b: Browse) => useLong<Card, Page>(['titles'], '/titles', b);
export const useLongMusic = <T,>(what: 'albums' | 'artists' | 'tracks', b: MusicBrowse) => useLong<T, MusicPage<T>>(['music', what], `/music/${what}`, b, 10_000);
