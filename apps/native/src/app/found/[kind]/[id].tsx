import { useCallback, useState } from 'react';
import { Linking, ScrollView, TVFocusGuideView, View } from 'react-native';
import { router, useFocusEffect, useLocalSearchParams } from 'expo-router';
import { canAsk, findFacts, hueOf, openSeasons, seasonLine, seasonsLine, useAct, useFound, useMe, useSend, type FindFull, type Kind, type Request } from '@mako/core';
import { Cast, POSTER, Rail, Stage } from '../../../cards.tsx';
import { asked, Doing, FindPoster, RequestSheet, SeasonSheet } from '../../../discover.tsx';
import { Btn, Failed, Middle, PAD, T, Tap, Tint, toast, TV, useC } from '../../../kit.tsx';

export default function Page() {
  const { kind, id } = useLocalSearchParams<{ kind: Kind; id: string }>(), q = useFound(kind, id), f = q.data, act = useAct();
  useFocusEffect(useCallback(() => { void act.fresh('found'); }, []));
  return <Tint hue={f ? f.hue ?? hueOf(f.title) : null}>{f ? <Found key={kind + id} f={f} /> : q.error ? <Failed error={q.error} retry={() => void q.refetch()} /> : <Middle busy />}</Tint>;
}
function Found({ f }: { f: FindFull }) {
  const C = useC(), me = useMe().data!, act = useAct(), [long, setLong] = useState(false), [pick, setPick] = useState(false), [open, setOpen] = useState<Request | null>(null), movie = f.kind === 'movie', free = openSeasons(f).map((s) => s.number), app = movie ? 'Radarr' : 'Sonarr';
  const ask = useSend((s?: number[]) => act.ask(f, s).catch((e: Error) => { toast(e.message); throw e; }), asked), more = !movie && f.seasons.some((s) => s.state !== ''), can = canAsk(f);
  const act1 = (r: Request) => me.admin || (r.mine && r.state === 'waiting');
  return <><Stage backdrop={f.backdrop} head={<>
    <T w={800} s={TV ? 42 : 36}>{f.title}</T>
    <T w={500} s={14.5} soft style={{ marginTop: 8 }}>{[...findFacts(f), f.rating ? `${f.rating.toFixed(1)} out of 10` : ''].filter(Boolean).join('   ')}</T>
    {!!f.tagline && <T w={600} style={{ marginTop: 12 }}>{f.tagline}</T>}
    {!!f.overview && (TV ? <T soft numberOfLines={5} style={{ marginTop: 10 }}>{f.overview}</T> : <Tap onPress={() => setLong(!long)} accessibilityLabel={f.overview}><T soft numberOfLines={long ? undefined : 5} style={{ marginTop: 10 }}>{f.overview}</T></Tap>)}
    {f.requests.map((r) => <View key={r.id} style={{ marginTop: 16, gap: 4 }}><Doing r={r} s={15} /><T soft s={13}>{[seasonsLine(r.seasons), r.mine ? 'Requested by you' : `Requested by ${r.user}`].filter(Boolean).join(' · ')}</T></View>)}
    {f.state === 'coming' && !f.requests.length && <T w={600} s={15} style={{ marginTop: 16 }}>{app} is already looking for this</T>}
    <TVFocusGuideView autoFocus style={{ flexDirection: 'row', gap: 9, marginTop: 18, flexWrap: 'wrap' }}>
      {f.titleId && <Btn main first icon="play" label={movie ? 'Watch it here' : 'See episodes here'} onPress={() => router.push(`/title/${f.titleId}`)} />}
      {can && <Btn main={!f.titleId} first={!f.titleId} icon="plus" busy={ask.busy} label={more ? 'Request more seasons' : 'Request'} onPress={() => (!movie && f.seasons.length > 1 ? setPick(true) : ask.send(movie ? undefined : free))} />}
      {f.requests.filter(act1).map((r, i) => <Btn key={r.id} first={!f.titleId && !can && !i} icon={me.admin && r.state === 'waiting' ? 'check' : 'sliders'} label={r.state === 'waiting' && me.admin ? `Answer ${r.mine ? 'your request' : r.user}` : r.state === 'waiting' ? 'Take back' : 'Options'} onPress={() => setOpen(r)} />)}
      {f.trailer && <Btn icon="play" label="Trailer" onPress={() => void Linking.openURL(`https://www.youtube.com/watch?v=${encodeURIComponent(f.trailer!)}`).catch(() => toast('There is no app here that can play it'))} />}
    </TVFocusGuideView></>}>
    {!movie && f.seasons.length > 0 && <View style={{ marginTop: 26 }}><T w={700} s={TV ? 16 : 18.5} style={{ paddingHorizontal: PAD }}>Seasons</T><ScrollView horizontal focusable={false} showsHorizontalScrollIndicator={false} contentContainerStyle={{ paddingHorizontal: PAD, gap: 10, paddingVertical: 10 }}>{f.seasons.map((s) => <View key={s.number} style={{ minWidth: 132, padding: 12, borderRadius: C.r(12), backgroundColor: C.glass }}><T w={600} s={14.5}>Season {s.number}</T><T soft s={13} style={{ marginTop: 2 }}>{seasonLine(s)}</T></View>)}</ScrollView></View>}
    <Cast people={f.people} />
    {f.similar.length > 0 && <Rail title={movie ? 'More like this' : 'Similar shows'} data={f.similar} width={POSTER} id={(x) => x.kind + x.id} render={(x) => <FindPoster f={x} />} />}
  </Stage>
    {pick && <SeasonSheet f={f} onClose={() => setPick(false)} send={(s) => ask.send(s)} />}<RequestSheet r={open} details={false} onClose={() => setOpen(null)} /></>;
}
