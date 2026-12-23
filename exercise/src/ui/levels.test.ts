import { describe, expect, it } from 'vitest';

import { DEFAULT_EFFORT, levels } from './levels.ts';

const shown = (typed: string, inUse?: string) => levels(typed, inUse).map(({ id, name }) => name ?? id);

describe('the levels of effort that the list offers', () => {
  it('are the server’s own default, then the usual ones, then the one in use when it is another', () => {
    expect(shown('')).toEqual([DEFAULT_EFFORT, 'low', 'medium', 'high']);
    expect(shown('', 'low')).toEqual([DEFAULT_EFFORT, 'low', 'medium', 'high']);
    expect(shown('', 'xhigh')).toEqual([DEFAULT_EFFORT, 'low', 'medium', 'high', 'xhigh']);
  });

  it('are narrowed by what is typed, which is offered last as it is, since no server lists its levels', () => {
    expect(shown('hi')).toEqual(['high', 'hi']);
    expect(shown(' xhigh ')).toEqual(['xhigh']);
    expect(shown('HIGH', 'xhigh')).toEqual(['high', 'xhigh', 'HIGH']);
    expect(shown('high', 'xhigh')).toEqual(['high', 'xhigh']);
    expect(shown('default')).toEqual([DEFAULT_EFFORT, 'default']);
    expect(levels('hi', undefined).map(({ typed }) => typed)).toEqual([undefined, true]);
  });
});
