import { act } from 'react';
import type { ReactNode } from 'react';
import { createRoot } from 'react-dom/client';
import type { Root } from 'react-dom/client';
import { afterEach, beforeEach, expect, test, vi } from 'vitest';
import { page, userEvent } from 'vitest/browser';

import background from '../../../diet/formats/log/fixtures/valid/a-v7-call-started-in-the-background.jsonl?raw';
import messages from '../../../diet/formats/log/fixtures/valid/a-v53-messages-sent-while-a-turn-ran.jsonl?raw';
import ownCommands from '../../../diet/formats/log/fixtures/valid/the-operators-own-commands.jsonl?raw';
import { App } from '../App.tsx';
import { sha256 } from '../drive/files.ts';
import type { FileSource } from '../drive/files.ts';
import type { EventSourceLike, Web } from '../drive/http.ts';
import type { LogLine } from '../drive/log.ts';
import { png } from '../drive/png.ts';
import { placed } from '../drive/recorded.ts';
import { REPLAY_ONLY } from '../drive/replay-only.ts';
import { SCENE_PNG, SCENE_REF } from '../drive/screenshot.ts';
import { nativeShell } from '../drive/shell.ts';
import type { Ack, AsksFirst, Command, Prompt, Refusal, Uploaded } from '../drive/transport.ts';
import { fold } from '../session/fold.ts';
import type { Returned, SessionState } from '../session/fold.ts';
import { PHASE_PROPOSED, PHASE_RULED_CONTINUE } from '../drive/served/phase-proposal.ts';
import { TANGENT_OPEN } from '../drive/served/tangent.ts';
import { Day, EDITED, flag, MADE } from '../stories/day.ts';
import '../theme/tokens.css';
import '../theme/themes/index.ts';
import { Composer } from './Composer.tsx';
import { PHASES } from './phases.ts';
import { Preferred } from './Prefs.tsx';
import { SessionView } from './SessionView.tsx';
import type { SessionViewProps } from './SessionView.tsx';
import { ShellPages } from './ShellPages.tsx';
import { CONFIRM_AFTER_MS } from './typing.ts';

/**
 * The plain page under the browser's own keys, focus and layout: what its box says and does, where the focus is, and that
 * nothing which stands on it moves. Its box is today's in other words, so what both do is tested where the details are open.
 */

let root: Root | undefined;
let host: HTMLElement;
beforeEach(async () => {
  sessionStorage.clear();
  localStorage.clear();
  await page.viewport(1280, 800);
  host = document.createElement('div');
  document.body.append(host);
  root = createRoot(host);
});
afterEach(() => {
  act(() => root?.unmount());
  root = undefined;
  document.body.replaceChildren();
});

const draw = (node: ReactNode) => act(async () => root!.render(<Preferred>{node}</Preferred>));
const settle = (ms = 200) => new Promise((resolve) => setTimeout(resolve, ms));

/** The person scrolls the page BY so many pixels, with the scrollbar in hand. */
async function scroll(by: number): Promise<void> {
  const scrolled = new Promise((resolve) => window.addEventListener('scroll', resolve, { once: true }));
  window.dispatchEvent(new PointerEvent('pointerdown'));
  window.scrollBy(0, by);
  await scrolled;
  window.dispatchEvent(new PointerEvent('pointerup'));
}

/** The page of the session that LOG tells, and what it posts. */
async function session(log: readonly LogLine[], more: Partial<SessionViewProps> = {}): Promise<Command[]> {
  const sent: Command[] = [];
  await draw(
    <SessionView session={fold(log)} surface={{ curtain: true, gaps: false }} composer={{ phases: PHASES, tangents: true, dispatch: async (command) => (sent.push(command), { ok: true }) }} follow {...more} />,
  );
  return sent;
}

/** The page of a session that goes on as a drive's does: DAY so far, what each command DOES to it, and the PICTURES that it takes and holds. What it posts, and a way to show what the log says now. */
async function live(day: Day, does: (command: Command) => Partial<Extract<Ack, { ok: true }>> | void, pictures?: Album): Promise<{ readonly sent: Command[]; readonly show: () => Promise<unknown> }> {
  const sent: Command[] = [];
  const here = root;
  // What it says once its test has ended is drawn nowhere, and never on the page of the next one.
  const show = async () => {
    if (root === here) await session(day.log, { composer: { phases: PHASES, tangents: true, dispatch, ...(pictures ? { upload: pictures.upload } : {}) }, ...(pictures ? { files: pictures.files } : {}) });
  };
  const dispatch = async (command: Command) => {
    sent.push(command);
    const said = does(command);
    // A drive answers a moment later, and the log says so a moment after that.
    setTimeout(() => void show(), 20);
    return { ok: true as const, ...said };
  };
  await show();
  return { sent, show };
}

/** What a drive does with a message, one that is said meanwhile, and a stop. */
const asDriven = (day: Day) => (command: Command) => {
  const files = 'files' in command && command.kind !== 'undo' && command.files ? { files: command.files.map((digest) => ({ ...SCENE_REF, path: `files/${digest}`, sha256: digest })) } : {};
  if (command.kind === 'ask') day.asks(command.text, files);
  if (command.kind === 'steer') {
    day.adds(command.text, false, files);
    return { answer: { steer: day.log.at(-1)!.seq } };
  }
  if (command.kind !== 'cancel') return;
  for (const line of day.session().waiting) day.put({ kind: 'steer.returned', steer: line.steer });
  day.ends('cancelled');
};

/** The pictures that a session's drive holds: the scene, and each that it is sent. */
interface Album {
  readonly files: FileSource;
  readonly upload: (bytes: Uint8Array) => Promise<Uploaded>;
}
function album(): Album {
  const holds = new Map([[SCENE_REF.sha256, SCENE_PNG]]);
  return {
    files: async (digest) => (holds.has(digest) ? { kind: 'bytes', bytes: holds.get(digest)! } : { kind: 'not-found' }),
    upload: async (bytes) => {
      const digest = await sha256(bytes);
      holds.set(digest, bytes);
      return { ok: true, sha256: digest, bytes: bytes.length };
    },
  };
}

/** The page of DAY's session is loaded, again where one was there before: the tab keeps what it kept. */
function load(day: Day, pictures: Album) {
  act(() => root?.unmount());
  root = createRoot(host);
  return live(day, asDriven(day), pictures);
}

/** A small picture called NAME, of its own SHADE. */
const shot = (name: string, shade: number) => new File([png(8, 6, () => [shade, 90, 160]) as Uint8Array<ArrayBuffer>], name, { type: 'image/png' });
/** The person attaches FILES to what they write. */
const attach = (...files: readonly File[]) => userEvent.upload(document.querySelector<HTMLInputElement>('.ex-box input[type="file"]')!, [...files]);
/** What the pictures in the box are called, in their order; and what it says of those that are missing there. */
const inTheBox = () => [...document.querySelectorAll('.ex-box__files img')].map((picture) => picture.getAttribute('alt'));
const missing = () => [...document.querySelectorAll('.ex-box .ex-mark[data-lost]')].map((mark) => mark.textContent);

/** The box alone, in STATE, on a drive that refuses what REFUSES says: what it posts. */
async function box(state: SessionState, { refuses, returned = [] }: { readonly refuses?: (command: Command) => Refusal | undefined; readonly returned?: readonly Returned[] } = {}): Promise<Command[]> {
  const sent: Command[] = [];
  let steer = 10;
  const dispatch = async (command: Command) => {
    sent.push(command);
    const refused = refuses?.(command);
    return refused === undefined ? { ok: true as const, ...(command.kind === 'steer' ? { answer: { steer: (steer += 1) } } : {}) } : { ok: false as const, refused };
  };
  await draw(<Composer state={state} phase="spec" phases={PHASES} dispatch={dispatch} tangents returned={returned} slashCommands={async () => ({ commands: [{ name: 'explain', text: 'Explain this code.', from: 'person' }], left_out: [] })} />);
  return sent;
}

const field = () => page.getByRole('textbox', { name: 'your ask' });
const says = () => document.querySelector('.ex-box__says')?.textContent;
const focused = () => document.activeElement?.getAttribute('aria-label') ?? document.activeElement?.textContent;

test('the cursor stands in the box as the page opens, and a person who is somewhere else on it stays there', async () => {
  await session(flag().log);
  await expect.element(field()).toHaveFocus();
  act(() => root?.unmount());
  const other = document.createElement('input');
  document.body.append(other);
  other.focus();
  root = createRoot(host);
  await session(flag().log);
  expect(document.activeElement).toBe(other);
});

test('when the first connection fails, what is typed at once is in the box all the same, and goes once the session is there', async () => {
  let refuse: (() => void) | undefined;
  const web: Web = {
    // A stream that is refused, and a drive that answers nothing.
    EventSource: class implements EventSourceLike {
      readyState = 2;
      onopen: ((event: Event) => void) | null = null;
      onmessage: ((event: MessageEvent<string>) => void) | null = null;
      onerror: ((event: Event) => void) | null = null;
      constructor() {
        refuse = () => this.onerror?.(new Event('error'));
      }
      addEventListener(): void {}
      close(): void {}
    },
    fetch: async () => Promise.reject(new TypeError('Failed to fetch')),
  };
  await draw(<App drive web={web} />);
  const status = () => document.querySelector('.ex-status')?.textContent;
  expect(status()).toBe('Connecting…');
  refuse!();
  await expect.poll(status).toBe('The page cannot connect: the drive cannot be reached.Connect again');
  expect(says()).toBe('');
  await userEvent.keyboard('Add a flag.{Enter}');
  await expect.element(field()).toHaveValue('Add a flag.');
  expect(says()).toBe('What you typed is kept.');
  const sent = await session(new Day().log);
  await expect.element(field()).toHaveValue('Add a flag.');
  expect(says()).toBe('');
  await userEvent.click(field());
  await userEvent.keyboard('{Enter}');
  await expect.poll(() => sent).toEqual([{ kind: 'ask', text: 'Add a flag.' }]);
});

test('Esc while a turn runs asks for a second one, from anywhere on the page, and only that stops the turn', async () => {
  const sent = await box('turn');
  (document.activeElement as HTMLElement).blur();
  await userEvent.keyboard('{Escape}');
  await expect.poll(says).toBe('Press Esc again to stop.');
  await settle(600);
  expect(sent).toEqual([]);
  // The question lets go after three seconds, which a busy machine may need for one key. Then the next Esc asks again.
  const again = async () => (await userEvent.keyboard('{Escape}'), sent);
  await expect.poll(again, { interval: 700, timeout: 15_000 }).toEqual([{ kind: 'cancel' }]);
});

test('Stop and Send never take turns in one place, so a second click on one, fast or slow, is no click on the other', async () => {
  const day = new Day();
  const { sent } = await live(day, asDriven(day));
  const button = (name: string) => page.getByRole('button', { name, exact: true });
  const middle = (el: Element) => {
    const { x, y, width, height } = el.getBoundingClientRect();
    return [x + width / 2, y + height / 2] as const;
  };
  const under = ([x, y]: readonly [number, number]) => document.elementFromPoint(x, y)?.closest('button')?.getAttribute('aria-label');
  const send = middle(button('Send').element());
  await userEvent.keyboard('Explain it.');
  await userEvent.click(button('Send'));
  await expect.element(button('Stop')).toBeVisible();
  const stop = middle(button('Stop').element());
  // What a person who clicks once more would press now.
  expect(under(send)).toBe('Send');
  await expect.element(button('Send')).toBeDisabled();
  // Something typed moves neither of them.
  await userEvent.keyboard('Also be brief.');
  expect([middle(button('Send').element()), middle(button('Stop').element())]).toEqual([send, stop]);
  await userEvent.keyboard('{Enter}');
  await expect.poll(() => document.querySelector('.ex-said[data-waiting]')).not.toBeNull();
  // The message that waited is in the box again. Where Stop stood there is nothing to press.
  await userEvent.click(button('Stop'));
  await expect.element(field()).toHaveValue('Also be brief.');
  expect(under(stop)).toBeUndefined();
  expect(under(send)).toBe('Send');
  // Someone who clicks there once more, however slowly, writes on in the box all the same.
  await settle(CONFIRM_AFTER_MS);
  await userEvent.click(document.querySelector('.ex-box__stop')!);
  await expect.element(field()).toHaveFocus();
  expect(sent.map(({ kind }) => kind)).toEqual(['ask', 'steer', 'cancel']);
});

test('the second half of a double click is no press: it may land on something that was not there at the first', async () => {
  const day = flag(4);
  const { sent } = await live(day, () => undefined);
  await userEvent.dblClick(page.getByRole('button', { name: 'Stop', exact: true }));
  await settle();
  expect(sent).toEqual([{ kind: 'cancel' }]);
});

test('a question takes no answer before it could be read, so a second click, fast or slow, allows no command unseen', async () => {
  const day = flag(4);
  const answered: string[] = [];
  const asks = (id: string): Prompt => ({ request: 3, id, name: 'bash', arguments: JSON.stringify({ command: `rm ${id}` }), cwd: '~/projects/tally' });
  const approving = (id: string): NonNullable<SessionViewProps['approving']> => ({
    waiting: asks(id),
    decide: async (call) => {
      answered.push(call);
      if (call === 'first') setTimeout(() => void session(day.log, { approving: approving('second') }));
      return { ok: true };
    },
  });
  await session(day.log, { approving: approving('first') });
  const once = page.getByRole('button', { name: 'Yes', exact: true });
  await settle(CONFIRM_AFTER_MS);
  // The next question stands where this one stood, and the person clicks once more at that very moment.
  const clicked = new Promise<void>((resolve) => {
    new MutationObserver((_, watch) => {
      if (document.querySelector('.ex-question pre')?.textContent !== 'rm second') return;
      watch.disconnect();
      (once.element() as HTMLElement).click();
      resolve();
    }).observe(document.body, { subtree: true, childList: true, characterData: true });
  });
  await userEvent.click(once);
  await clicked;
  await settle(CONFIRM_AFTER_MS);
  expect(answered).toEqual(['first']);
  await userEvent.click(once);
  await expect.poll(() => answered).toEqual(['first', 'second']);
});

test('a question that comes again is another one, also where the page hears of the answer and of it at once: it says so, and takes an answer', async () => {
  const day = flag(4);
  const answered: number[] = [];
  const asks = (again: number): Prompt => ({
    request: 3,
    id: 'write-1',
    name: 'write',
    arguments: '{"path":"plan.md","content":"new\\n"}',
    cwd: '~/projects/tally',
    replaces: { text: again === 0 ? 'old\n' : `mine, ${again}\n` },
    ...(again === 0 ? {} : { again }),
  });
  const approving = (again: number): NonNullable<SessionViewProps['approving']> => ({
    waiting: asks(again),
    decide: async () => {
      answered.push(again);
      if (again < 2) setTimeout(() => void session(day.log, { approving: approving(again + 1) }));
      return { ok: true };
    },
  });
  await session(day.log, { approving: approving(0) });
  const says = () => document.querySelector('.ex-question')?.textContent;
  const yes = page.getByRole('button', { name: 'Yes', exact: true });
  expect(says()).not.toContain('since you were asked');
  for (const again of [1, 2]) {
    await settle(CONFIRM_AFTER_MS);
    await userEvent.click(yes);
    await expect.poll(says).toContain(`mine, ${again}`);
    expect(says()).toContain('The file has changed since you were asked. This is the change now.');
  }
  await settle(CONFIRM_AFTER_MS);
  await userEvent.click(yes);
  await expect.poll(() => answered).toEqual([0, 1, 2]);
});

test('a line tells how long a call ran, and not how long the person thought about it', async () => {
  const day = new Day({ version: 61, levers: { approval: 'ask' } }).asks('Install it.').step({ calls: [{ name: 'bash', args: { command: 'npm install' } }] });
  const request = day.log.findLast((line) => line.kind === 'request')!.seq;
  const npm: Prompt = { request, id: 'call-1', name: 'bash', arguments: '{"command":"npm install"}', cwd: '~/projects/tally' };
  const seconds = () => Number.parseInt(document.querySelector('.ex-line__time')?.textContent ?? '0', 10);
  await session(day.log, { approving: { waiting: npm } });
  await settle(3_100);
  await session(day.log, { approving: { waiting: undefined } });
  expect(document.querySelector('.ex-did')?.textContent).toContain('Running');
  expect(seconds()).toBeLessThan(3);
  // The same on the other page, and on this one again.
  await userEvent.click(page.getByRole('button', { name: 'Details', exact: true }));
  expect(document.querySelector('.ex-elapsed')?.textContent).toMatch(/^running · (\d+ ms|[0-2]\.\d s)$/);
  await userEvent.click(page.getByRole('button', { name: 'close details' }));
  expect(seconds()).toBeLessThan(3);
  const ended = async (more: Record<string, unknown>) => {
    const line = { kind: 'tool_call', request, turn: 1, id: 'call-1', name: 'bash', arguments: npm.arguments, ...more };
    await session([...day.log, { seq: day.log.length, t: day.log.at(-1)!.t + 60_000, ...line } as unknown as LogLine]);
    return document.querySelector('.ex-did')?.textContent;
  };
  expect(await ended({ outcome: 'refused', reason: 'declined' })).toMatch(/you said no$/);
  expect(await ended({ outcome: 'cancelled' })).toMatch(/the turn was stopped$/);
  expect(await ended({ outcome: 'ran', exit: 0, stdout: '', stderr: '', shown: '', approval: { scope: 'once', decided_at: day.log.at(-1)!.t + 50_000 } })).toMatch(/npm install10 s$/);
}, 20_000);

test('someone who presses an answer again and again gives it once, as soon as the question could be read', async () => {
  const answered: string[] = [];
  const at: number[] = [];
  const npm: Prompt = { request: 3, id: 'first', name: 'bash', arguments: '{"command":"npm install"}', cwd: '~/projects/tally' };
  const came = performance.now();
  await session(flag(4).log, { approving: { waiting: npm, decide: async (call) => (answered.push(call), at.push(performance.now()), { ok: true }) } });
  const once = page.getByRole('button', { name: 'Yes', exact: true }).element();
  // Ten presses, four in a second. To the browser that is one double click which goes on and on.
  for (let press = 1; press <= 10; press += 1) {
    act(() => void once.dispatchEvent(new MouseEvent('click', { bubbles: true, cancelable: true, detail: press })));
    await settle(250);
  }
  expect(answered).toEqual(['first']);
  expect(at[0]! - came).toBeGreaterThanOrEqual(CONFIRM_AFTER_MS);
});

test('the second half of a double click on an answer gives it no second time, while the question still stands there', async () => {
  const sent = await session(PHASE_PROPOSED);
  await settle(CONFIRM_AFTER_MS);
  await userEvent.dblClick(page.getByRole('button', { name: 'Yes, go on' }));
  await settle();
  expect(sent.map(({ kind }) => kind)).toEqual(['ratify-phase', 'steer']);
  // The mouse took the keyboard from nobody.
  await expect.element(field()).toHaveFocus();
});

test('a second press of a button is no Enter in the box, where the first one has brought the keyboard', async () => {
  const enter = () => act(() => void document.activeElement!.dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', bubbles: true, cancelable: true })));
  // The message is in the box to be changed, and the keyboard with it.
  const failed = await session(flag().asks('Now release it.').fails('server', 'out of memory').ends('failed').log);
  const change = page.getByRole('button', { name: 'Change it first' }).element() as HTMLElement;
  change.focus();
  await act(async () => change.click());
  await expect.element(field()).toHaveFocus();
  enter();
  expect(failed).toEqual([]);
  await expect.element(field()).toHaveValue('Now release it.');
  // Half a draft stands in the box, and Stop is gone after the first press.
  await userEvent.fill(field(), 'Half a draft');
  const day = flag(4);
  const { sent } = await live(day, asDriven(day));
  const once = new Promise<void>((resolve) => field().element().addEventListener('focusin', () => (enter(), resolve()), { once: true }));
  const stop = page.getByRole('button', { name: 'Stop', exact: true }).element() as HTMLElement;
  stop.focus();
  await userEvent.keyboard('{Enter}');
  await once;
  await settle(CONFIRM_AFTER_MS);
  expect(sent).toEqual([{ kind: 'cancel' }]);
  enter();
  await expect.poll(() => sent.at(-1)).toEqual({ kind: 'ask', text: 'Half a draft' });
});

test('the mouse takes the keyboard from nobody: whoever writes in the box writes on after a click', async () => {
  const day = flag(4);
  await live(day, () => undefined);
  await userEvent.keyboard('Also ');
  // The model is not done with it yet, so the button is still there.
  await userEvent.click(page.getByRole('button', { name: 'Stop', exact: true }));
  await userEvent.keyboard('be brief.');
  await expect.element(field()).toHaveValue('Also be brief.');
  // The second half of a double click on Send is on a button that is switched off by then.
  await userEvent.dblClick(page.getByRole('button', { name: 'Send' }));
  await expect.element(page.getByRole('button', { name: 'Send' })).toBeDisabled();
  await settle();
  await expect.element(field()).toHaveFocus();
  // Or it is on the bare page, where the button was that is gone since the first. The browser takes the focus away for that.
  const pressOn = async (...places: readonly Element[]) => {
    for (const place of places) place.dispatchEvent(new PointerEvent('pointerdown', { bubbles: true }));
    act(() => (field().element() as HTMLElement).blur());
    await settle();
  };
  await pressOn(page.getByRole('button', { name: 'Stop', exact: true }).element(), document.body);
  await expect.element(field()).toHaveFocus();
  // Later, someone presses there because they want to be there.
  await settle(CONFIRM_AFTER_MS);
  await pressOn(document.body);
  await expect.element(field()).not.toHaveFocus();
  // From somewhere else on the page, a press on a button of the box is a press in the box.
  await userEvent.click(page.getByRole('button', { name: /^Ran cargo test/ }));
  await expect.element(field()).not.toHaveFocus();
  await userEvent.click(page.getByRole('button', { name: 'Stop', exact: true }));
  await expect.element(field()).toHaveFocus();
});

test('the keyboard is in the box again once what was pressed with it is gone or switched off', async () => {
  const day = new Day();
  const { sent, show } = await live(day, asDriven(day));
  /** Press the button NAME by the keyboard, as someone does who came to it with Tab. */
  const press = async (name: string | RegExp) => {
    const button = page.getByRole('button', { name, exact: true });
    await expect.element(button).toBeVisible();
    (button.element() as HTMLElement).focus();
    await userEvent.keyboard('{Enter}');
  };
  await userEvent.keyboard('Explain it.');
  await press('Send');
  await expect.element(page.getByRole('button', { name: 'Stop', exact: true })).toBeVisible();
  await expect.element(field()).toHaveFocus();
  await userEvent.keyboard('Also be brief.{Enter}');
  await press(/^Take back/);
  day.put({ kind: 'steer.returned', steer: day.session().waiting[0]!.steer });
  await show();
  await expect.element(field()).toHaveFocus();
  day.ends().asks('Now release it.').fails('server', 'out of memory').ends('failed');
  await show();
  await press('Ask again');
  await expect.poll(() => sent.map(({ kind }) => kind)).toEqual(['ask', 'steer', 'take-back', 'ask']);
  await expect.element(field()).toHaveFocus();
  await press('Stop');
  await expect.poll(() => document.querySelector('[aria-label="Stop"]')).toBeNull();
  await expect.element(field()).toHaveFocus();
});

test('an answered question gives the keyboard back to the box, and one that the person opened takes it', async () => {
  await session(PHASE_PROPOSED);
  const yes = page.getByRole('button', { name: 'Yes, go on' });
  // It came by itself, and took nobody away from the box.
  await expect.element(field()).toHaveFocus();
  (yes.element() as HTMLElement).focus();
  await session(PHASE_RULED_CONTINUE);
  await expect.element(field()).toHaveFocus();
  await session(TANGENT_OPEN);
  (page.getByRole('button', { name: 'End it…' }).element() as HTMLElement).focus();
  await userEvent.keyboard('{Enter}');
  await expect.poll(() => document.activeElement?.closest('.ex-question')).not.toBeNull();
});

test('someone who left a button by themselves is not taken to the box when it goes', async () => {
  const day = flag(4).adds('Also be brief.');
  await session(day.log);
  const back = page.getByRole('button', { name: /^Take back/ }).element() as HTMLElement;
  back.focus();
  back.blur();
  await settle(50);
  day.put({ kind: 'steered', turn: 1, steer: day.session().waiting[0]!.steer });
  await session(day.log);
  expect(document.querySelector('[aria-label^="Take back"]')).toBeNull();
  await settle(50);
  expect(document.activeElement).toBe(document.body);
});

test('the box says what Enter does with a command, and why one was not taken', async () => {
  const sent = await box('awaiting', { refuses: (command) => (command.kind === 'shell' ? 'no-commands' : undefined) });
  await userEvent.keyboard('!ls');
  await expect.poll(says).toBe('Enter runs this in the project folder.');
  await expect.element(page.getByRole('button', { name: 'Run' })).toBeVisible();
  await userEvent.keyboard('{Enter}');
  await expect.poll(says).toBe('Not taken: this session has no project folder, so it runs no commands.');
  await userEvent.clear(page.getByRole('textbox'));
  await userEvent.keyboard('/exp');
  await expect.poll(says).toBe('Enter takes it. Esc closes the list.');
  await userEvent.keyboard('{Enter}');
  await expect.poll(says).toBe('This is the text of /explain. Enter sends it.');
  await userEvent.clear(field());
  await userEvent.keyboard('/refill');
  await expect.poll(says).toBe('Enter takes it. Esc closes the list.');
  await userEvent.keyboard('{Escape}');
  await expect.poll(says).toBe('Enter makes room: the model goes on from notes on the older messages.');
  await userEvent.keyboard('{Enter}');
  await expect.poll(() => sent.at(-1)).toEqual({ kind: 'meditation' });
});

test('no field checks the spelling, on either page: the app’s WebKit would make other quotes and dashes of what is typed', async () => {
  await session(flag().log);
  const fields = () => [...document.querySelectorAll<HTMLElement>('textarea, input[type="text"]')].map((one) => [one.getAttribute('aria-label') ?? one.id, one.spellcheck]);
  expect(fields()).toEqual([['your ask', false]]);
  await userEvent.click(page.getByRole('button', { name: 'Details' }));
  expect(fields().length).toBeGreaterThan(1);
  expect(fields().filter(([, checked]) => checked)).toEqual([]);
});

test('a message whose picture the drive does not take stays in the box, and the box says what to do', async () => {
  const sent = await box('awaiting', { refuses: () => 'outside-read-scope' });
  await userEvent.keyboard('Make it like ~/mock.png.{Enter}');
  await expect.poll(says).toBe('Not taken: a picture that the message names is outside the folders that this session may read. Attach the picture itself.');
  await expect.element(field()).toHaveValue('Make it like ~/mock.png.');
  expect(sent).toEqual([{ kind: 'ask', text: 'Make it like ~/mock.png.' }]);
});

test('a message that names no file goes, and the box says on both pages that no picture went along, until the person writes on', async () => {
  const day = flag();
  const drive = asDriven(day);
  const { sent } = await live(day, (command) => (void drive(command), { answer: { seq: 9, turn: 2, no_such_file: ['icon.png'] } }));
  const line = () => document.querySelector('.ex-composer__state')?.textContent;
  await userEvent.click(field());
  await userEvent.keyboard('Save it as icon.png.{Enter}');
  await expect.poll(says).toBe('No picture went along for “icon.png”, because there is no such file.');
  await expect.element(field()).toHaveValue('');
  expect(sent).toEqual([{ kind: 'ask', text: 'Save it as icon.png.' }]);
  await userEvent.click(page.getByRole('button', { name: 'Details', exact: true }));
  await expect.poll(line).toContain(' · no picture went along for “icon.png”, because there is no such file');
  await userEvent.click(page.getByRole('button', { name: 'close details' }));
  await userEvent.click(field());
  await userEvent.keyboard('A');
  await expect.poll(says).toBe('');
});

test('/pin keeps a fact for the model, and the box says so until the person writes on', async () => {
  const sent = await box('awaiting');
  await userEvent.keyboard('/pin Use pnpm.');
  await expect.poll(says).toBe('Enter pins this, and the model keeps it.');
  await userEvent.keyboard('{Enter}');
  await expect.poll(() => sent).toEqual([{ kind: 'pin', text: 'Use pnpm.' }]);
  await expect.element(field()).toHaveValue('');
  await expect.poll(says).toBe('It is pinned. The model gets it with your next message, and keeps it.');
  await userEvent.keyboard('N');
  await expect.poll(says).toBe('');
});

test('a / and Enter alone change nothing, and a /refill that comes too early is told what to do first', async () => {
  const sent: Command[] = [];
  const dispatch = async (command: Command) => (sent.push(command), { ok: false as const, refused: 'nothing-to-meditate' as const });
  await session(new Day().log, { composer: { phases: PHASES, tangents: true, slashCommands: async () => ({ commands: [], left_out: [] }), dispatch } });
  await userEvent.keyboard('/');
  await expect.poll(() => document.querySelectorAll('[role="option"]').length).toBe(3);
  await userEvent.keyboard('{Enter}');
  await expect.element(field()).toHaveValue('/pin ');
  expect(sent).toEqual([]);
  await userEvent.clear(field());
  await userEvent.keyboard('/refill{Enter}');
  await expect.poll(says).toBe('The model has no notes to go on from yet. Type /pin and what it must keep, and then try again.');
  expect(sent).toEqual([{ kind: 'meditation' }]);
});

test('a message that the model never read is in the box again, and the box says why until it goes', async () => {
  const sent = await box('turn');
  await userEvent.keyboard('Use pnpm.{Enter}');
  await expect.element(field()).toHaveValue('');
  const back: readonly Returned[] = [{ steer: 11, text: 'Use pnpm.' }];
  await draw(<Composer state="awaiting" phase="spec" phases={PHASES} dispatch={async (command) => (sent.push(command), { ok: true })} tangents returned={back} />);
  await expect.element(field()).toHaveValue('Use pnpm.');
  await expect.poll(says).toBe('This came back, because the model had not read it.');
  await userEvent.keyboard('{Enter}');
  await expect.poll(() => sent.at(-1)).toEqual({ kind: 'ask', text: 'Use pnpm.' });
  await expect.poll(says).toBe('');
});

/** What a drive does with an undo, also: the files that went back, and the ones that stay. */
const alsoUndoes = (day: Day, more: Record<string, unknown> = {}) => (command: Command) => {
  if (command.kind === 'undo') day.undoes(more);
  else return asDriven(day)(command);
};
const undoButton = (name = 'Undo') => page.getByRole('button', { name, exact: true });
/** The same after an undo, until something new is asked. */
const TOO = 'Undo this turn too';
/** A turn in which the person says ASKS, and the model answers. */
const turnOf = (day: Day, asks: string) => day.asks(asks).step({ says: 'Done.' }).ends();

test('Undo under the last turn takes it back: the words are in the box, to be changed and sent, and a line says what became of the files', async () => {
  const day = turnOf(turnOf(new Day(), 'Add a flag.').changes([{ path: 'a.ts', added: 5, removed: 0 }]), 'Now rename it.').changes([{ path: 'a.ts', added: 1, removed: 1 }, { path: 'b.ts', added: 2, removed: 0 }]);
  const { sent } = await live(day, alsoUndoes(day, { back: ['a.ts', 'b.ts'], left: [{ path: '.env', why: 'ignored' }] }));
  // It stands beside the files of that turn, under it and under no other.
  expect([...document.querySelectorAll('.ex-came__row')].map((row) => row.textContent)).toEqual(['Changed 1 file+5 5 lines added, 0 lines taken out', 'Changed 2 files+3 −13 lines added, 1 line taken outUndo']);
  await settle(CONFIRM_AFTER_MS);
  await userEvent.click(undoButton());
  await expect.element(field()).toHaveValue('Now rename it.');
  await expect.element(field()).toHaveFocus();
  expect(says()).toBe('The model no longer has this. You can change it and send it.');
  await expect.poll(() => document.querySelector('.ex-undone > .ex-line')?.textContent).toBe('You took backNow rename it.2 files are as before');
  expect(document.querySelector('.ex-undone > .ex-mark')?.textContent).toBe('.env stays as it is, because git ignores it, so there is no copy of what it was.');
  expect([...document.querySelectorAll('.ex-said')].map((said) => said.textContent)).toEqual(['Add a flag.']);
  await userEvent.keyboard(' To --json.');
  expect(says()).toBe('');
  await userEvent.keyboard('{Enter}');
  await expect.poll(() => sent).toEqual([{ kind: 'undo', turn: 2 }, { kind: 'ask', text: 'Now rename it. To --json.' }]);
  // The model works now, and there is nothing to press.
  await expect.element(undoButton()).not.toBeInTheDocument();
});

test('another undo takes the turn before that, and its words take the place of the later ones, unless the person changed those', async () => {
  const day = turnOf(turnOf(turnOf(new Day(), 'One.'), 'Two.'), 'Three.');
  const { sent } = await live(day, alsoUndoes(day));
  const goesBack = async (to: string, named?: string) => {
    await settle(CONFIRM_AFTER_MS);
    await userEvent.click(undoButton(named));
    await expect.element(field()).toHaveValue(to);
  };
  await goesBack('Three.');
  await goesBack('Two.', TOO);
  await userEvent.keyboard(' And a half.');
  await goesBack('One.\n\nTwo. And a half.', TOO);
  expect(sent).toEqual([3, 2, 1].map((turn) => ({ kind: 'undo', turn })));
  await expect.poll(() => [...document.querySelectorAll('.ex-undone .ex-line__what')].map((line) => line.textContent)).toEqual(['One.', 'Two.', 'Three.']);
  await expect.element(undoButton(TOO)).not.toBeInTheDocument();
  // What left the box is in the line of its turn, and goes back from there.
  await userEvent.click(page.getByRole('button', { name: /^You took back Three/ }));
  await userEvent.click(page.getByRole('button', { name: 'Put it back in the box' }));
  await expect.element(field()).toHaveValue('Three.\n\nOne.\n\nTwo. And a half.');
  // Something new was asked: the next undo is a first one again.
  await session(turnOf(day, 'Four.').log);
  await expect.element(undoButton()).toBeVisible();
  // A page that draws nothing for a while, as one in the background does, has it right too.
  await session(turnOf(day, 'Five.').undoes().log);
  await expect.element(undoButton(TOO)).toBeVisible();
});

test('a second press on Undo, fast or slow, takes no second turn before a person could see that the first is gone', async () => {
  const day = turnOf(turnOf(new Day(), 'One.'), 'Two.');
  const { sent } = await live(day, alsoUndoes(day));
  await settle(CONFIRM_AFTER_MS);
  await userEvent.dblClick(undoButton());
  await expect.poll(() => document.querySelectorAll('.ex-undone').length).toBe(1);
  await userEvent.click(undoButton(TOO));
  await settle(CONFIRM_AFTER_MS);
  expect(sent).toEqual([{ kind: 'undo', turn: 2 }]);
  await userEvent.click(undoButton(TOO));
  await expect.poll(() => sent.at(-1)).toEqual({ kind: 'undo', turn: 1 });
});

/** The page of DAY on a drive that answers when the test says so. */
async function asking(day: Day) {
  const sent: Command[] = [];
  let answers: (ack: Ack) => void = () => {};
  const composer = { phases: PHASES, tangents: true, slashCommands: async () => ({ commands: [], left_out: [] }), dispatch: (command: Command) => (sent.push(command), new Promise<Ack>((resolve) => (answers = resolve))) };
  const at = () => session(day.log, { composer });
  await at();
  const undone = (asks?: AsksFirst) => answers(asks ? { ok: false, refused: 'asks-first', asks } : { ok: true });
  /** The person presses Undo, and the drive ASKS first. */
  const press = async (asks: AsksFirst) => {
    await settle(CONFIRM_AFTER_MS);
    await userEvent.click(undoButton());
    undone(asks);
    await settle(CONFIRM_AFTER_MS);
  };
  return { sent, at, undone, press, question: page.getByRole('alertdialog') };
}
const COMMAND = { name: 'bash', args: { command: 'npm run format' }, gave: '' };
/** A turn whose command changed PATHS. */
const formatted = (...paths: string[]) =>
  new Day().asks('Format it.').step({ calls: [COMMAND] }).step({ says: 'Done.' }).ends().changes(paths.map((path) => ({ path, added: 1, removed: 1, by_command: true })));
const FEW: AsksFirst = { byCommand: ['a.ts'], more: 0 };

test('what the drive asks before an undo stands over the box, and Cancel and Esc leave everything', async () => {
  const day = formatted();
  const { sent, at, undone, press, question } = await asking(day);
  await press({ byCommand: Array.from({ length: 7 }, (_, i) => `b-${i}.ts`), more: 2 });
  await expect.element(question).toHaveAccessibleName('undo the last turn');
  await expect.element(question).toHaveAccessibleDescription(/^These files changed while a command or a tool ran: b-0\.ts .* and 4 more If you saved something in one of them then, .* Files that git ignores, such as \.env or node_modules, are not looked at\. They stay as they are\.$/);
  expect([...document.querySelectorAll('.ex-question li')].map((file) => file.textContent)).toEqual(['b-0.ts', 'b-1.ts', 'b-2.ts', 'b-3.ts', 'b-4.ts', 'and 4 more']);
  expect([...document.querySelectorAll('.ex-question button')].map((answer) => answer.textContent)).toEqual(['Undo the turn', 'Undo, but leave these files', 'Cancel']);
  await userEvent.click(page.getByRole('button', { name: 'Cancel' }));
  await expect.element(question).not.toBeInTheDocument();
  await expect.element(field()).toHaveFocus();
  // The command asks the same, and the keyboard is at the question then. After a no it is out of the box.
  await userEvent.keyboard('/undo{Enter}');
  undone(FEW);
  await expect.element(question).toHaveFocus();
  // It is at no answer yet, so whoever begins to type now presses none. Tab goes to the first of them.
  await settle(CONFIRM_AFTER_MS);
  await userEvent.keyboard('And then the tests.{Enter}');
  await expect.element(question).toBeVisible();
  expect(sent).toHaveLength(2);
  await userEvent.keyboard('{Tab}');
  await expect.element(page.getByRole('button', { name: 'Undo the turn' })).toHaveFocus();
  await userEvent.keyboard('{Escape}');
  await expect.element(question).not.toBeInTheDocument();
  await expect.element(field()).toHaveValue('');
  await expect.element(field()).toHaveFocus();
  // Whoever writes on while the drive looks is not taken away from the box: a space would answer the question.
  await settle(CONFIRM_AFTER_MS);
  await userEvent.click(undoButton());
  await userEvent.keyboard('And then');
  undone(FEW);
  await expect.element(question).toBeVisible();
  await userEvent.keyboard(' the tests.');
  await expect.element(field()).toHaveValue('And then the tests.');
  // A question that another turn has made pointless goes, and does not come back. Nor does one come for a turn that is not the last now.
  day.asks('Go on.');
  await at();
  await expect.element(question).not.toBeInTheDocument();
  day.step({ says: 'Done.' }).ends().undoes();
  await at();
  await expect.element(undoButton(TOO)).toBeVisible();
  await expect.element(question).not.toBeInTheDocument();
  await settle(CONFIRM_AFTER_MS);
  await userEvent.click(undoButton(TOO));
  day.asks('Go on.');
  await at();
  undone(FEW);
  await settle(50);
  await expect.element(question).not.toBeInTheDocument();
  expect(sent).toEqual(Array.from({ length: 4 }, () => ({ kind: 'undo', turn: 1 })));
});

test('a yes takes the turn back, and until the drive has answered the question says that it is at work', async () => {
  const day = formatted('a.ts');
  const { sent, at, undone, press, question } = await asking(day);
  await press(FEW);
  await userEvent.click(page.getByRole('button', { name: 'Undo the turn' }));
  await expect.element(page.getByRole('button', { name: 'Undoing the turn…' })).toBeDisabled();
  expect(says()).toBe('Undoing the turn…');
  await userEvent.keyboard('{Escape}');
  day.undoes({ back: ['a.ts'], kept_in: '~/logs/undone-1-1', stopped: ['npm run dev -- --port 5190\n'] });
  await at();
  await expect.element(question).toBeVisible();
  undone();
  await expect.element(question).not.toBeInTheDocument();
  await expect.element(field()).toHaveValue('Format it.');
  expect(sent).toEqual([{ kind: 'undo', turn: 1 }, { kind: 'undo', turn: 1, files: 'back' }]);
  // The question had promised the folder, so nobody has to open the line for it.
  const marks = [...document.querySelectorAll('.ex-undone > .ex-mark')].map((mark) => mark.textContent);
  expect(marks).toEqual(['The undo stopped a command that still ran in the background: npm run dev -- --port 5190', 'What the turn had written is in this folder: ~/logs/undone-1-1']);
  // The line of the turn opens to its answer too, and says what an undo does not look at.
  await userEvent.click(page.getByRole('button', { name: /^You took back/ }));
  await expect.poll(() => document.querySelector('.ex-undone > .ex-under')?.textContent).toMatch(/^Format it\.Done\.The model has nothing of this turn\..*As before the turn:a\.tsFiles that git ignores, such as \.env or node_modules, are not looked at\./);
});

test('the files that a command changed can stay while the turn goes, and then the folder of the copies is in the opened line', async () => {
  const day = formatted('a.ts');
  const { sent, at, undone, press } = await asking(day);
  await press(FEW);
  await userEvent.click(page.getByRole('button', { name: 'Undo, but leave this file' }));
  await expect.poll(() => sent.at(-1)).toEqual({ kind: 'undo', turn: 1, files: 'leave' });
  day.undoes({ back: ['b.ts'], left: [{ path: 'a.ts', why: 'as-asked' }], kept_in: '~/logs/undone-1-1' });
  await at();
  undone();
  const marks = () => [...document.querySelectorAll<HTMLElement>('.ex-undone > .ex-mark')];
  await expect.poll(() => marks().map((mark) => mark.textContent)).toEqual(['a.ts stays as it is, as you asked.']);
  expect(marks().some((mark) => mark.dataset['lost'] !== undefined), 'nothing to warn of').toBe(false);
  await userEvent.click(page.getByRole('button', { name: /^You took back/ }));
  await expect.poll(() => document.querySelector('.ex-undone > .ex-under')?.textContent).toContain('What the turn had written is in this folder:~/logs/undone-1-1Not as before the turn:a.ts, because you asked for that');
});

test('where no file can go back, the question is whether the conversation goes alone, and the files are named', async () => {
  const day = turnOf(new Day(), 'Set the port.');
  const { sent, at, undone, press, question } = await asking(day);
  await press({ left: [{ path: '.env', why: 'ignored' }, { path: 'a.ts', why: 'changed-since' }], more: 0 });
  await expect.element(question).toHaveAccessibleName('take back only the conversation');
  expect(document.querySelector('.ex-question')?.textContent).toBe('Take back only the conversation?No file can go back..env stays as it is, because git ignores it, so there is no copy of what it was.a.ts stays as it is, because it was changed after the turn.Take back the conversationCancel');
  await userEvent.click(page.getByRole('button', { name: 'Cancel' }));
  await press({ left: [{ path: 'a.ts' }], more: 3, allStay: 'The turn switched the project to another branch, other.' });
  expect(document.querySelector('.ex-question')?.textContent).toBe('Take back only the conversation?No file can go back. The turn switched the project to another branch, other. These files stay as they are:a.tsand 3 moreTake back the conversationCancel');
  await userEvent.click(page.getByRole('button', { name: 'Take back the conversation' }));
  await expect.element(page.getByRole('button', { name: 'Taking back the conversation…' })).toBeDisabled();
  expect(sent.at(-1)).toEqual({ kind: 'undo', turn: 1, files: 'leave' });
  // The files are named after it too.
  day.undoes({ all_stay: 'The turn switched the project to another branch, other.', left: ['a.ts', 'b.ts', 'c.ts', 'd.ts'].map((path) => ({ path })), left_more: 3 });
  await at();
  undone();
  await expect.poll(() => document.querySelector('.ex-undone > .ex-mark')?.textContent).toBe('a.ts, b.ts, c.ts and 4 more stay as the turn left them. The turn switched the project to another branch, other.');
  await userEvent.click(page.getByRole('button', { name: /^You took back/ }));
  await expect.poll(() => document.querySelector('.ex-undone > .ex-under')?.textContent).toContain('Not as before the turn:a.tsb.tsc.tsd.ts3 more');
});

test('where the tool of a server ran, the question and the line of the turn say that what it did elsewhere stays', async () => {
  const notes = { name: 'notes', tools: ['mcp__notes__add'], titles: ['Add a note'], tools_sha256: 'a'.repeat(64), tools_tokens: 240 };
  const day = new Day({ version: 60, mcp_servers: [notes] }).asks('Note it.').step({ calls: [{ name: 'mcp__notes__add', args: { text: 'Buy milk.' }, gave: 'It is noted.' }] }).step({ says: 'Noted.' }).ends();
  const { at, undone, press, question } = await asking(day);
  const stays = 'What the tools of notes did outside the project folder, such as making a ticket, stays as it is.';
  for (const asks of [FEW, { left: [{ path: 'a.ts' }], more: 0 }] as const) {
    await press(asks);
    await expect.element(question).toHaveAccessibleDescription(new RegExp(`${stays}$`));
    await userEvent.click(page.getByRole('button', { name: 'Cancel' }));
  }
  // The drive asks nothing where the turn changed no file.
  await settle(CONFIRM_AFTER_MS);
  await userEvent.click(undoButton());
  day.undoes();
  await at();
  undone();
  await expect.poll(() => [...document.querySelectorAll('.ex-undone > .ex-mark')].map((mark) => mark.textContent)).toEqual([stays]);
});

/** Does IN a window of WIDTH what the test is about, and gives it its size back. */
async function inWindow(width: number, does: () => Promise<void>) {
  const was = [window.innerWidth, window.innerHeight] as const;
  await page.viewport(width, 780);
  try {
    await does();
  } finally {
    await page.viewport(...was);
  }
}

test('in a narrow window a long path or a long name breaks in the question, and pushes no answer out of it', async () => {
  await inWindow(390, async () => {
    const { press } = await asking(formatted());
    const within = (el: Element) => {
      const { left, right } = el.getBoundingClientRect();
      return left >= 0 && right <= 390;
    };
    const wide = () => [...document.querySelectorAll('.ex-question :is(button, code, p)')].filter((el) => !within(el)).map((el) => el.textContent);
    await press({ left: [], more: 0, allStay: `The turn switched the project to another branch, ${'a'.repeat(90)}.` });
    expect(wide(), 'a long name of a branch').toEqual([]);
    await userEvent.click(page.getByRole('button', { name: 'Cancel' }));
    await press({ byCommand: [`services/${'customer-account/src/main/java/com/example/'.repeat(3)}CustomerAccountServiceImplTest.java`], more: 0 });
    expect(wide(), 'a long path').toEqual([]);
    expect(document.documentElement.scrollWidth).toBe(390);
  });
});

test('what the box says stands between its buttons and moves nothing, and where there is no room for it there it has a row over them', async () => {
  // The name of the model is as long as they come.
  const model = 'mlx-community/Qwen3-Next-80B-A3B-Instruct-4bit';
  const picking = { list: async () => [model, 'another'].map((id) => ({ id, context: 131_072 })), change: async () => ({ ok: true as const }), effort: async () => ({ ok: true as const }) };
  // In a session whose model cannot be changed its name is no button, and its hint has all of it.
  for (const [width, picks] of [[1100, true], [640, true], [390, true], [340, true], [390, false]] as const) {
    await inWindow(width, async () => {
      const day = new Day({ model }).asks('Add a flag.').step({ says: 'Done.' }).ends();
      const dispatch = async (command: Command) => (command.kind === 'undo' && day.undoes(), { ok: true as const });
      const at = () => session(day.log, { ...(picks ? { picking } : {}), composer: { phases: PHASES, tangents: true, upload: album().upload, dispatch } });
      await at();
      const of = (part: string) => document.querySelector<HTMLElement>(`.ex-box ${part}`)!;
      const rect = (part: string) => of(part).getBoundingClientRect();
      const [bar, name, send] = [() => rect('.ex-box__bar').height, () => rect('.ex-header__model'), () => rect('[aria-label="Send"]')];
      if (picks) await expect.element(page.getByRole('button', { name: `${model}: change the model` })).toBeVisible();
      else expect(of('.ex-header__model').title).toBe(model);
      expect(of('.ex-header__model').scrollWidth, 'it gives way').toBeGreaterThan(name().width);
      expect(bar(), 'one row').toBe(32);
      const place = send().left;
      // In a narrow box it has all the room beside the buttons, up to its most.
      if (width < 600) expect(name().width > 127 || name().left - rect('[aria-label="Attach a picture"]').right < 12).toBe(true);
      await settle(CONFIRM_AFTER_MS);
      await userEvent.click(undoButton());
      await at();
      await expect.poll(says).toBe('The model no longer has this. You can change it and send it.');
      const note = rect('.ex-box__says');
      if (width < 600) {
        expect([note.width, note.bottom <= send().top]).toEqual([rect('.ex-box__bar').width, true]);
        expect(bar(), 'as much more as the note needs').toBeLessThan(32 + note.height + 8);
      } else {
        // On a wide page nothing moves. Between the two, how many lines it has depends on the system's font, and the row
        // is as tall as they are.
        if (width === 1100) expect(bar(), 'one row still').toBe(32);
        else expect(bar(), 'no taller than the note').toBeLessThan(Math.max(32, note.height) + 1);
        expect(note.width).toBeGreaterThan(100);
      }
      // The name and the button that sends stand in one row, inside the box, and the button is as far from its side as before.
      expect(Math.abs(send().top + send().height / 2 - name().top - name().height / 2)).toBeLessThan(4);
      expect(send().left).toBeCloseTo(place);
      expect(send().right).toBeLessThanOrEqual(rect('.ex-box__field').right);
    });
    act(() => root?.unmount());
    root = createRoot(host);
  }
});

test('Undo says that it is at work until the drive has answered, and why it was not taken', async () => {
  let answers: (ack: Ack) => void = () => {};
  const dispatch = () => new Promise<Ack>((resolve) => (answers = resolve));
  await session(turnOf(new Day(), 'Add a flag.').changes([{ path: 'a.ts', added: 1, removed: 1 }]).log, { composer: { phases: PHASES, tangents: true, dispatch } });
  await settle(CONFIRM_AFTER_MS);
  await userEvent.click(undoButton());
  await expect.element(page.getByRole('button', { name: 'Undoing…' })).toBeDisabled();
  expect(says()).toBe('Undoing the turn…');
  answers({ ok: false, refused: 'in-flight' });
  await expect.element(undoButton()).toBeEnabled();
  await expect.poll(says).toMatch(/^Not taken: /);
});

test('/undo does what the button does, and the box says why it does not', async () => {
  const day = turnOf(new Day(), 'Add a flag.');
  const slashCommands = async () => ({ commands: [], left_out: [] });
  const sent: Command[] = [];
  const at = async (more: Partial<SessionViewProps['composer']> = {}) => session(day.log, { composer: { phases: PHASES, tangents: true, slashCommands, dispatch: async (command) => (sent.push(command), { ok: true }), ...more } });
  await at();
  await userEvent.keyboard('/und');
  await expect.poll(() => document.querySelector('[role="option"]')?.textContent).toBe('/undo takes back your last message, and what the model did after it');
  await userEvent.keyboard('o{Escape}');
  await expect.poll(says).toBe('Enter takes back your last message, and what the model did after it.');
  await userEvent.keyboard(' it{Enter}');
  await expect.poll(says).toBe('Not taken: /undo takes no words after it.');
  await userEvent.keyboard('{Backspace}{Backspace}{Backspace}{Enter}');
  await expect.element(field()).toHaveValue('Add a flag.');
  expect(sent).toEqual([{ kind: 'undo', turn: 1 }]);
  day.undoes();
  await at();
  await userEvent.clear(field());
  await userEvent.keyboard('/undo{Enter}');
  await expect.poll(says).toBe('Not taken: there is no turn of this session to take back.');
  day.asks('Go on.');
  await at();
  await userEvent.keyboard('{Enter}');
  await expect.poll(says).toBe('Not taken: the model still works. Stop it first.');
  day.step({ says: 'Done.' }).ends();
  await at({ dispatch: async () => ({ ok: false, refused: 'tangent-open' }) });
  await userEvent.keyboard('{Enter}');
  await expect.poll(says).toBe('Not taken: a tangent is open -- end it first.');
  // What was refused stays in the box.
  await expect.element(field()).toHaveValue('/undo');
  expect(sent).toHaveLength(1);
});

test('Undo goes from under a turn as the next one begins, and nothing that stands under it moves', async () => {
  const shell = { kind: 'shell', command: 'ls', cwd: '~/projects/tally', isolation: 'sandbox', network: 'host' };
  for (const changes of [[], [{ path: 'a.ts', added: 1, removed: 1 }]]) {
    const day = turnOf(new Day(), 'Add a flag.').changes(changes);
    const own = day.put(shell);
    day.put({ kind: 'shell.ended', shell: own, outcome: 'exited', exit: 0, shown: 'a.ts' });
    await session(day.log);
    const at = () => ['.ex-answer', `[data-id="${own}"]`].map((of) => document.querySelector(of)!.getBoundingClientRect().top + window.scrollY);
    const was = at();
    await expect.element(undoButton()).toBeVisible();
    // It covers nothing: not the button that copies the answer, whatever that one says, and not the command under it.
    const { left, top, width, height } = undoButton().element().getBoundingClientRect();
    const copies = page.getByRole('button', { name: 'Copy' }).first().element();
    // Where the two are in one row, the other one is seen too, wherever the pointer is.
    await userEvent.hover(field());
    expect(getComputedStyle(copies.parentElement!).opacity).toBe(changes.length === 0 ? '1' : '0');
    const copy = copies.getBoundingClientRect();
    // That one is where it is under every answer: its word begins where the answer does, but for a border that is not seen.
    expect(copy.left + parseFloat(getComputedStyle(copies).paddingLeft) - document.querySelector('.ex-answer')!.getBoundingClientRect().left).toBeLessThan(1.5);
    copies.textContent = 'not copied';
    if (changes.length === 0) {
      expect(left + parseFloat(getComputedStyle(undoButton().element()).paddingLeft)).toBeGreaterThan(copies.getBoundingClientRect().right);
      expect([top, height], 'on one line').toEqual([copy.top, copy.height]);
    }
    copies.textContent = 'Copy';
    expect(document.elementFromPoint(left + width / 2, top + height / 2)?.textContent).toBe('Undo');
    day.asks('Now the tests.');
    await session(day.log);
    await expect.element(undoButton()).not.toBeInTheDocument();
    expect(at()).toEqual(was);
    act(() => root?.unmount());
    root = createRoot(host);
  }
});

test('under a turn that ended short Undo stands in one row with the other buttons, or beside the files that the turn changed', async () => {
  const day = turnOf(new Day(), 'Add a flag.').asks('Now rename it.').fails('server', 'That is not allowed here.').ends('failed');
  const { sent, show } = await live(day, alsoUndoes(day));
  const buttons = (row: string) => [...document.querySelectorAll(`${row} button`)].map((button) => button.textContent);
  expect([buttons('.ex-came'), buttons('.ex-next')]).toEqual([[], ['Ask again', 'Change it first', 'Undo']]);
  expect(new Set([...document.querySelectorAll('.ex-next button')].map((button) => button.getBoundingClientRect().top)).size).toBe(1);
  await settle(CONFIRM_AFTER_MS);
  await userEvent.click(undoButton());
  await expect.element(field()).toHaveValue('Now rename it.');
  expect(sent).toEqual([{ kind: 'undo', turn: 2 }]);
  const edit = { name: 'edit', args: { file_path: 'a.ts', old_string: 'x', new_string: 'y' }, gave: EDITED('a.ts') };
  day.asks('Rename it.').step({ calls: [edit] }).fails('server', 'It is busy.').ends('failed');
  await show();
  expect([buttons('.ex-came'), buttons('.ex-next')]).toEqual([['Changed 1 file+1 −11 line added, 1 line taken out', 'Undo'], ['Go on']]);
});

test('what the person had said while the turn ran comes back with it, and so does a picture', async () => {
  const files = [SCENE_REF];
  const day = new Day().asks('What is this?', { files }).adds('Be brief.', true).step({ says: 'A scene.' }).ends();
  let there = true;
  const file = async () => (there ? { kind: 'bytes' as const, bytes: SCENE_PNG } : { kind: 'not-found' as const });
  const sent: Command[] = [];
  const dispatch = async (command: Command) => (sent.push(command), command.kind === 'undo' ? (day.undoes(), { ok: true as const }) : { ok: true as const });
  const at = () => session(day.log, { files: file, composer: { phases: PHASES, tangents: true, upload: async () => ({ ok: false, refused: 'not-a-png' }), dispatch } });
  await at();
  await settle(CONFIRM_AFTER_MS);
  await userEvent.click(undoButton());
  await expect.element(field()).toHaveValue('What is this?\n\nBe brief.');
  await expect.poll(() => document.querySelectorAll('.ex-box__files img').length).toBe(1);
  await at();
  await userEvent.click(page.getByRole('button', { name: 'Send' }));
  await expect.poll(() => sent.at(-1)).toEqual({ kind: 'ask', text: 'What is this?\n\nBe brief.', files: [SCENE_REF.sha256] });
  // With the words of a later turn its picture leaves the box too.
  // And so does the mark of one that cannot be read back.
  for (const lost of [0, 1]) {
    there = lost === 0;
    turnOf(day, 'Something else.').asks('And this?', { files }).step({ says: 'The same.' }).ends();
    await at();
    for (const [text, pictures, named] of [['And this?', 1, 'Undo'], ['Something else.', 0, TOO]] as const) {
      await settle(CONFIRM_AFTER_MS);
      await userEvent.click(undoButton(named));
      await expect.element(field()).toHaveValue(text);
      await expect.poll(() => [document.querySelectorAll('.ex-box__files img').length, missing().length]).toEqual(lost === 0 ? [pictures, 0] : [0, pictures]);
      await at();
    }
  }
});

test('a file that a command changed opens to its lines, and one whose lines are not here says so', async () => {
  const lines = new TextEncoder().encode(JSON.stringify({ 'a.ts': '@@ -8,2 +8,3 @@\n before\n+const json = true;\n after\n', 'other.ts': '' }));
  const digest = [...new Uint8Array(await crypto.subtle.digest('SHA-256', lines))].map((byte) => byte.toString(16).padStart(2, '0')).join('');
  const edit = { name: 'edit', args: { file_path: 'a.ts', old_string: 'x', new_string: 'y\nz' }, gave: EDITED('a.ts') };
  const day = new Day().asks('Format it.').step({ calls: [edit, { name: 'bash', args: { command: 'npm run format' }, gave: '' }] }).step({ says: 'Done.' }).ends();
  const files = async (sha256: string) => (sha256 === digest ? { kind: 'bytes' as const, bytes: lines } : { kind: 'not-found' as const });
  const row = () => document.querySelector('.ex-came__row')?.textContent;
  await session(day.log, { files });
  expect(row()).toBe('Changed 1 file+2 −12 lines added, 1 line taken outUndo');
  // The log names them all a moment after the turn is over.
  day.changes([{ path: 'a.ts', added: 1, removed: 0 }], { lines_sha256: digest });
  await session(day.log, { files });
  expect(row()).toBe('Changed 1 file+1 1 line added, 0 lines taken outUndo');
  day.undoes().asks('Format it.').step({ calls: [edit] }).step({ says: 'Done.' }).ends();
  day.changes([{ path: 'a.ts', added: 1, removed: 0 }, { path: 'logo.png' }, { path: 'old.ts', change: 'gone', added: 0, removed: 4 }], { lines_sha256: digest });
  await session(day.log, { files });
  await userEvent.click(page.getByRole('button', { name: /^Changed 3 files/ }));
  const file = (name: string) => [...document.querySelectorAll<HTMLElement>('.ex-came li > .ex-line')].find((line) => line.textContent?.startsWith(name))!;
  expect(['a.ts', 'logo.png', 'old.ts'].map((name) => file(name).textContent)).toEqual(['a.ts+1 1 line added, 0 lines taken out', 'logo.png', 'old.tsdeleted −40 lines added, 4 lines taken out']);
  await userEvent.click(file('a.ts'));
  await expect.poll(() => [...document.querySelectorAll('.ex-diff > *')].map((row) => row.textContent)).toEqual(['… 7 unchanged lines', ' before', '+added: const json = true;', ' after']);
  await userEvent.click(file('a.ts'));
  await userEvent.click(file('logo.png'));
  await expect.poll(() => document.querySelector('.ex-came .ex-mark')?.textContent).toBe('What changed in it cannot be shown here.');
});

test('a page that is loaded again has the pictures of its draft, by their names and in their order', async () => {
  const [day, pictures] = [flag(), album()];
  await load(day, pictures);
  await attach(shot('mock.png', 30), shot('now.png', 60));
  await expect.poll(inTheBox).toEqual(['mock.png', 'now.png']);
  await userEvent.click(field());
  await userEvent.keyboard('Make it like the first.');
  await load(day, pictures);
  await expect.element(field()).toHaveValue('Make it like the first.');
  await expect.poll(inTheBox).toEqual(['mock.png', 'now.png']);
  // One that the person takes out stays out.
  await userEvent.click(page.getByRole('button', { name: 'remove now.png' }));
  const { sent } = await load(day, pictures);
  await expect.poll(inTheBox).toEqual(['mock.png']);
  await userEvent.keyboard('{Enter}');
  const digest = await sha256(new Uint8Array(await shot('mock.png', 30).arrayBuffer()));
  await expect.poll(() => sent).toEqual([{ kind: 'ask', text: 'Make it like the first.', files: [digest] }]);
  // What was sent is in the box no longer.
  await load(day, pictures);
  await settle();
  expect([inTheBox(), missing()]).toEqual([[], []]);
});

test('a message that comes back has its pictures, also on a page that was loaded since it was sent or since it came back', async () => {
  const [day, pictures] = [flag(4), album()];
  await load(day, pictures);
  await attach(shot('mock.png', 30));
  await expect.poll(inTheBox).toEqual(['mock.png']);
  await userEvent.click(field());
  await userEvent.keyboard('Like this.{Enter}');
  await expect.poll(inTheBox).toEqual([]);
  await load(day, pictures);
  await userEvent.click(page.getByRole('button', { name: 'Stop', exact: true }));
  for (const loaded of [false, true]) {
    if (loaded) await load(day, pictures);
    await expect.element(field()).toHaveValue('Like this.');
    await expect.poll(inTheBox).toEqual(['returned image']);
  }
});

test('a message that is changed first has its pictures, also on a page that is loaded again', async () => {
  const day = flag().asks('Make it like this.', { files: [SCENE_REF] }).fails('server', 'out of memory').ends('failed');
  const pictures = album();
  await load(day, pictures);
  await userEvent.click(page.getByRole('button', { name: 'Change it first' }));
  for (const loaded of [false, true]) {
    if (loaded) await load(day, pictures);
    await expect.element(field()).toHaveValue('Make it like this.');
    await expect.poll(inTheBox).toEqual(['returned image']);
  }
});

test('a message waits for a picture that is read back, but not for a drive that never answers', async () => {
  const asked: { readonly answer: () => void; readonly signal: AbortSignal | undefined }[] = [];
  const files: FileSource = (_, signal) => new Promise((resolve) => asked.push({ answer: () => resolve({ kind: 'bytes', bytes: SCENE_PNG }), signal }));
  const send = page.getByRole('button', { name: 'Send', exact: true });
  /** The page is loaded with a draft that has a picture, and an Enter that comes before the drive has answered sends nothing. */
  const waiting = async () => {
    sessionStorage.setItem('exercise.composer.draft', 'Like this.');
    sessionStorage.setItem('exercise.composer.pictures', JSON.stringify([{ sha256: SCENE_REF.sha256, name: 'mock.png' }]));
    const { sent } = await load(flag(), { ...album(), files });
    await expect.element(send).toBeDisabled();
    await userEvent.click(field());
    await userEvent.keyboard('{Enter}');
    await settle();
    expect(sent).toEqual([]);
    return sent;
  };
  const answered = await waiting();
  asked.at(-1)!.answer();
  await expect.poll(inTheBox).toEqual(['mock.png']);
  await userEvent.keyboard('{Enter}');
  await expect.poll(() => answered).toEqual([{ kind: 'ask', text: 'Like this.', files: [SCENE_REF.sha256] }]);
  const without = await waiting();
  await expect.poll(missing, { timeout: 8_000 }).toEqual(['The picture “mock.png” is missing here, because its file cannot be read. Attach it again if the model needs it.']);
  expect(asked.at(-1)!.signal?.aborted).toBe(true);
  await userEvent.keyboard('{Enter}');
  await expect.poll(() => without).toEqual([{ kind: 'ask', text: 'Like this.' }]);
  await expect.poll(missing).toEqual([]);
});

test('an upload that never has an answer ends, and the message can go without the picture', async () => {
  const day = flag();
  const signals: (AbortSignal | undefined)[] = [];
  const upload = (_: Uint8Array, signal?: AbortSignal) => new Promise<Uploaded>(() => signals.push(signal));
  const { sent } = await load(day, { ...album(), upload });
  const send = page.getByRole('button', { name: 'Send', exact: true });
  vi.useFakeTimers({ toFake: ['setTimeout', 'clearTimeout'] });
  try {
    await attach(shot('mock.png', 30), shot('now.png', 60));
    await expect.poll(() => signals.length).toBe(1);
    await userEvent.fill(field(), 'Like this.');
    await expect.element(send).toBeDisabled();
    act(() => void vi.advanceTimersByTime(60_000));
    await expect.poll(says).toBe('Not attached: the drive did not answer within a minute. Attach the picture again.');
  } finally {
    vi.useRealTimers();
  }
  // Nobody waits for the second one.
  expect(signals.map((signal) => signal?.aborted)).toEqual([true]);
  await userEvent.click(send);
  await expect.poll(() => sent).toEqual([{ kind: 'ask', text: 'Like this.' }]);
});

test('a draft that goes along to another session says which of its pictures that one does not have', async () => {
  const [day, pictures] = [flag(), album()];
  await load(day, pictures);
  // Two pictures from the clipboard have one name.
  await attach(shot('image.png', 30), shot('image.png', 60));
  await expect.poll(inTheBox).toEqual(['image.png', 'image.png']);
  await userEvent.click(field());
  await userEvent.keyboard('Like this.');
  const mark = 'The picture “image.png” is missing here, because this session does not have it. Attach it again if the model needs it.';
  const another = async () => {
    const { sent } = await load(new Day({ opened: 1790000009000 }), album());
    await expect.element(field()).toHaveValue('Like this.');
    await expect.poll(missing).toEqual([mark, mark]);
    return sent;
  };
  await another();
  // In their own session they are there again.
  await load(day, pictures);
  await expect.poll(inTheBox).toEqual(['image.png', 'image.png']);
  expect(missing()).toEqual([]);
  // In the other one the person attaches one of them again, copied anew since, and the other is missing still.
  const sent = await another();
  await attach(shot('image.png', 31));
  await expect.poll(inTheBox).toEqual(['image.png']);
  expect(missing()).toEqual([mark]);
  await userEvent.click(field());
  await userEvent.keyboard('{Enter}');
  await expect.poll(() => sent).toEqual([{ kind: 'ask', text: 'Like this.', files: [expect.any(String)] }]);
});

test('the keyboard opens the details and closes them: the draft stays, the block that is read stays where it is, and the choice is kept', async () => {
  const { log } = flag();
  await session(log);
  await userEvent.keyboard('A draft.');
  await scroll(-400);
  const blocks = () => [...document.querySelectorAll<HTMLElement>('.ex-trunk [data-id]')];
  const read = blocks().find((block) => block.getBoundingClientRect().bottom > 60)!.id;
  const top = () => Math.round(document.getElementById(read)!.getBoundingClientRect().top);
  const was = top();
  document.querySelector<HTMLElement>('[data-details]')!.focus({ preventScroll: true });
  await userEvent.keyboard('{Enter}');
  await expect.poll(focused).toBe('close details');
  expect(document.querySelector('.ex-session[data-plain]')).toBeNull();
  expect(Math.abs(top() - was)).toBeLessThanOrEqual(1);
  await expect.element(field()).toHaveValue('A draft.');
  expect(JSON.parse(localStorage.getItem('exercise.prefs')!)).toMatchObject({ details: 'on' });
  await userEvent.keyboard('{Enter}');
  await expect.poll(focused).toBe('Details');
  expect(Math.abs(top() - was)).toBeLessThanOrEqual(1);
  await expect.element(field()).toHaveValue('A draft.');
  expect(JSON.parse(localStorage.getItem('exercise.prefs')!)).toMatchObject({ details: 'off' });
});

test('by the keyboard alone, everything on the page that can be pressed is reached, and shows that it has the focus', async () => {
  const day = flag().asks('Now release it.').fails('server', 'The model server failed.').ends('failed');
  await session(day.log);
  const pressable = [...document.querySelectorAll<HTMLElement>('button, a[href], textarea, [tabindex="0"]')].filter((el) => !(el as HTMLButtonElement).disabled && el.checkVisibility());
  expect(pressable.length).toBeGreaterThan(15);
  const reached = new Set<Element>();
  // Past the last one the focus leaves the page once, and comes in again at the first.
  for (let i = 0; i < pressable.length + 1; i += 1) {
    await userEvent.keyboard('{Tab}');
    const el = document.activeElement as HTMLElement;
    if (el === document.body) continue;
    reached.add(el);
    // The box has its ring on the edge around it.
    const ringed = getComputedStyle(el.closest('.ex-box__field:has(textarea:focus)') ?? el);
    expect(ringed.outlineStyle !== 'none' || ringed.boxShadow !== 'none', `${el.className}: ${focused()}`).toBe(true);
  }
  expect(pressable.filter((el) => !reached.has(el)).map((el) => el.textContent)).toEqual([]);
});

/** A short session is looked at from its first line to its last. */
const everywhere = () => true;

test.each([
  ['a long turn, a rebuild and another turn', () => flag().refills({ carried_entries: 6, carried_turns: 1 }).asks('Now add the flag to the README.').step({ thinks: 'Under Options.', says: 'I add it.', calls: [{ name: 'bash', args: { command: 'ls' }, gave: 'README.md' }] }).step({ says: 'Done.' }).ends().log, everywhere],
  [
    'a step whose first call fails while the next one waits for it',
    () => {
      const calls = [
        { name: 'bash', args: { command: 'npm test' }, gave: { exit: 1, stdout: 'one\ntwo\nthree\n', stderr: '', shown: '' } },
        { name: 'bash', args: { command: 'npm run lint' }, gave: 'no problems' },
        { name: 'read', args: { path: 'src/a.ts' }, gave: 'export {};' },
      ];
      return new Day().asks('Check it.').step({ says: 'I run the checks.', calls }).step({ says: 'One test fails.' }).ends().log;
    },
    everywhere,
  ],
  [
    'a recorded session of a hundred requests, around its failed commands and its rebuild',
    () => placed(REPLAY_ONLY['quake-fps']),
    (line: LogLine) => line.kind === 'meditation' || (line.kind === 'tool_call' && (line.exit ?? 0) !== 0),
  ],
] as const)('nothing that stands on the page moves as a session goes on: %s', async (_what, told, happens) => {
  const log = told();
  expect(log.filter(happens).length).toBeGreaterThan(1);
  // The page is looked at after each line, but for most pieces of an answer. Each look draws it whole, and that takes the
  // longer the more stands on it. So a long session is looked at around what HAPPENS in it, for some four requests before
  // that and after it, and at its beginning and its end.
  const lines = log.flatMap((line, at) => (line.kind !== 'delta' || at % 400 === 0 ? [at] : []));
  const looks = lines.filter((_, i) => i === 0 || i === lines.length - 1 || lines.slice(Math.max(0, i - 12), i + 13).some((at) => happens(log[at]!)));
  const stood = new Map<string, number>();
  const moved: string[] = [];
  let foot: number | undefined;
  for (const at of looks) {
    const { kind } = log[at]!;
    await session(log.slice(0, at + 1), { trunkShown: Infinity });
    const base = document.querySelector('.ex-trunk')!.getBoundingClientRect().top;
    for (const el of document.querySelectorAll<HTMLElement>('.ex-trunk [data-id]')) {
      const top = el.getBoundingClientRect().top - base;
      const was = stood.get(el.id);
      if (was !== undefined && Math.abs(top - was) > 0.5) moved.push(`${el.className} ${el.id}, by ${top - was} px, at line ${at}: ${kind}`);
      stood.set(el.id, top);
    }
    // The box stands at the foot of the window, at one height, whatever the row over it says.
    const { height } = document.querySelector('.ex-session__composer')!.getBoundingClientRect();
    foot ??= height;
    if (Math.abs(height - foot) > 0.5) moved.push(`the box, by ${height - foot} px, at line ${at}: ${kind}`);
  }
  expect(stood.size).toBeGreaterThan(5);
  expect(moved).toEqual([]);
}, 60_000);

test.each([900, 480])('in a window %i pixels wide nothing runs over its edge, and the row on top stays one line', async (width) => {
  await page.viewport(width, 700);
  const day = flag().asks('Go on.').step({ says: 'Done.', ends: { usage: { prompt_tokens: 118_000, completion_tokens: 20 } } }).fails('server', 'The model server failed.').ends('failed');
  await session(day.log);
  expect(document.documentElement.scrollWidth).toBe(width);
  const row = [...document.querySelectorAll<HTMLElement>('.ex-top > *')];
  expect(row.map((el) => el.textContent)).toContain('3 files changed');
  for (const el of row) expect(el.classList.contains('ex-top__space') || el.getBoundingClientRect().height < 36, `${el.textContent}`).toBe(true);
});

test.each([360, 720, 820, 1280])('in a window %i pixels wide each list of the row on top opens inside it, on either page', async (width) => {
  await page.viewport(width, 700);
  const tickets = { name: 'tickets', tools: ['mcp__tickets__find'], titles: ['Find a ticket'], tools_sha256: 'a'.repeat(64), tools_tokens: 240 };
  const made = { name: 'write', args: { path: `src/${'a-long-folder-name/'.repeat(4)}a.ts`, content: 'x\n' }, gave: MADE('a.ts') };
  await session(new Day({ version: 60, mcp_servers: [tickets] }).asks('Make it.').step({ calls: [made] }).ends().log);
  const stands = (list: Element) => {
    const { left, right } = list.getBoundingClientRect();
    return left >= 0 && right <= width ? 'inside' : `from ${left} to ${right}`;
  };
  await userEvent.click(page.getByRole('button', { name: '1 file changed' }));
  expect(stands(document.querySelector('.ex-top__panel')!)).toBe('inside');
  await userEvent.click(page.getByRole('button', { name: 'Details' }));
  await expect.poll(focused).toBe('close details');
  const lists = [...document.querySelectorAll('.ex-header__levers')].map((list) => [list.querySelector('summary')!, list.querySelector('dl')!] as const);
  for (const [word, list] of lists) {
    await userEvent.click(word);
    expect(stands(list), word.textContent).toBe('inside');
    await userEvent.click(word);
  }
  expect(lists.map(([word]) => word.textContent)).toEqual(['levers', 'servers']);
});

test('someone who reads further up is left there as new text comes in, and someone at the end stays at the end', async () => {
  const day = flag(5);
  await session(day.log);
  const atEnd = () => window.innerHeight + window.scrollY >= document.documentElement.scrollHeight - 2;
  expect(document.documentElement.scrollHeight).toBeGreaterThan(window.innerHeight);
  await expect.poll(atEnd).toBe(true);
  day.step({ says: 'One more line.\n\n'.repeat(12), calls: [] });
  await session(day.log);
  await expect.poll(atEnd).toBe(true);
  await scroll(-300);
  const y = window.scrollY;
  day.step({ says: 'And another.\n\n'.repeat(12), calls: [] });
  await session(day.log);
  await settle();
  expect(window.scrollY).toBe(y);
});

/** How far the view stands over the end of the page. */
const overTheEnd = () => Math.round(document.documentElement.scrollHeight - window.innerHeight - window.scrollY);
const frame = () => new Promise((resolve) => requestAnimationFrame(resolve));
/** A session some windows long, in a turn that goes on. */
const long = () => flag().asks('Go on.').step({ says: 'A line of the answer.\n\n'.repeat(60), calls: [] });

test('someone who scrolls up on a page that is busy stays where they went, however late the page hears of it', async () => {
  const day = long();
  await session(day.log);
  await expect.poll(overTheEnd).toBe(0);
  // A wheel whose scroll glides. The page hears of its first bit in one frame, and of the rest in the next, and each of them
  // comes after almost a second in which it was busy.
  window.dispatchEvent(new WheelEvent('wheel', { deltaY: -300 }));
  for (const step of [-20, -280]) {
    window.scrollBy(0, step);
    const from = performance.now();
    while (performance.now() - from < 900);
    await frame();
  }
  const at = window.scrollY;
  await session(day.step({ says: 'One more line.\n\n'.repeat(20) }).log);
  await settle();
  expect(window.scrollY).toBe(at);
  expect(overTheEnd()).toBeGreaterThan(600);
});

test('the page does not go to its end under the hand of someone who goes up, and goes there once the hand is gone', async () => {
  const day = long();
  await session(day.log);
  await expect.poll(overTheEnd).toBe(0);
  const goes = window.scrollTo.bind(window) as (...to: unknown[]) => void;
  const after: number[] = [];
  const pressed = performance.now();
  vi.spyOn(window, 'scrollTo').mockImplementation((...to: unknown[]) => (after.push(performance.now() - pressed), goes(...to)));
  // A key that scrolls, and a new line before the scroll has begun. WebKit glides, and to move the page would end that.
  document.body.dispatchEvent(new KeyboardEvent('keydown', { key: 'PageUp', bubbles: true }));
  await session(day.step({ says: 'One more line.' }).log);
  expect(overTheEnd()).toBeGreaterThan(0);
  // They did not scroll after all.
  await expect.poll(overTheEnd).toBe(0);
  vi.restoreAllMocks();
  expect(Math.min(...after)).toBeGreaterThan(700);
});

test('a click is no one who goes up, also where the page gets shorter with it and is moved', async () => {
  const day = long();
  await session(day.log);
  await expect.poll(overTheEnd).toBe(0);
  // The clock stands still, so the hand stays on the page.
  vi.spyOn(performance, 'now').mockReturnValue(performance.now());
  // A click on Send: a tall draft goes, and the browser moves the page by what that took. WebKit tells of it late.
  window.dispatchEvent(new PointerEvent('pointerdown'));
  window.dispatchEvent(new PointerEvent('pointerup'));
  window.scrollBy(0, -20);
  await frame();
  await session(day.step({ says: 'One more line.' }).log);
  await expect.poll(overTheEnd).toBe(0);
  vi.restoreAllMocks();
});

test('the scrollbar in someone’s hand leaves the end at once, and back at the end the page goes on with it', async () => {
  const day = long();
  await session(day.log);
  await expect.poll(overTheEnd).toBe(0);
  window.dispatchEvent(new PointerEvent('pointerdown'));
  // So near the end still counts as at it.
  window.scrollBy(0, -20);
  await frame();
  const at = window.scrollY;
  await session(day.step({ says: 'One more line.' }).log);
  await settle();
  expect(window.scrollY).toBe(at);
  window.scrollTo(0, document.documentElement.scrollHeight);
  await frame();
  await session(day.step({ says: 'And one more.' }).log);
  await expect.poll(overTheEnd).toBe(0);
  window.dispatchEvent(new PointerEvent('pointerup'));
});

/** A session some windows long, whose last thing so far is a command that printed twenty lines. */
const ranAtTheEnd = () => flag().asks('Go on.').step({ says: 'A line of the answer.\n\n'.repeat(60), calls: [{ name: 'bash', args: { command: 'npm test' }, gave: Array.from({ length: 20 }, (_, i) => `ok ${i + 1}`).join('\n') }] });
const topOf = (el: Element) => Math.round(el.getBoundingClientRect().top);

test.each([
  ['the plain page', false, '.ex-did > .ex-line'],
  ['the details', true, '.ex-block--tool .ex-more'],
])('what a person opens at the end of %s stays where they pressed it, and closed there the page goes on with its end', async (_, details, selector) => {
  const day = ranAtTheEnd();
  await session(day.log);
  if (details) await userEvent.click(document.querySelector('[data-details]')!);
  await expect.poll(overTheEnd).toBe(0);
  const opens = [...document.querySelectorAll(selector)].at(-1)!;
  // With the details open, the button stands under what it opens.
  const block = opens.closest('.ex-trunk__node')!;
  const at = topOf(block);
  await userEvent.click(opens);
  await settle();
  expect(opens.getAttribute('aria-expanded')).toBe('true');
  expect(overTheEnd()).toBeGreaterThan(100);
  expect(topOf(block)).toBe(at);
  await userEvent.click(opens);
  await expect.poll(overTheEnd).toBe(0);
  await session(day.step({ says: 'One more line.\n\n'.repeat(6), calls: [] }).log);
  await expect.poll(overTheEnd).toBe(0);
});

test('someone who reads what they opened at the end is left there as the model writes on, and is taken to what they send', async () => {
  const day = ranAtTheEnd();
  const { show } = await live(day, asDriven(day));
  await expect.poll(overTheEnd).toBe(0);
  const line = [...document.querySelectorAll('.ex-did > .ex-line')].at(-1)!;
  const at = topOf(line);
  // By the keyboard too.
  (line as HTMLElement).focus({ preventScroll: true });
  await userEvent.keyboard('{Enter}');
  day.step({ says: 'One more line.\n\n'.repeat(6) }).ends();
  await show();
  await settle();
  expect(topOf(line)).toBe(at);
  expect(overTheEnd()).toBeGreaterThan(200);
  await userEvent.click(field());
  await userEvent.keyboard('And now?{Enter}');
  await expect.poll(() => document.querySelectorAll('.ex-said').length).toBe(day.log.filter((line) => line.kind === 'ask').length);
  await expect.poll(overTheEnd).toBe(0);
});

test('someone who had scrolled up, and opens something there, is left there also when they send something', async () => {
  const day = ranAtTheEnd().step({ says: 'More of the answer.\n\n'.repeat(60) }).ends();
  await live(day, asDriven(day));
  await expect.poll(overTheEnd).toBe(0);
  await scroll(-1000);
  const line = [...document.querySelectorAll('.ex-did > .ex-line')].at(-1)!;
  line.scrollIntoView({ block: 'center' });
  await frame();
  const at = topOf(line);
  await userEvent.click(line);
  await userEvent.click(field());
  await userEvent.keyboard('And now?{Enter}');
  await expect.poll(() => day.log.at(-1)!.kind).toBe('settlement');
  await settle();
  expect(topOf(line)).toBe(at);
});

test('when the connection drops, the page says so where it says what goes on, and nothing moves, now or when it is back', async () => {
  const day = flag();
  await session(day.log);
  await userEvent.keyboard('A draft.');
  const status = () => document.querySelector('.ex-status')!.textContent;
  const places = () => [...document.querySelectorAll('.ex-trunk [data-id], .ex-box__field')].map((el) => Math.round(el.getBoundingClientRect().top));
  const before = places();
  await session(day.log, { link: 'reconnecting' });
  expect(status()).toBe('The connection dropped. The page tries again by itself.');
  expect(says()).toBe('What you typed is kept.');
  expect(places()).toEqual(before);
  await session(day.log);
  expect(status()).toBe('');
  expect(says()).toBe('');
  expect(places()).toEqual(before);
  await expect.element(field()).toHaveValue('A draft.');
});

test('that a long output is kept whole is said with the output, and not under a closed line', async () => {
  const kept = { path: `files/${'c'.repeat(64)}`, sha256: 'c'.repeat(64), media_type: 'text/plain', bytes: 120_000 };
  const long = { name: 'bash', args: { command: 'npm test' }, gave: { exit: 0, stdout: 'ok\n', stderr: '', shown: 'ok\n', files: [kept] } };
  await session(new Day().asks('Test it.').step({ calls: [long] }).step({ says: 'Done.' }).ends().log);
  const said = () => document.querySelector('.ex-did .ex-kept')?.textContent;
  expect(said()).toBeUndefined();
  await userEvent.click(page.getByRole('button', { name: /^Ran npm test/ }));
  expect(said()).toMatch(/^The whole of it, .* is kept with the session\.$/);
  // It begins where the words of the line do, as every mark under a call.
  const left = (el: Element) => el.getBoundingClientRect().left;
  expect(Math.abs(left(document.querySelector('.ex-did .ex-kept .ex-mark')!) - left(document.querySelector('.ex-did > .ex-line > span')!))).toBeLessThan(1);
});

test('what a person’s own command printed stands there without the notice that the model gets with a long output', async () => {
  const day = new Day();
  const shell = day.put({ kind: 'shell', command: 'seq 1 3000', cwd: '~/projects/tally', isolation: 'sandbox', network: 'host' });
  const notice = 'Tool output was too large and has been truncated.\nThe full output has been saved to: ~/logs/files/abc\n\nTruncated part of the output:\n';
  day.put({ kind: 'shell.ended', shell, outcome: 'exited', exit: 0, shown: `${notice}1\n2\n3\n` });
  await session(day.log);
  expect(document.querySelector('.ex-output')?.textContent).toBe('1\n2\n3');
});

test('a request that fails says so once, also where it fails in the middle of a call', async () => {
  const day = flag(3);
  const request = day.put({ kind: 'request', lane: 'trunk', turn: 1 });
  day.put({ kind: 'delta', request, text: 'I write a command.' });
  day.put({ kind: 'delta', request, tool_call: { index: 0, id: 'half', name: 'bash', arguments: '{"command": "echo' } });
  day.put({ kind: 'request.failed', request, reason: 'transport', message: 'The line is dead.', partial: 'I write a command.' });
  await session(day.ends('failed').log);
  expect([...document.querySelectorAll('.ex-wrong')].map((el) => el.textContent)).toEqual(['The connection to the model server dropped.The line is dead.']);
  expect(document.querySelector('.ex-trunk')!.textContent).not.toContain('The turn failed.');
});

test('a session that ends over a draft says so, and the draft can still be read and copied', async () => {
  const day = flag();
  await session(day.log);
  await userEvent.keyboard('One more thing: ');
  day.put({ kind: 'settlement', from: 'awaiting', to: 'ended' });
  await session(day.log);
  expect(says()).toBe('This session has ended. You can still copy what you typed.');
  await expect.element(field()).toHaveValue('One more thing: ');
  await expect.element(field()).toBeEnabled();
  await expect.element(field()).toHaveAttribute('readonly');
  await expect.element(page.getByRole('button', { name: 'Send' })).toBeDisabled();
});

test('a long draft is shown whole on whichever page it is looked at', async () => {
  await session(flag().log);
  await userEvent.fill(field(), Array.from({ length: 7 }, (_, i) => `Line ${i + 1} of my draft.`).join('\n'));
  const whole = () => {
    const box = document.querySelector('textarea')!;
    return box.clientHeight >= box.scrollHeight && box.clientHeight > 100;
  };
  expect(whole()).toBe(true);
  for (let turn = 0; turn < 3; turn += 1) {
    await act(async () => document.querySelector<HTMLElement>('[data-details]')!.click());
    expect(whole(), document.querySelector('textarea')!.className).toBe(true);
  }
});

test('the box names a missing picture inside a narrow window, however long its name is', async () => {
  await page.viewport(400, 700);
  sessionStorage.setItem('exercise.composer.pictures', JSON.stringify([{ sha256: 'f'.repeat(64), name: `${'a'.repeat(64)}.png` }]));
  await load(flag(), album());
  await expect.poll(missing).toHaveLength(1);
  expect(document.documentElement.scrollWidth).toBe(400);
});

test('what the box says of a word that names no file stays in its place in a narrow window, however long the word is', async () => {
  await page.viewport(400, 700);
  const word = `https://example.com/${'a'.repeat(64)}.png`;
  await live(flag(), () => ({ answer: { seq: 9, turn: 2, no_such_file: [word] } }));
  await userEvent.click(field());
  await userEvent.keyboard('Like the one there.{Enter}');
  await expect.poll(says).toContain(word);
  const line = document.querySelector('.ex-box__says')!;
  expect(line.scrollWidth).toBe(line.clientWidth);
});

test('a picture stays in its message in a narrow window', async () => {
  await page.viewport(400, 700);
  await session(new Day().asks('Make the scene look like this.', { files: [SCENE_REF] }).log, { files: async () => ({ kind: 'bytes', bytes: SCENE_PNG }) });
  const right = (part: string) => document.querySelector(part)!.getBoundingClientRect().right;
  expect(right('.ex-picture')).toBeLessThanOrEqual(right('.ex-said__bubble'));
});

test('the button that copies an answer lies on nothing that comes under it, and nobody can press it while it is not seen', async () => {
  const answered = (more: Partial<Parameters<Day['step']>[0]> = {}) => new Day().asks('Is it there?').step({ says: 'Yes, it is.', ...more });
  const cut = { finish_reason: 'length', capped: true };
  const own = answered().ends();
  own.put({ kind: 'shell', command: 'ls -la', cwd: '~/projects/tally', isolation: 'none', network: 'host' });
  const model = answered().ends();
  model.put({ kind: 'model.changed', from: 'my-model', to: 'a-larger-model' });
  const under: readonly (readonly [string, Day])[] = [
    ['.ex-came', flag()],
    ['.ex-next', answered({ ends: cut }).ends('failed')],
    ['.ex-did', answered({ ends: cut, calls: [{ name: 'write', args: { path: 'src/long.rs', content: 'x' }, gave: { outcome: 'cancelled' } }] })],
    ['[aria-label="you ran"]', own],
    ['.ex-wrong', answered().ends('timeout')],
    ['.ex-between', model],
    ['.ex-said', answered().ends().asks('Then use it.')],
    ['.ex-said[data-waiting]', answered().adds('And use it.')],
  ];
  for (const [part, day] of under) {
    await session(day.log);
    const copy = [...document.querySelectorAll('.ex-answer__copy button')].at(-1)!;
    const next = [...document.querySelectorAll(part)].find((el) => copy.compareDocumentPosition(el) & Node.DOCUMENT_POSITION_FOLLOWING)!;
    const { left, width, top, height, bottom } = copy.getBoundingClientRect();
    expect(bottom, part).toBeLessThanOrEqual(next.getBoundingClientRect().top);
    const pressed = () => document.elementFromPoint(left + width / 2, top + height / 2);
    // It is always seen where Undo stands beside it.
    const seen = copy.closest('.ex-trunk__node')!.querySelector(':scope > .ex-came[data-alone]') !== null;
    expect(pressed() === copy, part).toBe(seen);
    await userEvent.hover(copy.closest('.ex-answer')!);
    expect(pressed(), part).toBe(copy);
    await userEvent.hover(field());
  }
  // What stands before a call has no such button, and its calls come close under it.
  await session(flag().log);
  const before = document.querySelector('.ex-answer')!;
  expect(before.querySelector('.ex-answer__copy')).toBeNull();
  expect(document.querySelector('.ex-did')!.getBoundingClientRect().top - before.getBoundingClientRect().bottom).toBeLessThan(10);
});

test('the list of changed files lies over the box, and its last line can be read and pressed however long it or the draft is', async () => {
  const day = new Day().asks('Rename it everywhere.');
  for (let i = 0; i < 60; i += 1) day.step({ calls: [{ name: 'write', args: { path: `src/${'a-long-folder-name/'.repeat(6)}file-${i}.ts`, content: 'x\n' }, gave: MADE(`file-${i}.ts`) }] });
  await session(day.ends().log);
  await userEvent.fill(field(), 'A long draft.\n'.repeat(40));
  await userEvent.click(page.getByRole('button', { name: '60 files changed' }));
  const panel = document.querySelector<HTMLElement>('.ex-top__panel')!;
  panel.scrollTo(0, panel.scrollHeight);
  const { left, width, bottom } = panel.getBoundingClientRect();
  expect(bottom).toBeLessThanOrEqual(window.innerHeight);
  expect(panel.scrollWidth).toBe(panel.clientWidth);
  const last = [...panel.querySelectorAll('li')].at(-1)!.getBoundingClientRect();
  expect(document.elementFromPoint(left + width / 2, last.top + last.height / 2)?.closest('.ex-top__panel')).toBe(panel);
});

test('a list that is open over the page closes on Esc, which stops no turn', async () => {
  const sent = await session(flag(4).log);
  await userEvent.click(page.getByRole('button', { name: '3 files changed' }));
  expect(document.querySelector('.ex-top__panel')).not.toBeNull();
  await userEvent.keyboard('{Escape}');
  await expect.poll(() => document.querySelector('.ex-top__panel')).toBeNull();
  expect(focused()).toBe('3 files changed');
  await settle(600);
  await userEvent.keyboard('{Escape}');
  await expect.poll(says).toBe('Press Esc again to stop.');
  expect(sent).toEqual([]);
});

test('a session of three hours mounts under 1,500 DOM nodes', async () => {
  const day = flag(3);
  for (let i = 0; i < 800; i += 1) day.step({ thinks: `Step ${i}.`, says: `Step ${i}: I list the tree.`, calls: [{ name: 'bash', args: { command: 'ls -R' }, gave: 'a line of the listing\n'.repeat(30) }] });
  await session(day.log);
  const nodes = document.querySelectorAll('*').length;
  expect(nodes, `${nodes} DOM nodes mounted`).toBeLessThan(1_500);
});

test.each([
  ['commands in the background', background, 13, '.ex-did > .ex-line', ['Startednpm run devstill ran when the session stopped', 'Startedsleep 600still ran when the session stopped']],
  ['a message that was held', messages, 7, '[data-waiting] > .ex-mark', ['The model did not get this, because the session ended first.']],
  ['a command of the person’s own', ownCommands, 4, '[id="3"] .ex-line [data-bad], [id="3"] .ex-mark', ['the session stopped before it ended', 'The model was not told of this, because the session ended first.']],
] as const)('a past session shows what it left open as over, and has no box: %s', async (_what, log, lines, where, over) => {
  const stopped = `${log.split('\n').slice(0, lines).join('\n')}\n`;
  const shell = { ...nativeShell({}), oldLog: async () => new TextEncoder().encode(stopped).buffer as ArrayBuffer };
  await draw(<ShellPages page={{ kind: 'old', folder: '/projects/my-app', began: Date.now() - 60_000, whyNot: null, back: 'list' }} shell={shell} />);
  await expect.poll(() => [...document.querySelectorAll(where)].map((el) => el.textContent)).toEqual(over);
  expect(document.querySelector('textarea, .ex-status, .ex-caret, [data-state="runs"]')).toBeNull();
});
