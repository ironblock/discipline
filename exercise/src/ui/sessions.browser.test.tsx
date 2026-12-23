import { act } from 'react';
import { createRoot } from 'react-dom/client';
import type { Root } from 'react-dom/client';
import { afterEach, expect, test } from 'vitest';
import { userEvent } from 'vitest/browser';

import background from '../../../diet/formats/log/fixtures/valid/a-v7-call-started-in-the-background.jsonl?raw';
import sideCall from '../../../diet/formats/log/fixtures/valid/a-v49-an-operator-fork-naming-its-imperative.jsonl?raw';
import messages from '../../../diet/formats/log/fixtures/valid/a-v53-messages-sent-while-a-turn-ran.jsonl?raw';
import ownCommands from '../../../diet/formats/log/fixtures/valid/the-operators-own-commands.jsonl?raw';
import served from '../drive/served/rehearsal-turns-1-4.log?raw';
import { nativeShell } from '../drive/shell.ts';
import type { KeptSession, Shell } from '../drive/shell.ts';
import type { ShellPage } from '../drive/shellPage.ts';
import { detailed } from './detailed.tsx';
import { ShellPages } from './ShellPages.tsx';

/**
 * The kept sessions with the browser's own keys and focus: a person finds one without a pointer, opens it to read, and is
 * back where they were in the list.
 */

let root: Root | undefined;
afterEach(() => {
  act(() => root?.unmount());
  root = undefined;
  document.body.replaceChildren();
  sessionStorage.clear();
});

const session = (id: string, ask: string, over: Partial<KeptSession> = {}): KeptSession => ({ id, folder: '/projects/my-app', began: Date.now() - 60_000, model: 'my-model', turns: 3, ask, from: null, whyNot: null, running: false, ...over });
const SESSIONS = [
  session('now', 'Write the release notes', { running: true }),
  session('two', 'Fix the parser for an empty line'),
  session('one', 'Fix the parser for a long line', { folder: '/projects/another-app' }),
];

/** The list as the menu opens it. */
const LIST = { kind: 'sessions', from: null } as const;

/** PAGE on a stand-in for the shell, and what the page asked of it. */
async function mount(page: ShellPage, over: Partial<Shell> = {}): Promise<string[]> {
  const asked: string[] = [];
  const shell: Shell = {
    ...nativeShell({}),
    sessions: async () => SESSIONS,
    read: async (id) => void asked.push(`read ${id}`),
    goOn: async (id) => (asked.push(`go on ${id}`), true),
    goBack: async () => void asked.push('back'),
    ...over,
  };
  const host = document.createElement('div');
  document.body.append(host);
  root = createRoot(host);
  await act(async () => root!.render(detailed(<ShellPages page={page} shell={shell} />)));
  return asked;
}

const listed = () => [...document.querySelectorAll('.ex-sessions__ask')].map((ask) => ask.textContent);
/** What has the focus: the field by its label, a session by its id, a button by its words. */
const focused = () => {
  const el = document.activeElement as HTMLElement | null;
  return el?.dataset['session'] ?? el?.getAttribute('aria-label') ?? el?.textContent;
};

test('the keyboard alone finds a session, opens it, and is on it again after the way back', async () => {
  const asked = await mount(LIST);
  await expect.poll(listed).toHaveLength(3);
  expect(focused()).toBe('Find a session');
  await userEvent.keyboard('parser');
  expect(listed()).toEqual(['Fix the parser for an empty line', 'Fix the parser for a long line']);
  await userEvent.keyboard('{ArrowDown}{ArrowDown}');
  expect(focused()).toBe('one');
  // Past the last one there is nothing, and above the first one is the field.
  await userEvent.keyboard('{ArrowDown}');
  expect(focused()).toBe('one');
  await userEvent.keyboard('{ArrowUp}{ArrowUp}');
  expect(focused()).toBe('Find a session');
  await userEvent.keyboard('{ArrowDown}{ArrowDown}{Enter}');
  expect(asked).toEqual(['read one']);

  // The shell shows the session, and then the list again, each a page that is loaded anew.
  act(() => root?.unmount());
  document.body.replaceChildren();
  await mount({ kind: 'sessions', from: 'one' });
  await expect.poll(focused).toBe('one');
  expect(listed()).toEqual(['Fix the parser for an empty line', 'Fix the parser for a long line']);
  // Opened from the menu later, it is whole.
  act(() => root?.unmount());
  document.body.replaceChildren();
  await mount(LIST);
  await expect.poll(listed).toHaveLength(3);
  expect(focused()).toBe('Find a session');
});

test('Enter in the field opens the first session that is left, and the one that runs now is gone back to', async () => {
  const asked = await mount(LIST);
  await expect.poll(listed).toHaveLength(3);
  await userEvent.keyboard('another-app{Enter}');
  expect(asked).toEqual(['read one']);
  await userEvent.keyboard('{Backspace>11/}release{Enter}');
  expect(listed()).toEqual(['Write the release notes']);
  expect(asked).toEqual(['read one', 'back']);
});

/** An old session's page, opened from the list. */
const OLD = { kind: 'old', folder: '/projects/my-app', began: Date.now() - 60_000, whyNot: null, back: 'list' } as const;
const oldLog = async () => new TextEncoder().encode(served).buffer;

test('the keyboard goes on with a session from the list, and from the session itself', async () => {
  let asked = await mount(LIST);
  await expect.poll(listed).toHaveLength(3);
  await userEvent.keyboard('empty{ArrowDown}{Tab}');
  expect(focused()).toBe('Go on');
  // One start at a time: the window goes on to it. Meanwhile the focus stays where it was.
  await userEvent.keyboard('{Enter}{Enter}');
  expect(asked).toEqual(['go on two']);
  expect(focused()).toBe('Go on');
  expect(document.activeElement?.getAttribute('aria-disabled')).toBe('true');

  act(() => root?.unmount());
  document.body.replaceChildren();
  asked = await mount(OLD, { oldLog });
  await userEvent.keyboard('{Tab}');
  expect(focused()).toBe('Back to the list');
  await userEvent.keyboard('{Tab}{Enter}');
  expect(asked).toEqual(['go on null']);
});

test('a past session opens as a replay, with no drive and no box to ask in', async () => {
  const asked = await mount(OLD, { oldLog });
  await expect.poll(() => document.querySelectorAll('.ex-trunk [data-tone="user"]').length).toBe(4);
  expect(document.querySelector('textarea, .ex-composer')).toBeNull();
  expect(document.querySelector('.ex-old__bar p')?.textContent).toMatch(/^This is an old session of my-app\. It began today at /);
  expect(document.querySelector('.ex-header__state')?.textContent).toBe('ended');
  await userEvent.click(document.querySelector('.ex-old__bar button')!);
  expect(asked).toEqual(['back']);
});

test.each([
  ['a command in the background', background, 13, '.ex-background', ['background bg_0123abcd · the session stopped', 'background bg_4567cdef · the session stopped']],
  ['a side call', sideCall, 11, '.ex-branch__outcome', ['the session stopped']],
  ['a message that was held', messages, 7, '.ex-waiting-said', ['never sent']],
  ['a command of the person’s own', ownCommands, 4, '[id="3"] .ex-block__foot', ['the session stoppedisolation sandbox · network nonenot sent: the session ended first']],
] as const)('%s that a stopped session left open is drawn as over', async (_what, log, lines, where, says) => {
  const stopped = `${log.split('\n').slice(0, lines).join('\n')}\n`;
  await mount(OLD, { oldLog: async () => new TextEncoder().encode(stopped).buffer });
  await expect.poll(() => [...document.querySelectorAll(where)].map((el) => el.textContent)).toEqual(says);
  expect(document.querySelector('.ex-block--live, .ex-caret, .ex-elapsed, .ex-header__slot[data-busy]')).toBeNull();
});
