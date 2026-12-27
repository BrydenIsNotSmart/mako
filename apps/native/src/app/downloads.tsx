import { router } from 'expo-router';
import { Downloads } from '../downloads.tsx';
import { Title } from '../kit.tsx';

export default function Page() { return <Downloads top={<Title name="Downloads" />} open={(k) => router.push(`/title/${k.titleId}`)} play={(k) => router.push(`/kept/${k.key}`)} />; }
