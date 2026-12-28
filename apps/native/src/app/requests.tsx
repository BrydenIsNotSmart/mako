import { useCallback, useState } from 'react';
import { ScrollView, View } from 'react-native';
import { router, useFocusEffect } from 'expo-router';
import { useSafeAreaInsets } from 'react-native-safe-area-context';
import { ago, requestTitle, useAct, useMe, useRequests, type Request } from '@mako/core';
import { AskedArt, Doing, openFind, RequestSheet } from '../discover.tsx';
import { Avatar, Failed, Icon, Middle, PAD, st, STEPS, T, Tap, TV, useC } from '../kit.tsx';

export default function Requests() {
  const q = useRequests(), me = useMe().data!, act = useAct(), safe = useSafeAreaInsets(), C = useC(), [open, setOpen] = useState<Request | null>(null), d = q.data;
  useFocusEffect(useCallback(() => { void act.fresh('requests', 'me'); }, []));
  if (q.error && !d) return <Failed error={q.error} retry={() => void q.refetch()} />;
  if (!d) return <Middle busy />;
  const parts: [string, Request[]][] = [[me.admin ? 'Waiting for your answer' : 'Waiting for approval', d.items.filter((r) => r.state === 'waiting')], ['On the way', d.items.filter((r) => r.state === 'approved')], ['Earlier', d.items.filter((r) => r.state === 'done' || r.state === 'declined')]], first = parts.find((p) => p[1].length)?.[1][0];
  // For most there is nothing to do but look, so then the page opens right away.
  const press = (r: Request) => (me.admin || r.state === 'waiting' || r.state === 'declined' ? setOpen(r) : r.musicId ? router.push(`/music/${r.kind as 'album'}/${r.musicId}`) : r.titleId ? router.push(`/title/${r.titleId}`) : openFind({ kind: r.kind, id: r.ref }));
  return <View style={{ flex: 1, paddingTop: safe.top + (TV ? 28 : 10) }}>
    <View style={[st.row, { paddingHorizontal: PAD, gap: 14, paddingBottom: 6 }]}>{!TV && <Tap onPress={() => router.back()} hitSlop={10} accessibilityLabel="Back"><Icon n="left" size={26} /></Tap>}<T w={800} s={TV ? 24 : 28}>Requests</T></View>
    {!d.items.length ? <Middle title="No requests yet" text={me.admin ? 'When someone asks for something in Discover, it appears here for you to approve.' : 'Find something in Discover and request it. You can follow it here until it is ready.'} /> : <ScrollView {...STEPS} showsVerticalScrollIndicator={false} contentContainerStyle={{ paddingBottom: safe.bottom + 40 }}>
      {d.left !== null && <T soft s={14} style={{ paddingHorizontal: PAD }}>{d.left ? `You can request ${d.left} more this week.` : 'You have used all your requests for this week.'}</T>}
      {d.trouble.map((t) => <T key={t} s={14} c="#ff9d92" style={{ paddingHorizontal: PAD, marginTop: 4 }}>{t}</T>)}
      {parts.map(([name, list]) => list.length > 0 && <View key={name} style={{ marginTop: 16 }}><T w={700} s={16.5} style={{ paddingHorizontal: PAD, marginBottom: 4 }}>{name}</T>{list.map((r) => <Tap key={r.id} first={TV && r === first} scrollSnapAlign="center" onPress={() => press(r)} lit={{ backgroundColor: C.glassUp }} accessibilityLabel={requestTitle(r)} style={[st.row, { gap: 14, padding: 8, marginHorizontal: PAD - 8, borderRadius: C.r(14) }]}>
        <AskedArt r={r} width={54} radius={6} /><View style={{ flex: 1, gap: 4 }}><T w={600} s={15.5} numberOfLines={2}>{requestTitle(r)}</T><Doing r={r} /><View style={[st.row, { gap: 7 }]}>{me.admin && <><Avatar name={r.user} hue={r.hue} face={r.face} size={18} /><T soft s={13}>{r.user}</T></>}<T soft s={13}>{ago(r.created)}</T></View></View>
      </Tap>)}</View>)}
    </ScrollView>}
    <RequestSheet r={open} onClose={() => setOpen(null)} />
  </View>;
}
