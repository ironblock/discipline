import type { SlashCommand, SlashCommands } from '../drive/transport.ts';
import type { Choice, Found } from './completion.ts';

/**
 * The slash commands of the ask box: those that are built in, and a person's own, whose text is put in the box. A text
 * is filled in as `OpenCode` 2 fills it in, whose files these are (`diet/src/drive/slash.rs`), so that a file does the
 * same in both.
 */

/**
 * The commands that are built in, and what each does. The page's own menu has no part in them: a new session and the settings
 * are the app's. The first one waits for more words, so that a `/` and Enter alone change nothing. A rebuild cannot be taken
 * back, and comes last.
 */
const BUILT_IN = {
  pin: 'and a fact, for the model to keep',
  undo: 'takes back your last message, and what the model did after it',
  refill: 'makes room: the model goes on from notes on the older messages',
} as const;

export type BuiltIn = keyof typeof BUILT_IN;

/** Whether NAME is a command that is built in. */
export const isBuiltIn = (name: string): name is BuiltIn => Object.hasOwn(BUILT_IN, name);

/** Where the words typed after a command's name go. */
const PLACE = /\$ARGUMENTS|\$([1-9])(?!\d)/g;

/** Whether TEXT has a place for words typed after its command's name. */
export function takesWords(text: string): boolean {
  return text.search(PLACE) !== -1;
}

/**
 * TEXT with WORDS in it. `$ARGUMENTS` is all of them, and `$1` to `$9` are one each, where quotes hold several words
 * together. The last of these takes the rest too. With no place for them, the words stand after the text.
 */
export function filledIn(text: string, words: string): string {
  if (!takesWords(text)) return words === '' ? text : `${text}\n\n${words}`.trim();
  const each = (words.match(/"[^"]*"|'[^']*'|[^\s"']+/g) ?? []).map((word) => word.replace(/^["']|["']$/g, ''));
  const last = Math.max(0, ...Array.from(text.matchAll(PLACE), ([, place]) => Number(place ?? 0)));
  return text
    .replace(PLACE, (_, place?: string) => {
      if (place === undefined) return words;
      const from = Number(place) - 1;
      return each.slice(from, Number(place) === last ? undefined : from + 1).join(' ');
    })
    .trim();
}

/** The command that TEXT, the whole of a box, names, and the words after its name. A name may hold spaces: the longest is meant. */
export function commandIn(text: string, commands: readonly SlashCommand[]): { readonly command: SlashCommand | BuiltIn; readonly words: string } | undefined {
  const named = (name: string) => text.startsWith(`/${name}`) && /^(\s|$)/.test(text.slice(name.length + 1));
  const words = (name: string) => text.slice(name.length + 1).trim();
  const builtIn = Object.keys(BUILT_IN).filter(isBuiltIn).find(named);
  if (builtIn) return { command: builtIn, words: words(builtIn) };
  const [command] = commands.filter(({ name }) => named(name)).sort((a, b) => b.name.length - a.name.length);
  return command && { command, words: words(command.name) };
}

/** How well NAME is like TYPED, its letters in their order: less is better, and nothing is no match. */
function like(name: string, typed: string): number | undefined {
  if (name === typed) return 0;
  if (name.startsWith(typed)) return 1;
  if (name.includes(typed)) return 2;
  let at = 0;
  for (const letter of name) if (letter === typed[at]) at += 1;
  return at === typed.length ? 3 : undefined;
}

/** How many of the files that were left out have a line of their own under the list. */
const LEFT_OUT_SHOWN = 5;

/**
 * The commands like TYPED as the list shows them, and the files that did not read. A built-in one comes after a person's
 * own that is as like: it changes the session at once, and theirs only put a text in the box.
 */
export function foundCommands({ commands, left_out }: SlashCommands, typed: string): Found {
  const own = commands.filter(({ name }) => !isBuiltIn(name));
  const choices = own.map(({ name, description, from }): Choice => {
    // Whose it is comes first, where no description hides it.
    const about = [from === 'project' ? 'from the project' : undefined, description].filter((part) => part !== undefined).join(' · ');
    return { name: `/${name}`, ...(about === '' ? {} : { about }) };
  });
  return {
    label: 'commands',
    choices: [...choices, ...Object.entries(BUILT_IN).map(([name, about]): Choice => ({ name: `/${name}`, about }))]
      .map((choice) => ({ choice, rank: like(choice.name.slice(1).toLowerCase(), typed.toLowerCase()) }))
      .filter(({ rank }) => rank !== undefined)
      .sort((a, b) => (a.rank ?? 0) - (b.rank ?? 0))
      .map(({ choice }) => choice),
    none: 'no command is like that',
    beside: [
      ...left_out.slice(0, LEFT_OUT_SHOWN).map(({ file, reason }) => `${file} is left out: ${reason}`),
      ...(left_out.length > LEFT_OUT_SHOWN ? [`and ${left_out.length - LEFT_OUT_SHOWN} more are left out`] : []),
      ...commands.filter(({ name }) => isBuiltIn(name)).map(({ name }) => `a file for /${name} is left out: that command is built in`),
    ],
    keys: 'enter takes the command · esc closes the list',
  };
}
