import { useLayoutEffect, useRef } from 'react';
import { StyleSheet } from 'react-native';

export type VideoPlayer = HTMLVideoElement;
export function VideoView({ player, style, contentFit }: { player: VideoPlayer; style?: object; contentFit?: string; [more: string]: unknown }) {
  const at = useRef<HTMLDivElement>(null); useLayoutEffect(() => { const e = at.current!; e.append(player); return () => { if (player.parentElement === e) player.remove(); }; }, [player]);
  useLayoutEffect(() => { player.style.objectFit = contentFit === 'cover' ? 'cover' : ''; }, [player, contentFit]);
  return <div ref={at} className="video" style={StyleSheet.flatten(style) as object} />;
}
