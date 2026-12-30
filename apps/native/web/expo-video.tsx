import { useLayoutEffect, useRef } from 'react';
import { StyleSheet } from 'react-native';

export type VideoPlayer = HTMLVideoElement;
export function VideoView({ player, style }: { player: VideoPlayer; style?: object; [more: string]: unknown }) {
  const at = useRef<HTMLDivElement>(null); useLayoutEffect(() => { const e = at.current!; e.append(player); return () => { if (player.parentElement === e) player.remove(); }; }, [player]);
  return <div ref={at} className="video" style={StyleSheet.flatten(style) as object} />;
}
