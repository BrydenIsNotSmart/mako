import { memo, useCallback, useRef } from 'react';
import { ScrollView, TVFocusGuideView, View } from 'react-native';
import { router, useFocusEffect } from 'expo-router';
import { up, type useFilterRow } from './back.ts';
import { Chip, PAD, STEPS, TV } from './kit.tsx';

const PAGES = [['guide', 'Guide'], ['on', 'On now'], ['schedule', 'Schedule'], ['series', 'Series'], ['recordings', 'Recordings']] as const;
/** How much room it takes above a page. */
export const LIVE_TABS = TV ? 44 : 46;
type Node = View & { requestTVFocus?: () => void };
/** The pages of Live TV, in the same place on top of each of them. `chip` is what the guide's row of filters gives to its buttons. */
export const LiveTabs = memo(function LiveTabs({ now, chip }: { now: (typeof PAGES)[number][0]; chip?: ReturnType<typeof useFilterRow> }) {
  const here = useRef<Node | null>(null), own = now === 'guide';
  // Like on the tabs, the remote stays on what was pressed. Only the guide takes it.
  useFocusEffect(useCallback(() => { if (!TV || own) return; if (!up.enter) return; up.enter = false; const t = setTimeout(() => here.current?.requestTVFocus?.(), 60); return () => clearTimeout(t); }, [own, now]));
  const go = (id: string) => { if (id === now) return; up.enter = TV && id !== 'guide'; if (id === 'guide') router.navigate('/live'); else if (id === 'on') router.navigate('/on'); else router.navigate({ pathname: '/recordings', params: { tab: id } }); };
  return <TVFocusGuideView autoFocus trapFocusLeft trapFocusRight style={{ height: LIVE_TABS, paddingTop: TV ? 2 : 6 }}><ScrollView {...STEPS} horizontal showsHorizontalScrollIndicator={false} contentContainerStyle={{ gap: 3, paddingHorizontal: PAD }}>
    {PAGES.map(([id, name]) => <Chip key={id} {...chip?.()} ref={id === now ? (here as never) : undefined} label={name} on={id === now} onPress={() => go(id)} />)}</ScrollView></TVFocusGuideView>;
});
