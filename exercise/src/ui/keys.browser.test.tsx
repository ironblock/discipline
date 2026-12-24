import { act } from 'react';
import type { ReactNode } from 'react';
import { createRoot } from 'react-dom/client';
import type { Root } from 'react-dom/client';
import { afterEach, expect, test } from 'vitest';
import { page, userEvent } from 'vitest/browser';

import gestures from '../../../diet/formats/log/fixtures/valid/a-v32-operator-keep-fork-and-shadow.jsonl?raw';
import goesOn from '../../../diet/formats/log/fixtures/valid/a-session-that-goes-on-from-anothers-end.jsonl?raw';
import { type FileSource, sha256 } from '../drive/files.ts';
import type { LogLine } from '../drive/log.ts';
import { respelled } from '../drive/spelling.ts';
import type { Command } from '../drive/transport.ts';
import { fold } from '../session/fold.ts';
import type { Returned } from '../session/fold.ts';
import { PHASES } from './phases.ts';
import { Composer } from './Composer.tsx';
import { detailed } from './detailed.tsx';
import { FilesContext } from './Files.tsx';
import { ForkAction, GestureContext, KeepAction } from './Gestures.tsx';
import { Memory } from './Memory.tsx';
import { SessionView } from './SessionView.tsx';

/**
 * The page's dialogs and keys under the browser's own keys and focus (the app audit's page walk, F4, F5, F11, F18):
 * what a key does is what a person's key does, and where the focus lands is where it lands.
 */

let root: Root | undefined;
afterEach(() => {
  act(() => root?.unmount());
  root = undefined;
  document.body.replaceChildren();
});

/** Mount NODE, and gather what it posts. */
async function mount(node: (act: (command: Command) => Promise<{ ok: true }>) => ReactNode): Promise<Command[]> {
  const sent: Command[] = [];
  const host = document.createElement('div');
  document.body.append(host);
  root = createRoot(host);
  await act(async () => root!.render(detailed(node(async (command) => (sent.push(command), { ok: true })))));
  return sent;
}

const settle = () => new Promise((resolve) => setTimeout(resolve, 600));

test('F4: the fork picker opens on "your own words", so an Enter right after opening sends nothing', async () => {
  const sent = await mount((post) => (
    <GestureContext.Provider value={post}>
      <ForkAction at={{ seq: 9, text: 'Read it.' }} label="step 7" />
    </GestureContext.Provider>
  ));
  await userEvent.click(page.getByRole('button', { name: 'Fork at step 7' }));
  await expect.poll(() => document.activeElement?.getAttribute('aria-label')).toBe('Your own question at step 7');
  await userEvent.keyboard('{Enter}');
  await settle();
  expect(sent).toEqual([]);
});

test('F4: a pinned ask opens to its whole text before it is sent, and sends only from its own button', async () => {
  const sent = await mount((post) => (
    <GestureContext.Provider value={post}>
      <ForkAction at={{ seq: 9, text: 'Read it.' }} label="step 7" />
    </GestureContext.Provider>
  ));
  await userEvent.click(page.getByRole('button', { name: 'Fork at step 7' }));
  await userEvent.click(page.getByRole('button', { name: 'Fork at step 7 asking TURN_BOUNDARY' }));
  await settle();
  expect(sent).toEqual([]);
  await userEvent.click(page.getByRole('button', { name: 'Ask TURN_BOUNDARY at step 7' }));
  await expect.poll(() => sent).toEqual([{ kind: 'fork', at: 9, ask: 'TURN_BOUNDARY' }]);
});

test('F5: Esc while a turn runs arms a cancel, from anywhere on the page; a second Esc sends it', async () => {
  const sent = await mount((post) => <Composer state="turn" phase="spec" phases={PHASES} dispatch={post} />);
  // Not from the ask box: the page itself has the focus.
  (document.activeElement as HTMLElement | null)?.blur();
  await userEvent.keyboard('{Escape}');
  await settle();
  expect(sent).toEqual([]);
  await expect.poll(() => document.querySelector('.ex-composer__state')?.textContent).toBe('cancel the turn? esc again');
  await userEvent.keyboard('{Escape}');
  await expect.poll(() => sent.map((c) => c.kind)).toEqual(['cancel']);
});

test('P14: Esc in an open picker or dialog while a turn runs closes it, and neither arms nor sends a cancel', async () => {
  const sent = await mount((post) => (
    <GestureContext.Provider value={post}>
      <Composer state="turn" phase="spec" phases={PHASES} dispatch={post} />
      <ForkAction at={{ seq: 9, text: 'Read it.' }} label="step 7" />
      <KeepAction logged={{ seq: 6, text: 'a note' }} label="call call-1" />
    </GestureContext.Provider>
  ));
  for (const opener of ['Fork at step 7', 'Keep from call call-1']) {
    await userEvent.click(page.getByRole('button', { name: opener }));
    await expect.poll(() => document.querySelector('dialog[open]') !== null).toBe(true);
    await userEvent.keyboard('{Escape}');
    await expect.poll(() => document.querySelector('dialog[open]')).toBe(null);
    await settle();
    expect(document.querySelector('.ex-composer__state')?.textContent).toBe('working · esc cancels');
    expect(sent).toEqual([]);
  }
});

test('F5: an armed cancel lets go after a few seconds, so a later Esc only arms it again', async () => {
  const sent = await mount((post) => <Composer state="turn" phase="spec" phases={PHASES} dispatch={post} />);
  (document.activeElement as HTMLElement | null)?.blur();
  await userEvent.keyboard('{Escape}');
  await expect.poll(() => document.querySelector('.ex-composer__state')?.textContent).toBe('cancel the turn? esc again');
  await new Promise((resolve) => setTimeout(resolve, 4_000));
  await expect.poll(() => document.querySelector('.ex-composer__state')?.textContent).toBe('working · esc cancels');
  await userEvent.keyboard('{Escape}');
  await settle();
  expect(sent).toEqual([]);
});

test('F5: an armed cancel lets go on any other key', async () => {
  const sent = await mount((post) => <Composer state="turn" phase="spec" phases={PHASES} dispatch={post} />);
  (document.activeElement as HTMLElement | null)?.blur();
  await userEvent.keyboard('{Escape}');
  await settle();
  await userEvent.keyboard('a');
  await expect.poll(() => document.querySelector('.ex-composer__state')?.textContent).toBe('working · esc cancels');
  await userEvent.keyboard('{Escape}');
  await settle();
  expect(sent).toEqual([]);
});

test('F11: retire on an entry of yours asks first; a second press retires it', async () => {
  const session = fold(gestures.trimEnd().split('\n').map((line) => respelled(JSON.parse(line) as LogLine)));
  const entry = session.memory.find((e) => e.lane === 'operator');
  expect(entry, 'the fixture keeps an entry of the operator’s').toBeDefined();
  const sent = await mount((post) => <Memory entries={session.memory} act={post} />);
  await userEvent.click(page.getByRole('button', { name: `Retire ${entry!.id}` }));
  await settle();
  expect(sent).toEqual([]);
  await userEvent.click(page.getByRole('button', { name: `Retire ${entry!.id}` }));
  await expect.poll(() => sent).toEqual([{ kind: 'retire-entry', id: entry!.id }]);
});

test('F18: "/" anywhere but a text field takes the focus to the ask box', async () => {
  await mount((post) => <Composer state="awaiting" phase="spec" phases={PHASES} dispatch={post} />);
  (document.activeElement as HTMLElement | null)?.blur();
  await userEvent.keyboard('/');
  await expect.poll(() => document.activeElement?.getAttribute('aria-label')).toBe('your ask');
  expect((document.activeElement as HTMLTextAreaElement).value).toBe('');
});

test('a keep of a line that only reasoned opens with the focus on its reasoning', async () => {
  await mount((post) => (
    <GestureContext.Provider value={post}>
      <KeepAction logged={{ seq: 9, text: '', reasoning: 'Read it.' }} label="step 7" />
    </GestureContext.Provider>
  ));
  await userEvent.click(page.getByRole('button', { name: 'Keep from step 7' }));
  await expect.poll(() => document.activeElement?.getAttribute('aria-label')).toBe('What step 7 reasoned');
});

/** The composer of a served drive while a turn runs, over what came back: what it posts, and a way to say more came back. */
async function steering(returned: readonly { readonly steer: number; readonly text: string }[] = []) {
  sessionStorage.clear();
  const sent: Command[] = [];
  let line = 10;
  // Answered after a while, as a drive is: what is typed meanwhile is the next words.
  const post = async (command: Command) => {
    sent.push(command);
    await new Promise((resolve) => setTimeout(resolve, 100));
    return { ok: true as const, ...(command.kind === 'steer' ? { answer: { steer: (line += 1) } } : {}) };
  };
  const host = document.createElement('div');
  document.body.append(host);
  root = createRoot(host);
  const show = (state: 'turn' | 'awaiting', back: readonly { readonly steer: number; readonly text: string }[]) =>
    act(async () => root!.render(detailed(<Composer state={state} phase="spec" phases={PHASES} dispatch={post} tangents returned={back} />)));
  await show('turn', returned);
  return { sent, show, box: page.getByRole('textbox', { name: 'your ask' }) };
}

test('while a turn runs, Enter sends what is typed and Shift+Enter is a new line; the box is free for the next words', async () => {
  const { sent, box } = await steering();
  await userEvent.click(box);
  await userEvent.keyboard('Use pnpm.{Shift>}{Enter}{/Shift}Never npm.{Enter}And be brief.');
  await expect.poll(() => sent).toEqual([{ kind: 'steer', text: 'Use pnpm.\nNever npm.' }]);
  await expect.element(box).toHaveValue('And be brief.');
  expect(document.querySelector('.ex-composer__state')?.textContent).toBe('working · enter sends after this step · esc cancels');
  await userEvent.click(page.getByRole('button', { name: 'send after this step' }));
  await expect.poll(() => sent.length).toBe(2);
});

test('a letter typed in the moment that a message is taken does not bring the message back', async () => {
  sessionStorage.clear();
  let take: (() => void) | undefined;
  const post = () => new Promise<{ ok: true }>((resolve) => (take = () => resolve({ ok: true })));
  await mount(() => <Composer state="awaiting" phase="spec" phases={PHASES} dispatch={post} />);
  const box = document.querySelector('textarea')!;
  await userEvent.click(box);
  await userEvent.keyboard('Use pnpm.{Enter}');
  await expect.poll(() => take).toBeDefined();
  take!();
  // What follows the answer at once has run, and no later task of the page has.
  for (let i = 0; i < 20; i += 1) await Promise.resolve();
  Object.getOwnPropertyDescriptor(HTMLTextAreaElement.prototype, 'value')!.set!.call(box, `${box.value}A`);
  box.dispatchEvent(new Event('input', { bubbles: true }));
  await expect.poll(() => box.value).toBe('A');
});

test('what comes back unsent goes back in the box, ahead of what was typed since, once and in order', async () => {
  const { show, box } = await steering();
  await userEvent.click(box);
  await userEvent.keyboard('Use pnpm.{Enter}');
  await expect.element(box).toHaveValue('');
  await userEvent.keyboard('And be brief.{Enter}');
  await expect.element(box).toHaveValue('');
  await userEvent.keyboard('What');
  const back = [
    { steer: 11, text: 'Use pnpm.' },
    { steer: 12, text: 'And be brief.' },
  ];
  // The log says so a line at a time.
  await show('turn', back.slice(0, 1));
  await expect.element(box).toHaveValue('Use pnpm.\n\nWhat');
  await show('awaiting', back);
  await expect.element(box).toHaveValue('Use pnpm.\n\nAnd be brief.\n\nWhat');
  await show('awaiting', [...back]);
  await expect.element(box).toHaveValue('Use pnpm.\n\nAnd be brief.\n\nWhat');
});

test('a message that comes back is a message still, even when it begins as a command does', async () => {
  const { sent, show, box } = await steering();
  await userEvent.click(box);
  for (const [text, steer] of [['/refill', 11], ['!`git diff`', 12]] as const) {
    // As a slash command's file may put one there.
    await userEvent.keyboard(` ${text}{Enter}`);
    await expect.poll(() => sent.at(-1)).toEqual({ kind: 'steer', text });
    await expect.element(box).toHaveValue('');
    await show('awaiting', [{ steer, text }]);
    await expect.element(box).toHaveValue(` ${text}`);
    await userEvent.keyboard('{Enter}');
    await expect.poll(() => sent.at(-1)).toEqual({ kind: 'ask', text });
    await expect.element(box).toHaveValue('');
    await show('turn', []);
  }
});

test('what another page sent, and what an earlier page got back, stay out of this box', async () => {
  const { box } = await steering([{ steer: 4, text: 'From the other window.' }]);
  await settle();
  await expect.element(box).toHaveValue('');
});

test('a session whose first ask is turn 13 is drawn whole, in the trunk and in the minimap', async () => {
  const log = goesOn.trim().split('\n').map((line) => JSON.parse(line) as LogLine);
  const post = async () => ({ ok: true as const });
  await mount(() => <SessionView session={fold(log)} surface={{ curtain: false, gaps: false }} composer={{ phases: PHASES, dispatch: post, tangents: true }} />);
  await expect.poll(() => document.querySelector('button[aria-label="Keep from ask 13"]')).not.toBeNull();
  await expect.element(page.getByText('Done.')).toBeInTheDocument();
  // The ask and its answer.
  const drawn = document.querySelectorAll('.ex-trunk .ex-block, .ex-trunk .ex-turnend').length;
  expect(drawn).toBeGreaterThan(1);
  await expect.poll(() => document.querySelectorAll('.ex-mm__picture > *').length).toBe(drawn);
});

/** A page's composer, as often as it is shown, over what an earlier session gave back, a picture among it: what it posts. */
async function goingOn() {
  const bytes = new Uint8Array([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a]);
  const digest = await sha256(bytes);
  const file = { path: `files/${digest}`, sha256: digest, media_type: 'image/png', bytes: bytes.length };
  sessionStorage.clear();
  const sent: Command[] = [];
  const post = async (command: Command) => (sent.push(command), { ok: true as const });
  const host = document.createElement('div');
  document.body.append(host);
  root = createRoot(host);
  const holds: FileSource = async (sha256) => (sha256 === digest ? { kind: 'bytes', bytes } : { kind: 'not-found' });
  const show = (key: string, returned: readonly Returned[]) =>
    act(async () =>
      root!.render(
        detailed(
          <FilesContext.Provider value={holds}>
            <Composer key={key} state="awaiting" phase="spec" phases={PHASES} dispatch={post} returned={returned} />
          </FilesContext.Provider>,
        ),
      ),
    );
  return { sent, show, digest, file, box: page.getByRole('textbox', { name: 'your ask' }) };
}

test('what an earlier session gave back goes in the box once, with its picture, and the next ask names it', async () => {
  const { sent, show, digest, file, box } = await goingOn();
  const back = [
    { steer: 3, text: 'Make it look like this.', given: { session: 7, files: [file] } },
    { steer: 4, text: 'Use pnpm.', given: { session: 7, files: [] } },
  ];
  // The log says so a line at a time.
  await show('a page', back.slice(0, 1));
  await expect.element(box).toHaveValue('Make it look like this.');
  await show('a page', back);
  await expect.element(box).toHaveValue('Make it look like this.\n\nUse pnpm.');
  await expect.element(page.getByRole('img', { name: 'returned image' })).toBeVisible();
  await userEvent.click(box);
  await userEvent.keyboard('{Control>}{Enter}{/Control}');
  await expect.poll(() => sent).toEqual([{ kind: 'ask', text: 'Make it look like this.\n\nUse pnpm.', files: [digest] }]);
  // The page loaded again before anything was said: the draft is what it was, and nothing goes in twice.
  await userEvent.fill(box, 'Something else.');
  await show('the page again', back);
  await expect.element(box).toHaveValue('Something else.');
});

test('a picture that came back without words is in the box on every page, and one whose file is gone is named there', async () => {
  const { sent, show, digest, file, box } = await goingOn();
  const gone = { ...file, path: `files/${'a'.repeat(64)}`, sha256: 'a'.repeat(64) };
  const back = [{ steer: 3, text: '', given: { session: 7, files: [file, gone] } }];
  const named = () => [...document.querySelectorAll('.ex-composer__unshown li')].map((line) => [line.textContent, line.getAttribute('title')]);
  // The page is loaded again before anything is said, and the box had no words to keep.
  for (const key of ['a page', 'the page again']) {
    await show(key, back);
    await expect.element(page.getByRole('img', { name: 'returned image' })).toBeVisible();
    await expect.poll(named).toEqual([['A picture is missing here, because its file is gone. Attach it again if the model needs it.', `there was a picture here, and its file is missing: ${gone.sha256}`]]);
    expect(document.querySelector('.ex-composer__state')?.textContent).toBe('your turn · the picture is from the earlier session, and the model does not have it');
  }
  await expect.element(box).toHaveValue('');
  await userEvent.fill(box, 'Like this.');
  await userEvent.click(box);
  await userEvent.keyboard('{Control>}{Enter}{/Control}');
  await expect.poll(() => sent).toEqual([{ kind: 'ask', text: 'Like this.', files: [digest] }]);
  await expect.poll(named).toEqual([]);
});

test('gone on with again, an earlier session does not double its message, and over a draft the page says which part it is', async () => {
  const { show, file, box } = await goingOn();
  const back = (session: number) => [{ steer: 3, text: 'Make it look like this.', given: { session, files: [file] } }];
  const line = () => document.querySelector('.ex-composer__state')?.textContent;
  await show('gone on with', back(7));
  await expect.element(box).toHaveValue('Make it look like this.');
  // The box keeps its draft from one session's page to the next.
  await show('gone on with again', back(8));
  await expect.element(page.getByRole('img', { name: 'returned image' })).toBeVisible();
  await expect.element(box).toHaveValue('Make it look like this.');
  expect(line()).toBe('your turn');
  // Another draft stays, under the message.
  await userEvent.fill(box, 'Use pnpm.');
  await show('and again', back(9));
  await expect.element(box).toHaveValue('Make it look like this.\n\nUse pnpm.');
  const which = ' · the first part is from the earlier session, and the model does not have it';
  await expect.poll(line).toBe(`your turn${which}`);
  await show('and once more', back(10));
  await settle();
  await expect.element(box).toHaveValue('Make it look like this.\n\nUse pnpm.');
  expect(line()).toBe(`your turn${which}`);
  // Its words taken out, its picture is there still.
  await userEvent.fill(box, 'Use pnpm.');
  await expect.poll(line).toBe('your turn · the picture is from the earlier session, and the model does not have it');
  await userEvent.click(page.getByRole('button', { name: 'remove returned image' }));
  await expect.poll(line).toBe('your turn');
});

test('the Enter that picks a word from an input method sends nothing, as WebKit sends it too', async () => {
  const { sent, box } = await steering();
  await userEvent.fill(box, 'にほん');
  // WebKit ends the composition first: its key says so by its code alone.
  const picks = new KeyboardEvent('keydown', { key: 'Enter', keyCode: 229, bubbles: true, cancelable: true });
  await act(async () => void box.element().dispatchEvent(picks));
  expect(sent).toEqual([]);
  await userEvent.click(box);
  await userEvent.keyboard('{Enter}');
  await expect.poll(() => sent).toEqual([{ kind: 'steer', text: 'にほん' }]);
});
