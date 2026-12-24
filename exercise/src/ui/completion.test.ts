import { describe, expect, it } from 'vitest';

import { asMessage, begun, isCommand, pathFor, wordAt } from './completion.ts';

/** The word at the caret, `|` in TEXT, with its sign. */
const at = (text: string) => {
  const caret = text.indexOf('|');
  const word = wordAt(text.replace('|', ''), caret);
  return word && word.sign + word.typed;
};

/** TEXT with PATH taken at the caret, `|`, and the caret after it. */
const taken = (text: string, path: string) => {
  const caret = text.indexOf('|');
  const plain = text.replace('|', '');
  const word = wordAt(plain, caret)!;
  const put = pathFor(plain, word, path);
  return `${plain.slice(0, word.from)}${put.text}|${plain.slice(put.to)}`;
};

describe('the word that `@` begins', () => {
  it('stands at the start of the text or after a space, and is the whole word the caret is in', () => {
    expect(at('@|')).toBe('@');
    expect(at('read @src/ma|')).toBe('@src/ma');
    expect(at('read\n@ma|in and go')).toBe('@main');
    expect(at('look at @|main.rs please')).toBe('@main.rs');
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

  it('gives way to a path that makes no command of the message, whatever its name is', () => {
    expect(taken('@ev|', '!sh<evil')).toBe(' !sh<evil |');
    expect(taken('read @ev|', '!sh<evil')).toBe('read !sh<evil |');
  });
});

describe('a path in a command for the shell', () => {
  it('is one word there, whatever a file is called', () => {
    expect(taken('!cat @ma|', 'src/main.rs')).toBe('!cat src/main.rs |');
    expect(taken('!cat @no|', 'my notes/a b.md')).toBe("!cat 'my notes/a b.md' |");
    expect(taken('!cat @x|', 'x;rm -rf $(pwd)`id`')).toBe("!cat 'x;rm -rf $(pwd)`id`' |");
    expect(taken('!cat @it|', "it's.md")).toBe("!cat 'it'\\''s.md' |");
    expect(taken('!cat @n|', '-n')).toBe('!cat ./-n |');
  });
});

describe('the word that `/` begins', () => {
  it('stands at the start of the text, and opens a list only in a box that was empty', () => {
    expect(at('/|')).toBe('/');
    expect(at('/team/re|view src')).toBe('/team/review');
    expect(at('/review src|')).toBeUndefined();
    expect(at('read /|')).toBeUndefined();
    expect(begun('/', 1, wordAt('/', 1)!)).toBe(true);
    expect(begun('/ and more', 1, wordAt('/ and more', 1)!)).toBe(false);
  });
});

describe('a text that begins with `!`', () => {
  it('is a command for the shell, but for one that begins a picture in Markdown or stands after a space', () => {
    expect(['!ls', '! [ -f notes.md ]', '!', '!\nls'].map(isCommand)).toEqual([true, true, true, true]);
    expect(['![the page](shot.png)\nWhat is wrong here?', ' !ls', 'ls!', ''].map(isCommand)).toEqual([false, false, false, false]);
  });

  it('that nobody typed stands after a space, as a message', () => {
    expect(['!ls', '/refill', '![the page](shot.png)', 'ls'].map(asMessage)).toEqual([' !ls', ' /refill', '![the page](shot.png)', 'ls']);
  });
});
