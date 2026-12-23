import { describe, expect, it } from 'vitest';

import { narrowed } from './narrowed.ts';

describe('the models a person finds by typing (#1182)', () => {
  const models = ['Vendor/Coder-32B', 'vendor/coder-7b', 'other/writer-32b'].map((id) => ({ id, context: null }));
  const found = (typed: string) => narrowed(models, typed).map(({ id }) => id);

  it('are all of them while nothing is typed', () => {
    expect(found(' ')).toEqual(models.map(({ id }) => id));
  });

  it('hold every word typed, in any order and any case, as the server lists them', () => {
    expect(found('32b')).toEqual(['Vendor/Coder-32B', 'other/writer-32b']);
    expect(found('32b VENDOR')).toEqual(['Vendor/Coder-32B']);
    expect(found('coder writer')).toEqual([]);
  });
});
