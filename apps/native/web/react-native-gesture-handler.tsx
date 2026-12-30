/** A remote does not drag, so nothing here does anything. */
import type { ReactNode } from 'react';
import { View } from 'react-native';
const none: unknown = new Proxy(() => none, { get: () => none });
export const Gesture = { Pan: () => none as any };
export const GestureDetector = ({ children }: { gesture: unknown; children: ReactNode }) => <>{children}</>;
export const GestureHandlerRootView = View;
