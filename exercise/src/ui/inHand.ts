/**
 * What the operator said from this page while a turn ran, until the log says what became of it (log v53): a message that
 * comes back unsent goes into the box of the page it was sent from, or taken back on, and into no other. Kept in the
 * tab's session storage, as the draft is, so a reload meanwhile loses nothing.
 */

import { asMessage } from './completion.ts';

const KEY = 'exercise.composer.in-hand';

/** For a page with no session storage: as long as the page. */
let page: Readonly<Record<string, string>> = {};

function held(): Readonly<Record<string, string>> {
  try {
    return JSON.parse(sessionStorage.getItem(KEY) ?? '{}') as Record<string, string>;
  } catch {
    return page;
  }
}

function keep(next: Readonly<Record<string, string>>): void {
  page = next;
  try {
    sessionStorage.setItem(KEY, JSON.stringify(next));
  } catch {
    // No session storage here: `page` holds it.
  }
}

/** TEXT, said on the `steer` line STEER, comes back to this page if it is not sent. */
export function hold(steer: number, text: string): void {
  keep({ ...held(), [steer]: text });
}

/** Whether TEXT, said on the `steer` line STEER, comes back to this page: true once. The text is checked too, as another session's lines have the same numbers. */
export function letGo(steer: number, text: string): boolean {
  const { [steer]: mine, ...rest } = held();
  if (mine !== text) return false;
  keep(rest);
  return true;
}

const GIVEN = 'exercise.composer.given-back';

/** For a page with no session storage: as long as the page. */
let given = '';

/**
 * Whether what the session this one goes on from gave back (log v55), on the line LINE of the session that opened at
 * OPENED, goes into this page's box: true once, so a reload does not put it there again beside the draft that holds it.
 */
export function takeGiven(opened: number, line: number): boolean {
  let last = given;
  try {
    last = sessionStorage.getItem(GIVEN) ?? '';
  } catch {
    // No session storage here: `given` holds it.
  }
  const [session, taken] = last.split(':');
  if (session === String(opened) && Number(taken) >= line) return false;
  given = `${opened}:${line}`;
  try {
    sessionStorage.setItem(GIVEN, given);
  } catch {
    // The same.
  }
  return true;
}

/** TEXT as it may stand in the box: as it was written, or as the box holds it at its start. */
const written = (text: string): readonly string[] => [text, asMessage(text)];

/**
 * Whether DRAFT holds TEXT already, as whole lines of its own. A draft outlives the page, so what an earlier session gave
 * back can stand in the box from the last time that it was gone on with.
 */
export function inBox(draft: string, text: string): boolean {
  return written(text).some((lines) => `\n${draft}\n`.includes(`\n${lines}\n`));
}

/** What DRAFT holds under the messages at its head that were GIVEN back. */
function underGiven(draft: string, given: readonly string[]): string {
  const messages = given.filter((text) => text.trim() !== '').flatMap(written);
  const under = (text: string): string => {
    const first = messages.find((lines) => `${text}\n`.startsWith(`${lines}\n`));
    return first === undefined ? text : under(text.slice(first.length).replace(/^\n+/, ''));
  };
  return under(draft);
}

/** Whether DRAFT begins with a message that was GIVEN back, and holds something else under it. */
export function headedByGiven(draft: string, given: readonly string[]): boolean {
  const rest = underGiven(draft, given);
  return rest !== draft && rest.trim() !== '';
}

/** Whether DRAFT is what was GIVEN back, and nothing else. */
export function allGiven(draft: string, given: readonly string[]): boolean {
  return draft.trim() !== '' && underGiven(draft, given).trim() === '';
}
