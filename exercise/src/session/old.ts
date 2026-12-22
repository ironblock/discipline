import type { LogLine } from '../drive/log.ts';
import { fold } from './fold.ts';
import type { Session } from './fold.ts';

/** An old session, as its log leaves it. */
export interface OldSession {
  readonly session: Session;
  /** Its log ends in the middle of something: the program stopped there, and never said that the session was over. */
  readonly cut: boolean;
}

/**
 * An old session from the bytes of its LOG, folded once, whole: the log of a long one is hundreds of thousands of lines,
 * and it says nothing new. A session whose program was stopped may end in half a line, which is not one of them.
 *
 * It is over, whatever its log came to say, so nothing in it is drawn as if it waited for something.
 */
export function oldSession(log: ArrayBuffer): OldSession {
  const lines = new TextDecoder().decode(log).split('\n').flatMap(lineOf);
  const session = fold(lines, { over: true });
  if (session.eras.length === 0) throw new Error('The log of this session does not begin as a log does, so it cannot be shown.');
  return { session: { ...session, state: 'ended' }, cut: session.state !== 'ended' && session.state !== 'awaiting' };
}

function lineOf(text: string): readonly LogLine[] {
  try {
    return [JSON.parse(text) as LogLine];
  } catch {
    return [];
  }
}
