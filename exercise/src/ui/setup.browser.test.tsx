import { act } from 'react';
import { createRoot } from 'react-dom/client';
import type { Root } from 'react-dom/client';
import { afterEach, expect, test } from 'vitest';
import { page, userEvent } from 'vitest/browser';

import { nativeShell } from '../drive/shell.ts';
import type { Entered, Models, RecommendedServer, Shell, Tried } from '../drive/shell.ts';
import { ShellPages } from './ShellPages.tsx';
import { CONFIRM_AFTER_MS } from './typing.ts';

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
    kept: async () => ({ folder: null, endpoint: null, model: null, contextWindow: null, effort: null, askFirst: false, keyFor: null, servers: [], serversUnread: null, back: false, instead: null }),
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
  // The space bar turns the switch on, and off again.
  await userEvent.keyboard('{Tab} ');
  const switched = document.activeElement as HTMLInputElement;
  expect([switched.type, switched.checked]).toEqual(['checkbox', true]);
  await userEvent.keyboard(' {Shift>}{Tab}{/Shift}{Enter}');
  await expect.poll(() => started).toEqual([{ endpoint: 'http://localhost:8000/v1', key: 'a-key', model: 'my-model', contextWindow: '', effort: '', askFirst: false, servers: '', removed: [] }]);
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

/** The page on what is kept, with a block of MCP servers in its field beside those that are KEPT, and each try of them for the test to answer. STOPS has how many tries there were at each stop. */
async function withServers(block: string, kept: readonly string[] = []): Promise<{ started: Entered[]; field: HTMLTextAreaElement; tries: { of: string; answer: (said: Tried) => void }[]; stops: number[] }> {
  const tries: { of: string; answer: (said: Tried) => void }[] = [];
  const stops: number[] = [];
  const started = await mount(async () => LISTED, {
    kept: async () => ({ folder: '~/projects/my-app', endpoint: 'http://localhost:8000/v1', model: 'my-model', contextWindow: null, effort: null, askFirst: false, keyFor: null, servers: kept, serversUnread: null, back: false, instead: null }),
    tryServers: (of) => new Promise((resolve) => tries.push({ of, answer: resolve })),
    stopTrying: async () => void stops.push(tries.length),
  });
  await expect.poll(() => document.querySelector('select[name="model"]')).not.toBeNull();
  const field = document.querySelector<HTMLTextAreaElement>('#ex-setup-servers')!;
  if (kept.length === 0) await userEvent.click(document.querySelector('.ex-setup__more > summary')!);
  if (block !== '') await userEvent.fill(field, block);
  return { started, field, tries, stops };
}
const press = (name: string) => userEvent.click([...document.querySelectorAll('button')].find((button) => button.textContent === name)!);
const STARTS: Tried = { ok: true, servers: [{ name: 'notes', titles: ['Find a note'], tools_tokens: 412 }] };

test('two tries of the MCP servers never run at once, and a second one of the same servers is the first', async () => {
  const block = (name: string) => `{"${name}": {"command": "${name}-mcp"}}`;
  const { started, field, tries, stops } = await withServers(block('notes'));
  await press('Try the servers');
  await press('Try the servers');
  await press('Start session');
  expect(stops).toEqual([]);
  // One of another block stops the first, which could go on for minutes, and waits until it is over. It is never made when its block has gone by then.
  for (const name of ['web', 'wiki']) {
    await userEvent.fill(field, block(name));
    await press('Try the servers');
  }
  await expect.poll(() => document.querySelector('#ex-setup-tried')?.textContent).toMatch(/^Waiting for each server to start\. .* a few minutes\.$/);
  expect(tries.map(({ of }) => of)).toEqual([block('notes')]);
  expect(stops).toEqual([1]);
  await act(async () => tries[0]!.answer(STARTS));
  await expect.poll(() => tries.map(({ of }) => of)).toEqual([block('notes'), block('wiki')]);
  // The first was of a block that is not there any more, so nothing is started with it.
  expect(started).toEqual([]);
  await press('Start session');
  await act(async () => tries[1]!.answer(STARTS));
  await expect.poll(() => started.length).toBe(1);
  expect(tries.length).toBe(2);
});

test('a try of the MCP servers goes on while the person chooses another model, and a session starts with it', async () => {
  const { started, tries, stops } = await withServers('{"notes": {"command": "notes-mcp"}}');
  await press('Try the servers');
  await userEvent.selectOptions(document.querySelector<HTMLSelectElement>('select[name="model"]')!, 'my-other-model');
  await expect.poll(() => document.querySelector<HTMLInputElement>('#ex-setup-context')!.value).toBe('128000');
  const says = () => document.querySelector('#ex-setup-tried')?.textContent;
  expect(says()).toMatch(/^Waiting for each server to start\./);
  expect(stops).toEqual([]);
  // What it says of the room holds for the window before.
  await act(async () => tries[0]!.answer({ ...STARTS, room: 9_000 }));
  await expect.poll(says).toBe('The server starts.notes: 1 tool, about 412 tokensFind a noteIts tools add about 412 tokens to every request.');
  await press('Start session');
  await expect.poll(() => started[0]?.model).toBe('my-other-model');
  expect(tries.length).toBe(1);
});

test('a start that waited for the MCP servers goes no further when the address has changed meanwhile, and the next press starts', async () => {
  const { started, tries, stops } = await withServers('{"notes": {"command": "notes-mcp"}}');
  await press('Start session');
  await expect.poll(() => tries.length).toBe(1);
  await userEvent.fill(document.querySelector('#ex-setup-endpoint')!, 'http://localhost:9999/v1');
  expect(document.querySelector('.ex-shell__go')?.textContent).toBe('Starting…');
  await act(async () => tries[0]!.answer(STARTS));
  await expect.poll(() => document.querySelector('.ex-shell__go')?.textContent).toBe('Start session');
  expect([stops, started]).toEqual([[], []]);
  // That server is asked for its models first, and the MCP servers are tried beside the window that it gives.
  await press('Start session');
  await expect.poll(() => tries.length).toBe(2);
  await act(async () => tries[1]!.answer(STARTS));
  await expect.poll(() => started.map(({ endpoint }) => endpoint)).toEqual(['http://localhost:9999/v1']);
});

test('a person stops waiting for the MCP servers, and the keyboard goes on at the button that began it', async () => {
  const { started, field, tries, stops } = await withServers('');
  const LATE: Tried = { ok: true, servers: [{ name: 'notes', failed: 'It had not listed its tools when you stopped waiting.' }], late: ['notes'] };
  const ways = [
    { began: '.ex-setup__tried button', to: '{Tab}', at: ['Try the servers', 'Try the servers'] },
    { began: '.ex-shell__go', to: '{Shift>}{Tab}{/Shift}', at: ['Starting…', 'Start anyway'] },
  ];
  for (const [i, { began, to, at }] of ways.entries()) {
    await userEvent.fill(field, `{"notes": {"command": "notes-mcp", "args": ["${i}"]}}`);
    document.querySelector<HTMLElement>(began)!.focus();
    await userEvent.keyboard('{Enter}');
    await expect.poll(() => tries.length).toBe(i + 1);
    await userEvent.keyboard(to);
    expect(focused()).toBe('Stop waiting');
    await userEvent.keyboard('{Enter}');
    expect(stops.length).toBe(i + 1);
    // The servers take a moment to end. A press while they do is none.
    await expect.poll(() => document.querySelector('.ex-setup__outcome button')?.textContent).toBe('Stopping…');
    expect(focused()).toBe(at[0]);
    await userEvent.keyboard('{Enter}');
    await act(async () => tries[i]!.answer(LATE));
    await expect.poll(() => document.querySelector('.ex-setup__outcome button')).toBeNull();
    expect(focused()).toBe(at[1]);
    expect(document.querySelector('.ex-setup__servers')?.textContent).toBe('notes: It had not listed its tools when you stopped waiting. A session that you start now leaves it out. Try the servers again to give it more time.');
  }
  expect(started).toEqual([]);
  await userEvent.keyboard('{Enter}');
  await expect.poll(() => started[0]?.without).toEqual(['notes']);
  expect(tries.length).toBe(2);
});

test('a start that stops at an MCP server leaves the focus on its button, and the button in view', async () => {
  // As high as the app's own window.
  await page.viewport(1280, 860);
  const { started, tries } = await withServers('{"notes": {"command": "notes-mcp"}}');
  const start = document.querySelector<HTMLElement>('.ex-shell__go')!;
  window.scrollTo(0, document.documentElement.scrollHeight);
  start.focus({ preventScroll: true });
  await userEvent.keyboard('{Enter}');
  await expect.poll(focused).toBe('Starting…');
  // A press while it waits is none.
  await userEvent.keyboard('{Enter}');
  const said = Array.from({ length: 20 }, (_, i) => `line ${i} of what it wrote`).join('\n');
  await act(async () => tries[0]!.answer({ ok: true, servers: [{ name: 'notes', failed: 'It stopped before it listed its tools.', said }] }));
  await expect.poll(focused).toBe('Start anyway');
  // All twenty lines stand there, and nothing has to be scrolled inside the page.
  const wrote = document.querySelector('.ex-setup__servers pre')!;
  expect(wrote.scrollHeight).toBeLessThanOrEqual(wrote.clientHeight);
  // The browser scrolls by whole pixels.
  await expect.poll(() => Math.floor(start.getBoundingClientRect().bottom) <= window.innerHeight && start.getBoundingClientRect().top >= 0).toBe(true);
  expect(started).toEqual([]);
  // The second of two presses comes while the first one's session starts.
  await userEvent.keyboard('{Enter}{Enter}');
  await expect.poll(() => started.length).toBe(1);
  await new Promise((resolve) => setTimeout(resolve, 100));
  expect([started.length, tries.length]).toEqual([1, 1]);
});

test('someone who goes to the field right after they removed an MCP server is left there', async () => {
  const { field } = await withServers('', ['notes', 'web']);
  const remove = document.querySelector<HTMLElement>('[aria-label="Remove notes"]')!;
  remove.focus();
  // Both within one frame, as on a slow machine.
  await act(async () => remove.click());
  field.focus();
  await new Promise((resolve) => requestAnimationFrame(() => requestAnimationFrame(resolve)));
  expect(document.activeElement).toBe(field);
});

test('the keyboard goes on after a kept MCP server is removed: at the next one, and at the field after the last', async () => {
  const { started, tries } = await withServers('', ['notes', 'web', 'wiki']);
  const label = () => document.activeElement?.getAttribute('aria-label');
  document.querySelector<HTMLElement>('[aria-label="Remove web"]')!.focus();
  for (const next of ['Remove wiki', 'Remove notes', 'MCP servers']) {
    await userEvent.keyboard('{Enter}');
    await expect.poll(label).toBe(next);
  }
  // None is left to try, and the start says which ones go.
  await press('Start session');
  await expect.poll(() => started[0]?.removed).toEqual(['web', 'wiki', 'notes']);
  expect(tries).toEqual([]);
});

test('“Not now” takes no press that was meant for what stood there before', async () => {
  let came = 0;
  const declined: number[] = [];
  const server: RecommendedServer = { name: 'jira', file: '.mcp.json', digest: 'a-digest', copies: [], runs: 'jira-mcp', kind: 'program', folder: null, values: '', headers: '', cut: 0, cwd: null, project: null, replaces: false };
  await mount(async () => LISTED, {
    recommended: async () => ((came = performance.now()), { servers: [server], more: 0, unread: [] }),
    declineServers: async () => void declined.push(performance.now()),
  });
  await expect.poll(focused).toBe('Choose…');
  await userEvent.keyboard('{Enter}');
  await expect.poll(() => document.querySelectorAll('.ex-setup__recommended li').length).toBe(1);
  await userEvent.keyboard('{Tab}{Tab}');
  expect(focused()).toBe('Not now');
  await expect.poll(async () => (await userEvent.keyboard('{Enter}'), document.querySelector('.ex-setup__recommended'))).toBeNull();
  expect(declined[0]! - came).toBeGreaterThanOrEqual(CONFIRM_AFTER_MS);
});

test('a press adds the one MCP server of the project that it was meant for, and no other', async () => {
  const server = (name: string): RecommendedServer => ({ name, file: '.mcp.json', digest: 'a-digest', copies: [], runs: `${name}-mcp`, kind: 'program', folder: null, values: '', headers: '', cut: 0, cwd: null, project: null, replaces: false });
  const declined: (readonly string[])[] = [];
  let came = 0;
  await mount(async () => LISTED, {
    recommended: async () => ((came = performance.now()), { servers: [server('jira'), server('web'), server('wiki')], more: 0, unread: [] }),
    declineServers: async (digests) => void declined.push(digests),
  });
  const added = () => [...document.querySelectorAll('.ex-setup__kept b')].map((name) => name.textContent);
  const label = () => document.activeElement?.getAttribute('aria-label');
  await expect.poll(focused).toBe('Choose…');
  await userEvent.keyboard('{Enter}');
  await expect.poll(() => document.querySelectorAll('.ex-setup__recommended li').length).toBe(3);
  // They have only just come, where something else may have stood, so no press counts yet.
  await userEvent.keyboard('{Tab}');
  expect(label()).toBe('Add "jira"');
  await expect.poll(async () => (await userEvent.keyboard('{Enter}'), added())).toEqual(['jira']);
  expect(performance.now() - came).toBeGreaterThanOrEqual(CONFIRM_AFTER_MS);
  // Enter is held, and the button that has the focus is still the same one.
  await userEvent.keyboard('{Enter}{Enter}{Enter}');
  expect([label(), added()]).toEqual(['"jira" is added', ['jira']]);
  // The second half of a double click finds no other server under the pointer.
  await userEvent.dblClick(document.querySelector(`[aria-label='Add "web"']`)!);
  expect(added()).toEqual(['jira', 'web']);
  await userEvent.keyboard('{Tab}{Tab}');
  expect(focused()).toBe('Not now');
  await userEvent.keyboard('{Enter}');
  await expect.poll(focused).toBe('ex-setup-endpoint');
  expect([declined, added()]).toEqual([[['a-digest']], ['jira', 'web']]);
  expect(document.querySelector('.ex-setup__recommended')?.textContent).toMatch(/^You added "jira" and "web"\./);
});

test('the place where a block of MCP servers stops being JSON is in view', async () => {
  const servers = Array.from({ length: 20 }, (_, at) => `  "server-${at}": {\n    "command": "npx",\n    "args": ["-y", "server-${at}-mcp"]${at === 9 ? ',' : ''}\n  }`);
  const block = `{\n${servers.join(',\n')}\n}`;
  const at = block.indexOf('}', block.indexOf('server-9-mcp'));
  const { field, tries } = await withServers(block);
  for (const from of [0, field.scrollHeight]) {
    field.scrollTop = from;
    await press('Try the servers');
    await act(async () => tries.at(-1)!.answer({ ok: false, error: 'This is not valid JSON.', at }));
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
