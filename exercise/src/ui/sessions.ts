import type { KeptSession } from '../drive/shell.ts';

/**
 * What the list of the kept sessions says of each (`Sessions.tsx`), and which of them the words that a person types
 * leave in it. Pure, so that a date is a case in a test.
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
  const turns = session.turns === 1 ? '1 turn' : `${session.turns} turns`;
  return [...(project !== undefined ? [project] : []), when(session.began, now), session.model, turns];
}

/** Whether every word in FIND stands somewhere in what the list says of SESSION. */
export function holds(session: KeptSession, find: string, now: number): boolean {
  const said = [session.ask ?? '', ...factsOf(session, now)].join(' ').toLowerCase();
  return find.toLowerCase().split(/\s+/).every((word) => said.includes(word));
}
