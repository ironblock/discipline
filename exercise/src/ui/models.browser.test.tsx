import { act } from 'react';
import { createRoot } from 'react-dom/client';
import type { Root } from 'react-dom/client';
import { afterEach, expect, test } from 'vitest';
import { page, userEvent } from 'vitest/browser';

import type { Model } from '../drive/shell.ts';
import type { Ack, Command } from '../drive/transport.ts';
import type { SessionState } from '../session/fold.ts';
import { Composer } from './Composer.tsx';
import { ModelChange } from './Message.tsx';
import { ModelName } from './Models.tsx';
import { PHASES } from './phases.ts';

/** The header's list of models under the browser's own keys, focus and presses (#1182). */

let root: Root | undefined;
afterEach(() => {
  act(() => root?.unmount());
  root = undefined;
  document.body.replaceChildren();
});

/** Some hundred models, as a gateway lists them. */
const MANY: readonly Model[] = Array.from({ length: 300 }, (_, i) => ({ id: `vendor-${i % 3}/model-${i}`, context: i % 2 === 0 ? 1024 * (i + 1) : null }));

/** Mount the name of `vendor-0/model-0` in STATE, over MODELS; what is taken, each answered with ANSWER. */
async function mount(models: readonly Model[] = MANY, state: SessionState = 'awaiting', answer: () => Promise<Ack> = async () => ({ ok: true })): Promise<string[]> {
  const taken: string[] = [];
  const host = document.createElement('div');
  document.body.append(host);
  root = createRoot(host);
  const picking = { list: async () => models, change: (model: string) => (taken.push(model), answer()) };
  await act(async () => root!.render(<ModelName session={{ model: 'vendor-0/model-0', state, opened: 1 }} picking={picking} />));
  return taken;
}

const name = () => page.getByRole('button', { name: 'vendor-0/model-0: change the model' });
const field = () => page.getByRole('combobox', { name: 'Find a model' });
const focused = () => document.activeElement?.getAttribute('aria-label');
/** The option that Enter takes. */
const active = () => {
  const at = document.activeElement?.getAttribute('aria-activedescendant');
  return at ? document.getElementById(at)?.querySelector('.ex-models__name')?.textContent : undefined;
};

test('by the keyboard: Enter opens the list, typing narrows it, the arrows move, and Enter takes a model once', async () => {
  let answered: (ack: Ack) => void = () => {};
  const taken = await mount(MANY, 'awaiting', () => new Promise((resolve) => (answered = resolve)));
  await expect.element(name()).toBeVisible();
  await userEvent.tab();
  expect(focused()).toBe('vendor-0/model-0: change the model');
  await userEvent.keyboard('{Enter}');
  await expect.poll(focused).toBe('Find a model');
  // It opens on the model in use, among all of them.
  expect(document.querySelectorAll('[role="option"]')).toHaveLength(300);
  expect(active()).toBe('vendor-0/model-0');
  await userEvent.keyboard('vendor-1 28');
  await expect.poll(() => document.querySelectorAll('[role="option"]').length).toBe(5);
  expect(active()).toBe('vendor-1/model-28');
  await userEvent.keyboard('{ArrowUp}{ArrowDown}{ArrowDown}');
  await expect.poll(active).toBe('vendor-1/model-280');
  await userEvent.keyboard('{Enter}{Enter}');
  await expect.element(page.getByText('Changing to vendor-1/model-280…')).toBeVisible();
  expect(taken).toEqual(['vendor-1/model-280']);
  answered({ ok: true });
  // Taken, it closes, and the focus is where it was.
  await expect.poll(() => document.querySelector('[role="listbox"]')).toBe(null);
  await expect.poll(focused).toBe('vendor-0/model-0: change the model');
});

test('while a change is asked for the list stays, and says how it went to a person who has gone elsewhere', async () => {
  let answered: (ack: Ack) => void = () => {};
  const taken = await mount(MANY, 'awaiting', () => new Promise((resolve) => (answered = resolve)));
  document.body.append(Object.assign(document.createElement('textarea'), { ariaLabel: 'elsewhere' }));
  const elsewhere = page.getByRole('textbox', { name: 'elsewhere' });
  const take = async () => {
    await userEvent.click(name());
    await userEvent.keyboard('{ArrowDown}{Enter}{Escape}');
    await userEvent.click(elsewhere);
    await expect.element(page.getByText('Changing to vendor-1/model-1…')).toBeVisible();
  };
  await take();
  await act(async () => answered({ ok: true }));
  await expect.poll(() => document.querySelector('[role="listbox"]')).toBe(null);
  expect(focused()).toBe('elsewhere');
  // A message sent meanwhile went first, so the change was refused.
  await take();
  await act(async () => answered({ ok: false, refused: 'in-flight' }));
  await expect.element(page.getByText('not taken: something is still running')).toBeVisible();
  expect(focused()).toBe('elsewhere');
  await userEvent.click(elsewhere);
  await expect.poll(() => document.querySelector('[role="listbox"]')).toBe(null);
  expect(taken).toHaveLength(2);
});

test('by the mouse: a press takes a model, and a press outside closes the list and takes none', async () => {
  const taken = await mount();
  await userEvent.click(name());
  await userEvent.click(page.getByRole('option', { name: 'vendor-2/model-2', exact: false }).first());
  await expect.poll(() => taken).toEqual(['vendor-2/model-2']);
  await userEvent.click(name());
  await expect.element(field()).toBeVisible();
  await userEvent.click(document.body, { position: { x: 5, y: 500 } });
  await expect.poll(() => document.querySelector('[role="listbox"]')).toBe(null);
  expect(taken).toHaveLength(1);
});

test('the model in use can be taken again, and Escape or leaving by Tab closes the list and takes none', async () => {
  const taken = await mount();
  await userEvent.click(name());
  await userEvent.keyboard('{Enter}');
  await expect.poll(() => document.querySelector('[role="listbox"]')).toBe(null);
  expect(taken).toEqual(['vendor-0/model-0']);
  await userEvent.click(name());
  await userEvent.keyboard('{Escape}');
  await expect.poll(() => document.querySelector('[role="listbox"]')).toBe(null);
  await expect.poll(focused).toBe('vendor-0/model-0: change the model');
  document.body.append(Object.assign(document.createElement('button'), { ariaLabel: 'after it' }));
  await userEvent.click(name());
  await expect.poll(focused).toBe('Find a model');
  await userEvent.tab();
  await expect.poll(() => document.querySelector('[role="listbox"]')).toBe(null);
  expect(focused()).toBe('after it');
  expect(taken).toHaveLength(1);
});

test('a model in use that the server does not list leaves Enter nothing to take until a person moves', async () => {
  const taken = await mount(MANY.slice(1, 4));
  await userEvent.click(name());
  await expect.poll(focused).toBe('Find a model');
  await userEvent.keyboard('{Enter}');
  expect(active()).toBe(undefined);
  expect(taken).toEqual([]);
  await userEvent.keyboard('{ArrowDown}{Enter}');
  await expect.poll(() => taken).toEqual(['vendor-1/model-1']);
});

test('while a turn runs the list says when it can be done and takes nothing, and its Escape cancels no turn', async () => {
  const sent: (string | Command['kind'])[] = [];
  const host = document.createElement('div');
  document.body.append(host);
  root = createRoot(host);
  const picking = { list: async () => MANY, change: async (model: string): Promise<Ack> => (sent.push(model), { ok: true }) };
  await act(async () =>
    root!.render(
      <>
        <ModelName session={{ model: 'vendor-0/model-0', state: 'turn', opened: 1 }} picking={picking} />
        <Composer state="turn" phase="spec" phases={PHASES} dispatch={async (command) => (sent.push(command.kind), { ok: true })} />
      </>,
    ),
  );
  await userEvent.click(name());
  await expect.element(page.getByText('You can change the model when it is your turn again.')).toBeVisible();
  await userEvent.keyboard('{ArrowDown}{Enter}');
  await userEvent.click(page.getByRole('option', { name: 'vendor-2/model-2', exact: false }).first(), { force: true });
  await userEvent.keyboard('{Escape}');
  await expect.poll(() => document.querySelector('[role="listbox"]')).toBe(null);
  expect(document.querySelector('.ex-composer__state')?.textContent).toBe('working · esc cancels');
  expect(sent).toEqual([]);
});

test('a refusal is said in the list, which stays open', async () => {
  const taken = await mount(MANY, 'awaiting', async () => ({ ok: false, refused: 'no-such-model' }));
  await userEvent.click(name());
  await userEvent.keyboard('{ArrowDown}{Enter}');
  await expect.element(page.getByText('not taken: the server no longer lists that model')).toBeVisible();
  expect(taken).toEqual(['vendor-1/model-1']);
  await expect.element(field()).toBeVisible();
});

test('the list is asked for as the page opens and again as it is opened, and stands when the server then has none', async () => {
  const answers: (readonly Model[])[] = [MANY.slice(0, 2), MANY.slice(0, 3), []];
  let asked = 0;
  const host = document.createElement('div');
  document.body.append(host);
  root = createRoot(host);
  const picking = { list: async () => answers[asked++] ?? [], change: async (): Promise<Ack> => ({ ok: true }) };
  await act(async () => root!.render(<ModelName session={{ model: 'vendor-0/model-0', state: 'awaiting', opened: 1 }} picking={picking} />));
  const listed = () => document.querySelectorAll('[role="option"]').length;
  await userEvent.click(name());
  await expect.poll(listed).toBe(3);
  await userEvent.keyboard('{Escape}');
  await userEvent.click(name());
  await expect.poll(() => asked).toBe(3);
  expect(listed()).toBe(3);
});

test('the mark of a change says who gave the window, and states no guess', async () => {
  const host = document.createElement('div');
  root = createRoot(host);
  const said = async (windowBy: string) => {
    const node = { kind: 'model', id: '1', to: 'my-model', window: 128_000, windowBy, endedAt: 0, from: [1], needs: [] } as never;
    await act(async () => root!.render(<ModelChange node={node} />));
    return host.textContent?.replace('the model is my-model from here on · ', '');
  };
  expect(await said('reported')).toBe('it can take 128,000 tokens');
  expect(await said('kept')).toBe('the server does not say how much it can take, so the session goes on with 128,000 tokens');
  expect(await said('default')).toBe('this session sends it 128,000 tokens at most, which is the default, and the server offers more');
  for (const bound of ['flag', 'regimen']) expect(await said(bound)).toBe('this session sends it 128,000 tokens at most');
});

test('with no model but the one in use, the model is only a name', async () => {
  await mount(MANY.slice(0, 1));
  await expect.element(page.getByText('vendor-0/model-0')).toBeVisible();
  await new Promise((resolve) => setTimeout(resolve, 300));
  expect(document.querySelector('button')).toBe(null);
});

test('one listed model that is not in use is offered', async () => {
  const taken = await mount(MANY.slice(1, 2));
  await userEvent.click(name());
  await userEvent.keyboard('{ArrowDown}{Enter}');
  await expect.poll(() => taken).toEqual(['vendor-1/model-1']);
});

test('a list that failed as the page opened is asked for again after a turn, and once for a log read all at once', async () => {
  const answers: (readonly Model[])[] = [[], MANY.slice(0, 2)];
  let asked = 0;
  const host = document.createElement('div');
  document.body.append(host);
  root = createRoot(host);
  const picking = { list: async () => answers[asked++] ?? [], change: async (): Promise<Ack> => ({ ok: true }) };
  const stands = async (...states: SessionState[]) => {
    for (const state of states) await act(async () => root!.render(<ModelName session={{ model: 'vendor-0/model-0', state, opened: 1 }} picking={picking} />));
  };
  await stands('awaiting', 'turn', 'awaiting', 'turn', 'awaiting');
  await expect.poll(() => asked).toBe(1);
  expect(document.querySelector('button')).toBe(null);
  await stands('turn', 'awaiting');
  await expect.element(name()).toBeVisible();
  expect(asked).toBe(2);
});

test('a turn that failed at once, within one drawing of the page, has the list asked for again too', async () => {
  const answers: (readonly Model[])[] = [[], MANY.slice(0, 2)];
  let asked = 0;
  const host = document.createElement('div');
  document.body.append(host);
  root = createRoot(host);
  const picking = { list: async () => answers[asked++] ?? [], change: async (): Promise<Ack> => ({ ok: true }) };
  const show = (session: { readonly lastSettled?: number }) =>
    act(async () => root!.render(<ModelName session={{ model: 'vendor-0/model-0', state: 'awaiting', opened: 1, ...session }} picking={picking} />));
  await show({});
  await expect.poll(() => asked).toBe(1);
  expect(document.querySelector('button')).toBe(null);
  // The page never drew the turn: only what it settled as says that there was one.
  await show({ lastSettled: 7 });
  await expect.element(name()).toBeVisible();
  expect(asked).toBe(2);
});
