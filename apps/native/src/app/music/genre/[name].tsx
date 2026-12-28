import { View } from 'react-native';
import { router, useLocalSearchParams } from 'expo-router';
import { useSafeAreaInsets } from 'react-native-safe-area-context';
import { hueOf } from '@mako/core';
import { Btn, Tint, Title, TV } from '../../../kit.tsx';
import { usePlay } from '../../../music.tsx';
import { Tiles } from '../../(tabs)/music.tsx';

export default function Page() {
  const name = useLocalSearchParams<{ name: string }>().name, play = usePlay(), safe = useSafeAreaInsets();
  return <Tint hue={hueOf(name)}><View style={{ flex: 1, paddingTop: safe.top + (TV ? 28 : 6) }}><Title name={name}><Btn main first icon="shuffle" label="Shuffle" onPress={() => play(`genre:${name}`, { shuffle: true, title: name })} /></Title><Tiles what="albums" want={{ genre: name }} none={() => router.back()} /></View></Tint>;
}
