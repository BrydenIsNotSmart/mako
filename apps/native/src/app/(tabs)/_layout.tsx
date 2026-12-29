import { View } from 'react-native';
import { useCallback, useEffect, useRef, useState } from 'react';
import { router, useFocusEffect } from 'expo-router';
import { Tabs } from 'expo-router/js-tabs';
import { BackHandler, TVFocusGuideView } from 'react-native';
import { useMe, useMusicState, type IconName } from '@mako/core';
import { INSIDE, up } from '../../back.ts';
import { Mini, useGround, useMini, toNow } from '../../music.tsx';
import { TvBar } from '../../remote.tsx';
import { Art, Avatar, Brand, Count, Icon, Leaning, PAD, st, T, Tap, TV, useC } from '../../kit.tsx';

const NAMES: Record<string, [IconName, string]> = { index: ['home', 'Home'], browse: ['browse', 'Browse'], live: ['guide', 'Live TV'], discover: ['compass', 'Discover'] };
export default function Layout() {
  const me = useMe().data!, mini = useMini();
  return <Tabs backBehavior="initialRoute" screenOptions={{ headerShown: false, lazy: true, tabBarPosition: TV ? 'top' : 'bottom', animation: 'none', sceneStyle: { backgroundColor: 'transparent', paddingTop: TV ? 62 : 0 } }} tabBar={(p) => {
    const active = p.state.routes[p.state.index], style = p.descriptors[active.key].options.tabBarStyle as { display?: string } | undefined; if (style?.display === 'none') return null;
    const items = p.state.routes.filter((r) => NAMES[r.name] && (r.name !== 'live' || me.hasLive && (me.live || me.admin)) && (r.name !== 'discover' || me.discover)), count = (n: string) => (n === 'discover' ? me.waiting : 0), go = (r: (typeof items)[number]) => { if (!p.emitter.emit({ type: 'tabPress', target: r.key, canPreventDefault: true }).defaultPrevented) p.navigateToTab(r.key); };
    // The tab somebody came from, also when it is a library.
    const lit = (n: string) => n === active.name || n === INSIDE[active.name]; up.back = () => { const last = p.state.routes.find((r) => r.name === up.trail.at(-2)); if (last) { up.trail.pop(); go(last); } return !!last; };
    return <Leaning on={active.name === 'live'}>{TV ? <TopBar items={items.map((r) => ({ key: r.key, id: r.name, name: NAMES[r.name][1], count: count(r.name), on: lit(r.name), own: r.name === 'live', go: () => go(r) }))} at={active.name} /> : <><TvBar />{mini && <Mini />}<BottomBar items={items.map((r) => ({ key: r.key, icon: NAMES[r.name][0], name: NAMES[r.name][1], count: count(r.name), on: lit(r.name), go: () => go(r) }))} at={active.name} /></>}</Leaning>;
  }}>{[...Object.keys(NAMES), ...Object.keys(INSIDE)].map((n) => <Tabs.Screen key={n} name={n} />)}</Tabs>;
}
interface Item { key: string; name: string; /** Shown next to the name when it is not 0 */ count: number; on: boolean; /** The screen takes the remote itself. */ own?: boolean; id?: string; go: () => void }
type Node = View & { requestTVFocus?: () => void };
/** Where somebody went. Whoever is at the tab that leads there again has left what is inside it. */
const useTrail = (at: string) => useEffect(() => { const gone = [at, ...Object.keys(INSIDE).filter((x) => INSIDE[x] === at)]; up.trail = at === 'index' ? gone : [...up.trail.filter((x) => !gone.includes(x)), at]; }, [at]);
function TopBar({ items, at }: { items: Item[]; /** The open page, which can be a library */ at: string }) {
  const C = useC(), me = useMe().data!, [here, setHere] = useState<Node | null>(null), nodes = useRef<Record<string, Node | null>>({}), was = useRef('');
  const lit = { onFocus: () => { up.lit = true; }, onBlur: () => { up.lit = false; } }, back = useRef((): boolean => false);
  // Changing tabs, or pressing Back to Home, leaves the remote on the tab that is now open. When the app starts, Home's first row has it.
  const on = items.find((t) => t.on);
  useTrail(at);
  back.current = () => {
    if (!up.lit) { if (up.step?.()) return true; const from = up.trail.at(-2), tab = INSIDE[at]; if (tab && from && (from === tab || tab === 'live' && INSIDE[from] === tab)) { up.enter = from !== 'live'; return up.back(); } const node = on && nodes.current[on.key]; node?.requestTVFocus?.(); return !!node; }
    return up.back();
  };
  useFocusEffect(useCallback(() => { const b = BackHandler.addEventListener('hardwareBackPress', () => back.current()); return () => { b.remove(); up.lit = false; }; }, []));
  useEffect(() => { if (!on) return; const start = !was.current, go = () => nodes.current[on.key]?.requestTVFocus?.(); was.current = on.key; setHere(nodes.current[on.key]); if (start || on.own) return; go(); const t = setTimeout(go, 60); return () => clearTimeout(t); }, [on?.key]);
  // It floats over the screen so artwork can reach the top. Coming up from below lands on the current tab.
  return <TVFocusGuideView trapFocusLeft trapFocusRight destinations={here ? [here] : undefined} style={[st.row, { position: 'absolute', left: 0, right: 0, top: 0, height: 62, paddingHorizontal: PAD, gap: 4, zIndex: 5 }]}>
    <Brand /><View style={{ width: 22 }} />
    {items.map((t) => <Tap key={t.key} ref={(n: Node | null) => { nodes.current[t.key] = n; }} {...lit} onPress={t.go} accessibilityState={{ selected: t.on }} lit={{ backgroundColor: C.main }} style={{ height: 36, paddingHorizontal: 15, borderRadius: C.pill, backgroundColor: t.on ? C.glassUp : 'transparent', flexDirection: 'row', alignItems: 'center', gap: 7 }}>{(f) => <><T w={600} c={f ? C.onMain : t.on ? C.text : C.soft}>{t.name}</T>{t.count > 0 && <Count n={t.count} />}</>}</Tap>)}
    <View style={{ flex: 1 }} />
    <OnNow lit={lit} />
    <Tap {...lit} onPress={() => router.push('/search')} accessibilityLabel="Search" lit={{ backgroundColor: C.main }} style={[st.row, { height: 36, paddingHorizontal: 15, gap: 9, borderRadius: C.pill, backgroundColor: C.glass }]}>{(f) => <><Icon n="search" size={17} color={f ? C.onMain : C.soft} /><T w={600} s={14} c={f ? C.onMain : C.soft}>Search</T></>}</Tap>
    <Tap {...lit} onPress={() => router.push('/you')} accessibilityLabel={`${me.name}, account`} ring style={{ borderRadius: 99, marginLeft: 8 }}><Avatar name={me.name} hue={me.hue} face={me.face} /></Tap>
  </TVFocusGuideView>;
}
/** What is on, on the way to the large player. */
function OnNow({ lit }: { lit: { onFocus: () => void; onBlur: () => void } }) {
  const C = useC(), s = useMusicState(), t = s.queue[s.index]?.track; if (!t) return null;
  return <Tap {...lit} onPress={toNow} accessibilityLabel={`${t.title}, open the player`} lit={{ backgroundColor: C.main }} style={[st.row, { height: 36, paddingLeft: 5, paddingRight: 13, gap: 8, borderRadius: C.pill, backgroundColor: C.glass, marginRight: 4 }]}>{(f) => <><Art title="" src={t.cover} square width={26} radius={13} /><Icon n={s.status === 'paused' ? 'pause' : 'volume'} size={16} color={f ? C.onMain : C.soft} /></>}</Tap>;
}
function BottomBar({ items, at }: { items: (Item & { icon: IconName })[]; at: string }) {
  const C = useC(), ground = useGround(), inside = !!INSIDE[at]; useTrail(at);
  useFocusEffect(useCallback(() => { if (!inside) return; const b = BackHandler.addEventListener('hardwareBackPress', () => up.back()); return () => b.remove(); }, [inside]));
  return <View style={{ flexDirection: 'row', backgroundColor: C.deep, paddingTop: 7, paddingBottom: ground + 5 }}>{items.map((t) => <Tap key={t.key} onPress={t.go} accessibilityRole="tab" accessibilityState={{ selected: t.on }} style={{ flex: 1, alignItems: 'center', gap: 2, paddingVertical: 4 }}><View><Icon n={t.icon} size={23} color={t.on ? C.text : C.soft} />{t.count > 0 && <View style={{ position: 'absolute', left: 14, top: -5 }}><Count n={t.count} /></View>}</View><T w={600} s={11.5} c={t.on ? C.text : C.soft} maxFontSizeMultiplier={1.1}>{t.name}</T></Tap>)}</View>;
}
