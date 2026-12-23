import { useEffect, useMemo, useRef, useState } from 'react';

import type { LogLine } from '../drive/log.ts';
import type { DriveTransport } from '../drive/transport.ts';
import { folding } from './fold.ts';
import type { Session } from './fold.ts';

/** The time from one picture on a screen to the next. A fast model writes several pieces in it, and they are drawn together. */
const FRAME_MS = 16;

/**
 * Subscribe to a transport's log and fold it, once for all the lines that come together. A long session's log is a
 * hundred thousand lines. All of them come at once when its page is loaded again, and while the model writes, one comes
 * every few milliseconds, which is less than a fold of them all takes (`folding`).
 */
export function useSession(transport: DriveTransport): Session {
  const [events, setEvents] = useState<readonly LogLine[]>([]);
  const [foldLog] = useState(folding);
  const took = useRef(0);
  const drawn = useRef(-Infinity);
  useEffect(() => {
    const seen: LogLine[] = [];
    setEvents([]);
    let gone = false;
    let due = false;
    const draw = () => {
      due = false;
      // The drawing comes later. Until then, each line would ask for one more, with a copy of the log.
      drawn.current = performance.now();
      if (!gone) setEvents([...seen]);
    };
    const unsubscribe = transport.subscribe((line) => {
      // A session's first line after another's: the drive restarted, and this is a new session.
      if (line.seq === 0) seen.length = 0;
      seen.push(line);
      if (due) return;
      due = true;
      // A line that comes soon after a drawing leaves the page free for a frame, or for as long as a longer fold took. A
      // timer counts that: a hidden window gets no animation frames, and the shell's notices come from the session.
      const pause = Math.max(FRAME_MS, took.current);
      if (performance.now() - drawn.current < pause) setTimeout(draw, pause);
      else queueMicrotask(draw);
    });
    return () => {
      gone = true;
      unsubscribe();
    };
  }, [transport]);
  // A page with no lines yet does not count as a drawing: what comes first is drawn at once.
  useEffect(() => {
    if (events.length > 0) drawn.current = performance.now();
  }, [events]);
  return useMemo(() => {
    const from = performance.now();
    const session = foldLog(events);
    took.current = performance.now() - from;
    return session;
  }, [events]);
}
