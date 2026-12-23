import { FORK_ASKS } from '../../../diet/dogma/fork-asks.ts';
import type { ForkAsk } from '../../../diet/dogma/fork-asks.ts';

/** The pinned ask that the picker shows first: one question about the whole turn, as the newer ask sets have it. The older ones, which ask for one kind of note each, are under "more". */
const FIRST = ['TURN_BOUNDARY'];

/** The pinned asks, split: those first, then the rest, both in the dogma's order. */
export function pickerAsks(asks: readonly ForkAsk[] = FORK_ASKS): { readonly first: readonly ForkAsk[]; readonly more: readonly ForkAsk[] } {
  return { first: asks.filter((ask) => FIRST.includes(ask.name)), more: asks.filter((ask) => !FIRST.includes(ask.name)) };
}
