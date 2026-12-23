import { isDeepStrictEqual } from 'node:util';

import { Lexer } from 'marked';
import { describe, expect, it } from 'vitest';

import type { LogLine } from '../drive/log.ts';
import { placed } from '../drive/recorded.ts';
import { SESSIONS } from '../drive/sessions.ts';
import { WHAT_MODELS_WRITE } from '../stories/markdown.ts';
import { lexing } from './lexing.ts';

const whole = (text: string) => [...Lexer.lex(text, { gfm: true })];

/** Reads TEXT as it grows, SIZE letters at a time, and holds each reading to that of all that has come, read whole. */
function agrees(text: string, size = 1): void {
  const read = lexing();
  for (let n = Math.min(size, text.length); ; n = Math.min(text.length, n + size)) {
    const come = text.slice(0, n);
    const blocks = [...read(come, false)];
    if (!isDeepStrictEqual(blocks, whole(come))) expect(blocks, JSON.stringify(come)).toEqual(whole(come));
    if (n === text.length) return;
  }
}

describe('a text read as it grows is the text read whole', () => {
  it.each([
    ['a list that goes on after an empty line', '1. one\n\n2. two\n\n   more of two\n\n- else\n\n-- not one\n\nend'],
    ['a line that turns out to be no heading, rule, quote or fence', 'one\n#two\n\nthree\n***four***\n\nfive\n>six\n\nseven\n``eight``\n\nend'],
    ['a dash that looks for one letter like the second line of a table', 'Steps:\n2. do this\n- and that\n\nend'],
    ['a line under another that makes it a heading, or a table', 'one\n\ntwo\n--\n\na | b\n-|-\n1 | 2\n\nthree\n===\n\nend'],
    ['a fence, open for a while, and a comment', 'one\n\n```js\nconst a = `b`;\n\n```\n\ntwo\n\n<!-- three\n\nfour -->\n\nfive\n\nend'],
    ['indented lines, and tasks', 'one\n\n    code\n\n    more\n\n- [ ] two\n- [x] three\n\nfour\n\nend'],
    ['an address that is given at the end', 'One [two][2] and [three].\n\nFour.\n\nFive.\n\n[2]: https://example.com\n\n[three]: https://example.org "Three"\n\nend'],
    ['a tag that stays open', 'One <a href="/two">two.\n\nhttps://example.com\n\nThree <code>four.\n\n&#65; five\n\nSix.\n\nend'],
    ['lines that end as on Windows', 'one\r\n\r\ntwo\r\n\r\n- three\r\n\r\n- four\r\n\r\nend'],
  ])('%s', (_, text) => agrees(text));

  it('what models write', () => agrees(WHAT_MODELS_WRITE, 3));

  it('each answer of a recording, by the few letters that a piece brings', () => {
    const answers = placed(SESSIONS['first-drive']).flatMap((line: LogLine) => (line.kind === 'response' ? [line.text] : []));
    expect(answers.length).toBeGreaterThan(20);
    for (const answer of answers) agrees(answer, 11);
  }, 60_000);

  it('and another text after it is read for itself', () => {
    const read = lexing();
    for (const text of ['one\n\ntwo\n\nthree\n\nfour', 'one\n\ntwo', 'five\n\nsix\n\nseven', '', 'five']) expect([...read(text, false)]).toEqual(whole(text));
  });

  it('and where it has ended, also with an address whose brackets stand paragraphs apart', () => {
    const text = '[one\n\ntwo\n\nthree\n\nfour\n\nfive]: /six';
    const read = lexing();
    for (let n = 1; n <= text.length; n++) read(text.slice(0, n), false);
    expect([...read(text, true)]).toEqual(whole(text));
  });
});

describe('a text that grows', () => {
  it.each([
    ['has only its last three blocks read again', 'one\n\ntwo\n\nthree\n\nfour\n\nfi', 've'],
    ['as well after a tag that is part of some code', '```html\n<a href="/one">\n```\n\ntwo\n\nthree\n\nfour\n\nfi', 've'],
  ])('%s', (_, text, more) => {
    const read = lexing();
    const before = read(text, false);
    const after = read(text + more, false);
    expect(after).toHaveLength(before.length);
    expect(after.map((block, i) => block === before[i])).toEqual([true, true, true, true, false, false, false, false, false]);
  });
});
