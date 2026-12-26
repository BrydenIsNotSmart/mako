import { View } from 'react-native';
import { accentOf, BACK_NAMES, colors, CORNER_NAMES, CORNERS, GENRES, genreHex, hex, HUE, HUE_NAMES, HUES, LOGO_NAMES, LOGOS, STYLE, useStyle, type Style } from '@mako/core';
import { Choices, Dot, Part, Tile } from '../choose.tsx';
import { attempt, Btn, Line, T, useC } from '../kit.tsx';

/** How Mako looks to whoever is signed in. */
export default function Look() {
  const { style: s, able, change, reset } = useStyle(), C = useC(), set = (b: Partial<Style>) => attempt(change(b)), box = (left: number, top: number, width: number, height: number, borderRadius: number, backgroundColor: string) => <View style={{ position: 'absolute', left, top, width, height, borderRadius, backgroundColor }} />;
  if (!able) return <Choices title="Appearance"><T soft>This server is too old to remember how you like Mako to look. Ask its owner to update it.</T></Choices>;
  return <Choices title="Appearance" text="Only for you, and the same on every device you are signed in on.">
    <Part title="Color">{[null, -1, ...HUES].map((h, i) => <Dot key={i} first={i === 0} on={s.hue === h} name={h === null ? 'Mako' : HUE_NAMES[h]} color={hex(0.6, h === -1 ? 0 : 0.13, h ?? HUE)} go={() => set({ hue: h })} />)}</Part>
    <Part title="Background">{BACK_NAMES.map(([back, name]) => { const c = colors(null, { ...s, back }); return <Tile key={back} on={s.back === back} name={name} back={c.bg} go={() => set({ back })}>{box(12, 11, 40, 5, 9, c.text)}{box(12, 25, 22, 26, 3, c.lift)}{box(39, 25, 22, 26, 3, c.raise)}{box(66, 25, 22, 26, 3, c.raise)}</Tile>; })}</Part>
    <Part title="Corners">{CORNER_NAMES.map(([corners, name]) => { const { by, pill } = CORNERS[corners]; return <Tile key={corners} on={s.corners === corners} name={name} back={C.raise} go={() => set({ corners })}>{box(13, 12, 30, 38, 7 * by, '#ffffff38')}{box(54, 17, 33, 14, Math.min(pill, 7), C.main)}{box(54, 38, 24, 5, 9, '#ffffff38')}</Tile>; })}</Part>
    <Part title="Buttons and selection">{[null, ...HUES].map((h, i) => <Dot key={i} on={s.accent === h} name={h === null ? 'White' : HUE_NAMES[h]} color={h === null ? C.text : hex(...accentOf(h).main)} go={() => set({ accent: h })} />)}</Part>
    <Part title="Logo">{LOGOS.map((c, i) => <Dot key={c} on={(s.logo ?? LOGOS[0]) === c} name={LOGO_NAMES[i]} color={c} go={() => set({ logo: i ? c : null })} />)}</Part>
    <View style={{ marginHorizontal: -12 }}><Line icon="image" label="Pages take on the color of their artwork" hint={s.art ? 'On' : 'Off'} onPress={() => set({ art: !s.art })} /><Line icon="guide" label="Color the guide by kind of program" hint={s.guide ? 'On' : 'Off'} onPress={() => set({ guide: !s.guide })} />
      {s.guide && <View style={{ flexDirection: 'row', flexWrap: 'wrap', gap: 12, paddingLeft: 45, paddingTop: 4 }}>{GENRES.map(([g, name]) => <View key={g} style={{ flexDirection: 'row', alignItems: 'center', gap: 6 }}><View style={{ width: 11, height: 11, borderRadius: 3, backgroundColor: genreHex(g)! }} /><T s={13} soft>{name}</T></View>)}</View>}</View>
    {JSON.stringify(s) !== JSON.stringify({ ...STYLE }) && <View style={{ flexDirection: 'row' }}><Btn icon="replay" label="Back to Mako's own look" onPress={() => attempt(reset())} /></View>}
  </Choices>;
}
