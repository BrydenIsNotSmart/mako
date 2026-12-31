import { useMemo, useState } from 'react';
import { View } from 'react-native';
import { router } from 'expo-router';
import { airing, day, nowS, span, time, useAct, useMe, useRecordings, useReminded, useReminders, useTick, type Airtime, type Kind, type ShowRow } from '@mako/core';
import { RecordSheet } from './dvr.tsx';
import { attempt, Btn, Icon, Line, Logo, PAD, Sheet, st, T, Tap, toast, TV, useC } from './kit.tsx';

/** Asks to be told when a programme begins: here, and on this person's TVs. Older servers cannot do it, and then it is not there. */
export function RemindLine({ channel, programme, start, title, first, done }: { channel: string; programme: number; start: number; title: string; first?: boolean; done: () => void }) {
  const act = useAct(), q = useReminders(!!useMe().data?.hasLive), on = q.data?.some((r) => r.channelId === channel && r.start === start);
  if (!q.data || start <= nowS()) return null;
  return <Line first={first} icon="bell" label={on ? 'You will be reminded' : 'Remind me'} hint={on ? 'Press to undo' : 'A message here and on your TVs when it begins'} on={on} onPress={() => { done(); attempt(act.remind(channel, programme, !on), on ? 'You will not be reminded' : `You will hear when it begins, ${day(start)} at ${time(start)}`); }} />;
}
/** Speaks up on a phone when a programme somebody asked about begins. */
export function Reminders() { useReminded(!TV && !!useMe().data?.hasLive, (text, ch) => toast(text, 9000, { label: 'Watch', run: () => router.navigate({ pathname: '/live', params: { ch } }) })); return null; }

/** When a movie or show is on Live TV, on its own page. */
export function OnTv({ title, kind, all }: { title: string; kind: Kind; all: Airtime[] }) {
  useTick(30_000); const C = useC(), n = nowS(), recs = useRecordings().data, me = useMe().data, [more, setMore] = useState(false), [pick, setPick] = useState<Airtime | null>(null), [ask, setAsk] = useState(false), left = all.filter((x) => x.stop > n), list = more ? left : left.slice(0, 4), shut = () => { setPick(null); setAsk(false); };
  const recorded = useMemo(() => new Set(recs?.recordings.filter((r) => r.state !== 'failed').map((r) => `${r.channelId}:${r.start}`)), [recs]), watch = (x: Airtime) => { shut(); router.navigate({ pathname: '/live', params: { ch: x.channelId } }); };
  if (!left.length) return null;
  return <View style={{ marginTop: 26 }}><T w={700} s={TV ? 16 : 18.5} style={{ paddingHorizontal: PAD, marginBottom: 6 }}>On TV</T>
    {list.map((x) => { const now = x.start <= n, a = airing([x.id, x.start, x.stop, title, x.sub, '', x.season, x.episode, x.fresh === null ? null : x.fresh ? 1 : 0, kind === 'movie' ? 1 : 0] as ShowRow), rec = recorded.has(`${x.channelId}:${x.start}`);
      return <Tap key={x.id} scrollSnapAlign="center" onPress={() => setPick(x)} lit={{ backgroundColor: C.glassUp }} accessibilityLabel={`${x.channel}, ${now ? 'on now' : `${day(x.start)} at ${time(x.start)}`}`} style={[st.row, { gap: 14, padding: 8, marginHorizontal: PAD - 8, borderRadius: C.r(14) }]}><Logo id={x.channelId} name={x.channel} has={x.logo} />
        <View style={{ flex: 1 }}><T w={600} s={15}>{now ? `On now, ${span(x.stop - n)} left` : `${day(x.start)}, ${time(x.start)}`}{a.tag ? <T w={600} s={13} c={C.main}>{`   ${a.tag}`}</T> : null}</T><T soft s={13} numberOfLines={1}>{[x.channel, a.episode, x.sub].filter(Boolean).join(' · ')}</T></View>{rec && <Icon n="record" size={16} color={C.live} />}</Tap>; })}
    {left.length > 4 && !more && <View style={{ flexDirection: 'row', paddingHorizontal: PAD - 8, marginTop: 4 }}><Btn quiet label={`Show all ${left.length}`} onPress={() => setMore(true)} /></View>}
    {pick && (ask ? <RecordSheet channel={{ id: pick.channelId, name: pick.channel }} programme={{ id: pick.id, start: pick.start, title, movie: kind === 'movie', knows: pick.fresh !== null }} onClose={shut} />
      : <Sheet title={title} onClose={shut}><T soft s={14} style={{ paddingHorizontal: 12, paddingBottom: 10 }}>{`${pick.channel} · ${day(pick.start)}, ${time(pick.start)} to ${time(pick.stop)}`}</T>
        <Line first icon="play" label={pick.start <= n ? 'Watch' : `Watch ${pick.channel}`} hint={pick.start <= n ? undefined : 'What is on there now'} onPress={() => watch(pick)} /><RemindLine channel={pick.channelId} programme={pick.id} start={pick.start} title={title} done={shut} />
        {recorded.has(`${pick.channelId}:${pick.start}`) ? <Line icon="record" label="Already being recorded" hint="See it in the schedule" onPress={() => { shut(); router.navigate('/recordings'); }} /> : me?.record !== false && <Line icon="record" label="Record" hint={kind === 'movie' ? undefined : 'This one or the series'} onPress={() => setAsk(true)} />}</Sheet>)}</View>;
}
