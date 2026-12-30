/** A plain picture that fades in. The page is signed in by cookie, so pictures need no headers and the browser keeps them itself. */
import { useEffect, useState } from 'react';
import { StyleSheet, View } from 'react-native';

export interface ImageProps { source: { uri: string } | null; style?: object; contentFit?: 'cover' | 'contain' | 'fill'; contentPosition?: string; transition?: number; blurRadius?: number; recyclingKey?: string; accessibilityLabel?: string; onLoad?: () => void; onError?: () => void }
export function Image({ source, style, contentFit = 'cover', contentPosition = 'center', transition = 0, blurRadius, recyclingKey, accessibilityLabel, onLoad, onError }: ImageProps) {
  const uri = source?.uri, [here, set] = useState(false); useEffect(() => set(false), [recyclingKey ?? uri]);
  return <View style={[{ overflow: 'hidden' }, StyleSheet.flatten(style)]}>{uri && <img key={recyclingKey ?? uri} src={uri} alt={accessibilityLabel ?? ''} decoding="async" draggable={false} ref={(e) => { if (e?.complete && e.naturalWidth) set(true); }} onLoad={() => { set(true); onLoad?.(); }} onError={() => onError?.()} style={{ position: 'absolute', left: 0, top: 0, width: '100%', height: '100%', objectFit: contentFit, objectPosition: contentPosition, opacity: here ? 1 : 0, transition: transition ? `opacity ${transition}ms` : undefined, filter: blurRadius ? `blur(${blurRadius / 3}px)` : undefined, transform: blurRadius ? 'scale(1.1)' : undefined }} />}</View>;
}
