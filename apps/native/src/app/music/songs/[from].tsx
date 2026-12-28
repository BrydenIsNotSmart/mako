import { View } from 'react-native';
import { useLocalSearchParams } from 'expo-router';
import { useSafeAreaInsets } from 'react-native-safe-area-context';
import { plural, span, useMusic, useMusicQueue, type IconName, type Track } from '@mako/core';
import { Icon, Middle, T, Tint, Title, TV, useC } from '../../../kit.tsx';
import { toNow } from '../../../music.tsx';
import { ListBones, SongPage, Start, Top } from '../../../songs.tsx';

const AUTO: Record<string, [string, IconName, number, string, string]> = { liked: ['Songs you like', 'heart', 12, '#a8425a', 'Press the heart on a song, and it is kept here on every device.'], top: ['Most played', 'chart', 150, '#2f7f5b', 'It fills up while you listen.'], recent: ['Played recently', 'history', 264, '#4663b8', 'It fills up while you listen.'] };
const NONE: Track[] = [];
/** Lists that make themselves. */
export default function Page() {
  const C = useC(), from = useLocalSearchParams<{ from: string }>().from, [title, icon, hue, color, none] = AUTO[from] ?? AUTO.liked, q = useMusicQueue(from), m = useMusic(), l = q.data?.tracks ?? NONE, safe = useSafeAreaInsets();
  if (!q.data && !q.error) return <View style={{ flex: 1, paddingTop: safe.top + (TV ? 34 : 6) }}><Title name="" /><ListBones /></View>;
  return <Tint hue={hue}><SongPage rows={l} start={(t) => { m.playList(l, { from, title, at: l.indexOf(t) }); if (TV) toNow(); }} none={<Middle title="Nothing here yet" text={none} />}
    head={<Top art={(n) => <View style={{ width: n, height: n, borderRadius: C.r(12), backgroundColor: color, alignItems: 'center', justifyContent: 'center' }}><Icon n={icon} size={n * 0.34} color="#fff" /></View>} kicker="Made for you" name={title} line={l.length > 0 && <T soft s={14}>{plural(l.length, 'song')} · {span(l.reduce((n, t) => n + t.duration, 0))}</T>}>{l.length > 0 && <Start from={from} title={title} />}</Top>} /></Tint>;
}
