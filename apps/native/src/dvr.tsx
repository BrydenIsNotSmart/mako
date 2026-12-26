import { useState } from 'react';
import { nowS, recordForm, startWith, turn, useAct, useRecordings, type Ask, type RecordOptions, type Recording, type Recordings, type Rule } from '@mako/core';
import { attempt, Group, Line, Sheet, toast } from './kit.tsx';

const SERIES = ['onlyNew', 'anywhere', 'keep'];
/** The choices, one line each. Pressing one moves it to the next answer. */
function Asks({ asks, set }: { asks: Ask[]; set: (id: Ask['id'], v: number | boolean) => void }) { return asks.map((a) => <Line key={a.id} label={a.label} hint={a.text} onPress={() => set(a.id, turn(a))} />); }

export function RecordSheet({ channel, programme: p, onClose }: { channel: { id: string; name: string }; programme: { id: number; start: number; title: string; movie: boolean; knows: boolean }; onClose: () => void }) {
  const d = useRecordings().data, act = useAct(), [o, setO] = useState<RecordOptions | null>(null); if (!d) return null;
  const now = o ?? startWith(d, p.movie, p.knows), set = (id: Ask['id'], v: number | boolean) => setO({ ...now, [id]: v }), asks = recordForm(d, { series: !p.movie, movie: p.movie, channel: channel.name }, now);
  const go = (series: boolean) => { onClose(); void act.record(channel.id, p.id, series, now).then((clash) => toast(clash ? `Planned, but it will probably be missed. ${clash}` : series ? `${p.title} is recorded from now on` : p.start <= nowS() ? `Recording ${p.title}` : `${p.title} will be recorded`, clash ? 7000 : undefined), (e: Error) => toast(e.message)); };
  return <Sheet title={`Record ${p.title}`} onClose={onClose}><Line first icon="record" label={p.movie ? 'Record' : 'Record this one'} onPress={() => go(false)} />{!p.movie && <Line icon="list" label="Record the series" onPress={() => go(true)} />}
    <Group title="How" /><Asks asks={asks.filter((a) => !SERIES.includes(a.id))} set={set} />{!p.movie && <><Group title="For the series" /><Asks asks={asks.filter((a) => SERIES.includes(a.id))} set={set} /></>}</Sheet>;
}
/** Changes something that is already planned. It is saved on the way out. */
export function EditSheet({ d, it, onClose }: { d: Recordings; it: Recording | Rule; onClose: () => void }) {
  const act = useAct(), one = 'ruleId' in it, from: RecordOptions = { library: it.library, early: it.early, late: it.late, ads: it.ads, onlyNew: !one && it.onlyNew, anywhere: !one && it.anywhere, keep: one ? 0 : it.keep }, [o, setO] = useState(from);
  const done = () => { onClose(); if (JSON.stringify(o) !== JSON.stringify(from)) attempt(one ? act.editRecording(it.id, { library: o.library, early: o.early, late: o.late, ads: o.ads }) : act.editRule(it.id, o), 'Saved'); };
  return <Sheet title={it.title} onClose={done}><Line first icon="check" label="Done" onPress={done} /><Asks asks={recordForm(d, { series: !one, movie: one && it.movie, channel: it.channel }, o)} set={(id, v) => setO({ ...o, [id]: v })} /></Sheet>;
}
