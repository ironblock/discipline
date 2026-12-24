import { act } from 'react';
import { createRoot } from 'react-dom/client';
import type { Root } from 'react-dom/client';
import { afterEach, expect, test } from 'vitest';
import { page, userEvent } from 'vitest/browser';

import type { Ack, Command, Link, Paths } from '../drive/transport.ts';
import type { SessionState } from '../session/fold.ts';
import { PHASES } from './phases.ts';
import { Composer } from './Composer.tsx';
import { detailed } from './detailed.tsx';

/** A command for the shell in the ask box, under the browser's own keys and focus. */

let root: Root | undefined;
afterEach(() => {
  act(() => root?.unmount());
  root = undefined;
  document.body.replaceChildren();
});

/** The box of a session in STATE, whose drive answers each command with ACK: what it posts. */
async function mount(state: SessionState = 'awaiting', { ack = { ok: true }, link = 'live', served = true }: { readonly ack?: Ack | Promise<Ack>; readonly link?: Link; readonly served?: boolean } = {}) {
  sessionStorage.clear();
  const sent: Command[] = [];
  const host = document.createElement('div');
  host.style.marginTop = '24rem';
  document.body.append(host);
  root = createRoot(host);
  const paths = async (): Promise<Paths> => ({ paths: ["it's a $(plan).md"] });
  await act(async () => root!.render(detailed(<Composer state={state} link={link} phase="spec" phases={PHASES} dispatch={async (command) => (sent.push(command), ack)} tangents={served} paths={paths} />)));
  await userEvent.click(document.querySelector('textarea')!);
  return { sent };
}

const value = () => document.querySelector('textarea')?.value;
const says = () => document.querySelector('.ex-composer__state')?.textContent;
const button = () => document.querySelector('.ex-composer__send') as HTMLButtonElement;

test('a text that begins with ! is a command: the box says so before it is run, and Enter runs it', async () => {
  const { sent } = await mount();
  await userEvent.keyboard('!');
  await expect.poll(says).toBe('a command for the shell · enter runs it in the project folder');
  expect(page.getByRole('textbox', { name: 'your command for the shell' }).element()).toBe(document.activeElement);
  expect(button().textContent).toBe('run');
  expect(button().disabled, 'there is no command yet').toBe(true);
  await userEvent.keyboard('{Enter}');
  expect(sent).toEqual([]);
  await userEvent.keyboard(' git status --short{Enter}');
  await expect.poll(() => sent).toEqual([{ kind: 'shell', command: 'git status --short' }]);
  await expect.poll(value).toBe('');
  expect(says()).toBe('your turn');
  expect(button().textContent).toBe('send');
});

test.each(['turn', 'capture', 'ratify'] as const)('a command runs at once while the session is in %s', async (state) => {
  const { sent } = await mount(state);
  await userEvent.keyboard('!npm test');
  expect(button().hidden).toBe(false);
  await userEvent.click(button());
  await expect.poll(() => sent).toEqual([{ kind: 'shell', command: 'npm test' }]);
  await expect.poll(value).toBe('');
});

test('a letter typed in the moment that a command is taken does not bring the command back', async () => {
  let take: ((ack: Ack) => void) | undefined;
  await mount('awaiting', { ack: new Promise((resolve) => (take = resolve)) });
  await userEvent.keyboard('!npm test{Enter}');
  const box = document.querySelector('textarea')!;
  take!({ ok: true });
  // What follows the answer at once has run, and no later task of the page has.
  for (let i = 0; i < 20; i += 1) await Promise.resolve();
  Object.getOwnPropertyDescriptor(HTMLTextAreaElement.prototype, 'value')!.set!.call(box, `${box.value}A`);
  box.dispatchEvent(new Event('input', { bubbles: true }));
  await expect.poll(value).toBe('A');
});

test('a command that is refused stays in the box, with the reason in a sentence', async () => {
  await mount('awaiting', { ack: { ok: false, refused: 'no-commands' } });
  await userEvent.keyboard('!ls{Enter}');
  await expect.poll(says).toBe('not taken: this session has no project folder, so it runs no commands');
  expect(value()).toBe('!ls');
});

test('Tab takes the file that @ names in a command, as one word of the shell’s, whatever it is called', async () => {
  const { sent } = await mount();
  await userEvent.keyboard('!cat @it');
  await expect.poll(() => document.querySelectorAll('[role="option"]').length).toBe(1);
  expect(says()).toBe('tab takes the path · enter runs the command · esc closes the list');
  await userEvent.keyboard('{Tab}');
  await expect.poll(value).toBe("!cat 'it'\\''s a $(plan).md' ");
  expect(sent).toEqual([]);
  await userEvent.keyboard('{Enter}');
  await expect.poll(() => sent).toEqual([{ kind: 'shell', command: "cat 'it'\\''s a $(plan).md'" }]);
});

test('Enter runs a command as it is typed, even while the list of files is open: @ means more than a file there', async () => {
  const { sent } = await mount();
  await userEvent.keyboard('!npm add @scope/name');
  await expect.poll(() => document.querySelectorAll('[role="option"]').length).toBe(1);
  await userEvent.keyboard('{Enter}');
  await expect.poll(() => sent).toEqual([{ kind: 'shell', command: 'npm add @scope/name' }]);
  await expect.poll(() => document.querySelector('.ex-choices')).toBe(null);
});

test('Shift+Enter goes on with the command on a new line, and nothing runs while the link is down', async () => {
  const down = await mount('awaiting', { link: 'reconnecting' });
  await userEvent.keyboard('!ls{Enter}');
  expect(down.sent).toEqual([]);
  act(() => root?.unmount());
  const { sent } = await mount();
  await userEvent.keyboard('!cd src{Shift>}{Enter}{/Shift}ls{Enter}');
  await expect.poll(() => sent).toEqual([{ kind: 'shell', command: 'cd src\nls' }]);
});

test('an older refusal does not hide that Enter runs the text', async () => {
  const { sent } = await mount('turn', { ack: { ok: false, refused: 'in-flight' } });
  await userEvent.keyboard('a message{Enter}');
  await expect.poll(says).toMatch(/^not taken/);
  await userEvent.clear(page.getByLabelText('your ask'));
  await userEvent.keyboard('!rm notes.txt');
  await expect.poll(says).toBe('a command for the shell · enter runs it in the project folder');
  expect(sent).toHaveLength(1);
});

test('a pasted text that begins with a picture in Markdown is a message', async () => {
  const { sent } = await mount();
  await userEvent.fill(page.getByLabelText('your ask'), '![the page](shot.png) What is wrong here?');
  await expect.poll(says).toBe('your turn');
  expect(button().textContent).toBe('send');
  await userEvent.keyboard('{Enter}');
  await expect.poll(() => sent).toEqual([{ kind: 'ask', text: '![the page](shot.png) What is wrong here?' }]);
});

test('where no drive runs commands, ! begins a message like any other', async () => {
  const { sent } = await mount('awaiting', { served: false });
  await userEvent.keyboard('!important{Enter}');
  await expect.poll(() => sent).toEqual([{ kind: 'ask', text: '!important' }]);
});
