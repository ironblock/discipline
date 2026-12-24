import { act } from 'react';
import { createRoot } from 'react-dom/client';
import type { Root } from 'react-dom/client';
import { afterEach, expect, test, vi } from 'vitest';
import { page, userEvent } from 'vitest/browser';

import type { Ack, Command, SlashCommand, SlashCommands } from '../drive/transport.ts';
import type { SessionState } from '../session/fold.ts';
import { PHASES } from './phases.ts';
import { Composer } from './Composer.tsx';
import { detailed } from './detailed.tsx';
import type { Undoable } from './plain.ts';

/** The slash commands of the ask box under the browser's own keys and focus. */

let root: Root | undefined;
afterEach(() => {
  vi.useRealTimers();
  act(() => root?.unmount());
  root = undefined;
  document.body.replaceChildren();
});

const OWN: readonly SlashCommand[] = [
  { name: 'explain', text: 'Explain this code clearly.', from: 'person' },
  { name: 'review', description: 'Review a file', text: 'Review $1 for $2.', from: 'project' },
];

/** The box of a driven session in STATE, whose person has COMMANDS: what it posts, and how often the files were read. */
async function mount(commands: readonly SlashCommand[] = OWN, state: SessionState = 'awaiting', left_out: SlashCommands['left_out'] = [], draft = '', answer?: () => Promise<SlashCommands>, ack: (command: Command) => Ack = () => ({ ok: true }), undo?: Undoable) {
  sessionStorage.clear();
  sessionStorage.setItem('exercise.composer.draft', draft);
  const sent: Command[] = [];
  const reads = { count: 0 };
  const host = document.createElement('div');
  host.style.marginTop = '24rem';
  document.body.append(host);
  root = createRoot(host);
  const files = async () => ((reads.count += 1), answer ? answer() : { commands, left_out });
  await act(async () => root!.render(detailed(<Composer state={state} phase="spec" phases={PHASES} dispatch={async (command) => (sent.push(command), ack(command))} tangents slashCommands={files} {...(undo ? { undo } : {})} />)));
  await userEvent.click(page.getByLabelText('your ask'));
  return { sent, reads };
}

const listed = () => [...document.querySelectorAll('[role="option"]')].map((option) => option.textContent);
const value = () => document.querySelector('textarea')?.value;
const says = () => document.querySelector('.ex-composer__state')?.textContent;
const settle = () => new Promise((resolve) => setTimeout(resolve, 200));

/** The pause after which a person may send the text that a command put in the box. */
const read = () => new Promise((resolve) => setTimeout(resolve, 600));

test('/ in an empty box lists the commands, and one that is taken puts its text in the box, to be sent as any message', async () => {
  const { sent } = await mount();
  await userEvent.keyboard('/');
  await expect.poll(listed).toEqual(['/explain', '/review from the project · Review a file', '/pin and a fact, for the model to keep', '/undo takes back your last message, and what the model did after it', '/refill makes room: the model goes on from notes on the older messages']);
  expect(page.getByRole('listbox', { name: 'commands' }).element()).toBeTruthy();
  await userEvent.keyboard('ex');
  await expect.poll(listed).toEqual(['/explain']);
  expect(says()).toBe('enter takes the command · esc closes the list');
  await userEvent.keyboard('{Enter}');
  await expect.poll(value).toBe('Explain this code clearly.');
  await read();
  expect(sent).toEqual([]);
  await userEvent.keyboard('{Enter}');
  await expect.poll(() => sent).toEqual([{ kind: 'ask', text: 'Explain this code clearly.' }]);
});

test('the words typed after a command’s name go where its text has a place for them', async () => {
  const { sent } = await mount();
  await userEvent.keyboard('/rev');
  await expect.poll(listed).toEqual(['/review from the project · Review a file']);
  await userEvent.keyboard('{Tab}');
  await expect.poll(value).toBe('/review ');
  await expect.poll(says).toBe('enter puts the text of /review in the box');
  await userEvent.keyboard('src/a.rs "error handling" and tests{Enter}');
  await expect.poll(value).toBe('Review src/a.rs for error handling and tests.');
  await read();
  expect(sent).toEqual([]);
  await userEvent.keyboard('{Enter}');
  await expect.poll(() => sent).toEqual([{ kind: 'ask', text: 'Review src/a.rs for error handling and tests.' }]);
});

test('one long Enter puts a command’s text in the box and does not send it, and neither does the second click on send', async () => {
  const { sent } = await mount();
  await userEvent.keyboard('/explain');
  await expect.poll(listed).toEqual(['/explain']);
  await userEvent.keyboard('{Enter>5/}');
  await expect.poll(value).toBe('Explain this code clearly.');
  await read();
  expect(sent).toEqual([]);
  // Held for longer than the pause, it repeats still.
  const repeats = new KeyboardEvent('keydown', { key: 'Enter', repeat: true, bubbles: true, cancelable: true });
  await act(async () => void document.querySelector('textarea')!.dispatchEvent(repeats));
  expect(repeats.defaultPrevented, 'nor does it break the line').toBe(true);
  expect(sent).toEqual([]);
  await userEvent.clear(page.getByLabelText('your ask'));
  await userEvent.keyboard('/explain src/a.rs');
  await userEvent.dblClick(page.getByRole('button', { name: 'send', exact: true }));
  await expect.poll(value).toBe('Explain this code clearly.\n\nsrc/a.rs');
  await read();
  expect(sent).toEqual([]);
  await userEvent.click(page.getByRole('button', { name: 'send', exact: true }));
  await expect.poll(() => sent).toHaveLength(1);
});

test('the box is as tall as its text, whoever wrote it, and says when it holds more than it shows', async () => {
  const text = (lines: number) => Array.from({ length: lines }, (_, at) => `Line ${at + 1} of what to look for.`).join('\n');
  const commands: SlashCommand[] = [
    { name: 'some', text: text(12), from: 'project' },
    { name: 'much', text: text(200).replaceAll('\n', '\r'), from: 'project' },
  ];
  const { sent } = await mount(commands);
  const box = document.querySelector('textarea')!;
  const before = box.clientHeight;
  await userEvent.keyboard('/some{Enter}');
  await expect.poll(value).toBe(text(12));
  expect(box.scrollHeight).toBeLessThanOrEqual(box.clientHeight);
  expect(says()).toBe('the text of /some · enter sends it');
  await read();
  await userEvent.keyboard('{Enter}');
  await expect.poll(() => sent).toEqual([{ kind: 'ask', text: text(12) }]);
  await expect.poll(() => box.clientHeight).toBe(before);
  await userEvent.keyboard('/much{Enter}');
  await expect.poll(says).toBe('the text of /much · enter sends it · the box holds more than it shows');
  expect(box.clientHeight).toBeLessThanOrEqual(window.innerHeight * 0.6 + 1);
  await userEvent.clear(page.getByLabelText('your ask'));
  await expect.poll(says).toBe('your turn');
  // What a person pastes is no different.
  await userEvent.fill(page.getByLabelText('your ask'), text(201));
  await expect.poll(says).toBe('your turn · the box holds more than it shows');
  await userEvent.clear(page.getByLabelText('your ask'));
  await expect.poll(says).toBe('your turn');
  // No browser breaks a row of joined emoji, so it is cut at the right.
  await userEvent.fill(page.getByLabelText('your ask'), Array.from({ length: 90 }, () => '\u{1f469}').join('\u200d'));
  await expect.poll(says).toBe('your turn · the box holds more than it shows');
});

test('Cmd-Z takes back a command’s text, all at once', async () => {
  await mount([{ name: 'some', text: 'One.\nTwo.\n\nThree <b>&amp; four.', from: 'project' }]);
  await userEvent.keyboard('/some now');
  await userEvent.keyboard('{Enter}');
  await expect.poll(value).toBe('One.\nTwo.\n\nThree <b>&amp; four.\n\nnow');
  await act(async () => void document.execCommand('undo'));
  await expect.poll(value).toBe('/some now');
});

test('files that do not come hold no message, and a refusal goes as a text comes', async () => {
  // The clock of the page stands still but where the test moves it, so it makes no difference how fast the text is typed.
  vi.useFakeTimers({ toFake: ['setTimeout', 'clearTimeout'] });
  let slow = true;
  const { sent } = await mount(OWN, 'awaiting', [], '', async () => (slow ? new Promise(() => undefined) : { commands: OWN, left_out: [] }));
  await userEvent.keyboard('/refill now{Enter}');
  await expect.poll(says).toBe('not taken: /refill takes no words after it');
  await userEvent.clear(page.getByLabelText('your ask'));
  await userEvent.keyboard('/usr/bin/env is missing{Enter}');
  expect(sent).toEqual([]);
  await act(async () => void vi.advanceTimersByTime(3_000));
  await expect.poll(() => sent).toEqual([{ kind: 'ask', text: '/usr/bin/env is missing' }]);
  slow = false;
  await userEvent.keyboard('/refill now{Enter}');
  await expect.poll(says).toBe('not taken: /refill takes no words after it');
  await userEvent.clear(page.getByLabelText('your ask'));
  await userEvent.keyboard('/explain');
  await expect.poll(listed).toEqual(['/explain']);
  await userEvent.keyboard('{Enter}');
  await expect.poll(says).toBe('the text of /explain · enter sends it');
});

test('a slash command does what its button does: /refill refills, and with words after it says that it takes none', async () => {
  const { sent } = await mount();
  await userEvent.keyboard('/refill now{Enter}');
  await expect.poll(says).toBe('not taken: /refill takes no words after it');
  expect(sent).toEqual([]);
  await userEvent.keyboard('{Backspace}{Backspace}{Backspace}{Backspace}{Enter}');
  await expect.poll(() => sent).toEqual([{ kind: 'meditation' }]);
  expect(value()).toBe('');
});

test('/pin waits for the fact, and pins it while a turn runs as at any time; what is refused stays in the box', async () => {
  const { sent } = await mount(OWN, 'turn', [], '', undefined, (command) => (command.kind === 'pin' && command.text === 'Use pnpm.' ? { ok: false, refused: 'restates' } : { ok: true }));
  await userEvent.keyboard('/pin');
  await expect.poll(() => listed()[0]).toMatch(/^\/pin and a fact/);
  await userEvent.keyboard('{Enter}');
  await expect.poll(value).toBe('/pin ');
  await expect.poll(says).toBe('enter pins it for the model to keep');
  await userEvent.keyboard('{Enter}');
  await expect.poll(says).toBe('not taken: /pin needs what to pin after it');
  await userEvent.keyboard('Use pnpm.{Enter}');
  await expect.poll(says).toBe('not taken: working memory already holds that text');
  expect(value()).toBe('/pin Use pnpm.');
  await userEvent.keyboard('{Shift>}{Enter}{/Shift}Never npm.{Enter}');
  await expect.poll(value).toBe('');
  expect(sent).toEqual([
    { kind: 'pin', text: 'Use pnpm.' },
    { kind: 'pin', text: 'Use pnpm.\nNever npm.' },
  ]);
});

test('/undo is refused while a turn runs, with the way out, and where there is no turn', async () => {
  const { sent } = await mount(OWN, 'turn');
  await userEvent.keyboard('/undo');
  await expect.poll(listed).toEqual(['/undo takes back your last message, and what the model did after it']);
  await userEvent.keyboard('{Enter}');
  await expect.poll(says).toBe('not taken: the model still works. Stop it first');
  act(() => root?.unmount());
  document.body.replaceChildren();
  await mount();
  await userEvent.keyboard('/undo{Enter}');
  await expect.poll(says).toBe('not taken: there is no turn of this session to take back');
  expect(sent).toEqual([]);
});

test('/undo asks at the box what the drive asks first, and after a no the keyboard is in the box', async () => {
  const asks = (command: Command): Ack => (command.kind === 'undo' && command.files === undefined ? { ok: false, refused: 'asks-first', asks: { byCommand: ['a.ts'], more: 0 } } : { ok: true });
  const { sent } = await mount(OWN, 'awaiting', [], '', undefined, asks, { turn: 2, text: 'Format it.', files: [], last: 't/9', servers: [], short: false, again: false });
  await userEvent.keyboard('/undo{Enter}');
  const question = page.getByRole('alertdialog', { name: 'undo the last turn' });
  await expect.element(question).toBeVisible();
  await read();
  await userEvent.click(page.getByRole('button', { name: 'Cancel' }));
  await expect.element(question).not.toBeInTheDocument();
  await expect.element(page.getByLabelText('your ask')).toHaveFocus();
  expect(value()).toBe('');
  await read();
  await userEvent.keyboard('/undo{Enter}');
  await expect.element(question).toBeVisible();
  await read();
  // The keyboard is at the question, and at none of its answers.
  await userEvent.keyboard(' {Enter}');
  expect(sent).toHaveLength(2);
  await userEvent.keyboard('{Tab}{Enter}');
  await expect.poll(() => sent).toEqual([{ kind: 'undo', turn: 2 }, { kind: 'undo', turn: 2 }, { kind: 'undo', turn: 2, files: 'back' }]);
  await expect.poll(value).toBe('Format it.');
});

test('while a turn runs, /refill is refused as the button is, and a person’s own command still puts its text in the box', async () => {
  const { sent } = await mount(OWN, 'turn');
  await userEvent.keyboard('/refi');
  await expect.poll(listed).toHaveLength(1);
  await userEvent.keyboard('{Enter}');
  await expect.poll(says).toBe('not taken: something is still running');
  expect(sent).toEqual([]);
  await userEvent.clear(page.getByLabelText('your ask'));
  await userEvent.keyboard('/explain src/a.rs{Enter}');
  await expect.poll(value).toBe('Explain this code clearly.\n\nsrc/a.rs');
  await read();
  await userEvent.keyboard('{Enter}');
  await expect.poll(() => sent).toEqual([{ kind: 'steer', text: 'Explain this code clearly.\n\nsrc/a.rs' }]);
});

test('a text that begins with / and names no command is a message, and / after other text lists nothing', async () => {
  const { sent } = await mount();
  await userEvent.keyboard('/usr/bin/env is missing{Enter}');
  await expect.poll(() => sent).toEqual([{ kind: 'ask', text: '/usr/bin/env is missing' }]);
  await userEvent.keyboard('either/or /');
  await settle();
  expect(listed()).toEqual([]);
});

test('what a file says is text and never a command, even when it begins as one', async () => {
  const { sent } = await mount([{ name: 'sly', text: '/refill', from: 'project' }]);
  await userEvent.keyboard('/sly{Enter}');
  await expect.poll(value).toBe(' /refill');
  await read();
  await userEvent.keyboard('{Enter}');
  await expect.poll(() => sent).toEqual([{ kind: 'ask', text: '/refill' }]);
});

test('a command kept in the box over a reload is still one, as its file says then', async () => {
  const { sent, reads } = await mount(OWN, 'awaiting', [], '/explain');
  expect(reads.count).toBe(0);
  await userEvent.keyboard('{Enter}');
  await expect.poll(value).toBe('Explain this code clearly.');
  expect(reads.count).toBe(1);
  expect(sent).toEqual([]);
});

test('a file that did not read has a line under the list that says why', async () => {
  await mount(OWN, 'awaiting', [{ file: '.opencode/commands/big.md', reason: 'it is longer than 64 KB' }]);
  await userEvent.keyboard('/');
  await expect.poll(() => document.querySelector('.ex-choices__beside')?.textContent).toBe('.opencode/commands/big.md is left out: it is longer than 64 KB');
});
