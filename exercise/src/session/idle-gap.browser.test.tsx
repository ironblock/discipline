import { act } from 'react';
import type { ReactNode } from 'react';
import { createRoot } from 'react-dom/client';
import type { Root } from 'react-dom/client';
import { afterEach, expect, test, vi } from 'vitest';
import { page, userEvent } from 'vitest/browser';

import type { LogLine } from '../drive/log.ts';
import { Composer } from '../ui/Composer.tsx';
import { detailed } from '../ui/detailed.tsx';
import { PHASES } from '../ui/phases.ts';
import { fold } from './fold.ts';
import type { Session } from './fold.ts';
import { useIdleGap } from './useIdleGap.ts';
import type { IdleGapCarrier } from './useIdleGap.ts';

let root: Root | undefined;
afterEach(() => {
  vi.restoreAllMocks();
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

/**
 * The gap that an ask carries from the box of a page, drawn as ON draws it. A turn has settled at second 1, and side calls
 * run still. The person comes to the box at second 3. At second 5 their words are there, as WRITES puts them. At second 8
 * they press Enter, and it is held. The ask goes at second 11.
 */
async function gapFrom(on: (node: ReactNode) => ReactNode, writes: (words: string) => Promise<void>) {
  sessionStorage.clear();
  let now = 1_000;
  vi.spyOn(performance, 'now').mockImplementation(() => now);
  let carrier: IdleGapCarrier | undefined;
  const session: Session = { ...fold(LINES.slice(0, 7)), state: 'capture' };
  function Page() {
    carrier = useIdleGap(session);
    return <Composer state={session.state} phase="spec" phases={PHASES} dispatch={async () => ({ ok: true })} />;
  }
  const host = document.createElement('div');
  document.body.append(host);
  root = createRoot(host);
  await act(async () => root!.render(on(<Page />)));
  now = 3_000;
  await userEvent.click(page.getByLabelText('your ask'));
  now = 5_000;
  await writes('go on');
  await expect.poll(() => document.querySelector('textarea')?.value).toBe('go on');
  now = 8_000;
  await userEvent.keyboard('{Enter}');
  now = 11_000;
  return carrier!.carry('ask');
}

for (const [name, on] of [
  ['the plain page', (node: ReactNode) => node],
  ['the page with the details', detailed],
] as const) {
  const MEASURED = { notice: 2_000, read: 2_000, compose: 3_000, away: 0, blocked: 3_000 };

  test(`on ${name}, the time from the first letter in the box is writing, until an Enter is held`, async () => {
    expect(await gapFrom(on, (words) => userEvent.keyboard(words))).toMatchObject(MEASURED);
  });

  test(`and on ${name}, from words that come without a key, as a paste from the menu does`, async () => {
    expect(await gapFrom(on, (words) => userEvent.fill(page.getByLabelText('your ask'), words))).toMatchObject(MEASURED);
  });
}
