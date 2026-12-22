/**
 * The word being typed in the ask box that a list completes. `@` begins a file's name: the list offers the project's
 * paths, and the one taken stands in the message in place of the word (`useCompletion.ts`, `Choices.tsx`).
 */
export interface Word {
  /** Where the word stands in the text: from its sign, to the first space after it. */
  readonly from: number;
  readonly to: number;
  /** The word after its sign. */
  readonly typed: string;
}

/** The word of TEXT that the caret stands in, when it begins with `@`: at the start of the text, or after a space. */
export function fileWord(text: string, caret: number): Word | undefined {
  let from = caret;
  while (from > 0 && !/\s/.test(text[from - 1] ?? '')) from -= 1;
  if (from === caret || text[from] !== '@') return undefined;
  const to = caret + (/^\S*/.exec(text.slice(caret))?.[0].length ?? 0);
  return { from, to, typed: text.slice(from + 1, to) };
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
