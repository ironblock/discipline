import { useEffect, useMemo, useRef, useState } from 'react';

import type { LogLine } from '../drive/log.ts';
import type { DriveTransport } from '../drive/transport.ts';
import { folding } from './fold.ts';
import type { Session } from './fold.ts';

/** A fold that takes longer than this leaves the page free for as long as it took, before the next one. */
const LONG_FOLD_MS = 8;

/**
 * Subscribe to a transport's log and fold it, once for all the lines that come together. A long session's log is a
 * hundred thousand lines. All of them come at once when its page is loaded again, and while the model writes, one comes
 * every few milliseconds, which is less than a fold of them all takes (`folding`).
 */
export function useSession(transport: DriveTransport): Session {
  const [events, setEvents] = useState<readonly LogLine[]>([]);
  const [foldLog] = useState(folding);
  const took = useRef(0);
  useEffect(() => {
    const seen: LogLine[] = [];
    setEvents([]);
    let gone = false;
    let due = false;
    const draw = () => {
      due = false;
      if (!gone) setEvents([...seen]);
    };
    const unsubscribe = transport.subscribe((line) => {
      // A session's first line after another's: the drive restarted, and this is a new session.
      if (line.seq === 0) seen.length = 0;
      seen.push(line);
      if (due) return;
      due = true;
      if (took.current < LONG_FOLD_MS) queueMicrotask(draw);
      else setTimeout(draw, took.current);
    });
    return () => {
      gone = true;
      unsubscribe();
    };
  }, [transport]);
  return useMemo(() => {
    const from = performance.now();
    const session = foldLog(events);
    took.current = performance.now() - from;
    return session;
  }, [events]);
}
