import { createContext, useContext, useEffect, useRef, useState, type ReactNode } from 'react';
import { Animated, PanResponder, View, type ViewProps } from 'react-native';
import { Icon, useC } from './kit.tsx';

/* A list whose rows can be dragged to another place, on a phone. */

/** The row that is being dragged lies over the others. */
export const Held = createContext<number | null>(null);
export const cellOf = <X,>(id: (x: X) => number) => function Cell({ item, index, style, ...p }: ViewProps & { item: X; index: number }) { const held = useContext(Held); return <View {...p} style={[style, held === id(item) && { zIndex: 2 }]} />; };
export interface Grip { len: number; set: (d: { from: number; to: number } | null) => void; drop: (from: number, to: number) => void }
/** One place in the list. While a row is dragged it follows the finger, and the others make room. */
export function Slot({ high: ROW, drag, i, grip, children }: { /** How tall a row is */ high: number; drag: { from: number; to: number } | null; i: number; grip?: Grip; children: (grip: ReactNode) => ReactNode }) {
  const C = useC(), [y] = useState(() => new Animated.Value(0)), now = useRef({ i, grip }), to = useRef(i), by = !drag || drag.from === i ? 0 : i > drag.from && i <= drag.to ? -ROW : i < drag.from && i >= drag.to ? ROW : 0; now.current = { i, grip };
  useEffect(() => { if (drag?.from === i) return; if (drag) Animated.timing(y, { toValue: by, duration: 130, useNativeDriver: true }).start(); else { y.stopAnimation(); y.setValue(0); } }, [by, !drag]);
  const [pan] = useState(() => PanResponder.create({ onStartShouldSetPanResponder: () => true, onMoveShouldSetPanResponder: () => true, onPanResponderTerminationRequest: () => false,
    onPanResponderGrant: () => { const n = now.current; to.current = n.i; n.grip?.set({ from: n.i, to: n.i }); },
    onPanResponderMove: (_, g) => { const n = now.current; if (!n.grip) return; const dy = Math.max(-n.i * ROW, Math.min((n.grip.len - 1 - n.i) * ROW, g.dy)), t = n.i + Math.round(dy / ROW); y.setValue(dy); if (t !== to.current) { to.current = t; n.grip.set({ from: n.i, to: t }); } },
    onPanResponderRelease: () => { const n = now.current; n.grip?.drop(n.i, to.current); n.grip?.set(null); }, onPanResponderTerminate: () => now.current.grip?.set(null) }));
  return <Animated.View style={{ transform: [{ translateY: y }] }}>{children(grip && <View {...pan.panHandlers} accessibilityLabel="Drag to move" style={{ width: 34, height: 44, marginLeft: -6, marginRight: -8, alignItems: 'center', justifyContent: 'center' }}><Icon n="grip" color={C.soft} /></View>)}</Animated.View>;
}
