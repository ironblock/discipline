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
  /** Whether the answer is not whole yet, and is to be asked for again. */
  readonly again?: boolean;
}

/**
 * Whether TEXT, the whole of the box, is a command for the shell and not a message: it begins with `!`. One that begins
 * with `![` is a message, since that begins a picture in Markdown, which a person pastes.
 */
export const isCommand = (text: string): boolean => /^!(?!\[)/.test(text);

/** TEXT as the box holds a message that nobody typed there: a sign at its start stands after a space, and begins no command. */
export function asMessage(text: string): string {
  return isCommand(text) || text.startsWith('/') ? ` ${text}` : text;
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
  const listed = 'paths' in answer ? answer : { paths: [], missing: undefined };
  return {
    label: 'files of the project',
    choices: listed.paths.map((path) => {
      const name = path.lastIndexOf('/', path.length - 2) + 1;
      return { folder: path.slice(0, name), name: path.slice(name) };
    }),
    none: 'why' in answer ? `the project’s files could not be listed: ${answer.why}` : listed.missing === 'reading' ? 'the project’s files are still being read' : 'no file or folder is like that',
    beside: listed.missing === 'cut' ? ['the project was too large to read whole, so files are missing here'] : [],
    keys: 'enter takes the path · esc closes the list',
    again: listed.missing === 'reading',
  };
}

/** PATH as a message names it. One that holds a space stands in backticks, more of them than it holds, so that its end is seen. */
function named(path: string): string {
  if (!/\s/.test(path)) return path;
  const ticks = '`'.repeat(1 + Math.max(0, ...(path.match(/`+/g) ?? []).map((run) => run.length)));
  // Next to a tick of the path's own, a space keeps the two apart.
  const pad = /^`|`$/.test(path) ? ' ' : '';
  return `${ticks}${pad}${path}${pad}${ticks}`;
}

/** PATH as the shell reads one word: in quotes when any letter of it means something there, and never as an option. */
function forTheShell(path: string): string {
  const named = path.startsWith('-') ? `./${path}` : path;
  return /^[\w@%+=:,./-]+$/.test(named) ? named : `'${named.replaceAll("'", `'\\''`)}'`;
}

/**
 * What stands in the box in place of WORD of TEXT once PATH is taken, and up to where: the path and one space. The `@`
 * goes away, as nothing tells the model what it means. In a command, which begins with `!`, backticks would run what they
 * hold: there the path is quoted for the shell. And no path makes a command of a message, whatever its first letter is.
 */
export function pathFor(text: string, word: Word, path: string): { readonly to: number; readonly text: string } {
  const put = isCommand(text) ? forTheShell(path) : word.from === 0 ? asMessage(named(path)) : named(path);
  return { to: text[word.to] === ' ' ? word.to + 1 : word.to, text: `${put} ` };
}

/**
 * Put TEXT in FIELD, in place of what stands between FROM and TO, as a person's own typing would: the caret goes after
 * it, and Cmd-Z takes it back. To set the field's value ends all that Cmd-Z could take back. The text goes in as HTML that
 * holds no tag, since a browser puts plain text in a line at a time, and is seconds over a long one.
 */
export function putIn(field: HTMLTextAreaElement, from: number, to: number, text: string): void {
  field.focus();
  field.setSelectionRange(from, to);
  if (document.execCommand('insertHTML', false, text.replaceAll('&', '&amp;').replaceAll('<', '&lt;'))) return;
  // Firefox has no such command for a field.
  field.setRangeText(text, from, to, 'end');
  field.dispatchEvent(new InputEvent('input', { bubbles: true }));
}
