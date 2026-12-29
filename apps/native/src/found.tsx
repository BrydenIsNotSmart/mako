import { useState, type ReactNode } from 'react';
import { ScrollView, TVFocusGuideView, View } from 'react-native';
import { router } from 'expo-router';
import { useSafeAreaInsets } from 'react-native-safe-area-context';
import { albumGroups, canAsk, clock, findFacts, finderOf, hereLine, plural, requestPart, useAct, useMe, useSend, type Find, type FindFull, type FindSong, type Request } from '@mako/core';
import { AlbumSheet, asked, Doing, FindPoster, FindRail, openFind, RequestSheet } from './discover.tsx';
import { Art, Btn, PAD, st, STEPS, T, Tap, Title, toast, TV, useC } from './kit.tsx';
import { Face, SONG, SQUARE } from './music.tsx';
import { Glow, Ground, Named, Top } from './songs.tsx';
import { Rail } from './cards.tsx';

export function useAsk(f: FindFull) { const act = useAct(); return useSend((parts?: number[] | string[]) => act.ask(f, parts).catch((e: Error) => { toast(e.message); throw e; }), asked); }
/** What was asked for before, and how it is going. */
export function Standing({ f }: { f: FindFull }) {
  const last = f.requests.slice(-2), more = f.requests.length - last.length, here = hereLine(f);
  return <>{!!here && <T w={600} s={15} style={{ marginTop: 16 }}>{here}</T>}{last.map((r) => <View key={r.id} style={{ marginTop: 16, gap: 4 }}><Doing r={r} s={15} /><T soft s={13}>{[r.kind === 'album' ? '' : requestPart(r), r.mine ? 'Requested by you' : `Requested by ${r.user}`].filter(Boolean).join(' · ')}</T></View>)}{more > 0 && <T soft s={13} style={{ marginTop: 10 }}>And {plural(more, 'earlier request')}</T>}
    {f.state === 'coming' && !f.requests.length && <T w={600} s={15} style={{ marginTop: 16 }}>{finderOf(f.kind)} is already looking for this</T>}</>;
}
/** For the request that this person can do something about. Several are easier to tell apart in the list of requests. */
export function Answers({ f, first, open }: { f: FindFull; first: boolean; open: (r: Request) => void }) {
  const me = useMe().data!, all = f.requests.filter((r) => me.admin || (r.mine && r.state === 'waiting'));
  if (all.length > 1) return <Btn first={first} icon="sliders" label="See the requests" onPress={() => router.push('/requests')} />;
  return <>{all.map((r) => <Btn key={r.id} first={first} icon={me.admin && r.state === 'waiting' ? 'check' : 'sliders'} label={r.state === 'waiting' && me.admin ? `Answer ${r.mine ? 'your request' : r.user}` : r.state === 'waiting' ? 'Take back' : 'Options'} onPress={() => open(r)} />)}</>;
}
const Page = ({ src, children }: { src: string | null; children: ReactNode }) => { const safe = useSafeAreaInsets(); return <Ground><Glow src={src} /><View style={{ flex: 1, paddingTop: safe.top + (TV ? 34 : 6) }}>{!TV && <Title name="" />}<ScrollView {...STEPS} showsVerticalScrollIndicator={false} contentContainerStyle={{ paddingBottom: safe.bottom + 40 }}>{children}</ScrollView></View></Ground>; };
const Keys = ({ children }: { children: ReactNode }) => <TVFocusGuideView autoFocus style={{ flexDirection: 'row', gap: 9, marginTop: 16, flexWrap: 'wrap' }}>{children}</TVFocusGuideView>;
const Shelf = ({ title, items, more }: { title: string; items: Find[]; more?: () => void }) => <Rail title={title} data={items} width={SQUARE} high={SQUARE} more={more} id={(x) => x.id} render={(x) => <FindPoster f={x} line={x.year ? String(x.year) : ''} />} />;

export function FoundAlbum({ f }: { f: FindFull }) {
  const ask = useAsk(f), can = canAsk(f), [open, setOpen] = useState<Request | null>(null), [kind, ...facts] = findFacts(f), who = f.artistId ? () => openFind({ kind: 'artist', id: f.artistId! }) : undefined;
  return <><Page src={f.poster}>
    <Top art={(n) => <Art title={f.title} src={f.poster} square width={n} radius={12} />} kicker={f.explicit ? `${kind}, explicit` : kind} name={f.title} line={<>{!!f.artist && <Named name={f.artist} go={who} />}<T soft s={14} style={{ marginTop: 3 }}>{facts.join(' · ')}</T></>}>
      <Standing f={f} />{f.state === 'partly' && !f.requests.length && !!f.have && !!f.songs && <T soft s={14} style={{ marginTop: 12 }}>{f.have} of {f.songs} songs are here.</T>}
      <Keys>{f.musicId && <Btn main first icon="play" label="Play it here" onPress={() => router.push(`/music/album/${f.musicId}`)} />}
        {can && <Btn main={!f.musicId} first={!f.musicId} icon="plus" busy={ask.busy} label={f.state === 'partly' ? 'Request the missing songs' : 'Request'} onPress={() => ask.send()} />}
        <Answers f={f} first={!f.musicId && !can} open={setOpen} /></Keys></Top>
    <View style={{ paddingHorizontal: PAD - 8 }}>{f.tracks?.map((t, i) => <Song key={i} t={t} n={i + 1} by={t.artist !== f.artist} />)}</View>
    {!!f.overview && <T soft s={14} style={{ paddingHorizontal: PAD, paddingTop: 18, maxWidth: 760 }}>{f.overview}</T>}
    {f.similar.length > 0 && <Shelf title={`More by ${f.artist}`} items={f.similar} more={who} />}
  </Page><RequestSheet r={open} details={false} onClose={() => setOpen(null)} /></>;
}
/** A song that cannot be played here yet. A remote still has to get past it. */
function Song({ t, n, by }: { t: FindSong; n: number; by: boolean }) {
  const C = useC(), style = [st.row, { height: SONG - 6, gap: 12, paddingHorizontal: 8, borderRadius: C.r(10) }], row = <><View style={{ width: 26, alignItems: 'center' }}><T soft s={14}>{n}</T></View><View style={{ flex: 1 }}><T w={600} s={15} numberOfLines={1}>{t.title}</T>{by && <T soft s={13} numberOfLines={1}>{t.artist}</T>}</View>{t.duration > 0 && <T soft s={13}>{clock(t.duration)}</T>}</>;
  return TV ? <Tap scrollSnapAlign="center" lit={{ backgroundColor: C.glassUp }} accessibilityLabel={t.title} style={style}>{row}</Tap> : <View style={style}>{row}</View>;
}
export function FoundArtist({ f }: { f: FindFull }) {
  const ask = useAsk(f), can = canAsk(f), [open, setOpen] = useState<Request | null>(null), [pick, setPick] = useState(false), [long, setLong] = useState(false), all = f.albums ?? [];
  const under = <><Standing f={f} /><Keys>{can && <Btn main first icon="plus" busy={ask.busy} label="Request albums" onPress={() => setPick(true)} />}{f.musicId && <Btn main={!can} first={!can} icon="music" label="Play what is here" onPress={() => router.push(`/music/artist/${f.musicId}`)} />}<Answers f={f} first={!can && !f.musicId} open={setOpen} /></Keys></>;
  return <><Page src={f.poster}>
    <View collapsable={false} scrollSnapAlign="start" style={{ paddingHorizontal: PAD }}><View style={[st.row, { gap: TV ? 26 : 16 }]}><Face a={{ name: f.title, image: f.poster }} size={TV ? 168 : 116} /><View style={{ flex: 1 }}><T w={800} s={TV ? 36 : 28} numberOfLines={3}>{f.title}</T><T soft s={14} style={{ marginTop: 5 }}>{findFacts(f).join(' · ')}</T>{TV && !!f.overview && <T soft s={14} numberOfLines={2} style={{ marginTop: 7, maxWidth: 620 }}>{f.overview}</T>}{TV && under}</View></View>
      {!TV && under}{!TV && !!f.overview && <Tap onPress={() => setLong(!long)} accessibilityLabel={long ? 'Show less' : 'Read more'} style={{ marginTop: 16 }}><T soft s={14.5} numberOfLines={long ? undefined : 3}>{f.overview}</T>{f.overview.length > 150 && <T w={600} s={14} style={{ marginTop: 4 }}>{long ? 'Show less' : 'Read more'}</T>}</Tap>}</View>
    {albumGroups(all).map((g) => <Shelf key={g.name} title={g.name} items={g.items} />)}
    {!all.length && <T soft style={{ paddingHorizontal: PAD, marginTop: 28 }}>Nothing by them is listed right now. Try again in a while.</T>}
    {f.similar.length > 0 && <FindRail title="Others like this" items={f.similar} />}
  </Page>{pick && <AlbumSheet f={f} onClose={() => setPick(false)} send={(a) => ask.send(a)} />}<RequestSheet r={open} details={false} onClose={() => setOpen(null)} /></>;
}
