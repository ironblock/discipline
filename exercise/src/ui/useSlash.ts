import { useRef } from 'react';

import type { SlashCommands } from '../drive/transport.ts';
import type { Found } from './completion.ts';
import { commandIn, filledIn, foundCommands, REFILL, takesWords } from './slash.ts';

const NONE: SlashCommands = { commands: [], left_out: [] };

/**
 * What the slash commands of the box do (`slash.ts`). READ answers a person's own, read from their files each time; PUT
 * puts a text in the box; REFILL does what the refill button does; REFUSE says why nothing was done. Without READ, `/`
 * is a letter like any other.
 */
export function useSlash({ read, put, refill, refuse }: {
  readonly read: (() => Promise<SlashCommands | undefined>) | undefined;
  readonly put: (text: string) => void;
  readonly refill: () => void;
  readonly refuse: (why: string) => void;
}) {
  /** What the files said when they were last read. */
  const held = useRef(NONE);
  /** The text last put in the box, and the command it is from. */
  const given = useRef({ text: '', name: '' });

  /** What TEXT, the whole of the box, does when it names a command. */
  const meant = (text: string): (() => void) | undefined => {
    const named = commandIn(text, held.current.commands);
    if (named?.command === REFILL) return named.words === '' ? refill : () => refuse(`/${REFILL} takes no words after it`);
    if (!named) return undefined;
    const { name, text: written } = named.command;
    const filled = filledIn(written, named.words);
    return () => {
      // What a file says is text, and never a command: a sign at its start stands after a space.
      given.current = { text: /^[!/]/.test(filled) ? ` ${filled}` : filled, name };
      put(given.current.text);
    };
  };

  return {
    /** The commands like TYPED: the files are read as the list opens, and each letter narrows what they said. */
    find: async (typed: string): Promise<Found | undefined> => {
      if (typed === '') {
        const now = await read?.();
        if (!now) return undefined;
        held.current = now;
      }
      return foundCommands(held.current, typed);
    },
    /** The list's choice NAME is taken: one that has a place for words waits for them, after its name. */
    take: (name: string) => {
      const own = held.current.commands.find((command) => `/${command.name}` === name);
      if (own && name !== `/${REFILL}` && takesWords(own.text)) return put(`${name} `);
      meant(name)?.();
    },
    /** What the message TEXT does in place of being sent, when it names a command as the files stand now. */
    meaning: async (text: string): Promise<(() => void) | undefined> => {
      if (!read || !text.startsWith('/')) return undefined;
      held.current = (await read()) ?? NONE;
      return meant(text);
    },
    /** What the state line says of TEXT, when it names a command, or is one's text and not yet sent. */
    says: (text: string): string | undefined => {
      if (!read || text === '') return undefined;
      const lines = text.split('\n').length;
      if (text === given.current.text) return `${lines === 1 ? '1 line' : `${lines} lines`} from /${given.current.name} · enter sends`;
      const named = text.startsWith('/') ? commandIn(text, held.current.commands) : undefined;
      return named && (named.command === REFILL ? 'enter refills' : `enter puts the text of /${named.command.name} in the box`);
    },
  };
}
