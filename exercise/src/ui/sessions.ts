import type { KeptSession } from '../drive/shell.ts';
import type { Session } from '../session/fold.ts';

/**
 * What the list of the kept sessions says of each (`Sessions.tsx`), which of them the words that a person types leave in
 * it, and what a session says of the one that it goes on from. Pure, so that a date is a case in a test.
 */

const DAY_MS = 24 * 60 * 60 * 1000;

/** When a session began, as a person says it: the day by its name while that says which, and then by its date. */
export function when(began: number, now: number): string {
  const [then, today] = [new Date(began), new Date(now)];
  const at = `at ${then.toLocaleTimeString('en-US', { hour: 'numeric', minute: '2-digit' })}`;
  // Whole days between the two midnights, rounded, since a day on which the clocks change is an hour longer or shorter.
  const days = Math.round((midnight(today) - midnight(then)) / DAY_MS);
  if (days <= 0) return `today ${at}`;
  if (days === 1) return `yesterday ${at}`;
  if (days < 7) return `${then.toLocaleDateString('en-US', { weekday: 'long' })} ${at}`;
  const year = then.getFullYear() === today.getFullYear() ? {} : { year: 'numeric' as const };
  return `${then.toLocaleDateString('en-US', { month: 'long', day: 'numeric', ...year })} ${at}`;
}

const midnight = (day: Date) => new Date(day.getFullYear(), day.getMonth(), day.getDate()).getTime();

/** The name of a project: its folder's own. None when the log names no folder. */
export function projectOf(folder: string | null): string | undefined {
  return folder?.split('/').findLast((part) => part !== '');
}

/** What stands under a session's first words, in order. */
export function factsOf(session: KeptSession, now: number): readonly string[] {
  const project = projectOf(session.folder);
  return [...(project !== undefined ? [project] : []), when(session.began, now), session.model, count(session.turns)];
}

const count = (turns: number) => (turns === 1 ? '1 turn' : `${turns} turns`);

/** What a session says that goes on from the one FROM: where it began, what the model has of it, and what this page shows. */
export function goesOnFrom({ opened, turns, notesAlone }: NonNullable<Session['goesOnFrom']>, now: number): string {
  const began = `This session goes on from an earlier one, which began ${when(opened, now)}`;
  // One that was stopped in its first turn left nothing with the model.
  if (turns === 0) return `${began}. This page shows what came after it.`;
  return `${began} and had ${count(turns)}. The model has ${notesAlone ? 'its notes of that' : 'what was said there'}. This page shows what came after it.`;
}

/** Whether every word in FIND stands somewhere in what the list says of SESSION. */
export function holds(session: KeptSession, find: string, now: number): boolean {
  const said = [session.ask ?? '', ...factsOf(session, now)].join(' ').toLowerCase();
  return find.toLowerCase().split(/\s+/).every((word) => said.includes(word));
}
