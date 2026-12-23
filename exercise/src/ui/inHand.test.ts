import { describe, expect, it } from 'vitest';

import { allGiven, headedByGiven, inBox } from './inHand.ts';

describe('a message that an earlier session gave back, and the box', () => {
  it('is in the box when it stands there as whole lines of its own', () => {
    for (const draft of ['Use pnpm.', 'Use pnpm.\n\nNever npm.', 'Never npm.\nUse pnpm.\n']) expect(inBox(draft, 'Use pnpm.'), draft).toBe(true);
    for (const draft of ['', 'Use pnpm', 'Use pnpm. Never npm.', 'Always: Use pnpm.']) expect(inBox(draft, 'Use pnpm.'), draft).toBe(false);
    expect(inBox('One.\n\nTwo.\n\nMine.', 'One.\n\nTwo.')).toBe(true);
    // A sign at the start of the box stands after a space there (`asMessage`).
    expect(inBox(' /clear is a word here', '/clear is a word here')).toBe(true);
  });

  it('heads the box when something else stands under it', () => {
    expect(headedByGiven('Use pnpm.\n\nNever npm.', ['Use pnpm.'])).toBe(true);
    expect(headedByGiven('Use pnpm.\n\nBe brief.\n\nNever npm.', ['Use pnpm.', 'Be brief.'])).toBe(true);
    expect(headedByGiven(' /clear is a word here\n\nNever npm.', ['/clear is a word here'])).toBe(true);
    // Nothing but what came back, the person's own words first, or nothing that came back.
    expect(headedByGiven('Use pnpm.\n\nBe brief.\n', ['Use pnpm.', 'Be brief.'])).toBe(false);
    expect(headedByGiven('Never npm.\n\nUse pnpm.', ['Use pnpm.'])).toBe(false);
    expect(headedByGiven('Never npm.', [])).toBe(false);
    expect(headedByGiven('', ['', 'Use pnpm.'])).toBe(false);
  });

  it('is all that the box holds until the person changes it', () => {
    expect(allGiven('Use pnpm.\n\nBe brief.\n', ['Use pnpm.', 'Be brief.'])).toBe(true);
    expect(allGiven('Use pnpm.', ['Use pnpm.', 'Be brief.'])).toBe(true);
    for (const draft of ['', '\n', 'Use pnpm.\n\nNever npm.', 'Use pnpm, please.', 'Never npm.']) expect(allGiven(draft, ['Use pnpm.', 'Be brief.']), draft).toBe(false);
  });
});
