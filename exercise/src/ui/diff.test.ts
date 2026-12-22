import { describe, expect, it } from 'vitest';

import { diffLines, newlineOnly, tally, withContext } from './diff.ts';
import type { DiffLine } from './diff.ts';

const signs = (lines: readonly DiffLine[]) => lines.map((l) => `${l.sign}${l.text}`);

describe('the lines an edit took out and put in', () => {
  it('keeps what both strings share at their ends as unchanged lines', () => {
    expect(signs(diffLines('a\nb\nc\nd', 'a\nb\nX\nd'))).toEqual([' a', ' b', '-c', '+X', ' d']);
  });

  it('puts the lines taken out before the lines that replace them', () => {
    expect(signs(diffLines('one\ntwo\nthree', 'ONE\nTWO\nthree'))).toEqual(['-one', '-two', '+ONE', '+TWO', ' three']);
  });

  it('finds a line kept between two changes, not a rewrite of everything', () => {
    expect(signs(diffLines('a\nkeep\nb', 'x\nkeep\ny'))).toEqual(['-a', '+x', ' keep', '-b', '+y']);
    expect(signs(diffLines('1\n2\n3\n4\n5\n6', '1\n3\n4\nfive\n6'))).toEqual([' 1', '-2', ' 3', ' 4', '-5', '+five', ' 6']);
  });

  it('is an insertion, or a deletion, when one side is empty', () => {
    expect(signs(diffLines('', 'new\nlines'))).toEqual(['+new', '+lines']);
    expect(signs(diffLines('gone\nlines', ''))).toEqual(['-gone', '-lines']);
    expect(signs(diffLines('a\nb', 'a\nb'))).toEqual([' a', ' b']);
  });

  it('counts a closing newline as the end of a line only when both strings have one', () => {
    expect(signs(diffLines('a\nb\n', 'a\nc\n'))).toEqual([' a', '-b', '+c']);
  });

  it('strips a closing newline from each text on its own: one that ends a text alone is not a line', () => {
    expect(signs(diffLines('a\nb', 'a\nb\n'))).toEqual([' a', ' b']);
    expect(tally(diffLines('x\n', 'y'))).toEqual({ added: 1, removed: 1 });
    expect(tally(diffLines('', 'x\ny\n'))).toEqual({ added: 2, removed: 0 });
  });

  it('says in words when the closing newline is the only change', () => {
    expect(newlineOnly('a\nb', 'a\nb\n')).toBe('The only change is a newline added at the end.');
    expect(newlineOnly('a\nb\n', 'a\nb')).toBe('The only change is the newline at the end taken out.');
    expect(newlineOnly('a\nb', 'a\nc\n')).toBeUndefined();
    expect(newlineOnly('a\n', 'a\n')).toBeUndefined();
  });

  it('tells added from removed lines, and never counts an unchanged one', () => {
    expect(tally(diffLines('a\nb\nc', 'a\nB\nC\nD'))).toEqual({ added: 3, removed: 2 });
  });

  it('is a script that replays: its kept and removed lines are the old text, its kept and added lines the new', () => {
    // A small property check over many random edits: replaying the signs rebuilds both strings.
    let seed = 7;
    const next = (n: number) => {
      seed = (seed * 1103515245 + 12345) & 0x7fffffff;
      return seed % n;
    };
    for (let round = 0; round < 200; round++) {
      const a = Array.from({ length: next(12) }, () => `l${next(5)}`);
      const b = Array.from({ length: next(12) }, () => `l${next(5)}`);
      const diff = diffLines(a.join('\n'), b.join('\n'));
      expect(diff.filter((l) => l.sign !== '+').map((l) => l.text)).toEqual(a);
      expect(diff.filter((l) => l.sign !== '-').map((l) => l.text)).toEqual(b);
    }
  });

  it('is fast on a file of five thousand lines, and shows a rewrite of it whole', () => {
    const file = Array.from({ length: 5000 }, (_, i) => `line ${i}`);
    const edited = [...file];
    edited[2500] = 'changed';
    edited.splice(100, 0, 'inserted');
    const began = performance.now();
    const small = diffLines(file.join('\n'), edited.join('\n'));
    expect(tally(small)).toEqual({ added: 2, removed: 1 });
    const rewritten = diffLines(file.join('\n'), file.map((l) => `${l}!`).join('\n'));
    expect(tally(rewritten)).toEqual({ added: 5000, removed: 5000 });
    expect(performance.now() - began).toBeLessThan(1500);
  });
});

describe('a diff with a few unchanged lines around each change', () => {
  const lines = diffLines(Array.from({ length: 20 }, (_, i) => `l${i}`).join('\n'), Array.from({ length: 20 }, (_, i) => (i === 10 ? 'X' : `l${i}`)).join('\n'));

  it('keeps the context asked for on each side and says how many lines it left out', () => {
    const rows = withContext(lines, 2);
    expect(rows.map((r) => (r.sign === '…' ? `…${r.skipped}` : `${r.sign}${r.text}`))).toEqual(['…8', ' l8', ' l9', '-l10', '+X', ' l11', ' l12', '…7']);
  });

  it('joins two changes whose context meets, and leaves out nothing in between', () => {
    const near = diffLines('a\nb\nc\nd\ne', 'A\nb\nc\nd\nE');
    expect(withContext(near, 3).every((r) => r.sign !== '…')).toBe(true);
  });
});
