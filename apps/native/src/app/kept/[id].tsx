import { router, useLocalSearchParams } from 'expo-router';
import { KeptPlayer } from '../../downloads.tsx';

export default function Page() { return <KeptPlayer id={useLocalSearchParams<{ id: string }>().id} back={() => (router.canGoBack() ? router.back() : router.replace('/downloads'))} />; }
