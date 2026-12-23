import { useRef, useState } from 'react';

import { sentenceOf } from '../drive/shell.ts';
import type { Shell } from '../drive/shell.ts';

/** What Go on does, after its name. */
export const GO_ON = 'starts a new session from where the old one stopped, with the server and the model in Settings. It ends the session that is running.';

/**
 * Go on with an old session: whether that start is under way, and what asks the shell for it, one at a time. Once a
 * session starts, the window goes on to it. What the shell answers instead goes to SAY, and the page is there to try
 * again. A button is marked while it waits, not disabled, since a disabled one loses the keyboard's focus.
 */
export function useGoOn(shell: Shell, say: (why: string | undefined) => void): { readonly starting: boolean; readonly goOn: (id: string | null) => void } {
  const under = useRef(false);
  const [starting, setStarting] = useState(false);
  const wait = (waiting: boolean) => setStarting((under.current = waiting));
  const goOn = (id: string | null) => {
    if (under.current) return;
    wait(true);
    say(undefined);
    shell.goOn(id).then(
      // Not started, the person kept the turn that runs.
      (started) => (started ? undefined : wait(false)),
      (why: unknown) => {
        wait(false);
        say(sentenceOf(why));
      },
    );
  };
  return { starting, goOn };
}
