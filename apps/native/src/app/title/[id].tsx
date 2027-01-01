import { memo, useCallback, useState } from 'react';
import { Linking, ScrollView, TVFocusGuideView, View } from 'react-native';
import { router, useFocusEffect, useLocalSearchParams } from 'expo-router';
import { airedOn, bytes, chosenFile, episodeCode, episodeDay, facts, hueOf, nextOn, plural, quality, saveVersion, seasonName, span, useAct, useApi, useExtras, useMe, useTitle, versionLabels, type Episode, type MediaFile, type Title } from '@mako/core';
import { BonePage, Cast, Poster, POSTER, Rail, Stage, WIDE } from '../../cards.tsx';
import { DownloadSheet, KeptButton, KeptSheet, useMayKeep } from '../../downloads.tsx';
import { keptOf, useKept, type Wish } from '../../kept.ts';
import { putIn, useAble, useShuffle } from '../../menu.tsx';
import { OnTv } from '../../ontv.tsx';
import { TvPicker, useOnTv } from '../../remote.tsx';
import { Art, attempt, Bar, Btn, Chip, Failed, Group, Icon, Line, PAD, Sheet, st, STEPS, T, Tap, Tint, toast, TV, useC, Ring } from '../../kit.tsx';
import { prefs } from '../../store.ts';
import { hand } from '../../../modules/caps';

export default function Page() {
  const id = Number(useLocalSearchParams<{ id: string }>().id), q = useTitle(id), t = q.data, act = useAct();
  useFocusEffect(useCallback(() => { void act.fresh('title'); }, []));
  return <Tint hue={t ? t.hue ?? hueOf(t.title) : null}>{t ? <About key={id} t={t} /> : q.error ? <Failed error={q.error} retry={() => void q.refetch()} /> : <BonePage />}</Tint>;
}
const OPINIONS = [[true, 'thumbUp', 'I like this', 'More like this will come up on your home page'], [false, 'thumbDown', 'Not for me', 'You will see less like this']] as const;
const tube = (id: string) => `https://www.youtube.com/watch?v=${encodeURIComponent(id)}`;
/** A trailer from the internet opens in YouTube, or in the browser. */
const watchWeb = (id: string) => void Linking.openURL(tube(id)).catch(() => toast('There is no app here that can play it'));
/** Plenty of TVs have neither YouTube nor a browser. */
const canWeb = () => !TV || hand.opens(tube('x'));
const wishOf = (t: Title, e: Episode, file?: number): Wish => ({ kind: 'episode', id: e.id, file, titleId: t.id, title: t.title, season: e.season, number: e.number, name: e.name });
function About({ t }: { t: Title }) {
  const C = useC(), act = useAct(), me = useMe().data, tv = useOnTv(), [far, setFar] = useState(false), [long, setLong] = useState(false), [part, setPart] = useState(false), [take, setTake] = useState(false), [, setRev] = useState(0), able = useAble(), keeps = useMayKeep(), kept = useKept(), mix = useShuffle(), extras = useExtras(t.id, able).data, [web] = useState(canWeb);
  const api = useApi(), episode = t.next?.id ?? t.episodes?.[0]?.id; useFocusEffect(useCallback(() => { void api.post(`/titles/${t.id}/ready${episode ? `?episode=${episode}` : ''}`).catch(() => {}); }, [api, t.id, episode]));
  const movie = t.kind === 'movie', file = movie ? chosenFile(prefs, me?.id, 'movie', t.id, t.files) : t.files[0], next = t.next, firstEp = next ?? t.episodes?.[0], epFile = !movie && firstEp ? chosenFile(prefs, me?.id, 'episode', firstEp.id, firstEp.files) : undefined, at = movie ? t.position ?? 0 : 0, len = file?.duration ?? (t.runtime ?? 0) * 60;
  const labels = movie && t.files.length > 1 ? versionLabels(t.files) : [];
  const fileQ = movie && t.files.length > 1 && file ? `?file=${file.id}` : !movie && firstEp?.files && firstEp.files.length > 1 && epFile ? `?file=${epFile.id}` : '';
  const play = movie ? `/watch/movie/${t.id}${fileQ}` : firstEp ? `/watch/episode/${firstEp.id}${fileQ}` : null, overPlay = movie ? `/watch/movie/${t.id}?from=0${t.files.length > 1 && file ? `&file=${file.id}` : ''}` : play ? `${play}${fileQ ? '&' : '?'}from=0` : null;
  const seasons = [...new Set(t.episodes?.map((e) => e.season) ?? [])], [season, setSeason] = useState(next?.season ?? seasons[0]), eps = t.episodes?.filter((e) => e.season === season) ?? [], done = eps.every((e) => e.watched), missing = eps.filter((e) => !keptOf(kept, 'episode', e.id));
  const own = extras?.here.find((x) => x.what === 'Trailer'), tubed = web ? extras?.web.find((x) => x.what === 'Trailer') : undefined, clips = [...(extras?.here.map((x) => ({ ...x, image: undefined as string | undefined, web: false })) ?? []), ...(web ? extras?.web.map((x) => ({ ...x, id: x.youtube, web: true })) ?? [] : [])];
  const send = (x: (typeof tv.tvs)[number]) => tv.open(x, movie ? { kind: 'movie', id: t.id } : { kind: 'episode', id: (next ?? t.episodes![0]).id });
  return <Stage backdrop={t.backdrop} over={<TvPicker open={far} onClose={() => setFar(false)} pick={send} />} head={<>
        <T w={800} s={TV ? 42 : 36}>{t.title}</T>
        <T w={500} s={14.5} soft style={{ marginTop: 8 }}>{[...facts(t), t.rating ? `${t.rating.toFixed(1)} out of 10` : '', t.over && !t.coming ? 'Ended' : ''].filter(Boolean).join('   ')}</T>
        {!!t.tagline && <T w={600} style={{ marginTop: 12 }}>{t.tagline}</T>}
        {!!t.overview && (TV ? <T soft numberOfLines={5} style={{ marginTop: 10 }}>{t.overview}</T> : <Tap onPress={() => setLong(!long)} accessibilityLabel={t.overview}><T soft numberOfLines={long ? undefined : 5} style={{ marginTop: 10 }}>{t.overview}</T></Tap>)}
        {t.coming && <View style={[st.row, { gap: 9, marginTop: 14 }]}><Icon n="calendar" size={18} color={C.main} /><T s={14.5} style={{ flexShrink: 1 }}><T w={700} s={14.5}>New episode </T>{nextOn(t.coming)}</T></View>}
        {at > 0 && <View style={[st.row, { gap: 12, marginTop: 16 }]}><Bar at={at / len} style={{ width: 130 }} /><T w={500} s={14} soft>{span(len - at)} left</T></View>}
        <TVFocusGuideView autoFocus style={[st.row, { gap: 9, marginTop: 18, flexWrap: 'wrap' }, TV && { marginRight: -300 }]}>
          {play && <Btn main first icon="play" label={movie ? (at > 0 ? 'Resume' : 'Play') : next ? `${next.progress ? 'Resume' : 'Play'} ${episodeCode(next)}` : 'Watch again'} onPress={() => router.push(play as '/')} />}
          {at > 0 && overPlay && <Btn icon="replay" label="Start over" onPress={() => router.push(overPlay as '/')} />}
          {(own || tubed) && <Btn icon="film" label="Trailer" onPress={() => (own ? router.push(`/watch/extra/${own.id}` as '/') : watchWeb(tubed!.youtube))} />}
          {!movie && able && (t.episodes?.length ?? 0) > 1 && <Btn icon="shuffle" label="Shuffle" onPress={() => mix(`t${t.id}`)} />}
          {play && tv.tvs.length > 0 && <Btn icon="tv" label="Play on TV" onPress={() => (tv.tvs.length === 1 ? send(tv.tvs[0]) : setFar(true))} />}
          <Btn icon="heart" on={t.listed} label={t.listed ? 'In my list' : 'My list'} onPress={() => attempt(act.listed(t.id, !t.listed))} />
          <Btn icon="check" on={false} accessibilityLabel={t.watched ? 'Mark as not watched' : 'Mark as watched'} onPress={() => attempt(act.watched(movie ? 'movie' : 'show', t.id, !t.watched), t.watched ? 'Marked as not watched' : 'Marked as watched')} style={t.watched ? { backgroundColor: C.glassUp } : undefined} />
          {t.thumb !== undefined && OPINIONS.map(([up, icon, name, said]) => <Btn key={icon} icon={icon} accessibilityLabel={name} accessibilityState={{ selected: t.thumb === up }} onPress={() => attempt(act.thumb(t.id, t.thumb === up ? null : up), t.thumb === up ? undefined : said)} style={t.thumb === up ? { backgroundColor: C.main } : undefined} ink={t.thumb === up ? C.onMain : undefined} />)}
          {movie && file && keeps && <KeptButton wish={{ kind: 'movie', id: t.id, file: t.files.length > 1 ? file.id : undefined, titleId: t.id, title: t.title }} file={file} />}
          {t.find && <Btn icon="plus" label="More seasons" onPress={() => router.push(`/found/show/${t.find}`)} />}
          {able && <Btn icon="queue" accessibilityLabel="Add to a playlist" onPress={() => putIn({ kind: t.kind, id: t.id, name: t.title })} />}
        </TVFocusGuideView>
        {movie && file && t.files.length > 1 && <TVFocusGuideView autoFocus style={[st.row, { gap: 4, marginTop: 14, flexWrap: 'wrap' }, TV && { marginRight: -300 }]}>{t.files.map((f, i) => <Chip key={f.id} label={labels[i]} on={f.id === file.id} onPress={() => { saveVersion(prefs, me?.id, 'movie', t.id, f.id, t.files[0]?.id); setRev((n) => n + 1); }} />)}</TVFocusGuideView>}
        {movie && file && <T soft s={13} style={{ marginTop: t.files.length > 1 ? 10 : 14 }}>{[...quality(file), bytes(file.size)].join(' · ')}</T>}
      </>}>
      {eps.length > 0 && <View style={{ marginTop: 26 }}>
        <TVFocusGuideView autoFocus scrollSnapOffset={28} style={[st.row, { paddingLeft: PAD - 3, paddingRight: PAD, marginBottom: 6, gap: 8 }]}>{seasons.length > 1 ? <ScrollView {...STEPS} horizontal showsHorizontalScrollIndicator={false} style={{ flex: 1 }} contentContainerStyle={{ gap: 3, padding: 3 }}>{seasons.map((n) => <Chip key={n} label={seasonName(n)} on={n === season} onPress={() => setSeason(n)} />)}</ScrollView> : <T w={700} s={18.5} style={{ flex: 1, paddingLeft: 3 }}>{seasonName(season)}</T>}
          <Btn quiet icon="more" accessibilityLabel={`Options for ${seasonName(season)}`} onPress={() => setPart(true)} /></TVFocusGuideView>
        {eps.map((e) => <Row key={e.id} e={e} t={t} user={me?.id} next={e.id === next?.id} able={able} keeps={keeps} onPick={() => setRev((n) => n + 1)} />)}
      </View>}
      {!!t.showings?.length && <OnTv title={t.title} kind={t.kind} all={t.showings} />}
      <Cast people={t.people} open={able} />
      {clips.length > 0 && <Rail title="Trailers and extras" data={clips} width={WIDE} id={(x) => x.id} render={(x) => <Tap grow={1.05} onPress={() => (x.web ? watchWeb(x.id) : router.push(`/watch/extra/${x.id}` as '/'))} accessibilityLabel={`${x.name}, ${x.what}`} style={{ width: WIDE }}><Ring><Art title={x.name} src={x.image ?? t.backdrop} wide width={WIDE}><View style={{ position: 'absolute', left: 9, bottom: 9, width: 32, height: 32, borderRadius: C.pill, backgroundColor: '#0a0f1cb8', alignItems: 'center', justifyContent: 'center' }}><Icon n="play" size={16} /></View></Art></Ring><T w={600} s={14} numberOfLines={1} style={{ marginTop: 8 }}>{x.name}</T><T soft s={12.5} numberOfLines={1}>{x.web ? `${x.what} · YouTube` : x.what}</T></Tap>} />}
      {t.similar.length > 0 && <Rail title={movie ? 'More like this' : 'Similar shows'} data={t.similar} width={POSTER} id={(c) => c.id} render={(c) => <Poster c={c} />} />}
      {eps.length > 0 && <Sheet open={part} title={seasonName(season)} onClose={() => setPart(false)}><Line first icon="check" label={done ? 'Mark season as not watched' : 'Mark season as watched'} hint={done ? undefined : `${eps.filter((e) => !e.watched).length} of ${eps.length} to watch`} onPress={() => { setPart(false); attempt(act.watched('show', t.id, !done, season)); }} />
        {able && <Line icon="queue" label="Add season to a playlist" onPress={() => { setPart(false); putIn({ kind: 'show', id: t.id, season, name: seasonName(season) }); }} />}{keeps && missing.length > 0 && <Line icon="save" label="Download season" hint={missing.length < eps.length ? `${plural(missing.length, 'episode')} not on this phone yet` : plural(eps.length, 'episode')} onPress={() => { setPart(false); setTake(true); }} />}</Sheet>}
      {take && <DownloadSheet title={`Download ${seasonName(season)}`} wishes={missing.map((e) => wishOf(t, e, chosenFile(prefs, me?.id, 'episode', e.id, e.files)?.id))} onClose={() => setTake(false)} />}
  </Stage>;
}
/** A season can have hundreds of these, so what only a few of them ever show is made when it is asked for. */
const Row = memo(function Row({ e, t, user, next, able, keeps, onPick }: { e: Episode; t: Title; user?: number; next: boolean; able: boolean; keeps: boolean; onPick: () => void }) {
  const C = useC(), [menu, setMenu] = useState<'menu' | 'take' | 'kept' | null>(null), [, setRev] = useState(0), w = TV ? 176 : 132, many = (e.files?.length ?? 0) > 1, file = many ? chosenFile(prefs, user, 'episode', e.id, e.files) : undefined, labels = many ? versionLabels(e.files!) : [], ver = many && file ? labels[e.files!.findIndex((f) => f.id === file.id)] : '';
  const open = () => router.push(`/watch/episode/${e.id}${many && file ? `?file=${file.id}` : ''}` as '/'), shut = () => setMenu(null), k = keptOf(useKept(), 'episode', e.id), dated = !!episodeDay(e);
  const pick = (fid: number) => { saveVersion(prefs, user, 'episode', e.id, fid, e.files?.[0]?.id); setRev((n) => n + 1); onPick(); };
  return <><Tap scrollSnapAlign="center" onPress={open} onLongPress={() => setMenu('menu')} lit={{ backgroundColor: C.glassUp }} accessibilityLabel={`${episodeCode(e)}, ${e.name}`} style={[st.row, { gap: TV ? 20 : 14, padding: 8, marginHorizontal: PAD - 8, borderRadius: C.r(14), backgroundColor: next ? '#ffffff0d' : 'transparent' }]}>
    <Art title={t.title} src={e.still} wide width={w}>{e.watched && <View style={[st.badge, { backgroundColor: '#0d1424d8' }]}><Icon n="check" size={14} /></View>}{e.progress ? <Bar at={e.progress} style={st.under} /> : null}</Art>
    <View style={{ flex: 1 }}><T w={600} s={15.5} numberOfLines={2}>{!dated && <T w={500} s={15.5} soft>{e.number}  </T>}{e.name}</T><View style={[st.row, { gap: 6, marginTop: 2 }]}>{k && <Icon n={k.step === 'ready' ? 'phone' : 'save'} size={13} color={C.soft} />}<T soft s={13} style={{ flexShrink: 1 }}>{[e.runtime ? span(e.runtime * 60) : '', e.aired && !dated ? airedOn(e.aired) : '', ver].filter(Boolean).join(' · ')}</T></View>{TV && !!e.overview && <T soft s={13.5} numberOfLines={2} style={{ marginTop: 4, maxWidth: 560 }}>{e.overview}</T>}</View>
    {!TV && <Tap onPress={() => setMenu('menu')} accessibilityLabel={`Options for ${e.name}`} style={{ width: 44, height: 44, marginRight: -6, marginLeft: -8, alignItems: 'center', justifyContent: 'center' }}><Icon n="more" color={C.soft} /></Tap>}
  </Tap>
    {menu === 'menu' && <Menu e={e} file={file} labels={labels} pick={pick} able={able} keeps={keeps} k={k} open={open} shut={shut} turn={setMenu} />}
    {menu === 'take' && <DownloadSheet title={`Download ${e.name}`} wishes={[wishOf(t, e, file?.id)]} file={file} onClose={shut} />}{menu === 'kept' && k && <KeptSheet k={k} onClose={shut} />}</>;
});
function Menu({ e, file, labels, pick, able, keeps, k, open, shut, turn }: { e: Episode; file?: MediaFile; labels: string[]; pick: (id: number) => void; able: boolean; keeps: boolean; k: ReturnType<typeof keptOf>; open: () => void; shut: () => void; turn: (to: 'take' | 'kept') => void }) {
  const act = useAct(), tv = useOnTv(), then = (f: () => void) => () => { shut(); f(); };
  return <Sheet title={`${episodeCode(e)} · ${e.name}`} onClose={shut}>{!!e.overview && <T soft style={{ paddingHorizontal: 12, paddingBottom: 8 }}>{e.overview}</T>}<Line first icon="play" label={e.progress ? 'Resume' : 'Play'} onPress={then(open)} />{!!e.progress && <Line icon="replay" label="Start over" onPress={then(() => router.push(`/watch/episode/${e.id}?from=0${file ? `&file=${file.id}` : ''}` as '/'))} />}{tv.tvs.map((x) => <Line key={x.id} icon="tv" label={`Play on ${x.name}`} onPress={then(() => tv.open(x, { kind: 'episode', id: e.id }))} />)}<Line icon="check" label={e.watched ? 'Mark as not watched' : 'Mark as watched'} onPress={then(() => attempt(act.watched('episode', e.id, !e.watched)))} />
      {able && <Line icon="queue" label="Add to a playlist" onPress={then(() => putIn({ kind: 'episode', id: e.id, name: e.name }))} />}{keeps && <Line icon="save" label={!k ? 'Download' : k.step === 'ready' ? 'On this phone' : 'Downloading'} onPress={() => turn(k ? 'kept' : 'take')} />}
      {e.files && e.files.length > 1 && <><Group title="Version" />{e.files.map((f, i) => <Line key={f.id} label={labels[i]} hint={[...quality(f), bytes(f.size)].join(' · ')} on={f.id === file?.id} onPress={() => pick(f.id)} />)}</>}</Sheet>;
}
