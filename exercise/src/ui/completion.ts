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

/** PATH as a message names it. One that holds a space stands in backticks, more of them than it holds, so that its end is seen. */
function named(path: string): string {
  if (!/\s/.test(path)) return path;
  const ticks = '`'.repeat(1 + Math.max(0, ...(path.match(/`+/g) ?? []).map((run) => run.length)));
  // Next to a tick of the path's own, a space keeps the two apart.
  const pad = /^`|`$/.test(path) ? ' ' : '';
  return `${ticks}${pad}${path}${pad}${ticks}`;
}

/**
 * What stands in the box in place of WORD of TEXT once PATH is taken, and up to where: the path and one space. The `@`
 * goes away, as nothing tells the model what it means.
 */
export function pathFor(text: string, word: Word, path: string): { readonly to: number; readonly text: string } {
  return { to: text[word.to] === ' ' ? word.to + 1 : word.to, text: `${named(path)} ` };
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
