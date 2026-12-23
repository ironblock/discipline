import { act } from 'react';
import type { ReactNode } from 'react';
import { createRoot } from 'react-dom/client';
import type { Root } from 'react-dom/client';
import { afterEach, beforeEach, expect, test } from 'vitest';
import { page, userEvent } from 'vitest/browser';

import background from '../../../diet/formats/log/fixtures/valid/a-v7-call-started-in-the-background.jsonl?raw';
import messages from '../../../diet/formats/log/fixtures/valid/a-v53-messages-sent-while-a-turn-ran.jsonl?raw';
import ownCommands from '../../../diet/formats/log/fixtures/valid/the-operators-own-commands.jsonl?raw';
import { App } from '../App.tsx';
import type { EventSourceLike, Web } from '../drive/http.ts';
import type { LogLine } from '../drive/log.ts';
import { placed } from '../drive/recorded.ts';
import { REPLAY_ONLY } from '../drive/replay-only.ts';
import { nativeShell } from '../drive/shell.ts';
import type { Command, Refusal } from '../drive/transport.ts';
import { fold } from '../session/fold.ts';
import type { Returned, SessionState } from '../session/fold.ts';
import { Day, flag } from '../stories/day.ts';
import '../theme/tokens.css';
import '../theme/themes/index.ts';
import { Composer } from './Composer.tsx';
import { PHASES } from './phases.ts';
import { Preferred } from './Prefs.tsx';
import { SessionView } from './SessionView.tsx';
import type { SessionViewProps } from './SessionView.tsx';
import { ShellPages } from './ShellPages.tsx';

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

test('while a turn runs there is one button: it stops the turn until something is typed, and then it is beside the one that sends', async () => {
  await box('turn');
  const buttons = () => [...document.querySelectorAll<HTMLElement>('.ex-round:not([hidden])')].map((button) => button.getAttribute('aria-label'));
  expect(buttons()).toEqual(['Stop']);
  await userEvent.keyboard('Use pnpm.');
  await expect.poll(buttons).toEqual(['Stop', 'Send']);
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

test.each([
  ['a long turn, a rebuild and another turn', () => flag().refills({ carried_entries: 6, carried_turns: 1 }).asks('Now add the flag to the README.').step({ thinks: 'Under Options.', says: 'I add it.', calls: [{ name: 'bash', args: { command: 'ls' }, gave: 'README.md' }] }).step({ says: 'Done.' }).ends().log],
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
  ],
  ['a recorded session of a hundred requests, with failed commands and a rebuild', () => placed(REPLAY_ONLY['quake-fps'])],
] as const)('nothing that stands on the page moves as a session goes on: %s', async (_what, told) => {
  const log = told();
  const stood = new Map<string, number>();
  const moved: string[] = [];
  let foot: number | undefined;
  for (const [at, line] of log.entries()) {
    // The page is looked at after each line, but for most pieces of an answer.
    if (line.kind === 'delta' && at % 400 > 0) continue;
    await session(log.slice(0, at + 1), { trunkShown: Infinity });
    const base = document.querySelector('.ex-trunk')!.getBoundingClientRect().top;
    for (const el of document.querySelectorAll<HTMLElement>('.ex-trunk [data-id]')) {
      const top = el.getBoundingClientRect().top - base;
      const was = stood.get(el.id);
      if (was !== undefined && Math.abs(top - was) > 0.5) moved.push(`${el.className} ${el.id}, by ${top - was} px, at line ${at}: ${line.kind}`);
      stood.set(el.id, top);
    }
    // The box stands at the foot of the window, at one height, whatever the row over it says.
    const { height } = document.querySelector('.ex-session__composer')!.getBoundingClientRect();
    foot ??= height;
    if (Math.abs(height - foot) > 0.5) moved.push(`the box, by ${height - foot} px, at line ${at}: ${line.kind}`);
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
