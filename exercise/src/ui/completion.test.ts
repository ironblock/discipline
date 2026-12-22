import { describe, expect, it } from 'vitest';

import { fileWord, pathFor } from './completion.ts';

/** The word at the caret, `|` in TEXT. */
const at = (text: string) => {
  const caret = text.indexOf('|');
  return fileWord(text.replace('|', ''), caret)?.typed;
};

/** TEXT with PATH taken at the caret, `|`, and the caret after it. */
const taken = (text: string, path: string) => {
  const caret = text.indexOf('|');
  const plain = text.replace('|', '');
  const word = fileWord(plain, caret)!;
  const put = pathFor(plain, word, path);
  return `${plain.slice(0, word.from)}${put.text}|${plain.slice(put.to)}`;
};

describe('the word that `@` begins', () => {
  it('stands at the start of the text or after a space, and is the whole word the caret is in', () => {
    expect(at('@|')).toBe('');
    expect(at('read @src/ma|')).toBe('src/ma');
    expect(at('read\n@ma|in and go')).toBe('main');
    expect(at('look at @|main.rs please')).toBe('main.rs');
  });

  it('is no other word', () => {
    expect(at('me@example.com|')).toBeUndefined();
    expect(at('read |@main')).toBeUndefined();
    expect(at('@main |')).toBeUndefined();
    expect(at('|')).toBeUndefined();
  });

  it('gives way to the path and one space, with the caret after them', () => {
    expect(taken('read @ma|', 'src/main.rs')).toBe('read src/main.rs |');
    expect(taken('@ma|in', 'src/main.rs')).toBe('src/main.rs |');
    expect(taken('read @ma| and go', 'src/main.rs')).toBe('read src/main.rs |and go');
    expect(taken('read @ma|\nthen go', 'src/main.rs')).toBe('read src/main.rs |\nthen go');
  });

  it('gives way to a path in backticks when the path holds a space', () => {
    expect(taken('read @no|', 'my notes/a b.md')).toBe('read `my notes/a b.md` |');
    expect(taken('read @no|', 'my `own` notes.md')).toBe('read ``my `own` notes.md`` |');
    expect(taken('read @no|', '`a b`')).toBe('read `` `a b` `` |');
    expect(taken('read @no|', 'a`b.md')).toBe('read a`b.md |');
  });
});
