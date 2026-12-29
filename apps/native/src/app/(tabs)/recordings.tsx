import { useState } from 'react';
import { ScrollView, View } from 'react-native';
import { router, useLocalSearchParams } from 'expo-router';
import { useSafeAreaInsets } from 'react-native-safe-area-context';
import { bytes, day, episodeOf, finished, moved, nowS, placeName, playOf, plural, recordingLine, ruleLine, schedule, span, time, underway, useAct, useMe, useRecordings, useTick, type Recording, type Rule } from '@mako/core';
import { Art, attempt, Failed, Icon, Line, Middle, PAD, Sheet, st, STEPS, T, Tap, TV, useC } from '../../kit.tsx';
import { EditSheet } from '../../dvr.tsx';
import { LiveTabs } from '../../livetabs.tsx';

const TABS = ['schedule', 'series', 'recordings'] as const;
export default function Dvr() {
  const q = useRecordings(), me = useMe().data, act = useAct(), C = useC(), safe = useSafeAreaInsets(), { tab: asked } = useLocalSearchParams<{ tab?: string }>(), tab = TABS.find((x) => x === asked) ?? 'schedule', [open, setOpen] = useState<Recording | Rule | null>(null), [edit, setEdit] = useState<Recording | Rule | null>(null); useTick(30_000);
  const top = { flex: 1, paddingTop: TV ? 0 : safe.top };
  if (q.error || !q.data) return <View style={top}><LiveTabs now={tab} />{q.error ? <Failed error={q.error} retry={() => void q.refetch()} /> : <Middle busy />}</View>;
  const d = q.data, going = underway(d), days = schedule(d), done = finished(d), mine = (x: { userId: number | null }) => !!me?.record && (me.admin || x.userId === me.id), clashes = d.recordings.filter((r) => r.state === 'scheduled' && r.clash).length, close = () => setOpen(null);
  const play = (x: Recording) => { const p = playOf(x); router.push(`/watch/${p.kind}/${p.id}`); }, how = `Hold ${TV ? 'OK' : 'your finger'} on a show in the guide and choose Record.`;
  const row = (x: Recording) => <Tap key={x.id} scrollSnapAlign="center" onPress={() => (x.state === 'done' ? play(x) : setOpen(x))} onLongPress={() => setOpen(x)} lit={{ backgroundColor: C.glassUp }} style={[st.row, { gap: 14, padding: 8, marginHorizontal: -8, borderRadius: C.r(14) }]}>
    {x.state === 'done' ? <Art title={x.title} src={x.still} wide width={TV ? 150 : 118} /> : x.state !== 'failed' && <View style={{ width: TV ? 86 : 70 }}><T w={600} s={14.5}>{time(x.start)}</T><T soft s={12.5}>{span(x.stop - x.start)}</T></View>}
    <View style={{ flex: 1, gap: 2 }}><T w={600} s={15.5} numberOfLines={1}>{x.title}{x.fresh && x.state === 'scheduled' ? <T s={12} w={700} soft>{'   New'}</T> : null}</T><T soft s={13} numberOfLines={2}>{recordingLine(x)}</T>{x.state === 'done' && <T soft s={13} numberOfLines={1}>{[`${day(x.start)}, ${time(x.start)}`, x.duration ? span(x.duration) : '', placeName(d, x.library)].filter(Boolean).join(' · ')}</T>}
      {x.state === 'recording' && <T w={600} s={13} c={C.live}>Recording now, {span(x.stop + x.late - nowS())} left</T>}{x.state === 'saving' && <T s={13} soft>Saving</T>}{x.state === 'scheduled' && !!x.clash && <T s={13} c="#ffc46b">{x.clash}</T>}{!!x.error && <T s={13} soft={x.state === 'done'} c={x.state === 'failed' ? '#ff9d92' : undefined}>{x.error}</T>}</View>
    {!TV && mine(x) && <Tap onPress={() => setOpen(x)} hitSlop={8} accessibilityLabel={`Options for ${x.title}`} style={{ padding: 8 }}><Icon n="more" color={C.soft} /></Tap>}</Tap>;
  const part = (name: string, l: Recording[]) => l.length > 0 && <View key={name}><T w={700} s={17} style={{ marginTop: 16, marginBottom: 4 }}>{name}</T>{l.map(row)}</View>;
  const next = (r: Rule) => { const s = d.recordings.filter((x) => x.ruleId === r.id && x.state === 'scheduled').sort((a, b) => a.start - b.start); return s.length ? `Next: ${day(s[0].start)}, ${time(s[0].start)}${episodeOf(s[0]) ? `, ${episodeOf(s[0])}` : ''}` : 'Nothing in the guide right now'; }, at = open && !('ruleId' in open) ? d.rules.findIndex((r) => r.id === open.id) : -1;
  return <View style={top}><LiveTabs now={tab} /><ScrollView key={tab} {...STEPS} contentContainerStyle={{ flexGrow: 1, paddingTop: 4, paddingBottom: 30, paddingHorizontal: PAD }}>
    {tab === 'schedule' ? <>{!going.length && !days.length && <Middle title="Nothing is planned" text={`${how} Everything that is coming up appears here.`} />}
      {clashes > 0 && <T s={14} soft style={{ marginTop: 6 }}>{plural(clashes, 'recording')} will probably be missed, because too many are on at once.</T>}{part('Now', going)}{days.map((g) => part(g.day, g.list))}</>
      : tab === 'series' ? <>{!d.rules.length && <Middle title="No series yet" text={`${how} Then pick the series, and new episodes are recorded by themselves.`} />}{d.rules.length > 1 && <T s={14} soft style={{ marginTop: 6, marginBottom: 4 }}>When there is room for only one, the one higher up is recorded.</T>}
        {d.rules.map((r) => <Tap key={r.id} scrollSnapAlign="center" onPress={() => setOpen(r)} lit={{ backgroundColor: C.glassUp }} style={{ padding: 10, marginHorizontal: -10, borderRadius: C.r(14), gap: 2 }}><T w={600} s={15.5}>{r.title}</T><T soft s={13}>{ruleLine(d, r)}</T><T soft s={13}>{next(r)}</T></Tap>)}</>
      : <>{!done.length && <Middle title="No recordings yet" text={`${how} It can be watched on every device.`} />}{done.map(row)}</>}
    {open && ('ruleId' in open ? <Sheet title={open.title} onClose={close}>{open.state === 'done' && <Line first icon="play" label="Play" onPress={() => { close(); play(open); }} />}{open.state === 'recording' && <Line first icon="play" label={`Watch ${open.channel}`} onPress={() => { close(); router.navigate({ pathname: '/live', params: { ch: open.channelId } }); }} />}
      {mine(open) && (open.state === 'scheduled' || open.state === 'recording') && <Line first={open.state === 'scheduled'} icon="sliders" label="Options" hint="Where it is saved, and extra minutes" onPress={() => { close(); setEdit(open); }} />}
      {mine(open) && open.state !== 'saving' && <Line icon={open.state === 'done' ? 'trash' : 'close'} label={open.state === 'done' ? 'Delete' : open.state === 'recording' ? 'Stop now' : open.state === 'failed' ? 'Remove' : open.ruleId ? 'Skip this one' : 'Do not record'} hint={open.state === 'done' ? `Removed from ${placeName(d, open.library)} for everyone${open.size ? `, ${bytes(open.size)}` : ''}` : open.state === 'recording' ? 'What was recorded so far is kept' : undefined} onPress={() => { attempt(act.dropRecording(open.id)); close(); }} />}
      {!mine(open) && open.state !== 'done' && open.state !== 'recording' && <T soft s={14} style={{ padding: 12 }}>Only the person who made this recording, or the owner, can change it.</T>}</Sheet>
      : <Sheet title={open.title} onClose={close}>{mine(open) && <Line first icon="sliders" label="Options" hint="Which episodes, where they are saved, how many are kept" onPress={() => { close(); setEdit(open); }} />}{me?.admin && at > 0 && <Line icon="up" label="Record this before the one above" onPress={() => { attempt(act.orderRules(moved(d.rules, open.id, -1))); close(); }} />}{me?.admin && at >= 0 && at < d.rules.length - 1 && <Line icon="down" label="Let the one below go first" onPress={() => { attempt(act.orderRules(moved(d.rules, open.id, 1))); close(); }} />}
        {mine(open) ? <Line icon="close" label="Stop recording this series" hint="Everything recorded so far stays" onPress={() => { attempt(act.dropRule(open.id), 'No more episodes will be recorded'); close(); }} /> : <T soft s={14} style={{ padding: 12 }}>Only the person who set this up, or the owner, can change it.</T>}</Sheet>)}
    {edit && <EditSheet key={edit.id} d={d} it={edit} onClose={() => setEdit(null)} />}
  </ScrollView></View>;
}
