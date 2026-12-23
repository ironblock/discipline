import { describe, expect, it } from 'vitest';

import { FORK_ASKS } from '../../../diet/dogma/fork-asks.ts';
import { pickerAsks } from './forkAsks.ts';

describe('the fork picker\u2019s pinned asks (#1021)', () => {
  it('offers the question about the whole turn first, and every other one under more, in the dogma’s order', () => {
    const { first, more } = pickerAsks();
    expect(first.map((ask) => ask.name)).toEqual(['TURN_BOUNDARY']);
    expect(more).toEqual(FORK_ASKS.filter((ask) => ask.name !== 'TURN_BOUNDARY'));
  });

  it('shows each ask with the text it sends', () => {
    for (const ask of FORK_ASKS) expect(ask.text.trim()).not.toBe('');
  });
});
