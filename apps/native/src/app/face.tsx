import { useState } from 'react';
import { View } from 'react-native';
import * as Picker from 'expo-image-picker';
import { avatar, faces, HUE_NAMES, HUES, useMe, useStyle } from '@mako/core';
import { Choices, Dot, Part } from '../choose.tsx';
import { attempt, Avatar, Btn, T, toast, TV } from '../kit.tsx';

/** What stands for this person: a photo, a drawing, or the first letters of their name. */
export default function Face() {
  const me = useMe().data!, { able, face, hue, photo } = useStyle(), [busy, setBusy] = useState(false), has = !!me.face?.startsWith('photo:');
  const pick = async () => {
    // The phone's own picker needs no permission: Mako only sees the picture that was chosen.
    const r = await Picker.launchImageLibraryAsync({ mediaTypes: ['images'], allowsEditing: true, aspect: [1, 1], quality: 0.8, base64: true }).catch(() => null); if (!r) { toast('The photos could not be opened'); return; }
    const b = r.assets?.[0]?.base64; if (!b) return;
    setBusy(true); attempt(photo(b).finally(() => setBusy(false)));
  };
  return <Choices title="Profile picture" text="Shown when choosing who is watching, on every device.">
    <View style={{ flexDirection: 'row', alignItems: 'center', gap: 18 }}><Avatar name={me.name} hue={me.hue} face={me.face} size={84} />{able && !TV && <View style={{ gap: 8, alignItems: 'flex-start' }}><Btn icon="image" label={has ? 'Another photo' : 'Choose a photo'} busy={busy} onPress={() => void pick()} />{has && <Btn quiet label="Remove photo" onPress={() => attempt(face(''))} />}</View>}{able && TV && <T soft s={14} style={{ flex: 1 }}>To use a photo, open this page in Mako on your phone or computer.</T>}</View>
    {able && <Part title="Drawings">{['', ...Object.keys(faces)].map((f, i) => <Dot key={f} first={i === 0} on={(me.face ?? '') === f} name={f || 'First letters of your name'} go={() => attempt(face(f))}><Avatar name={me.name} hue={me.hue} face={f} size={TV ? 44 : 46} /></Dot>)}</Part>}
    <Part title="Color">{HUES.map((h, i) => <Dot key={h} first={!able && i === 0} on={me.hue === h} name={HUE_NAMES[h]} color={avatar(h).back} go={() => attempt(hue(h))} />)}</Part>
  </Choices>;
}
