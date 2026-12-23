import { Lexer } from 'marked';
import type { Token, TokensList } from 'marked';

/** A text that has been read, and its blocks. FIXED: what comes after it leaves every block before the last three as it is. */
interface Read {
  readonly text: string;
  readonly blocks: readonly Token[];
  readonly fixed: boolean;
}

/** A tag that `marked` takes to be open in the blocks after it too, until it is closed. */
const OPENS = /<(?:a |(?:pre|code|kbd|script)[\s>])/i;

/**
 * Reads a text that grows, as Markdown: each time into what `Lexer.lex` reads the whole of it into. An answer grows by a
 * few letters many times a second, and WebKit, which draws the desktop app, takes 23 ms to read one of 17,000 letters
 * where Chromium takes 1. What comes in at the end changes the last blocks. A list goes on after an empty line. A dash
 * looks like the second line of a table until the next letter comes, and ends the paragraph two lines above it. So the
 * text is read again from the last block but two, and each block before is the very one that it was.
 *
 * `marked` seldom looks back further than that. So that no difference lasts, a text that has ENDED is read whole.
 */
export function lexing(): (text: string, ended: boolean) => readonly Token[] {
  let last: Read | undefined;
  return (text, ended) => {
    last = (!ended && last?.fixed && text.startsWith(last.text) ? grown(last, text) : undefined) ?? whole(text);
    return last.blocks;
  };
}

/**
 * All of TEXT, read at once. An address that is given for a link counts for links before it too. And `marked` turns
 * carriage returns into something else, so that the lengths of the blocks no longer add up to the text.
 */
function whole(text: string): Read {
  const blocks: TokensList = Lexer.lex(text, { gfm: true });
  return { text, blocks, fixed: Object.keys(blocks.links).length === 0 && !text.includes('\r') };
}

/** TEXT, which goes on from LAST, read from the last block but two. None where a block before that can read otherwise now. */
function grown(last: Read, text: string): Read | undefined {
  const from = last.blocks.flatMap((block, i) => (block.type === 'space' ? [] : [i])).at(-3) ?? 0;
  const kept = last.blocks.slice(0, from);
  if (kept.some((block) => block.type !== 'code' && block.type !== 'html' && OPENS.test(block.raw))) return undefined;
  const rest = whole(text.slice(kept.reduce((length, block) => length + block.raw.length, 0)));
  return rest.fixed ? { text, blocks: [...kept, ...rest.blocks], fixed: true } : undefined;
}
