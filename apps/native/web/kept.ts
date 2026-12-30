/** Nothing is kept on a TV. */
import type { Kept } from '../src/kept.ts';
import { Api } from '@mako/core';
const none: Kept[] = [], nothing = () => {};
export type * from '../src/kept.ts';
export const useKept = () => none, keptOf = () => undefined, ready = () => none, picture = () => null, free = () => 0, onCell = nothing, attend = () => nothing, keep = nothing, hold = nothing, carryOn = nothing, drop = nothing, send = async () => {}, after = () => undefined, lineOf = () => '';
export class Shelf extends Api {}
