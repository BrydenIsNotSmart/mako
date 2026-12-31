import { nowS, time, useAct, useMe, useReminders } from '@mako/core';
import { attempt, I } from './ui.tsx';

/** Asks to be told when a programme begins: here, and on this person's TVs. */
export function RemindButton({ channel, programme, start, title, small }: { channel: string; programme: number; start: number; title: string; small?: boolean }) {
  const act = useAct(), me = useMe().data!, q = useReminders(me.hasLive), on = q.data?.some((r) => r.channelId === channel && r.start === start);
  // Older servers cannot do this.
  if (!q.data || start <= nowS()) return null;
  const set = () => attempt(act.remind(channel, programme, !on), on ? 'You will not be reminded' : `You will hear when ${title} begins at ${time(start)}`);
  return small ? <button className="icon-btn" aria-pressed={!!on} aria-label={`Remind me of ${title}`} title={on ? 'You will be reminded. Click to undo.' : 'Remind me when it begins'} onClick={set}><I n="bell" /></button>
    : <button className="btn" aria-pressed={!!on} onClick={set}><I n="bell" />{on ? 'Will remind you' : 'Remind me'}</button>;
}
