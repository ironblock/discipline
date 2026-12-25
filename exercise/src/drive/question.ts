/**
 * What a call asks that waits for the person's yes (`Prompt`): in the words of a heading, and what it is about. The page
 * says it over the box (`ui/Approval.tsx`), and the native shell in a notification (`notices.ts`).
 */

import { objectOf } from '../session/fold.ts';
import type { Prompt } from './transport.ts';

export interface Asked {
  readonly title: string;
  /** The same as a thing that waits, for a screen reader and a notification. */
  readonly label: string;
  /** The command, the path of the file, or the tool. */
  readonly about: string;
  readonly args: Readonly<Record<string, unknown>>;
}

export function askedOf(prompt: Prompt): Asked {
  const args = objectOf(prompt.arguments);
  const text = (...keys: readonly string[]) => keys.map((key) => args[key]).find((value) => typeof value === 'string') ?? prompt.arguments;
  if (prompt.server !== undefined) return { title: `Use this tool of ${prompt.server}?`, label: `a tool of ${prompt.server} waits for you`, about: prompt.title ?? prompt.name, args };
  if (prompt.name === 'bash') return { title: 'Run this command?', label: 'a command waits for you', about: text('command'), args };
  const there = prompt.name === 'edit' || prompt.replaces !== undefined;
  return { title: there ? 'Change this file?' : 'Make this file?', label: `a ${there ? 'change to a' : 'new'} file waits for you`, about: text('file_path', 'path'), args };
}
