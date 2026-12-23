import { act } from 'react';
import { createRoot } from 'react-dom/client';
import type { Root } from 'react-dom/client';
import { afterEach, expect, test } from 'vitest';
import { userEvent } from 'vitest/browser';

import { nativeShell } from '../drive/shell.ts';
import type { Entered, Models, Shell } from '../drive/shell.ts';
import { ShellPages } from './ShellPages.tsx';

/**
 * The setup page with the browser's own keys and focus: a person can go from the first launch to a session without a
 * pointer, and the focus is where the next thing to do is.
 */

let root: Root | undefined;
afterEach(() => {
  act(() => root?.unmount());
  root = undefined;
  document.body.replaceChildren();
});

/** The page at the first launch, on a stand-in for the shell whose server lists two models, and what it starts. */
async function mount(listModels: Shell['listModels']): Promise<Entered[]> {
  const started: Entered[] = [];
  const shell: Shell = {
    ...nativeShell({}),
    kept: async () => ({ folder: null, endpoint: null, model: null, contextWindow: null, effort: null, keyFor: null, servers: null, back: false, instead: null }),
    chooseFolder: async () => '~/projects/my-app',
    listModels,
    start: async (entered) => (started.push(entered), true),
  };
  const host = document.createElement('div');
  document.body.append(host);
  root = createRoot(host);
  await act(async () => root!.render(<ShellPages page={{ kind: 'setup' }} shell={shell} />));
  return started;
}

const LISTED: Models = {
  ok: true,
  models: [
    { id: 'my-model', context: 131_072, session: 131_072 },
    { id: 'my-other-model', context: null, session: 128_000 },
  ],
};
/** What has the focus, by its id or its words. */
const focused = () => document.activeElement?.id || document.activeElement?.textContent;

test('the keyboard alone goes from the first launch to a session', async () => {
  const asked: unknown[] = [];
  const started = await mount(async (...ask) => (asked.push(ask), LISTED));
  await expect.poll(focused).toBe('Choose…');
  await userEvent.keyboard('{Enter}');
  await expect.poll(() => document.querySelector('#ex-setup-folder')?.textContent).toBe('~/projects/my-app');
  await userEvent.keyboard('{Tab}');
  expect(focused()).toBe('ex-setup-endpoint');
  await userEvent.keyboard('http://localhost:8000/v1{Tab}');
  expect(focused()).toBe('ex-setup-key');
  // Enter asks the server for its models rather than start without one, and the model is the next thing to choose.
  await userEvent.keyboard('a-key{Enter}');
  await expect.poll(focused).toBe('ex-setup-model');
  expect(asked).toEqual([['http://localhost:8000/v1', 'a-key']]);
  expect(started).toEqual([]);
  await userEvent.selectOptions(document.activeElement as HTMLSelectElement, 'my-model');
  await userEvent.keyboard('{Tab}');
  expect(focused()).toBe('ex-setup-effort');
  await userEvent.keyboard('{Tab}');
  expect(focused()).toBe('ex-setup-context');
  expect((document.activeElement as HTMLInputElement).value).toBe('131072');
  await userEvent.keyboard('{Enter}');
  await expect.poll(() => started).toEqual([{ endpoint: 'http://localhost:8000/v1', key: 'a-key', model: 'my-model', contextWindow: '', effort: '', servers: '' }]);
});

test('a list that comes while the person is elsewhere does not take the focus', async () => {
  let answer: ((said: Models) => void) | undefined;
  await mount(() => new Promise((resolve) => (answer = resolve)));
  await expect.poll(focused).toBe('Choose…');
  await userEvent.keyboard('{Tab}http://localhost:8000/v1{Enter}{Tab}');
  expect(focused()).toBe('ex-setup-key');
  await act(async () => answer!(LISTED));
  await expect.poll(() => document.querySelector('select[name="model"]')).not.toBeNull();
  expect(focused()).toBe('ex-setup-key');
});
