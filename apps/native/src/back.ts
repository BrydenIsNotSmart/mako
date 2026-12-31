import { useCallback, useRef } from 'react';
import { router, useFocusEffect } from 'expo-router';
import { TV } from './kit.tsx';

/** Back on a TV goes up one step at a time: first inside the open tab, then to the tabs, then to the tab before. */
export const up: { /** The open tab's own step. Says whether it used the press. */ step: (() => boolean) | null; /** The remote is on the tabs. */ lit: boolean; /** The tabs somebody went through. It starts over at Home, so Back always gets there. */ trail: string[]; /** Opens the tab somebody came from. Says whether there is one. */ back: () => boolean; /** The remote goes into the page that opens next instead of staying where it was. */ enter: boolean } = { step: null, lit: false, trail: [], back: () => false, enter: false };
/** Pages without a place of their own in the row of tabs, and the tab that leads to them and stays lit: Browse for the libraries, Live TV for what lies next to the guide. */
export const INSIDE: Record<string, string> = { movies: 'browse', shows: 'browse', mixed: 'browse', music: 'browse', on: 'live', recordings: 'live' };
/** Out of a library, to where somebody came from. */
export const toBrowse = () => { if (!up.back()) router.navigate('/browse'); };
type Node = { requestTVFocus?: () => void };
/** For a tab with filters above its contents: Back goes to the filter that is chosen. `first` may use the press before that. Returns what each button in the row of filters needs. */
export function useFilterRow(first?: () => boolean) {
  const here = useRef(false), chosen = useRef<Node | null>(null), step = useRef((): boolean => false);
  step.current = () => { if (here.current) return false; if (first?.()) return true; if (!chosen.current?.requestTVFocus) return false; chosen.current.requestTVFocus(); return true; };
  useFocusEffect(useCallback(() => { if (!TV) return; const mine = () => step.current(); up.step = mine; if (up.enter) { up.enter = false; setTimeout(() => chosen.current?.requestTVFocus?.(), 60); } return () => { if (up.step === mine) up.step = null; }; }, []));
  return useCallback((on = false) => ({ ref: on ? chosen : undefined, onFocus: () => { here.current = true; }, onBlur: () => { here.current = false; } }), []);
}
