import { act } from 'react';
import { createRoot } from 'react-dom/client';
import type { Root } from 'react-dom/client';
import { afterEach, expect, test } from 'vitest';
import { page, userEvent } from 'vitest/browser';

import type { Command } from '../drive/transport.ts';
import type { Folded, MemoryEntry } from '../session/fold.ts';
import { Memory } from './Memory.tsx';

/**
 * An entry's actions under the browser's own clicks: a click on `flag` opens the note to write, and sends nothing
 * until the note is sent. A story's synthetic events never run a click's default action, so only here is it tried.
 */

let root: Root | undefined;
afterEach(() => {
  act(() => root?.unmount());
  root = undefined;
  document.body.replaceChildren();
});

const entry = { id: 'd1', category: 'decision', text: 'a note', state: 'live', by: 'model', landedAt: 1, fresh: false, from: [1], needs: [] } as unknown as Folded<MemoryEntry>;

test('a click on flag opens the note and sends nothing until it is sent', async () => {
  const sent: Command[] = [];
  const host = document.createElement('div');
  document.body.append(host);
  root = createRoot(host);
  await act(async () => root!.render(<Memory entries={[entry]} act={async (command) => (sent.push(command), { ok: true })} />));
  await userEvent.click(page.getByRole('button', { name: 'Flag d1' }));
  await expect.element(page.getByRole('textbox', { name: 'Flag d1' })).toBeVisible();
  expect(sent).toEqual([]);
  await userEvent.keyboard('still true?');
  await userEvent.click(page.getByRole('button', { name: 'Send flag d1' }));
  await expect.poll(() => sent).toEqual([{ kind: 'flag-entry', id: 'd1', note: 'still true?' }]);
});

/** The panel with SENT's act, where the operator can pin. */
async function pinning(sent: Command[], entries: readonly Folded<MemoryEntry>[] = []): Promise<void> {
  const host = document.createElement('div');
  document.body.append(host);
  root = createRoot(host);
  await act(async () => root!.render(<Memory entries={entries} pinnable act={async (command) => (sent.push(command), { ok: true })} />));
}

test('a fact of two lines is pinned from the keyboard, its line break kept', async () => {
  const sent: Command[] = [];
  await pinning(sent);
  const field = page.getByRole('textbox', { name: 'Pin a fact' });
  await userEvent.click(field);
  await userEvent.keyboard('  Use pnpm.{Shift>}{Enter}{/Shift}Never npm.');
  expect(sent).toEqual([]);
  await userEvent.keyboard('{Enter}');
  await expect.poll(() => sent).toEqual([{ kind: 'pin', text: '  Use pnpm.\nNever npm.' }]);
  await expect.element(field).toHaveValue('');
  await userEvent.keyboard('{Enter}');
  expect(sent).toHaveLength(1);
});

test('an edit of a pin keeps its line breaks, and Enter saves it', async () => {
  const sent: Command[] = [];
  await pinning(sent, [{ ...entry, id: 'user-pin-1', text: 'Use pnpm.\nNever npm.', lane: 'operator', pinned: true } as Folded<MemoryEntry>]);
  await userEvent.click(page.getByRole('button', { name: 'Edit user-pin-1' }));
  const field = page.getByRole('textbox', { name: 'Edit user-pin-1' });
  await expect.element(field).toHaveValue('Use pnpm.\nNever npm.');
  await userEvent.keyboard('{End}{Shift>}{Enter}{/Shift}Nor yarn.{Enter}');
  await expect.poll(() => sent).toEqual([{ kind: 'edit-entry', id: 'user-pin-1', content: 'Use pnpm.\nNever npm.\nNor yarn.' }]);
});

test('the Enter that picks a word from an input method pins nothing, as WebKit sends it too', async () => {
  const sent: Command[] = [];
  await pinning(sent);
  const field = page.getByRole('textbox', { name: 'Pin a fact' });
  await userEvent.fill(field, 'にほん');
  // WebKit ends the composition first: its key says so by its code alone.
  const picks = new KeyboardEvent('keydown', { key: 'Enter', keyCode: 229, bubbles: true, cancelable: true });
  await act(async () => void field.element().dispatchEvent(picks));
  expect(sent).toEqual([]);
  await expect.element(field).toHaveValue('にほん');
  await userEvent.click(field);
  await userEvent.keyboard('{Enter}');
  await expect.poll(() => sent).toEqual([{ kind: 'pin', text: 'にほん' }]);
});
