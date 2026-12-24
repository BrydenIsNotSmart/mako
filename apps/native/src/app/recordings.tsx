import { useState } from 'react';
import { ScrollView, View } from 'react-native';
import { router } from 'expo-router';
import { useSafeAreaInsets } from 'react-native-safe-area-context';
import { day, nowS, span, time, useAct, useRecordings, type Recording } from '@mako/core';
import { Art, attempt, Failed, Group, Icon, Line, Middle, PAD, Sheet, st, STEPS, T, Tap, TV, useC } from '../kit.tsx';

export default function Recordings() {
  const q = useRecordings(), act = useAct(), C = useC(), safe = useSafeAreaInsets(), [open, setOpen] = useState<Recording | null>(null), r = q.data?.recordings ?? [], rules = q.data?.rules ?? [];
  if (q.error) return <Failed error={q.error} retry={() => void q.refetch()} />; if (!q.data) return <Middle busy />;
  const groups: [string, Recording[]][] = [['Recording now', r.filter((x) => x.state === 'recording' || x.state === 'saving')], ['Recorded', r.filter((x) => x.state === 'done' || x.state === 'failed')], ['Coming up', r.filter((x) => x.state === 'scheduled').reverse()]], firstId = groups.flatMap((g) => g[1])[0]?.id;
  const press = (x: Recording) => (x.state === 'done' ? router.push(`/watch/recording/${x.id}`) : setOpen(x));
  return <ScrollView {...STEPS} contentContainerStyle={{ flexGrow: 1, paddingTop: safe.top + (TV ? 28 : 12), paddingBottom: safe.bottom + 30, paddingHorizontal: PAD }}>
    <View style={[st.row, { gap: 12, marginBottom: 6 }]}>{!TV && <Tap onPress={() => router.back()} hitSlop={10} accessibilityLabel="Back"><Icon n="left" size={26} /></Tap>}<T w={800} s={28}>Recordings</T></View>
    {!r.length && !rules.length && <Middle title="No recordings yet" text={`Hold ${TV ? 'OK' : 'your finger'} on any show in the guide and choose Record. It can be watched on every device.`} />}
    {groups.map(([n, l]) => l.length > 0 && <View key={n}><T w={700} s={17} style={{ marginTop: 16, marginBottom: 4 }}>{n}</T>{l.map((x) => <Tap key={x.id} scrollSnapAlign="center" first={x.id === firstId} onPress={() => press(x)} onLongPress={() => setOpen(x)} lit={{ backgroundColor: C.glassUp }} style={[st.row, { gap: 14, padding: 8, marginHorizontal: -8, borderRadius: 14 }]}><Art title={x.title} src={x.still} wide width={TV ? 150 : 118} /><View style={{ flex: 1, gap: 2 }}><T w={600} s={15.5} numberOfLines={1}>{x.title}</T><T soft s={13} numberOfLines={2}>{[x.sub, x.channel, `${day(x.start)}, ${time(x.start)}`, x.duration ? span(x.duration) : ''].filter(Boolean).join(' · ')}</T>{x.state === 'recording' && <T w={600} s={13} c={C.live}>{span(x.stop - nowS())} left</T>}{x.state === 'saving' && <T s={13} soft>Saving</T>}{x.error && <T s={13} c="#ff9d92">{x.error}</T>}</View>{!TV && <Tap onPress={() => setOpen(x)} hitSlop={8} accessibilityLabel={`Options for ${x.title}`} style={{ padding: 8 }}><Icon n="more" color={C.soft} /></Tap>}</Tap>)}</View>)}
    {rules.length > 0 && <><T w={700} s={17} style={{ marginTop: 16 }}>Series</T>{rules.map((x) => <Line key={x.id} icon="record" label={x.title} hint={`Every showing on ${x.channel}. Press to stop.`} onPress={() => attempt(act.dropRule(x.id), 'No more showings will be recorded')} />)}</>}
    {open && <Sheet title={open.title} onClose={() => setOpen(null)}>{open.state === 'done' && <Line first icon="play" label="Play" onPress={() => { setOpen(null); press(open); }} />}{open.state !== 'saving' && <Line icon={open.state === 'done' ? 'trash' : 'close'} label={open.state === 'done' ? 'Delete' : open.state === 'recording' ? 'Stop recording' : open.state === 'failed' ? 'Remove' : 'Cancel recording'} hint={open.state === 'done' ? 'Removed from the server for everyone' : undefined} onPress={() => { attempt(act.dropRecording(open.id)); setOpen(null); }} />}</Sheet>}
  </ScrollView>;
}
