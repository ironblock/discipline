import { act } from 'react';
import { createRoot } from 'react-dom/client';
import type { Root } from 'react-dom/client';
import { afterEach, expect, test } from 'vitest';
import { page, userEvent } from 'vitest/browser';

import type { Command, SlashCommand, SlashCommands } from '../drive/transport.ts';
import type { SessionState } from '../session/fold.ts';
import { PHASES } from './phases.ts';
import { Composer } from './Composer.tsx';

/** The slash commands of the ask box under the browser's own keys and focus. */

let root: Root | undefined;
afterEach(() => {
  act(() => root?.unmount());
  root = undefined;
  document.body.replaceChildren();
});

const OWN: readonly SlashCommand[] = [
  { name: 'explain', text: 'Explain this code clearly.', from: 'person' },
  { name: 'review', description: 'Review a file', text: 'Review $1 for $2.', from: 'project' },
];

/** The box of a driven session in STATE, whose person has COMMANDS: what it posts, and how often the files were read. */
async function mount(commands: readonly SlashCommand[] = OWN, state: SessionState = 'awaiting', left_out: SlashCommands['left_out'] = [], draft = '') {
  sessionStorage.clear();
  sessionStorage.setItem('exercise.composer.draft', draft);
  const sent: Command[] = [];
  const reads = { count: 0 };
  const host = document.createElement('div');
  host.style.marginTop = '24rem';
  document.body.append(host);
  root = createRoot(host);
  const read = async () => ((reads.count += 1), { commands, left_out });
  await act(async () => root!.render(<Composer state={state} phase="spec" phases={PHASES} dispatch={async (command) => (sent.push(command), { ok: true })} tangents slashCommands={read} />));
  await userEvent.click(page.getByLabelText('your ask'));
  return { sent, reads };
}

const listed = () => [...document.querySelectorAll('[role="option"]')].map((option) => option.textContent);
const value = () => document.querySelector('textarea')?.value;
const says = () => document.querySelector('.ex-composer__state')?.textContent;
const settle = () => new Promise((resolve) => setTimeout(resolve, 200));

test('/ in an empty box lists the commands, and one that is taken puts its text in the box, to be sent as any message', async () => {
  const { sent } = await mount();
  await userEvent.keyboard('/');
  await expect.poll(listed).toEqual(['/explain', '/review Review a file · from the project', '/refill rebuilds the context from working memory, as the refill button does']);
  expect(page.getByRole('listbox', { name: 'commands' }).element()).toBeTruthy();
  await userEvent.keyboard('ex');
  await expect.poll(listed).toEqual(['/explain']);
  expect(says()).toBe('enter takes the command · esc closes the list');
  await userEvent.keyboard('{Enter}');
  await expect.poll(value).toBe('Explain this code clearly.');
  await settle();
  expect(sent).toEqual([]);
  await userEvent.keyboard('{Enter}');
  await expect.poll(() => sent).toEqual([{ kind: 'ask', text: 'Explain this code clearly.' }]);
});

test('the words typed after a command’s name go where its text has a place for them', async () => {
  const { sent } = await mount();
  await userEvent.keyboard('/rev');
  await expect.poll(listed).toEqual(['/review Review a file · from the project']);
  await userEvent.keyboard('{Tab}');
  await expect.poll(value).toBe('/review ');
  await expect.poll(says).toBe('enter puts the text of /review in the box');
  await userEvent.keyboard('src/a.rs "error handling" and tests{Enter}');
  await expect.poll(value).toBe('Review src/a.rs for error handling and tests.');
  expect(sent).toEqual([]);
  await userEvent.keyboard('{Enter}');
  await expect.poll(() => sent).toEqual([{ kind: 'ask', text: 'Review src/a.rs for error handling and tests.' }]);
});

test('the box shows the whole of what a command put there, says how long it is, and is as it was once it is sent', async () => {
  const lines = Array.from({ length: 12 }, (_, at) => `Line ${at + 1} of what to look for.`).join('\n');
  const { sent } = await mount([{ name: 'long', text: lines, from: 'project' }]);
  const box = document.querySelector('textarea')!;
  const before = box.clientHeight;
  await userEvent.keyboard('/long{Enter}');
  await expect.poll(value).toBe(lines);
  expect(box.scrollHeight).toBeLessThanOrEqual(box.clientHeight);
  expect(box.clientHeight).toBeGreaterThan(before);
  expect(says()).toBe('12 lines from /long · enter sends');
  await userEvent.keyboard(' And be brief.');
  await expect.poll(says).toBe('your turn');
  await userEvent.keyboard('{Enter}');
  await expect.poll(() => sent).toEqual([{ kind: 'ask', text: `${lines} And be brief.` }]);
  await expect.poll(() => box.clientHeight).toBe(before);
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
