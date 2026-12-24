import { useSafeAreaInsets } from 'react-native-safe-area-context';
import { View } from 'react-native';
import { Library } from '../library.tsx';
import { TV } from '../kit.tsx';
export default function List() { const safe = useSafeAreaInsets(); return <View style={{ flex: 1, paddingTop: TV ? 24 : 0, paddingBottom: safe.bottom }}><Library kind="" /></View>; }
