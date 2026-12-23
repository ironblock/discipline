import { act } from 'react';
import { createRoot } from 'react-dom/client';
import type { Root } from 'react-dom/client';
import { afterEach, expect, test } from 'vitest';

import type { LogLine } from '../drive/log.ts';
import { fold } from './fold.ts';
import type { Session } from './fold.ts';
import { useIdleGap } from './useIdleGap.ts';
import type { IdleGapCarrier } from './useIdleGap.ts';

let root: Root | undefined;
afterEach(() => {
  act(() => root?.unmount());
  root = undefined;
  document.body.replaceChildren();
});

/** Two turns: the second begun with no command of this page's. */
const LINES = [
  { kind: 'session.start', version: 53, opened: 1790000000000, model: 'a-model', head: [{ role: 'system', content: 'you are the trunk' }] },
  { kind: 'ask', turn: 1, text: 'build it' },
  { kind: 'settlement', from: 'awaiting', to: 'turn' },
  { kind: 'request', lane: 'trunk', turn: 1 },
  { kind: 'response', to_request: 3, text: 'Done.' },
  { kind: 'turn.settled', turn: 1, reason: 'final' },
  { kind: 'settlement', from: 'turn', to: 'awaiting' },
  { kind: 'ask', turn: 2, text: 'and test it' },
  { kind: 'settlement', from: 'awaiting', to: 'turn' },
].map((line, seq) => ({ ...line, seq, t: seq })) as unknown as LogLine[];

/** The gap an ask would carry, on a page drawn after each count of LINES in DRAWN and no other. */
async function gapOver(drawn: readonly number[]) {
  let carrier: IdleGapCarrier | undefined;
  function Page({ session }: { readonly session: Session }) {
    carrier = useIdleGap(session);
    return null;
  }
  const host = document.createElement('div');
  document.body.append(host);
  root = createRoot(host);
  for (const lines of drawn) await act(async () => root!.render(<Page session={fold(LINES.slice(0, lines))} />));
  return carrier!.carry('ask');
}

test('a settled turn opens its gap, though the page is drawn before the state says so', async () => {
  expect(await gapOver([5, 7])).toMatchObject({ opened_by: 5, ended_by: 'ask' });
});

test('and when it is drawn between the two lines', async () => {
  expect(await gapOver([5, 6, 7])).toMatchObject({ opened_by: 5, ended_by: 'ask' });
});

test('a turn that this page did not begin ends the gap, however the page is drawn', async () => {
  expect(await gapOver([5, 7, 9])).toBeUndefined();
});

test('and when both turns are in one drawing', async () => {
  expect(await gapOver([5, 9])).toBeUndefined();
});
