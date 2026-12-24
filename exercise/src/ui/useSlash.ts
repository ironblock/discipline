import { useRef } from 'react';

import type { SlashCommands } from '../drive/transport.ts';
import { asMessage } from './completion.ts';
import type { Found } from './completion.ts';
import { commandIn, filledIn, foundCommands, isBuiltIn, takesWords } from './slash.ts';
import { within } from './within.ts';

/** How long a message waits to learn whether it is a command: one that a reload kept in the box, whose files are not read yet. */
const READS_WITHIN_MS = 1_000;

/** What Enter does with a text that names a command, or that a command put in the box. */
export interface Meant {
  readonly does: 'sends' | 'refills' | 'pins' | 'undoes' | 'puts';
  readonly name: string;
}

/**
 * What the slash commands of the box do (`slash.ts`). READ answers a person's own, read from their files each time; PUT
 * puts a text in the box; REFILL does what the refill button does; PIN pins the words after its name; UNDO takes the last
 * turn back; REFUSE says why nothing was done. Without READ, `/` is a letter like any other.
 */
export function useSlash({ read, put, refill, pin, undo, refuse }: {
  readonly read: ((signal?: AbortSignal) => Promise<SlashCommands | undefined>) | undefined;
  readonly put: (text: string) => void;
  readonly refill: () => void;
  readonly pin: (text: string) => void;
  readonly undo: () => void;
  readonly refuse: (why: string) => void;
}) {
  /** What the files said when they were last read. */
  const held = useRef<SlashCommands | undefined>(undefined);
  /** The text last put in the box, the command it is from, and when. */
  const given = useRef({ text: '', name: '', at: 0 });

  /** What TEXT, the whole of the box, does when it names a command. */
  const meant = (text: string): (() => void) | undefined => {
    const named = commandIn(text, held.current?.commands ?? []);
    if (!named) return undefined;
    const { command, words } = named;
    if (command === 'refill') return words === '' ? refill : () => refuse('/refill takes no words after it');
    if (command === 'undo') return words === '' ? undo : () => refuse('/undo takes no words after it');
    if (command === 'pin') return words === '' ? () => refuse('/pin needs what to pin after it') : () => pin(words);
    const { name, text: written } = command;
    // With the line breaks that a text field has, whatever the file's are.
    const filled = filledIn(written, words).replace(/\r\n?/g, '\n');
    return () => {
      // What a file says is text, and never a command of the box's.
      given.current = { text: asMessage(filled), name, at: performance.now() };
      put(given.current.text);
    };
  };

  return {
    /** The commands like TYPED: the files are read as the list opens, and each letter narrows what they said. */
    find: async (typed: string, signal: AbortSignal): Promise<Found | undefined> => {
      if (typed === '' || held.current === undefined) {
        const now = await read?.(signal);
        if (!now) return undefined;
        held.current = now;
      }
      return foundCommands(held.current, typed);
    },
    /** The list's choice NAME is taken: one that has a place for words waits for them, after its name. */
    take: (name: string) => {
      const own = held.current?.commands.find((command) => `/${command.name}` === name && !isBuiltIn(command.name));
      if (name === '/pin' || (own && takesWords(own.text))) return put(`${name} `);
      meant(name)?.();
    },
    /** What the message TEXT does in place of being sent, when it names a command. */
    meaning: async (text: string): Promise<(() => void) | undefined> => {
      if (!read || !text.startsWith('/')) return undefined;
      if (held.current === undefined && meant(text) === undefined) held.current = await within(READS_WITHIN_MS, new AbortController(), read);
      return meant(text);
    },
    /** Whether TEXT, the whole of the box, is a command's text that was put there less than MS ago: nobody has read it yet. */
    justPut: (text: string, ms: number): boolean => text === given.current.text && performance.now() - given.current.at < ms,
    /** What Enter does with TEXT, when it names a command, or is one's text and not yet sent. */
    onEnter: (text: string): Meant | undefined => {
      if (!read || text === '') return undefined;
      if (text === given.current.text) return { does: 'sends', name: given.current.name };
      const named = text.startsWith('/') ? commandIn(text, held.current?.commands ?? []) : undefined;
      if (!named) return undefined;
      if (named.command === 'refill') return { does: 'refills', name: 'refill' };
      if (named.command === 'undo') return { does: 'undoes', name: 'undo' };
      return named.command === 'pin' ? { does: 'pins', name: 'pin' } : { does: 'puts', name: named.command.name };
    },
  };
}
