import { act } from 'react';
import { createRoot } from 'react-dom/client';
import type { Root } from 'react-dom/client';
import { afterEach, expect, test } from 'vitest';

import type { LogLine } from '../drive/log.ts';
import type { DriveTransport } from '../drive/transport.ts';
import type { Session } from './fold.ts';
import { useSession } from './useSession.ts';

/** A long session's log as its page meets it when it is loaded again: the whole of it at once, then its tail. */

let root: Root | undefined;
afterEach(() => {
  act(() => root?.unmount());
  root = undefined;
});

const PIECES = 200_000;
const LOG = [
  { kind: 'session.start', seq: 0, t: 0, version: 53, opened: 1, model: 'my-model', head: [] },
  { kind: 'ask', seq: 1, t: 1, turn: 1, text: 'Write a long answer.' },
  { kind: 'request', seq: 2, t: 2, turn: 1, lane: 'trunk' },
  ...Array.from({ length: PIECES }, (_, i) => ({ kind: 'delta', seq: i + 3, t: i + 3, request: 2, text: 'word ' })),
] as unknown as readonly LogLine[];

test('a long log that comes at once is drawn at once, and so is what comes after it', async () => {
  let tell: ((line: LogLine) => void) | undefined;
  const transport: DriveTransport = {
    subscribe: (listener) => {
      tell = listener;
      for (const line of LOG) listener(line);
      return () => {};
    },
    dispatch: async () => ({ ok: true }),
  };
  let session: Session | undefined;
  const Shown = () => ((session = useSession(transport)), null);
  root = createRoot(document.createElement('div'));
  act(() => root!.render(<Shown />));
  await expect.poll(() => session?.events, { timeout: 5_000 }).toBe(LOG.length);
  expect(session?.eras[0]?.nodes.at(-1)).toMatchObject({ kind: 'assistant', text: 'word '.repeat(PIECES) });
  tell!({ kind: 'delta', seq: LOG.length, t: LOG.length, request: 2, text: 'end' } as unknown as LogLine);
  await expect.poll(() => session?.events, { timeout: 5_000 }).toBe(LOG.length + 1);
});
