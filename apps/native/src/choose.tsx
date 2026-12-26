import { type ReactNode } from 'react';
import { ScrollView, View } from 'react-native';
import { router } from 'expo-router';
import { useSafeAreaInsets } from 'react-native-safe-area-context';
import { Icon, PAD, st, STEPS, T, Tap, TV, useC } from './kit.tsx';

/** A page of choices: what somebody looks like, and what Mako looks like to them. */
export function Choices({ title, text, children }: { title: string; text?: string; children: ReactNode }) {
  const safe = useSafeAreaInsets();
  return <ScrollView {...STEPS} contentContainerStyle={{ paddingTop: safe.top + (TV ? 36 : 12), paddingBottom: safe.bottom + 30, paddingHorizontal: PAD, alignSelf: 'center', width: '100%', maxWidth: 640, gap: 24 }}>
    <View><View style={[st.row, { gap: 14 }]}>{!TV && <Tap onPress={() => router.back()} hitSlop={10} accessibilityLabel="Back"><Icon n="left" size={26} /></Tap>}<T w={800} s={26}>{title}</T></View>{text && <T soft s={14} style={{ marginTop: 6 }}>{text}</T>}</View>
    {children}
  </ScrollView>;
}
export const Part = ({ title, children }: { title: string; children: ReactNode }) => <View style={{ gap: 12 }}><T w={700} s={16.5}>{title}</T><View style={{ flexDirection: 'row', flexWrap: 'wrap', gap: TV ? 14 : 11 }}>{children}</View></View>;
/** Something round to pick. The one that is chosen has a ring, and the one the remote is on is larger. */
export function Dot({ on, color, name, go, size = TV ? 34 : 38, first, children }: { on: boolean; color?: string; name: string; go: () => void; size?: number; first?: boolean; children?: ReactNode }) {
  const C = useC();
  return <Tap scrollSnapAlign="center" first={first} grow={1.16} onPress={go} accessibilityLabel={name} accessibilityState={{ selected: on }} lit={{ borderColor: C.text }} style={{ minWidth: size + 10, minHeight: size + 10, padding: 2.5, borderRadius: 99, borderWidth: 2.5, borderColor: on ? C.text : 'transparent', alignItems: 'center', justifyContent: 'center' }}>{children ?? <View style={{ width: size, height: size, borderRadius: 99, backgroundColor: color }} />}</Tap>;
}
/** A choice drawn the way it would look. */
export function Tile({ on, name, go, back, children }: { on: boolean; name: string; go: () => void; back: string; children: ReactNode }) {
  const C = useC();
  return <Tap scrollSnapAlign="center" grow={1.05} onPress={go} accessibilityLabel={name} accessibilityState={{ selected: on }} style={{ width: 104, gap: 7 }}>{(f) => <><View style={{ height: 66, borderRadius: C.r(10), borderWidth: on || f ? 2.5 : 1, borderColor: f ? C.text : on ? C.main : '#ffffff24', backgroundColor: back, overflow: 'hidden' }}>{children}</View><T w={600} s={13} center c={on || f ? C.text : C.soft}>{name}</T></>}</Tap>;
}
