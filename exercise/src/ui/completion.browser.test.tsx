import { act } from 'react';
import { createRoot } from 'react-dom/client';
import type { Root } from 'react-dom/client';
import { afterEach, expect, test } from 'vitest';
import { page, userEvent } from 'vitest/browser';

import type { Command, Paths } from '../drive/transport.ts';
import type { SessionState } from '../session/fold.ts';
import { PHASES } from './phases.ts';
import { Composer } from './Composer.tsx';

/** The list at the ask box under the browser's own keys, focus and pointer. */

let root: Root | undefined;
afterEach(() => {
  act(() => root?.unmount());
  root = undefined;
  document.body.replaceChildren();
});

const FILES = ['src/', 'README.md', 'src/main.rs', 'src/drive/', 'my notes/a b.md', 'src/drive/serve.rs', 'src/drive/session.rs'];
/** What a drive answers, as far as a test needs it: the paths that hold the letters typed. */
const like = async (typed: string): Promise<Paths> => ({ paths: FILES.filter((path) => path.includes(typed)) });

/** The box of a driven session in STATE, whose drive answers PATHS: what it posts, and what was asked of the drive. */
async function mount(state: SessionState = 'awaiting', paths: ((typed: string) => Promise<Paths | undefined>) | undefined = like) {
  sessionStorage.clear();
  const sent: Command[] = [];
  const asked: string[] = [];
  const host = document.createElement('div');
  host.style.marginTop = '24rem';
  document.body.append(host);
  root = createRoot(host);
  const find = paths && ((typed: string) => (asked.push(typed), paths(typed)));
  await act(async () => root!.render(<Composer state={state} phase="spec" phases={PHASES} dispatch={async (command) => (sent.push(command), { ok: true })} tangents paths={find} />));
  const box = page.getByLabelText('your ask');
  await userEvent.click(box);
  return { sent, asked, box };
}

const listed = () => [...document.querySelectorAll('[role="option"]')].map((option) => option.textContent);
const marked = () => document.querySelector('[role="option"][aria-selected="true"]')?.textContent;
const value = () => document.querySelector('textarea')?.value;
const says = () => document.querySelector('.ex-composer__state')?.textContent;
const settle = () => new Promise((resolve) => setTimeout(resolve, 200));

test('typing @ lists the files of the project, and by the keyboard alone one of them stands in the message', async () => {
  const { sent } = await mount();
  await userEvent.keyboard('Read @');
  await expect.poll(listed).toEqual(FILES);
  expect(marked()).toBe('src/');
  await userEvent.keyboard('drive');
  await expect.poll(listed).toEqual(['src/drive/', 'src/drive/serve.rs', 'src/drive/session.rs']);
  await userEvent.keyboard('{ArrowDown}{ArrowDown}{ArrowUp}');
  await expect.poll(marked).toBe('src/drive/serve.rs');
  expect(says()).toBe('enter takes the path · esc closes the list');
  await userEvent.keyboard('{Enter}');
  await expect.poll(value).toBe('Read src/drive/serve.rs ');
  expect(listed()).toEqual([]);
  expect(sent).toEqual([]);
  // The caret stands after the path, and the list is closed: this Enter sends.
  await userEvent.keyboard('and say what it does.{Enter}');
  await expect.poll(() => sent).toEqual([{ kind: 'ask', text: 'Read src/drive/serve.rs and say what it does.' }]);
});

test('Tab takes the marked file and leaves the focus in the box; Up from the first goes to the last', async () => {
  const { box } = await mount();
  await userEvent.keyboard('@');
  await expect.poll(listed).toEqual(FILES);
  await userEvent.keyboard('{ArrowUp}');
  await expect.poll(marked).toBe('src/drive/session.rs');
  await userEvent.keyboard('{Tab}');
  await expect.poll(value).toBe('src/drive/session.rs ');
  await expect.element(box).toHaveFocus();
});

test('a click takes the file it is on, and the focus stays in the box; a path that holds a space stands in backticks', async () => {
  const { box } = await mount();
  await userEvent.keyboard('Read @');
  await userEvent.click(page.getByRole('option', { name: 'my notes/a b.md' }));
  await expect.poll(value).toBe('Read `my notes/a b.md` ');
  await expect.element(box).toHaveFocus();
  expect(listed()).toEqual([]);
});

test('the list is a listbox of a combobox, which names the marked file; closed, the box is a text field again', async () => {
  await mount();
  await userEvent.keyboard('@main');
  await expect.poll(listed).toEqual(['src/main.rs']);
  const box = page.getByRole('combobox', { name: 'your ask' }).element();
  const list = page.getByRole('listbox', { name: 'files of the project' }).element();
  expect(box.getAttribute('aria-expanded')).toBe('true');
  expect(box.getAttribute('aria-controls')).toBe(list.id);
  expect(document.getElementById(box.getAttribute('aria-activedescendant') ?? '')?.textContent).toBe('src/main.rs');
  await userEvent.keyboard('{Escape}');
  await expect.poll(listed).toEqual([]);
  expect(page.getByRole('textbox', { name: 'your ask' }).element()).toBe(box);
});

test('Esc closes the list while a turn runs and arms no cancel; the letters after it do not open it again', async () => {
  const { sent } = await mount('turn');
  await userEvent.keyboard('@ma');
  await expect.poll(listed).toEqual(['src/main.rs']);
  await userEvent.keyboard('{Escape}');
  await expect.poll(listed).toEqual([]);
  expect(says()).toBe('working · enter sends after this step · esc cancels');
  await userEvent.keyboard('in');
  await settle();
  expect(listed()).toEqual([]);
  expect(value()).toBe('@main');
  // The next Esc is the turn's again.
  await userEvent.keyboard('{Escape}');
  await expect.poll(says).toBe('cancel the turn? esc again');
  await userEvent.keyboard('{Enter}');
  await expect.poll(() => sent).toEqual([{ kind: 'steer', text: '@main' }]);
});

test('nothing like the word: the box says so, and Enter sends the text as it stands', async () => {
  const { sent } = await mount();
  await userEvent.keyboard('Ask @nobody');
  await expect.poll(() => document.querySelector('.ex-choices > [role="status"]')?.textContent).toBe('no file or folder is like that');
  await userEvent.keyboard('{Enter}');
  await expect.poll(() => sent).toEqual([{ kind: 'ask', text: 'Ask @nobody' }]);
  expect(document.querySelector('.ex-choices')).toBeNull();
});

test('files that could not be listed are said to be, with the reason', async () => {
  await mount('awaiting', async () => ({ why: 'the folder is gone' }));
  await userEvent.keyboard('@');
  await expect.poll(() => document.querySelector('.ex-choices')?.textContent).toBe("the project's files could not be listed: the folder is gone");
});

test('the list closes when the caret leaves the word, or the focus the box; an @ within a word opens none', async () => {
  const { asked } = await mount();
  await userEvent.keyboard('Read @ma');
  await expect.poll(listed).toEqual(['src/main.rs']);
  await userEvent.keyboard('{ArrowLeft>3/}');
  await expect.poll(listed).toEqual([]);
  await userEvent.keyboard('{ArrowRight>3/}');
  await settle();
  expect(listed()).toEqual([]);
  await userEvent.keyboard(' @dr');
  await expect.poll(listed).toEqual(['src/drive/', 'src/drive/serve.rs', 'src/drive/session.rs']);
  (document.activeElement as HTMLElement).blur();
  await expect.poll(listed).toEqual([]);
  await userEvent.click(page.getByLabelText('your ask'));
  await userEvent.keyboard(' me@');
  await settle();
  expect(listed()).toEqual([]);
  expect(asked.at(-1)).toBe('dr');
});

test('an Enter that comes before the answer takes the best of what was typed, and never of an older answer', async () => {
  const { sent } = await mount('awaiting', async (typed) => {
    await new Promise((resolve) => setTimeout(resolve, 300));
    return like(typed);
  });
  await userEvent.keyboard('@');
  await expect.poll(listed).toEqual(FILES);
  await userEvent.keyboard('serve{Enter}');
  // The older list still stands.
  expect(value()).toBe('@serve');
  await expect.poll(value).toBe('src/drive/serve.rs ');
  await userEvent.keyboard('@nobody{Enter}');
  await expect.poll(() => sent).toEqual([{ kind: 'ask', text: 'src/drive/serve.rs @nobody' }]);
});

test('the keys that pick a word from an input method are not the list’s', async () => {
  await mount();
  await userEvent.keyboard('@');
  await expect.poll(listed).toEqual(FILES);
  for (const key of ['Enter', 'ArrowDown', 'Escape', 'Tab']) {
    const composing = new KeyboardEvent('keydown', { key, keyCode: 229, bubbles: true, cancelable: true });
    await act(async () => void document.querySelector('textarea')!.dispatchEvent(composing));
    expect(composing.defaultPrevented, key).toBe(false);
  }
  expect(marked()).toBe('src/');
  expect(value()).toBe('@');
});

test('where the drive has no files to list, @ is a letter like any other', async () => {
  const folderless = await mount('awaiting', async () => undefined);
  await userEvent.keyboard('Ask @main{Enter}');
  await expect.poll(() => folderless.sent).toEqual([{ kind: 'ask', text: 'Ask @main' }]);
  expect(folderless.asked).toEqual(['']);
  expect(document.querySelector('.ex-choices')).toBeNull();
});
