import { describe, expect, it } from 'vitest';

import { diffLines, lastBreak, linesSaid, rowsOf, tally, withContext } from './diff.ts';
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

  it('says in words what becomes of the closing newline, alone or beside a line', () => {
    expect(lastBreak('a\nb', 'a\nb\n')).toBe('The only change is a line break added at the end of this text.');
    expect(lastBreak('a\nb\n', 'a\nb')).toBe('The only change is that the line break at the end of this text goes.');
    expect(lastBreak('a\nb', 'a\nc\n')).toBe('A line break is added at the end of this text too.');
    expect(lastBreak('a\nb\n', 'a\nc')).toBe('The line break at the end of this text goes too.');
    for (const [before, after] of [['a\n', 'b\n'], ['a', 'b'], ['', 'b\n'], ['a\n', '']] as const) expect(lastBreak(before, after)).toBeUndefined();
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

it('says how many lines went in and out to someone who hears the page, and one line is one line', () => {
  expect(linesSaid(1, 0)).toBe('1 line added, 0 lines taken out');
  expect(linesSaid(12, 1)).toBe('12 lines added, 1 line taken out');
});

describe('the changed lines of a file as the session keeps them', () => {
  const rows = (text: string) => rowsOf(text).map((row) => (row.sign === '…' ? `… ${row.skipped}` : row.sign + row.text));

  it('are its rows, with how many lines each part leaves out before it', () => {
    expect(rows('@@ -4,3 +4,4 @@ fn main() {\n a\n+b\n c\n d\n@@ -20,2 +21 @@\n-e\n f\n')).toEqual(['… 3', ' a', '+b', ' c', ' d', '… 13', '-e', ' f']);
    expect(rows('@@ -7,0 +8 @@\n+after the seventh\n')).toEqual(['… 7', '+after the seventh']);
    // A new file, and one that is gone.
    expect(rows('@@ -0,0 +1,2 @@\n+one\n+\n')).toEqual(['+one', '+']);
    expect(rows('@@ -1 +0,0 @@\n-one\n')).toEqual(['-one']);
  });

  it('are taken for what they are, whatever they begin with, and a last line with no line break says so', () => {
    expect(rows('@@ -1 +1,3 @@\n-@@ -1 +1 @@\n+-- a comment\n+\\ a backslash\n+++i\n')).toEqual(['-@@ -1 +1 @@', '+-- a comment', '+\\ a backslash', '+++i']);
    expect(rows('@@ -1 +1 @@\n-one\n\\ No newline at end of file\n+one\n')).toEqual(['-one (no line break at the end)', '+one']);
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
