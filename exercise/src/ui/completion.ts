/**
 * The word being typed in the ask box that a list completes (`useCompletion.ts`, `Choices.tsx`). `@` begins a file's
 * name: the list offers the project's paths, and the one taken stands in the message in place of the word. `/` at the
 * start of an empty box begins a command's name (`slash.ts`).
 */
import type { Paths } from '../drive/transport.ts';

export interface Word {
  readonly sign: '@' | '/';
  /** Where the word stands in the text: from its sign, to the first space after it. */
  readonly from: number;
  readonly to: number;
  /** The word after its sign. */
  readonly typed: string;
}

/** One entry of the list. */
export interface Choice {
  /** What stands before its name: a file's folders. */
  readonly folder?: string;
  readonly name: string;
  /** What it is for. */
  readonly about?: string;
}

/** What is like a word: what the list shows. */
export interface Found {
  /** What the list holds, for a screen reader. */
  readonly label: string;
  /** The best first. */
  readonly choices: readonly Choice[];
  /** Said in place of an empty list. */
  readonly none: string;
  /** Said under the list, a line each. */
  readonly beside?: readonly string[];
  /** Said of the box's keys while the list has choices. */
  readonly keys: string;
}

/** The word of TEXT that the caret stands in, when it begins with `@`, or with `/` at the start of the text. */
export function wordAt(text: string, caret: number): Word | undefined {
  let from = caret;
  while (from > 0 && !/\s/.test(text[from - 1] ?? '')) from -= 1;
  const sign = text[from];
  if (from === caret || !(sign === '@' || (sign === '/' && from === 0))) return undefined;
  const to = caret + (/^\S*/.exec(text.slice(caret))?.[0].length ?? 0);
  return { sign, from, to, typed: text.slice(from + 1, to) };
}

/** Whether WORD of TEXT was begun just now, the caret right after its sign: a list opens then, and at no word that was pasted. */
export function begun(text: string, caret: number, word: Word): boolean {
  return caret === word.from + 1 && (word.sign === '@' || text === '/');
}

/** The project's paths as the list shows them. */
export function foundPaths(answer: Paths): Found {
  const paths = 'paths' in answer ? answer.paths : [];
  return {
    label: 'files of the project',
    choices: paths.map((path) => {
      const name = path.lastIndexOf('/', path.length - 2) + 1;
      return { folder: path.slice(0, name), name: path.slice(name) };
    }),
    none: 'why' in answer ? `the project's files could not be listed: ${answer.why}` : 'no file or folder is like that',
    keys: 'enter takes the path · esc closes the list',
  };
}

/**
 * TEXT with PATH and a space in place of WORD, and where the caret goes. The `@` goes away, as nothing tells the model
 * what it means. A path that holds a space stands in backticks, so that its end is seen.
 */
export function withPath(text: string, word: Word, path: string): { readonly text: string; readonly caret: number } {
  const named = /\s/.test(path) ? `\`${path}\`` : path;
  const after = text.slice(word.to);
  return { text: `${text.slice(0, word.from)}${named}${after.startsWith(' ') ? '' : ' '}${after}`, caret: word.from + named.length + 1 };
}
