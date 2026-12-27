import { useEffect, useRef } from 'react';
import { AppState } from 'react-native';
import { router, usePathname } from 'expo-router';
import { useQueryClient } from '@tanstack/react-query';
import { TvLink as Link, useApi, type Stage, type TvKey } from '@mako/core';
import { hand } from '../modules/caps';
import { up } from './back.ts';
import { toast, TV } from './kit.tsx';

const CODES: Record<Exclude<TvKey, 'home'>, number> = { back: 4, up: 19, down: 20, left: 21, right: 22, ok: 23 };
let link: Link | null = null;
/** The screen that plays something. Returns how to take it back. */
export const onStage = (s: Stage) => link?.enter(s) ?? (() => {});

/** On a TV: does what someone asks for on their phone, and tells it what is on. */
export function Listen() {
  const api = useApi(), queries = useQueryClient(), path = usePathname(), here = useRef(path); here.current = path;
  useEffect(() => {
    if (!TV) return;
    const l = link = make(() => here.current, api, () => void queries.invalidateQueries({ queryKey: [api.key, 'me'] })); if (AppState.currentState !== 'background') l.start();
    // Someone who left Mako on the TV should not have it move in the background.
    const s = AppState.addEventListener('change', (x) => { if (x === 'active') l.start(); else if (x === 'background') l.stop(); });
    return () => { s.remove(); l.stop(); if (link === l) link = null; };
  }, [api]);
  useEffect(() => { link?.changed(); }, [path]);
  return null;
}
const make = (page: () => string, api: ReturnType<typeof useApi>, renew: () => void) => new Link(api, {
  renew,
  can: { keys: hand.keys, volume: hand.volume }, page, volume: hand.turn, say: (t) => toast(t, 9000),
  open(o) {
    if (o.kind === 'channel') { router.dismissTo({ pathname: '/live', params: { ch: String(o.id) } }); return; }
    const to = { pathname: '/watch/[kind]/[id]' as const, params: { kind: o.kind, id: String(o.id), ...(o.from !== undefined && { from: String(o.from) }) } };
    if (page().startsWith('/watch/')) router.replace(to); else router.push(to);
  },
  // Back on Home's tab would close Mako, and the phone could not open it again.
  key(k) { if (k === 'home') router.dismissTo('/'); else if (k !== 'back' || page() !== '/' || !up.lit) hand.key(CODES[k]); },
  search(q) { if (page() === '/search') router.setParams({ q }); else router.push({ pathname: '/search', params: { q } }); },
});
