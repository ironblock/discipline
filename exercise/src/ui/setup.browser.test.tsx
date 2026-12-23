import { act } from 'react';
import { createRoot } from 'react-dom/client';
import type { Root } from 'react-dom/client';
import { afterEach, expect, test } from 'vitest';
import { userEvent } from 'vitest/browser';

import { nativeShell } from '../drive/shell.ts';
import type { Entered, Models, Shell, Tried } from '../drive/shell.ts';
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

/** The page at the first launch, on a stand-in for the shell whose server lists two models, and what it starts. OVER is another answer of the shell's. */
async function mount(listModels: Shell['listModels'], over: Partial<Shell> = {}): Promise<Entered[]> {
  const started: Entered[] = [];
  const shell: Shell = {
    ...nativeShell({}),
    kept: async () => ({ folder: null, endpoint: null, model: null, contextWindow: null, effort: null, keyFor: null, servers: null, back: false, instead: null }),
    chooseFolder: async () => '~/projects/my-app',
    listModels,
    start: async (entered) => (started.push(entered), true),
    ...over,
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

/** The page on what is kept, with a block of MCP servers in its field, and each try of them for the test to answer. */
async function withServers(block: string): Promise<{ started: Entered[]; field: HTMLTextAreaElement; tries: { of: string | null; answer: (said: Tried) => void }[] }> {
  const tries: { of: string | null; answer: (said: Tried) => void }[] = [];
  const started = await mount(async () => LISTED, {
    kept: async () => ({ folder: '~/projects/my-app', endpoint: 'http://localhost:8000/v1', model: 'my-model', contextWindow: null, effort: null, keyFor: null, servers: null, back: false, instead: null }),
    tryServers: (of) => new Promise((resolve) => tries.push({ of, answer: resolve })),
  });
  await expect.poll(() => document.querySelector('select[name="model"]')).not.toBeNull();
  const field = document.querySelector<HTMLTextAreaElement>('#ex-setup-servers')!;
  await userEvent.fill(field, block);
  return { started, field, tries };
}
const press = (name: string) => userEvent.click([...document.querySelectorAll('button')].find((button) => button.textContent === name)!);
const STARTS: Tried = { ok: true, servers: [{ name: 'notes', tools: ['mcp__notes__find'], tools_tokens: 412 }] };

test('two tries of the MCP servers never run at once, and a second one of the same servers is the first', async () => {
  const block = (name: string) => `{"${name}": {"command": "${name}-mcp"}}`;
  const { started, field, tries } = await withServers(block('notes'));
  await press('Try the servers');
  await press('Try the servers');
  await press('Start session');
  // One of another block waits until the first is over. It is never made when its block has gone by then.
  for (const name of ['web', 'wiki']) {
    await userEvent.fill(field, block(name));
    await press('Try the servers');
  }
  await expect.poll(() => document.querySelector('#ex-setup-tried')?.textContent).toContain('Starting each server once…');
  expect(tries.map(({ of }) => of)).toEqual([block('notes')]);
  await act(async () => tries[0]!.answer(STARTS));
  await expect.poll(() => tries.map(({ of }) => of)).toEqual([block('notes'), block('wiki')]);
  // The first was of a block that is not there any more, so nothing is started with it.
  expect(started).toEqual([]);
  await press('Start session');
  await act(async () => tries[1]!.answer(STARTS));
  await expect.poll(() => started.length).toBe(1);
  expect(tries.length).toBe(2);
});

test('the place where a block of MCP servers stops being JSON is in view', async () => {
  const servers = Array.from({ length: 20 }, (_, at) => `  "server-${at}": {\n    "command": "npx",\n    "args": ["-y", "server-${at}-mcp"]${at === 9 ? ',' : ''}\n  }`);
  const block = `{\n${servers.join(',\n')}\n}`;
  const at = block.indexOf('}', block.indexOf('server-9-mcp'));
  const { field, tries } = await withServers(block);
  for (const from of [0, field.scrollHeight]) {
    field.scrollTop = from;
    await press('Try the servers');
    await act(async () => tries.at(-1)!.answer({ ok: false, error: 'The text is no JSON.', at }));
    await expect.poll(focused).toBe('ex-setup-servers');
    expect(field.selectionStart).toBe(at);
    // No line of it wraps, so each is as high as the others.
    const lines = (text: string) => text.split('\n').length;
    const high = field.scrollHeight / lines(block);
    const top = (lines(block.slice(0, at)) - 1) * high - field.scrollTop;
    expect(top).toBeGreaterThan(-high);
    expect(top).toBeLessThan(field.clientHeight);
    // The same text is tried again.
    await act(async () => field.blur());
  }
});
