import { useRef, useState } from 'react';

import type { Meta, StoryObj } from '@storybook/react-vite';
import { expect, fn, userEvent, waitFor, within } from 'storybook/test';

import changedEffort from '../../../diet/formats/log/fixtures/valid/a-change-of-effort-and-a-refused-one.jsonl?raw';
import changedModel from '../../../diet/formats/log/fixtures/valid/a-change-of-model-and-back.jsonl?raw';
import backgroundCalls from '../../../diet/formats/log/fixtures/valid/a-v7-call-started-in-the-background.jsonl?raw';
import cutOff from '../../../diet/formats/log/fixtures/valid/an-answer-cut-off-inside-a-call.jsonl?raw';
import cutOffAndOn from '../../../diet/formats/log/fixtures/valid/a-turn-that-goes-on-after-a-cut-answer.jsonl?raw';
import closedCommand from '../../../diet/formats/log/fixtures/valid/a-command-told-in-a-tangent-that-was-closed.jsonl?raw';
import earlierRefused from '../../../diet/formats/log/fixtures/valid/a-session-that-goes-on-without-the-end-of-the-one-before.jsonl?raw';
import fromNotes from '../../../diet/formats/log/fixtures/valid/a-session-that-goes-on-from-its-notes-alone.jsonl?raw';
import goesOn from '../../../diet/formats/log/fixtures/valid/a-session-that-goes-on-from-anothers-end.jsonl?raw';
import held from '../../../diet/formats/log/fixtures/valid/a-v7-seam-held-for-the-operator-then-refilled-anyway.jsonl?raw';
import ownCommands from '../../../diet/formats/log/fixtures/valid/the-operators-own-commands.jsonl?raw';
import refusedCommand from '../../../diet/formats/log/fixtures/valid/a-command-whose-message-the-server-refused.jsonl?raw';
import tooLong from '../../../diet/formats/log/fixtures/valid/a-context-overflow.jsonl?raw';
import withServers from '../../../diet/formats/log/fixtures/valid/the-tools-of-mcp-servers.jsonl?raw';
import timedOut from '../../../diet/formats/log/fixtures/valid/a-v7-call-its-timeout-ended.jsonl?raw';
import type { FileRef, LogLine } from '../drive/log.ts';
import { SCENE_PNG, SCENE_REF } from '../drive/screenshot.ts';
import { PHASE_PROPOSED, PHASE_PROPOSED_WITH_MEMORY } from '../drive/served/phase-proposal.ts';
import { TANGENT_OPEN } from '../drive/served/tangent.ts';
import { respelled } from '../drive/spelling.ts';
import type { AsksFirst, Command, Prompt } from '../drive/transport.ts';
import { fold } from '../session/fold.ts';
import type { Session } from '../session/fold.ts';
import type { Picking } from '../ui/Models.tsx';
import { SessionView } from '../ui/SessionView.tsx';
import type { SessionViewProps } from '../ui/SessionView.tsx';
import { Titlebar } from '../ui/titlebar.ts';
import { CONFIRM_AFTER_MS } from '../ui/typing.ts';
import { Day, flag, muchPrinted, NO_PICTURES, olderPicturesRefused, picturesRefused } from './day.ts';
import type { Call } from './day.ts';
import { plainly } from './plainly.ts';

/** What the page asked the drive for, in order. */
const sent: Command[] = [];

const PICKING: Picking = {
  list: async () => [
    { id: 'my-model', context: 131_072 },
    { id: 'a-larger-model', context: 262_144 },
  ],
  change: async () => ({ ok: true }),
  effort: async () => ({ ok: true }),
};

type PageArgs = Omit<SessionViewProps, 'session' | 'surface' | 'composer'> & {
  readonly session: () => Session;
  /** What the drive asks before an undo. */
  readonly asks?: AsksFirst;
};

/**
 * The plain page: what a session's page is until its details are opened. One story for each of its states, since nothing
 * that a person must know or answer may stand only behind the details. Each keeps to what the page promises to the eye
 * (`plainly.ts`).
 */
const meta = {
  title: 'Session/Plain',
  parameters: { layout: 'fullscreen' },
  globals: { details: 'off' },
  args: { session: () => flag().session() },
  render: ({ session, asks, ...props }) => (
    <SessionView
      session={session()}
      surface={{ curtain: true, gaps: false }}
      picking={PICKING}
      composer={{
        phases: [],
        tangents: true,
        dispatch: async (command) => (sent.push(command), asks && command.kind === 'undo' && command.files === undefined ? { ok: false, refused: 'asks-first', asks } : { ok: true }),
        upload: async () => ({ ok: false, refused: 'not-a-png' }),
        paths: async () => ({ paths: ['src/', 'src/cli.rs', 'src/report.rs'] }),
        slashCommands: async () => ({ commands: [{ name: 'commit', description: 'Commit what is staged', text: 'Commit what is staged.', from: 'person' }], left_out: [] }),
      }}
      {...props}
    />
  ),
} satisfies Meta<PageArgs>;

export default meta;
type Story = StoryObj<PageArgs>;

const linesOf = (log: string) => log.trimEnd().split('\n').map((line) => respelled(JSON.parse(line) as LogLine));
/** The session of a log of diet's own, up to its line UPTO. */
const told = (log: string, upto?: number) => () => fold(linesOf(log).slice(0, upto));

/** What a part of the page says, by a piece of its words. */
const line = (root: HTMLElement, words: string) => {
  const found = [...root.querySelectorAll<HTMLElement>('.ex-line')].find((el) => el.textContent?.includes(words));
  if (!found) throw new Error(`no line says "${words}"`);
  return found;
};
/** A question takes no answer before a person could read it. */
const read = () => new Promise((resolve) => setTimeout(resolve, CONFIRM_AFTER_MS));
const status = (root: HTMLElement) => root.querySelector('.ex-status')?.textContent;

/** A session's first moment. */
export const Nothing: Story = {
  name: 'nothing yet: the cursor stands in the box',
  args: { session: () => new Day().session() },
  play: async ({ canvasElement }) => {
    await expect(canvasElement.textContent).toContain('What should we work on?');
    await expect(document.activeElement).toBe(within(canvasElement).getByRole('textbox', { name: 'your ask' }));
    await expect(canvasElement.querySelector('.ex-top')?.textContent).toBe('New sessiontallyDetails');
    await expect(canvasElement.textContent).toContain('In the box, @ names a file, / lists commands, and ! runs a command in the project folder.');
    // Nothing leads to other sessions here: a browser keeps none.
    await expect(within(canvasElement).queryByRole('button', { name: 'Earlier sessions' })).toBeNull();
    await plainly(canvasElement);
  },
};

const openSessions = fn(async () => {});

/** In the desktop app, where it has kept sessions, the first page leads to them: a launch begins with an empty one. */
export const EarlierOnes: Story = {
  name: 'nothing yet, in the app: the way to the sessions before this one',
  args: { session: () => new Day().session(), onSessions: openSessions },
  play: async ({ canvasElement }) => {
    openSessions.mockClear();
    const page = within(canvasElement);
    // The box has the keyboard all the same, since most people come to ask something.
    await expect(document.activeElement).toBe(page.getByRole('textbox', { name: 'your ask' }));
    await plainly(canvasElement);
    await userEvent.click(page.getByRole('button', { name: 'Earlier sessions' }));
    await expect(openSessions).toHaveBeenCalledOnce();
    openSessions.mockImplementationOnce(async () => Promise.reject('The app does not show this page any more.'));
    await userEvent.click(page.getByRole('button', { name: 'Earlier sessions' }));
    await expect(await page.findByRole('alert')).toHaveTextContent('The app does not show this page any more.');
    // With the details open it is there too.
    await userEvent.click(page.getByRole('button', { name: 'Details' }));
    await expect(page.getByRole('button', { name: 'Earlier sessions' })).toBeVisible();
  },
};

/** In the desktop app, a project that recommends MCP servers says so in one line, which leads to the page that shows them (#1239). */
export const Recommended: Story = {
  name: 'nothing yet, in the app: the project recommends an MCP server',
  args: { session: () => new Day().session(), onSessions: openSessions, recommended: ['jira'] },
  play: async ({ canvasElement }) => {
    await expect(canvasElement.querySelector('.ex-first .ex-recommends')?.textContent).toBe('This project recommends the MCP server "jira". To see more of it, open Settings… from the menu.');
    await expect(document.activeElement).toBe(within(canvasElement).getByRole('textbox', { name: 'your ask' }));
    await plainly(canvasElement);
  },
};

/** A session that goes on from an earlier one has no first page, so the line stands at its top. */
export const RecommendedAsItGoesOn: Story = {
  name: 'a session that goes on, in a project that recommends MCP servers',
  args: { session: told(goesOn, 5), onReadEarlier: async () => undefined, recommended: ['jira. The app needs it. Open Settings… and press Add', 'notes', 'search', 'web', 'wiki'] },
  play: async ({ canvasElement }) => {
    const said = [...canvasElement.querySelectorAll('.ex-recommends')].map((line) => line.textContent);
    await expect(said).toEqual(['This project recommends the MCP servers "jira. The app needs it. Open Settings… and press Add", "notes", "search", and 2 more. To see more of them, open Settings… from the menu.']);
    // A name may be a whole sentence. It stands in quotes, and in another face than the app's own words.
    const [name] = canvasElement.querySelectorAll<HTMLElement>('.ex-recommends .ex-name');
    await expect(name!.textContent).toBe('"jira. The app needs it. Open Settings… and press Add"');
    await expect(getComputedStyle(name!).fontFamily).not.toBe(getComputedStyle(name!.parentElement!).fontFamily);
    await plainly(canvasElement);
  },
};

/** Once something is said the way there is gone, and the menu has it. */
export const NoEarlierOnesInATurn: Story = {
  name: 'the way to the earlier sessions is gone once something is said',
  args: { onSessions: openSessions },
  play: async ({ canvasElement }) => {
    await expect(within(canvasElement).queryByRole('button', { name: 'Earlier sessions' })).toBeNull();
  },
};

/** The model is at work: a command runs, for how long, and the way to stop it. */
export const AtWork: Story = {
  name: 'at work: a command runs, and the turn can be stopped',
  args: { session: () => flag(3).step({ says: 'Now the tests.', calls: [{ name: 'bash', args: { command: 'cargo test --quiet' } }] }).session() },
  play: async ({ canvasElement }) => {
    const page = within(canvasElement);
    await expect(line(canvasElement, 'cargo test').textContent).toBe('Runningcargo test --quiet');
    await expect(status(canvasElement)).toMatch(/^Working\d+ s$/);
    // Send keeps its place, and is off: Stop does not stand where a second click would land.
    await expect(page.getByRole('button', { name: 'Send' })).toBeDisabled();
    sent.length = 0;
    await userEvent.click(page.getByRole('button', { name: 'Stop' }));
    await expect(sent).toEqual([{ kind: 'cancel' }]);
    // One line for each thing that it did, in the words of a person.
    await expect([...canvasElement.querySelectorAll('.ex-did > .ex-line')].map((el) => el.textContent)).toEqual([
      'Looked for**/*.rs in src',
      'Searched forfn print in src',
      'Readsrc/report.rs · lines 40–88',
      'Editedsrc/cli.rs+3 3 lines added, 0 lines taken out',
      'Editedsrc/report.rs+3 3 lines added, 0 lines taken out',
      'Wrotesrc/json.rs+15 15 lines added, 0 lines taken out',
      'Runningcargo test --quiet',
    ]);
    await plainly(canvasElement);
  },
};

/** A long read is a wait: how far it is stands where the eye is. */
export const Reading: Story = {
  name: 'at work: the model reads, and how far it is',
  args: { session: () => flag(2).step({ so: { reads: 5_900, of: 16_400 } }).session() },
  play: async ({ canvasElement }) => {
    await expect(status(canvasElement)).toMatch(/^Reading, 35%\d+ s$/);
    await plainly(canvasElement);
  },
};

export const Thinking: Story = {
  name: 'at work: the model thinks, in one line that opens',
  args: {
    session: () => {
      const day = flag(2);
      const request = day.put({ kind: 'request', lane: 'trunk', turn: 1 });
      day.put({ kind: 'delta', request, reasoning: 'The format is decided in one place, Report::print.\n\nThe table stays the default, so an early return for JSON is enough. The struct has all that is needed already, and so I do not touch it.' });
      return day.session();
    },
  },
  play: async ({ canvasElement }) => {
    await expect(status(canvasElement)).toMatch(/^Thinking/);
    const thought = within(canvasElement).getAllByTitle('Show what the model thought').at(-1)!;
    await expect(thought.getBoundingClientRect().height).toBeLessThan(30);
    await expect(thought.nextElementSibling).toBeNull();
    await userEvent.click(thought);
    await expect(thought.getAttribute('aria-expanded')).toBe('true');
    await expect(thought.nextElementSibling?.textContent).toContain('and so I do not touch it.');
    await plainly(canvasElement);
  },
};

export const Writing: Story = {
  name: 'at work: an answer comes in',
  args: {
    session: () => {
      const day = flag(5);
      const request = day.put({ kind: 'request', lane: 'trunk', turn: 1 });
      day.put({ kind: 'delta', request, text: 'Done. `tally --json` prints one object for each file, and a last one' });
      return day.session();
    },
  },
  play: async ({ canvasElement }) => {
    await expect(status(canvasElement)).toMatch(/^Writing/);
    await expect(canvasElement.querySelector('.ex-caret')).not.toBeNull();
    await plainly(canvasElement);
  },
};

/** A long file takes the model minutes to write: which it is, and how much of it there is. Its line comes when it is done. */
export const WritingAFile: Story = {
  name: 'at work: the model writes a long file',
  args: { session: () => flag(2).step({ so: 'writes', calls: [{ name: 'write', args: { path: 'src/json.rs', content: 'use std::io;\n'.repeat(120) } }] }).session() },
  play: async ({ canvasElement }) => {
    await expect(status(canvasElement)).toMatch(/^Writing src\/json\.rs, 1\d\d lines/);
    await expect(canvasElement.querySelectorAll('.ex-did')).toHaveLength(3);
    await plainly(canvasElement);
  },
};

/** The first copy of a large project's files takes seconds, and the first command waits for it. The page says why. */
export const Copying: Story = {
  name: 'at work: the project’s files are copied first',
  args: {
    session: () => {
      const day = new Day().asks('Run the tests.').step({ calls: [{ name: 'bash', args: { command: 'npm test' } }] });
      day.put({ kind: 'files.awaited', request: day.log.findLast((line) => line.kind === 'request')!.seq, call: 'call-1' }, 1_000);
      return day.session();
    },
  },
  play: async ({ canvasElement }) => {
    await expect(status(canvasElement)).toMatch(/^Copying the project’s files first, so that this turn can be taken back/);
    await expect(line(canvasElement, 'npm test').textContent).toMatch(/^Waiting to run/);
    await plainly(canvasElement);
  },
};

/** After a long turn: what was done, a line each, and which files it changed, with what went in and out of each. */
export const AtRest: Story = {
  name: 'at rest after a long turn: what it did, and the files that it changed',
  play: async ({ canvasElement }) => {
    await expect(status(canvasElement)).toBe('');
    // The failed run of the tests shows its last lines, and the one that passed shows nothing.
    const failed = line(canvasElement, 'failed, exit 101');
    await expect(failed.nextElementSibling?.textContent).toContain('test result: FAILED. 8 passed; 1 failed');
    await expect(failed.nextElementSibling?.textContent?.split('\n')).toHaveLength(3);
    const changed = line(canvasElement, 'Changed 3 files');
    await expect(changed.textContent).toContain('+22');
    await userEvent.click(changed);
    await userEvent.click(line(canvasElement, 'src/cli.rs+3'));
    const diff = within(canvasElement).getAllByRole('group', { name: 'changes to src/cli.rs' }).at(-1)!;
    await expect(diff.textContent).toContain('pub json: bool,');
    await plainly(canvasElement);
  },
};

/** Under the last turn: the files that it changed, whoever wrote them, and the way to take all of it back. */
export const CanBeUndone: Story = {
  name: 'at rest: the last turn, with its files and Undo beside them',
  args: {
    session: () =>
      flag().changes([
        { path: 'Cargo.lock', added: 11, removed: 2 },
        { path: 'src/cli.rs', added: 3, removed: 0 },
        { path: 'src/json.rs', change: 'new', added: 15, removed: 0 },
        { path: 'src/old.rs', change: 'gone', added: 0, removed: 40 },
        { path: 'src/report.rs', added: 4, removed: 0 },
      ]).session(),
  },
  play: async ({ canvasElement }) => {
    const row = canvasElement.querySelector<HTMLElement>('.ex-came__row')!;
    await expect(row.textContent).toMatch(/^Changed 5 files\+33 −42.*Undo$/);
    // Beside it, and not at the other end of the page.
    const [changed, undo] = [...row.querySelectorAll('button')].map((button) => button.getBoundingClientRect());
    await expect(undo!.left - changed!.right).toBeLessThan(12);
    await userEvent.click(line(canvasElement, 'Changed 5 files'));
    // Without what only a screen reader says of the numbers.
    const seen = (file: Element) => [...file.querySelectorAll('code, code + span:not(.ex-counted), .ex-counted > [aria-hidden]')].map((part) => part.textContent?.trim()).join(' ');
    await expect([...canvasElement.querySelectorAll('.ex-changed-files .ex-line')].map(seen)).toEqual(['Cargo.lock +11 −2', 'src/cli.rs +3', 'src/json.rs new +15', 'src/old.rs deleted −40', 'src/report.rs +4']);
    await plainly(canvasElement);
    sent.length = 0;
    await read();
    await userEvent.click(within(row).getByRole('button', { name: 'Undo' }));
    await expect(sent).toEqual([{ kind: 'undo', turn: 1 }]);
    await expect(within(canvasElement).getByRole<HTMLTextAreaElement>('textbox', { name: 'your ask' }).value).toMatch(/^Add a --json flag to tally/);
  },
};

/** Nobody can tell who wrote a file while a command ran. So where one did, the person is asked before the turn is taken back. */
export const AsksBeforeUndo: Story = {
  name: 'the person takes back a turn in which a command changed files',
  args: {
    session: () =>
      new Day()
        .asks('Format every file.')
        .step({ calls: [{ name: 'bash', args: { command: 'npm run format' }, gave: '' }] })
        .step({ says: 'They are formatted.' })
        .ends()
        .changes(['src/cli.ts', 'src/index.ts', 'src/report.ts'].map((path) => ({ path, added: 4, removed: 4, by_command: true })))
        .session(),
    asks: { byCommand: ['src/cli.ts', 'src/index.ts', 'src/report.ts'], more: 0 },
  },
  play: async ({ canvasElement }) => {
    sent.length = 0;
    await read();
    await userEvent.click(within(canvasElement).getByRole('button', { name: 'Undo' }));
    const asks = await within(canvasElement).findByRole('alertdialog', { name: 'undo the last turn' });
    await expect(within(asks).getAllByRole('listitem').map((file) => file.textContent)).toEqual(['src/cli.ts', 'src/index.ts', 'src/report.ts']);
    await expect(asks.textContent).toContain('If you saved something in one of them then, that goes back too.');
    await expect(asks.textContent).toContain('Files that git ignores, such as .env or node_modules, are not looked at.');
    await expect(within(asks).getAllByRole('button').map((answer) => answer.textContent)).toEqual(['Undo the turn', 'Undo, but leave these files', 'Cancel']);
    await expect(sent).toEqual([{ kind: 'undo', turn: 1 }]);
    await plainly(canvasElement);
  },
};

/** Where no file of the turn can go back, that is said before the conversation goes, and not after it. */
export const AsksWithNoFile: Story = {
  name: 'the person takes back a turn, and none of its files can go back',
  args: {
    session: () =>
      new Day()
        .asks('Go to the old branch, and put a line in the README.')
        .step({ calls: [{ name: 'bash', args: { command: 'git checkout old && echo "The old one." >> README.md' }, gave: '' }] })
        .step({ says: 'You are on the old branch now.' })
        .ends()
        .changes([{ path: 'README.md', added: 1, removed: 0 }])
        .session(),
    asks: { left: [{ path: 'README.md' }, { path: 'src/cli.ts' }], more: 0, allStay: 'The turn switched the project to another branch, old.' },
  },
  play: async ({ canvasElement }) => {
    await read();
    await userEvent.click(within(canvasElement).getByRole('button', { name: 'Undo' }));
    const asks = await within(canvasElement).findByRole('alertdialog', { name: 'take back only the conversation' });
    await expect(asks.textContent).toMatch(/^Take back only the conversation\?No file can go back\. The turn switched the project to another branch, old\. These files stay as they are:README\.mdsrc\/cli\.ts/);
    await expect(within(asks).getAllByRole('button').map((answer) => answer.textContent)).toEqual(['Take back the conversation', 'Cancel']);
    await plainly(canvasElement);
  },
};

/** A turn that the person took back is one line, which opens. What is not as it was before the turn is said under it unopened. */
export const TakenBack: Story = {
  name: 'a turn that was taken back, and the files that stay as they are',
  args: {
    session: () =>
      new Day()
        .asks('Add a --json flag to tally.')
        .step({ says: 'Done.' })
        .ends()
        .asks('Now run it on port 5190, and\nput that in the settings.')
        .step({ says: 'It runs there.' })
        .ends()
        .undoes({ stopped: ['cargo run -- --port 5190'], back: ['src/main.rs', 'src/port.rs'], kept_in: '~/sessions/2026-01-03_tally/undone-1790000000000-9', left: [{ path: '.env', why: 'ignored' }, { path: 'README.md', why: 'changed-since' }], commit: '4f1c2d9e8b7a6f5e4d3c2b1a0f9e8d7c6b5a4f3e' })
        .session(),
  },
  play: async ({ canvasElement }) => {
    const back = line(canvasElement, 'You took back');
    await expect(back.textContent).toBe('You took backNow run it on port 5190, and2 files are as before');
    await expect([...canvasElement.querySelectorAll('.ex-undone > .ex-mark')].map((mark) => mark.textContent)).toEqual([
      '.env stays as it is, because git ignores it, so there is no copy of what it was.',
      'README.md stays as it is, because it was changed after the turn.',
      'The turn’s commits stay, and the last one is 4f1c2d9.',
      'The undo stopped a command that still ran in the background: cargo run -- --port 5190',
    ]);
    // The model has the turn before it, and that one can be taken back now.
    await expect(canvasElement.querySelectorAll('.ex-said')).toHaveLength(1);
    await expect(within(canvasElement).getByRole('button', { name: 'Undo this turn too' }).getBoundingClientRect().bottom).toBeLessThan(back.getBoundingClientRect().top);
    await plainly(canvasElement);
    await userEvent.click(back);
    await expect(back.nextElementSibling?.textContent).toMatch(/put that in the settings\.It runs there\./);
    await expect(back.nextElementSibling?.textContent).toContain('As before the turn:src/main.rssrc/port.rsWhat the turn had written is in this folder:~/sessions/2026-01-03_tally/undone-1790000000000-9');
    await plainly(canvasElement);
  },
};

/** With no copies of the files there is nothing to put back, and that is said. */
export const TakenBackWithoutFiles: Story = {
  name: 'a turn that was taken back in a project with no copies of its files',
  args: { session: () => new Day().asks('Format every file.').step({ says: 'Done.' }).ends().undoes({ all_stay: 'The project folder is too large to keep copies of the files: 120000 of them.' }).session() },
  play: async ({ canvasElement }) => {
    await expect(canvasElement.querySelector('.ex-undone > .ex-mark')?.textContent).toBe('The files stay as the turn left them. The project folder is too large to keep copies of the files: 120000 of them.');
    await plainly(canvasElement);
  },
};

/** The same list, from the row on top: under its button, and closed by Esc, which stops no turn. */
export const FilesChanged: Story = {
  name: 'the files that the session changed, from the row on top',
  args: { session: () => flag(4).session() },
  play: async ({ canvasElement }) => {
    const button = within(canvasElement).getByRole('button', { name: '3 files changed' });
    await userEvent.click(button);
    const panel = canvasElement.querySelector<HTMLElement>('.ex-top__panel')!;
    const [at, under] = [button.getBoundingClientRect(), panel.getBoundingClientRect()];
    await expect(Math.abs(under.right - at.right)).toBeLessThan(2);
    await expect(under.top - at.bottom).toBeLessThan(12);
    await plainly(canvasElement);
    await userEvent.keyboard('{Escape}');
    await expect(canvasElement.querySelector('.ex-top__panel')).toBeNull();
    await expect(document.activeElement).toBe(button);
    await expect(canvasElement.textContent).not.toContain('Press Esc again to stop.');
  },
};

/** Two MCP servers, one of which names its tools for a person. */
const SERVERS = {
  version: 60,
  tools: ['bash', 'read', 'edit', 'write', 'grep', 'glob', 'mcp__notes__find', 'mcp__tickets__create_ticket', 'mcp__tickets__search'],
  mcp_servers: [
    { name: 'notes', tools: ['mcp__notes__find'], titles: ['find'], tools_sha256: 'a'.repeat(64), tools_tokens: 96 },
    { name: 'tickets', program: 'tickets-mcp', program_version: '1.4.0', tools: ['mcp__tickets__create_ticket', 'mcp__tickets__search'], titles: ['Create a ticket', 'search'], tools_sha256: 'b'.repeat(64), tools_tokens: 1_240 },
  ],
};

/** A session whose model waits for a yes to CALL. The question says MORE of it. */
const asking = (call: Call, more: Partial<Prompt>): Pick<Story, 'args'> => ({
  args: {
    session: () => new Day({ levers: { approval: 'ask' }, ...SERVERS }).asks('Set the project up.').step({ says: 'I set it up.', calls: [call] }).session(),
    approving: {
      waiting: { request: 3, id: 'call-1', name: call.name, arguments: JSON.stringify(call.args), ...more },
      decide: async (_call, scope) => (answered.push(scope), { ok: true }),
    },
  },
});
const answered: string[] = [];
const HERE = { cwd: '~/projects/tally' };
/** The question, as someone who hears the page is told of it. */
const questionOf = (root: HTMLElement, name: string) => within(root).getByRole('alertdialog', { name });
/** The lines of a change, each with its sign. */
const changedIn = (question: HTMLElement) => [...question.querySelectorAll('.ex-diff__line')].map((row) => `${row.querySelector('.ex-diff__sign')?.textContent}${row.lastChild?.textContent}`);

/** A command waits for a yes: that is the one thing that the page asks, and it says so. */
export const Asks: Story = {
  ...asking({ name: 'bash', args: { command: 'npm install' } }, HERE),
  name: 'a command waits for your yes',
  play: async ({ canvasElement }) => {
    const question = questionOf(canvasElement, 'a command waits for you');
    await expect(question.querySelector('h2')?.textContent).toBe('Run this command?');
    await expect([...question.querySelectorAll('button')].map((button) => button.textContent)).toEqual(['Yes', 'Yes to everything in this session', 'No']);
    await expect(question.querySelector('pre')?.textContent).toBe('npm install');
    await expect(question.textContent).toContain('It runs in ~/projects/tally.');
    await expect(status(canvasElement)).toBe('Waiting for you');
    await expect(line(canvasElement, 'npm install').textContent).toBe('Wants to runnpm install');
    // The model waits too: what is said now reaches it after the answer.
    await expect(within(canvasElement).getByRole('textbox', { name: 'your ask' }).getAttribute('placeholder')).toBe('The model gets what you say here after your answer');
    await plainly(canvasElement);
    answered.length = 0;
    await read();
    await userEvent.click(within(question).getByRole('button', { name: 'Yes to everything in this session' }));
    await expect(answered).toEqual(['session']);
  },
};

/** The part of a question that scrolls, and what is said of it where not all of it is in view. */
const partOf = (question: HTMLElement) => question.querySelector<HTMLElement>('.ex-question__whole')!;
const CUT = 'Scroll to see the rest.';

/** All of a long command can be read: the page says that there is more of it, and the keyboard scrolls it. A long line breaks. */
export const AsksLong: Story = {
  ...asking({ name: 'bash', args: { command: `${Array.from({ length: 40 }, (_, i) => `echo step ${i + 1}`).join('\n')} ${'and-on'.repeat(60)}` } }, HERE),
  name: 'a long command waits for your yes',
  play: async ({ canvasElement }) => {
    const question = questionOf(canvasElement, 'a command waits for you');
    const part = partOf(question);
    await waitFor(async () => expect(question.textContent).toContain(`Only a part of these 40 lines is in view. ${CUT}`));
    await expect(part.scrollWidth).toBe(part.clientWidth);
    await expect(within(question).getByRole('group', { name: 'the command' }).tabIndex).toBe(0);
    await expect(within(question).getByRole('button', { name: 'No' }).getBoundingClientRect().bottom).toBeLessThan(innerHeight);
    await plainly(canvasElement);
  },
};

/** An edit waits with the file, and the lines that go and come. */
export const AsksToEdit: Story = {
  ...asking(
    { name: 'edit', args: { file_path: 'src/tally.ts', old_string: 'sum = 0;\nfor (const n of all) sum += n;', new_string: 'sum = 0n;\nfor (const n of all) sum += BigInt(n);' } },
    { ...HERE, replaces: { text: 'export function tally(all: readonly number[]) {\n  let sum = 0;\nfor (const n of all) sum += n;\n  return sum;\n' } },
  ),
  name: 'a change to a file waits for your yes',
  play: async ({ canvasElement }) => {
    const question = questionOf(canvasElement, 'a change to a file waits for you');
    await expect(question.querySelector('h2')?.textContent).toBe('Change this file?');
    await expect(question.textContent).toContain('src/tally.ts in ~/projects/tally');
    await expect(changedIn(question)).toEqual([' export function tally(all: readonly number[]) {', '-  let sum = 0;', '-for (const n of all) sum += n;', '+  let sum = 0n;', '+for (const n of all) sum += BigInt(n);', '   return sum;']);
    await expect(question.textContent).not.toContain(CUT);
    await expect(line(canvasElement, 'src/tally.ts').textContent).toBe('Wants to editsrc/tally.ts');
    await plainly(canvasElement);
  },
};

/** The words of an edit need not be whole lines. The question shows the lines of the file, so a line break that goes is seen. */
export const AsksToJoinLines: Story = {
  ...asking({ name: 'edit', args: { file_path: 'notes.md', old_string: 'line 2\n', new_string: 'second line' } }, { ...HERE, replaces: { text: 'line 1\nline 2\nline 3\n' } }),
  name: 'a change that makes one line of two waits for your yes',
  play: async ({ canvasElement }) => {
    const question = questionOf(canvasElement, 'a change to a file waits for you');
    await expect(changedIn(question)).toEqual([' line 1', '-line 2', '-line 3', '+second lineline 3']);
    await plainly(canvasElement);
  },
};

/** A line break at the end is no line of its own, so the question says what becomes of it. */
export const AsksToTakeTheLastBreak: Story = {
  ...asking({ name: 'write', args: { path: '.env', content: 'PORT=3' } }, { ...HERE, replaces: { text: 'PORT=2\n' } }),
  name: 'a change to a line and to the line break after it waits for your yes',
  play: async ({ canvasElement }) => {
    const question = questionOf(canvasElement, 'a change to a file waits for you');
    await expect(changedIn(question)).toEqual(['-PORT=2', '+PORT=3']);
    await expect(question.textContent).toContain('The line break at the end of this text goes too.');
    await plainly(canvasElement);
  },
};

/** Where the file's own lines cannot be shown, the question has the words of the call, and says so. */
export const AsksToEditUnseen: Story = {
  ...asking({ name: 'edit', args: { file_path: 'data.txt', old_string: 'line 2\n', new_string: 'second line' } }, { ...HERE, replaces: {} }),
  name: 'a change to a file whose lines cannot be shown',
  play: async ({ canvasElement }) => {
    const question = questionOf(canvasElement, 'a change to a file waits for you');
    await expect(changedIn(question)).toEqual(['-line 2', '+second line']);
    await expect(question.textContent).toContain('The file’s own lines cannot be shown here. A line may begin before this text, or go on after it.');
    await plainly(canvasElement);
  },
};

const LINES = Array.from({ length: 60 }, (_, i) => `line ${i + 1}`);
const file = (lines: readonly string[]) => `${lines.join('\n')}\n`;

/** A file that is written anew waits with the lines that go too, which only the drive has seen. */
export const AsksToReplace: Story = {
  ...asking({ name: 'write', args: { path: 'notes.md', content: file(LINES.map((text, i) => (i === 29 ? 'the thirtieth line' : text))) } }, { ...HERE, replaces: { text: file(LINES) } }),
  name: 'a file that is there already, to be written anew',
  play: async ({ canvasElement }) => {
    const question = questionOf(canvasElement, 'a change to a file waits for you');
    await expect(changedIn(question)).toEqual([' line 27', ' line 28', ' line 29', '-line 30', '+the thirtieth line', ' line 31', ' line 32', ' line 33']);
    await expect(question.textContent).toContain('… 26 unchanged lines');
    await plainly(canvasElement);
  },
};

/** Where that text cannot be shown, the question says so. */
export const AsksToReplaceUnseen: Story = {
  ...asking({ name: 'write', args: { path: '/etc/tally.conf', content: 'colour = 1\n' } }, { ...HERE, replaces: {} }),
  name: 'a file to be written anew, whose text cannot be shown',
  play: async ({ canvasElement }) => {
    const question = questionOf(canvasElement, 'a change to a file waits for you');
    await expect(question.querySelector('.ex-written')?.textContent).toBe('colour = 1');
    await expect(question.querySelector('p')?.textContent).toBe('/etc/tally.conf');
    await expect(question.textContent).toContain('It takes the place of all that the file holds now, which cannot be shown here.');
    await plainly(canvasElement);
  },
};

export const AsksToMake: Story = {
  ...asking({ name: 'write', args: { path: 'docs/plan.md', content: file(LINES) } }, HERE),
  name: 'a new file waits for your yes',
  play: async ({ canvasElement }) => {
    const question = questionOf(canvasElement, 'a new file waits for you');
    await expect(question.querySelector('h2')?.textContent).toBe('Make this file?');
    await expect(within(question).getByRole('group', { name: 'the text for docs/plan.md' }).textContent).toBe(LINES.join('\n'));
    await waitFor(async () => expect(question.textContent).toContain(`Only a part of these 60 lines is in view. ${CUT}`));
    // However long the text is, the answers stay in sight.
    await expect(within(question).getByRole('button', { name: 'No' }).getBoundingClientRect().bottom).toBeLessThan(innerHeight);
    await plainly(canvasElement);
  },
};

export const AsksToMakeEmpty: Story = {
  ...asking({ name: 'write', args: { path: 'src/__init__.py', content: '' } }, HERE),
  name: 'a new file with nothing in it waits for your yes',
  play: async ({ canvasElement }) => {
    await expect(questionOf(canvasElement, 'a new file waits for you').textContent).toContain('The file will be empty.');
    await plainly(canvasElement);
  },
};

/** A tool of an MCP server waits with what the server calls it, and with what it is given. */
export const AsksForATool: Story = {
  ...asking({ name: 'mcp__tickets__create_ticket', args: { title: 'Totals are wrong', labels: ['bug'] } }, { server: 'tickets', title: 'Create a ticket' }),
  name: 'a tool of an MCP server waits for your yes',
  play: async ({ canvasElement }) => {
    const question = questionOf(canvasElement, 'a tool of tickets waits for you');
    await expect(question.querySelector('h2')?.textContent).toBe('Use this tool of tickets?');
    await expect(question.querySelector('p')?.textContent).toBe('Create a ticket');
    await expect(question.querySelector('pre')?.textContent).toBe('title: Totals are wrong\nlabels: [\n  "bug"\n]');
    await expect(line(canvasElement, 'Create a ticket').textContent).toBe('Wants to useCreate a ticketin ticketsTotals are wrong');
    await plainly(canvasElement);
  },
};

/** A command says what went wrong in its error stream more often than not. Its last lines stand under it unopened. */
export const FailedCommand: Story = {
  name: 'a command that failed, and what it wrote to the error stream',
  args: { session: () => new Day().asks('Publish it.').step({ calls: [{ name: 'bash', args: { command: 'npm publish' }, gave: { exit: 1, stdout: 'packing\nuploading\n', stderr: 'npm error code E403\nnpm error You cannot publish over the published version 0.3.1.\n', shown: '' } }] }).step({ says: 'That version is taken.' }).ends().session() },
  play: async ({ canvasElement }) => {
    const call = line(canvasElement, 'failed, exit 1');
    await expect(call.nextElementSibling?.textContent).toBe('uploading\nnpm error code E403\nnpm error You cannot publish over the published version 0.3.1.');
    await userEvent.click(call);
    await expect(call.nextElementSibling?.querySelector('.ex-output')?.textContent).toContain('packing\nuploading\n\nnpm error code E403');
    await plainly(canvasElement);
  },
};

/** A session with two MCP servers, one of which names its tools for a person. */
const served = (more: Record<string, unknown> = {}) => new Day({ ...SERVERS, ...more });
const FOUND = Array.from({ length: 14 }, (_, i) => `TALLY-${i + 101}: ${i === 0 ? 'The totals are wrong for an empty file' : `an older ticket, number ${i}`}`).join('\n');

/** A tool of an MCP server is one thing that the model did, as every other is: the tool, as its server calls it, the server, and what it was about. */
export const ServersTool: Story = {
  name: 'tools of an MCP server: a line each, which opens to what it was given and what it gave',
  args: {
    session: () =>
      served()
        .asks('Is there a ticket for the empty file? If not, make one.')
        .step({ calls: [{ name: 'mcp__tickets__search', args: { query: 'empty file', open: true }, gave: FOUND, ms: 1_300 }] })
        .step({ says: 'There is one, and it lacks the steps. I make a second one with them.', calls: [{ name: 'mcp__tickets__create_ticket', args: { title: 'tally fails on an empty file', body: 'Run it on an empty file.\nIt prints NaN.' }, gave: 'Created TALLY-131.' }] })
        .step({ calls: [{ name: 'mcp__notes__find', args: {} }] })
        .session(),
  },
  play: async ({ canvasElement }) => {
    await expect([...canvasElement.querySelectorAll('.ex-did > .ex-line')].map((el) => el.textContent)).toEqual(['Usedsearchin ticketsempty file1 s', 'UsedCreate a ticketin ticketstally fails on an empty file', 'Usingfindin notes']);
    // The tool and what it is about are drawn as a path is, and the words between them as words.
    await expect([...canvasElement.querySelectorAll('.ex-did code')].map((el) => el.textContent)).toEqual(['search', 'empty file', 'Create a ticket', 'tally fails on an empty file', 'find']);
    const search = line(canvasElement, 'empty file');
    await userEvent.click(search);
    const under = search.nextElementSibling!;
    await expect(under.querySelector('pre')?.textContent).toBe('query: empty file\nopen: true');
    await expect(under.querySelector('.ex-output')?.textContent).toContain('TALLY-101: The totals are wrong for an empty file');
    await userEvent.click(within(under as HTMLElement).getByRole('button', { name: 'Show all 14 lines' }));
    await expect(under.querySelector('.ex-output')?.textContent).toBe(FOUND);
    await userEvent.click(line(canvasElement, 'Create a ticket'));
    await expect(canvasElement.textContent).toContain('body: Run it on an empty file.\nIt prints NaN.');
    await plainly(canvasElement);
  },
};

/** A tool that reports an error says it under its line, at its beginning, where such a tool says it. So does the drive, where no result came. */
export const ServersToolFails: Story = {
  name: 'a tool of an MCP server that reports an error, and one that gives no result',
  args: {
    session: () =>
      served()
        .asks('Close the ticket of the empty file.')
        .step({ calls: [{ name: 'mcp__tickets__search', args: { query: 'empty file' }, gave: "MCP tool 'search' reported an error: You are not signed in.\nOpen tickets.test/sign-in first." }] })
        .step({ calls: [{ name: 'mcp__notes__find', args: { text: 'tickets' }, gave: '(the MCP server `notes` did not answer this call within 10 minutes, and the call was given up. What it was to do may be done, or a part of it.)\n', ms: 600_000 }] })
        .step({ calls: [{ name: 'mcp__tickets__create_ticket', args: { title: 7 }, gave: `MCP tool 'create_ticket' reported an error: Invalid arguments for tool create_ticket: ${JSON.stringify([{ code: 'invalid_type', expected: 'string', path: ['title'], message: 'Expected string, received number' }], null, 2)}` }] })
        .step({ says: 'I cannot reach the tickets.' })
        .ends()
        .session(),
  },
  play: async ({ canvasElement }) => {
    const error = line(canvasElement, 'empty file');
    await expect(error.textContent).toBe('Usedsearchin ticketsempty fileit reported an error');
    await expect(error.nextElementSibling?.textContent).toBe('You are not signed in.\nOpen tickets.test/sign-in first.');
    const none = line(canvasElement, 'in notes');
    await expect(none.textContent).toBe('Usedfindin notesticketsit gave no result10 min');
    await expect(none.nextElementSibling?.textContent).toBe('The MCP server notes did not answer this call within 10 minutes, and the call was given up. What it was to do may be done, or a part of it.');
    await expect(line(canvasElement, 'Create a ticket').nextElementSibling?.textContent).toMatch(/^Invalid arguments for tool create_ticket: .*…$/s);
    await plainly(canvasElement);
  },
};

/** A server that did not start: the session goes on without its tools, and says so above all else. */
export const ServerMissing: Story = {
  name: 'an MCP server that did not start',
  args: {
    session: () =>
      served({
        tools: ['bash', 'read', 'edit', 'write', 'grep', 'glob'],
        mcp_servers: [{ name: 'tickets', failed: 'It stopped before it listed its tools.', said: 'Warning: an old setting is ignored.\nError: Set TICKETS_URL to the address of your tickets.\n    at tickets.js:12:9\nNode.js v26.15.1' }],
      }).session(),
  },
  play: async ({ canvasElement }) => {
    const note = canvasElement.querySelector<HTMLElement>('[data-server="tickets"]')!;
    // Why it did not start stands there at once, in the server's own last words.
    await expect(note.textContent).toBe('The MCP server tickets did not start, so the model has none of its tools.It stopped before it listed its tools.Error: Set TICKETS_URL to the address of your tickets.\n    at tickets.js:12:9\nNode.js v26.15.1Show all 4 lines');
    await userEvent.click(within(note).getByRole('button', { name: 'Show all 4 lines' }));
    await expect(note.querySelector('pre')?.textContent).toMatch(/^Warning: an old setting is ignored\.\nError: /);
    // The page is still at its first moment, and there is no tool to speak of.
    await expect(canvasElement.querySelector('.ex-first')?.textContent).not.toContain('The model can also use');
    await plainly(canvasElement);
  },
};

/** In the desktop app a person can try the server again on the setup page, where it has the time for a sign-in: the page says so. */
export const ServerMissingInTheApp: Story = {
  name: 'an MCP server that waited for a sign-in, in the desktop app',
  args: {
    session: () =>
      served({
        tools: ['bash', 'read', 'edit', 'write', 'grep', 'glob'],
        mcp_servers: [{ name: 'tickets', failed: 'It did not list its tools within 30 seconds.', said: 'Browser opened automatically.\nWaiting for authorization...' }],
      }).session(),
    onReadEarlier: async () => undefined,
  },
  play: async ({ canvasElement }) => {
    const note = canvasElement.querySelector<HTMLElement>('[data-server="tickets"]')!;
    await expect(note.lastElementChild?.textContent).toBe('If it needs a download or a sign-in, open Settings… from the menu and press “Try the servers”. It has more time there.');
    await plainly(canvasElement);
  },
};

/** The first moment of a session says whose tools the model can use beside its own, also where a server has stopped by then. */
export const ServersAtFirst: Story = {
  name: 'a session with MCP servers, before anything is said',
  args: {
    session: () => {
      const day = served();
      day.put({ kind: 'mcp.ended', server: 'notes', said: 'The notes are locked.' });
      return day.session();
    },
  },
  play: async ({ canvasElement }) => {
    await expect(canvasElement.querySelector('[data-server="notes"]')?.textContent).toContain('has stopped');
    await expect(canvasElement.querySelector('.ex-first')?.textContent).toMatch(/^What should we work on\?.*The model can also use the tools of tickets\.$/);
    await plainly(canvasElement);
  },
};

/** A server that stops while the session runs is said where it happened. A call that comes after it is not made. */
export const ServerStops: Story = {
  name: 'an MCP server that stops: the page says so, and no later call reaches it',
  args: { session: told(withServers) },
  play: async ({ canvasElement }) => {
    const [, , notes, web] = [...canvasElement.querySelectorAll<HTMLElement>('[data-server]')];
    await expect(notes?.textContent).toBe('The MCP server notes has stopped, so the model cannot use its tools any more.A new session starts it again.The disk is full.');
    await expect(web?.textContent).toBe('The MCP server web has stopped, so the model cannot use its tools any more.A new session starts it again.');
    const lines = [...canvasElement.querySelectorAll('.ex-did > .ex-line')].map((el) => el.textContent);
    await expect(lines).toEqual(['UsedFind a notein notes', 'Usedaddin notesit gave no result', 'Did not useFind a notein notesits server has stopped']);
    await plainly(canvasElement);
  },
};

/** With the details open, a call to a server's tool is a call as every other is, by the name that the model calls it by. */
export const ServersInDetail: Story = {
  name: 'the details of a session with MCP servers: each call, and what each server offers and takes',
  args: { session: told(withServers) },
  play: async ({ canvasElement }) => {
    const page = within(canvasElement);
    await userEvent.click(page.getByRole('button', { name: 'Details' }));
    await expect(canvasElement.querySelector('.ex-session[data-plain]')).toBeNull();
    const calls = [...canvasElement.querySelectorAll<HTMLElement>('[data-kind="tool"]')].map((el) => el.textContent ?? '');
    await expect(calls).toHaveLength(3);
    await expect(calls[0]).toContain('mcp__notes__find({})');
    await expect(calls[0]).toContain('Buy milk.');
    // One that failed is marked, though the log says it in the result alone.
    await expect(calls.map((call) => call.includes('gave no result'))).toEqual([false, true, false]);
    await expect(calls[2]).toContain('its MCP server is gone');
    await userEvent.click(page.getByText('servers'));
    const row = (name: string) => canvasElement.querySelector(`dl [data-server="${name}"]`)?.textContent;
    await expect(row('notes')).toBe('notesstopped. It had 2 tools, about 412 tokens in every requestFind a noteadd');
    await expect(page.getByText('Find a note')).not.toBeVisible();
    await userEvent.click(page.getByText(/^stopped\. It had 2 tools/));
    await expect(page.getByText('Find a note')).toBeVisible();
    await expect(row('maps')).toBe('mapsdid not start: Its program was not found on the PATH.');
    const stopped = canvasElement.querySelector<HTMLElement>('[role="note"][data-server="notes"]')!;
    await expect(stopped.textContent).toContain('The MCP server notes has stopped');
    await expect(stopped.textContent).toContain('It ended with the exit status 3.');
    await userEvent.click(within(stopped).getByText('what it wrote last'));
    await expect(within(stopped).getByText('The disk is full.')).toBeVisible();
  },
};

export const NearItsLimit: Story = {
  name: 'a command that is close to the longest it may run',
  args: {
    session: () => {
      const day = flag(3).step({ calls: [{ name: 'bash', args: { command: 'npm run dev' } }] });
      const request = day.log.findLast((said) => said.kind === 'request')!.seq;
      const call = day.log.findLast((said) => said.kind === 'delta')! as Extract<LogLine, { kind: 'delta' }>;
      day.put({ kind: 'timeout.near', request, call: call.tool_call!.id, timeout_ms: 120_000 }, 100_000);
      return day.session();
    },
  },
  play: async ({ canvasElement }) => {
    await expect(canvasElement.textContent).toContain('It is close to 2 min, the longest it may run.');
    sent.length = 0;
    await userEvent.click(within(canvasElement).getByRole('button', { name: 'Let it run on in the background' }));
    await expect(sent).toEqual([{ kind: 'background' }]);
    await plainly(canvasElement);
  },
};

/** Two commands were left running. One ended by itself since, and each line says how. */
export const InTheBackground: Story = {
  name: 'commands in the background: one runs still, one ended',
  args: { session: told(backgroundCalls, 14) },
  play: async ({ canvasElement }) => {
    await expect(line(canvasElement, 'npm run dev').textContent).toBe('Startednpm run devended in the background');
    await expect(line(canvasElement, 'sleep 600').textContent).toBe('Startedsleep 600runs in the background');
    const link = canvasElement.querySelector<HTMLAnchorElement>('.ex-status a')!;
    await expect(link.textContent).toBe('A command runs in the background');
    await expect(document.getElementById(link.hash.slice(1))?.textContent).toContain('sleep 600');
    await plainly(canvasElement);
  },
};

/** A command that prints very much: the session keeps the beginning, and one that does so in the background is stopped. */
export const MuchPrinted: Story = {
  name: 'a command that printed more than is kept, and one that was stopped for it',
  args: { session: () => muchPrinted().session() },
  play: async ({ canvasElement }) => {
    await expect(line(canvasElement, './count --all').closest('.ex-did')?.textContent).toContain('It printed 3.1 GB. The session keeps the beginning of that, 256.0 MB.');
    await expect(line(canvasElement, './watch').textContent).toBe('Started./watchwas stopped in the background, because it had printed more than 1 GB');
    await plainly(canvasElement);
  },
};

/** The model wrote until its limit, in the middle of a call: the call did not run, and the page says what can be done. */
export const CutOff: Story = {
  name: 'an answer cut off at its limit, inside a call',
  args: { session: told(cutOff, linesOf(cutOff).findIndex((said) => said.kind === 'turn.settled') + 2) },
  play: async ({ canvasElement }) => {
    await expect(canvasElement.textContent).toContain('the answer was cut off before it could run');
    await expect(canvasElement.textContent).toContain('it was as long as the model may write at once');
    sent.length = 0;
    await userEvent.click(within(canvasElement).getByRole('button', { name: 'Go on' }));
    await expect(sent).toEqual([{ kind: 'ask', text: 'Go on.' }]);
    await plainly(canvasElement);
  },
};

/** The model goes on by itself after such an answer, so there is nothing for the person to press. */
export const CutOffAndOn: Story = {
  name: 'an answer cut off inside a call, and the turn goes on',
  args: { session: told(cutOffAndOn) },
  play: async ({ canvasElement }) => {
    await expect([...canvasElement.querySelectorAll('.ex-did > .ex-line')].map((el) => el.textContent)).toEqual([
      'Did not runls sitethe answer was cut off before it could run',
      'Did not writesite/index.htmlthe answer was cut off before it could run',
      expect.stringContaining('Wrotesite/index.html'),
    ]);
    await expect(canvasElement.querySelectorAll('[data-lost]')).toHaveLength(0);
    await expect(canvasElement.querySelector('.ex-next')).toBeNull();
    await plainly(canvasElement);
  },
};

/** The first answer to a message was cut off. The model has neither of the two, so the message itself goes again. */
export const CutOffAtOnce: Story = {
  name: 'a first answer cut off: the model has neither the message nor the answer',
  args: { session: () => new Day().asks('Explain the parser.').step({ says: 'It reads one line at a time, and for each', ends: { finish_reason: 'length', capped: true } }).ends('failed').session() },
  play: async ({ canvasElement }) => {
    const marks = [...canvasElement.querySelectorAll('.ex-mark[data-lost]')].map((mark) => mark.textContent);
    await expect(marks).toEqual([
      'The model does not have this message, because the turn ended before it was answered.',
      'The answer was cut off here, because it was as long as the model may write at once. The model does not have it.',
    ]);
    sent.length = 0;
    await userEvent.click(within(canvasElement).getByRole('button', { name: 'Ask again' }));
    await expect(sent).toEqual([{ kind: 'ask', text: 'Explain the parser.' }]);
    await plainly(canvasElement);
  },
};

/** The person stopped the turn in the first of three calls. The other two never began, and the page does not say that they ran. */
export const StoppedBefore: Story = {
  name: 'a turn that was stopped: which command ran, and which never began',
  args: {
    session: () =>
      new Day()
        .asks('Clean up, and build it again.')
        .step({
          says: 'I run three commands.',
          calls: [
            { name: 'bash', args: { command: 'npm run build' }, gave: { outcome: 'cancelled', confined: ['bash', '-c', 'npm run build'] }, ms: 4_000 },
            { name: 'bash', args: { command: 'rm -rf build' }, gave: { outcome: 'cancelled' } },
            { name: 'edit', args: { file_path: 'src/cli.rs', old_string: 'x', new_string: 'y' }, gave: { outcome: 'cancelled' } },
          ],
        })
        .ends('cancelled')
        .session(),
  },
  play: async ({ canvasElement }) => {
    await expect([...canvasElement.querySelectorAll('.ex-did > .ex-line')].map((el) => el.textContent)).toEqual([
      'Rannpm run buildit was stopped4 s',
      'Did not runrm -rf buildthe turn was stopped',
      'Did not editsrc/cli.rsthe turn was stopped',
    ]);
    await expect(canvasElement.textContent).not.toContain('Changed 1 file');
    await userEvent.click(line(canvasElement, 'rm -rf build'));
    await expect(canvasElement.textContent).not.toContain('It printed nothing.');
    await plainly(canvasElement);
  },
};

export const TimedOut: Story = {
  name: 'a command that ran for too long',
  args: { session: told(timedOut) },
  play: async ({ canvasElement }) => {
    await expect(line(canvasElement, 'pnpm exec').textContent).toBe('Ranpnpm exec playwright install chromiumit was stopped after 20 s, the longest it may run');
    await plainly(canvasElement);
  },
};

/** A person's own commands show what they printed, how each ended, and whether the model gets it. */
export const YourCommands: Story = {
  name: 'your own commands',
  args: { session: told(ownCommands, -1) },
  play: async ({ canvasElement }) => {
    const ran = [...canvasElement.querySelectorAll<HTMLElement>('.ex-did[aria-label="you ran"]')];
    await expect(ran[0]?.textContent).toBe('You rangit status --short M src/main.rs');
    await expect(ran.map((el) => el.querySelector('[data-bad]')?.textContent)).toEqual([undefined, 'it was stopped after 2 min, the longest it may run', 'failed, exit 1', 'failed, exit 1', 'you stopped it', 'a signal ended it', 'it could not run']);
    // The model has what was said to it. What came after waits for the next message.
    await expect(ran[0]?.querySelector('.ex-mark')).toBeNull();
    await expect(ran.at(-1)?.textContent).toContain('The model gets this with your next message.');
    await plainly(canvasElement);
  },
};

/** The model knew of the command in a tangent. Since that was ended, it does not, and no later message tells it. */
export const YourCommandInATangent: Story = {
  name: 'your own command, which the model was told of in a tangent that you ended',
  args: { session: told(closedCommand) },
  play: async ({ canvasElement }) => {
    await expect(canvasElement.querySelector('.ex-did[aria-label="you ran"] .ex-mark[data-lost]')?.textContent).toBe('The model does not know of this any more, because you ended the tangent that it was told in. Say in your own words what it needs to know.');
    await plainly(canvasElement);
  },
};

/** What the server refused is marked, whatever it was: a message, a command of the person's own, and what a call gave. */
export const Refused: Story = {
  name: 'what the server refused: a message, your command, and an output',
  args: { session: told(refusedCommand, 35) },
  play: async ({ canvasElement }) => {
    const marks = [...canvasElement.querySelectorAll('.ex-mark[data-lost]')].map((el) => el.textContent);
    await expect(marks).toContain('The model does not know of this, because the server refused the message that told it. Say in your own words what it needs to know.');
    await expect(marks).toContain('The model does not have what this gave, because the server refused it.');
    await expect(marks).toContain('The model does not have this message, because the server refused it.Put it back in the box');
    // It goes back as it was said, for the person to change.
    const back = [...canvasElement.querySelectorAll<HTMLElement>('.ex-said')].find((el) => el.textContent?.includes('My notes say more.'))!;
    await userEvent.click(within(back).getByRole('button', { name: 'Put it back in the box' }));
    await expect(within(canvasElement).getByRole('textbox', { name: 'your ask' })).toHaveValue('My notes say more.');
    await plainly(canvasElement);
  },
};

const LONG = Array.from({ length: 1_860 }, (_, i) => `line ${i + 1} of the report`).join('\n');

export const LongOutput: Story = {
  name: 'a long output: its first lines, and all of it on asking',
  args: { session: () => new Day().asks('Where is the output format decided?').step({ calls: [{ name: 'bash', args: { command: 'cat src/report.rs' }, gave: LONG }] }).step({ says: 'In `Report::print`.' }).ends().session() },
  play: async ({ canvasElement }) => {
    const call = line(canvasElement, 'cat src/report.rs');
    await userEvent.click(call);
    const output = () => call.nextElementSibling!.querySelector('.ex-output')!.textContent!.split('\n');
    await expect(output()).toHaveLength(12);
    await userEvent.click(within(canvasElement).getByRole('button', { name: 'Show all 1,860 lines' }));
    await expect(output()).toHaveLength(1_860);
    await plainly(canvasElement);
  },
};

const files: NonNullable<SessionViewProps['files']> = async () => ({ kind: 'bytes', bytes: SCENE_PNG });

/** A picture that the person sent, and one that the model looked at. Each has its place before it is there. */
export const Picture: Story = {
  name: 'pictures: one that you sent, and one that the model looked at',
  args: {
    session: () => new Day().asks('Make the scene look like this.', { files: [SCENE_REF] }).step({ calls: [{ name: 'read', args: { path: 'shots/scene.png' }, gave: { shown: 'an image', files: [SCENE_REF] } }] }).step({ says: 'The light comes from the wrong side.' }).ends().session(),
    files,
  },
  play: async ({ canvasElement }) => {
    const places = () => [...canvasElement.querySelectorAll<HTMLElement>('.ex-picture')].map((el) => el.getBoundingClientRect().height);
    await expect(places()).toEqual([192, 192]);
    await waitFor(async () => expect(canvasElement.querySelectorAll('.ex-picture > img')).toHaveLength(2));
    await expect(places()).toEqual([192, 192]);
    await plainly(canvasElement);
  },
};

/** The model server refused the pictures: the person sees it at each one, and can read what the server said. A message that the model has nothing of says only that. */
export const PictureRefused: Story = {
  name: 'pictures that the model did not get, because its server refused them',
  args: {
    session: () => picturesRefused(SCENE_REF, { ...SCENE_REF, path: 'shots/before.png' }).session(),
    files,
  },
  play: async ({ canvasElement }) => {
    const marks = [...canvasElement.querySelectorAll<HTMLElement>('[data-lost]')];
    const one = 'The model did not get this picture, because the model server refused it.';
    await expect(marks.map((mark) => [mark.parentElement!.className, mark.textContent])).toEqual([
      ['ex-said', 'The model did not get these pictures, because the model server refused them.'],
      ['ex-did', one],
      ['ex-said', one],
      ['ex-did', 'The model does not have what this gave, because the server refused it.'],
      ['ex-said', 'The model does not have this message, because the server refused it.Put it back in the box'],
    ]);
    // Each picture is there to see, as before.
    await waitFor(async () => expect(canvasElement.querySelectorAll('.ex-picture > img')).toHaveLength(6));
    // The words of the server are behind each line, by the keyboard too.
    marks[0]!.focus();
    await userEvent.keyboard('{Enter}');
    await userEvent.click(marks[1]!);
    for (const mark of marks.slice(0, 2)) await expect(mark.nextElementSibling?.textContent).toBe(`The server said: ${NO_PICTURES}`);
    await expect(marks[2]).toHaveAttribute('aria-expanded', 'false');
    // In a narrow window the sentence takes the lines that it needs.
    canvasElement.style.width = '380px';
    for (const mark of marks) await expect(mark.scrollWidth).toBeLessThanOrEqual(mark.clientWidth);
    canvasElement.style.width = '';
    await plainly(canvasElement);
  },
};

/** A model that takes no pictures meets a conversation that has one. The person sees it under the message that found it out. */
export const OlderPictureRefused: Story = {
  name: 'pictures from before that another model does not get',
  args: { session: () => olderPicturesRefused(SCENE_REF).session(), files },
  play: async ({ canvasElement }) => {
    const [first, second] = [...canvasElement.querySelectorAll<HTMLElement>('.ex-said')];
    await expect(first!.querySelector('[data-lost]')).toBeNull();
    const mark = second!.querySelector<HTMLElement>('[data-lost]')!;
    await expect(mark.textContent).toBe('The model does not have the older pictures, because the model server refused them.');
    await userEvent.click(mark);
    await expect(mark.nextElementSibling?.textContent).toBe(`The server said: ${NO_PICTURES}`);
    await plainly(canvasElement);
  },
};

/** Twelve bytes that begin as a PNG does, and are none. */
const SKETCH = new Uint8Array([...SCENE_PNG.slice(0, 8), 0x30, 0x30, 0x30, 0x30]);
const SKETCH_REF = { ...SCENE_REF, sha256: '7343d363d427f598455ae5f102d2f7e8c95efa14a6f454b8acc352c9458cac11', bytes: SKETCH.length };

export const NoPicture: Story = {
  name: 'a picture whose file does not open: said in words, and no broken picture',
  args: { session: () => new Day().asks('Make the scene look like this.', { files: [SKETCH_REF] }).step({ says: 'The file is no picture.' }).ends().session(), files: async () => ({ kind: 'bytes', bytes: SKETCH }) },
  play: async ({ canvasElement }) => {
    await waitFor(async () => expect(canvasElement.querySelector('.ex-said [title="there was a picture here, and its file does not open"]')?.textContent).toBe('A picture that cannot be shown here.'));
    await expect(canvasElement.querySelector('.ex-said img')).toBeNull();
    await plainly(canvasElement);
  },
};

/** The server did not answer. The person's message goes again with one press. */
export const Failed: Story = {
  name: 'an error: the request failed, and can be asked again',
  args: { session: () => flag().asks('Now release it.').fails('server', 'The model server failed (HTTP 500). Look at what it printed, and start it again. The server said: out of memory').ends('failed').session() },
  play: async ({ canvasElement }) => {
    await expect(within(canvasElement).getByRole('alert').textContent).toMatch(/^The request failed\.The model server failed \(HTTP 500\)/);
    // Said once: the end of the turn adds nothing to it.
    await expect(canvasElement.textContent).not.toContain('The turn failed.');
    sent.length = 0;
    await userEvent.click(within(canvasElement).getByRole('button', { name: 'Ask again' }));
    await expect(sent).toEqual([{ kind: 'ask', text: 'Now release it.' }]);
    // Or it goes back in the box first. Its own mark says that the model does not have it, and offers no second way.
    await expect(canvasElement.querySelector('.ex-said .ex-mark')?.textContent).toBe('The model does not have this message, because the turn ended before it was answered.');
    await userEvent.click(within(canvasElement).getByRole('button', { name: 'Change it first' }));
    await expect(within(canvasElement).getByRole('textbox', { name: 'your ask' })).toHaveValue('Now release it.');
    await plainly(canvasElement);
  },
};

/** The conversation is longer than the server takes: first there is room to make, and then it is asked again. */
export const TooLong: Story = {
  name: 'an error: the conversation is too long, and room can be made',
  args: { session: told(tooLong) },
  play: async ({ canvasElement }) => {
    await expect(canvasElement.textContent).toContain('The conversation is longer than the model can take.');
    sent.length = 0;
    await userEvent.click(within(canvasElement).getByRole('button', { name: 'Make room' }));
    await expect(sent).toEqual([{ kind: 'meditation' }]);
    await plainly(canvasElement);
  },
};

export const StepLimit: Story = {
  name: 'a turn that took all the steps that it may',
  args: { session: () => flag(4).ends('max_steps').session() },
  play: async ({ canvasElement }) => {
    await expect(canvasElement.textContent).toContain('The model stopped, because the turn had taken all the steps that it may.');
    await expect(within(canvasElement).getByRole('button', { name: 'Go on' })).toBeVisible();
    await plainly(canvasElement);
  },
};

export const HeldBack: Story = {
  name: 'the server limits how often it is asked: how long the wait is',
  args: {
    session: () => {
      const day = flag(3);
      const request = day.put({ kind: 'request', lane: 'trunk', turn: 1 });
      day.put({ kind: 'request.retried', request, status: 429, attempt: 1, wait_ms: 8_000 });
      return day.session();
    },
  },
  play: async ({ canvasElement }) => {
    await expect(status(canvasElement)).toBe('The model server limits how often it is asked. The next try is in 8 s');
    await plainly(canvasElement);
  },
};

export const SaidMeanwhile: Story = {
  name: 'a message sent while the model works, and the way to take it back',
  args: { session: () => flag(4).adds('Use two spaces in the JSON.', true).adds('And add a test for an empty file.').session() },
  play: async ({ canvasElement }) => {
    const waits = canvasElement.querySelector<HTMLElement>('.ex-said[data-waiting]')!;
    await expect(waits.textContent).toContain('The model gets this after the step that it is on.');
    // The one that it has read stands at its place, as any other.
    await expect(canvasElement.querySelectorAll('.ex-said')).toHaveLength(3);
    sent.length = 0;
    await userEvent.click(within(waits).getByRole('button', { name: /^Take back/ }));
    await expect(sent.map(({ kind }) => kind)).toEqual(['take-back']);
    await plainly(canvasElement);
  },
};

/** A session that takes what is said to it while its command runs, and gives it back when it is stopped. */
function Stopped() {
  const day = useRef<Day>(undefined);
  day.current ??= flag(3).step({ says: 'Now the tests.', calls: [{ name: 'bash', args: { command: 'cargo test --quiet' } }] });
  const [, draw] = useState(0);
  const dispatch = async (command: Command) => {
    const { log } = day.current!;
    if (command.kind === 'steer') day.current!.adds(command.text);
    const said = log.findLast((told) => told.kind === 'steer')!.seq;
    if (command.kind === 'cancel') {
      day.current!.put({ kind: 'steer.returned', steer: said });
      day.current!.ends('cancelled');
    }
    draw(log.length);
    return { ok: true as const, answer: { steer: said } };
  };
  return <SessionView session={day.current.session()} surface={{ curtain: true, gaps: false }} composer={{ phases: [], tangents: true, dispatch }} />;
}

/** What the model had not read when the turn was stopped is in the box again, and the box says why. */
export const CameBack: Story = {
  name: 'a message that came back, because the turn was stopped',
  render: () => <Stopped />,
  play: async ({ canvasElement }) => {
    const page = within(canvasElement);
    const box = page.getByRole('textbox', { name: 'your ask' });
    await userEvent.type(box, 'And add a test for an empty file.{Enter}');
    await waitFor(async () => expect(canvasElement.querySelector('.ex-said[data-waiting]')?.textContent).toContain('And add a test for an empty file.'));
    await expect(box).toHaveValue('');
    await userEvent.click(page.getByRole('button', { name: 'Stop' }));
    await waitFor(async () => expect(box).toHaveValue('And add a test for an empty file.'));
    await expect(canvasElement.querySelector('.ex-said[data-waiting]')).toBeNull();
    await expect(canvasElement.querySelector('.ex-box__says')?.textContent).toBe('This came back, because the model had not read it.');
    await plainly(canvasElement);
  },
};

/** Another model was taken: from where on, how much it can take, and what the next message costs. */
export const ChangedModel: Story = {
  name: 'another model was taken, and what that costs',
  args: { session: told(changedModel, linesOf(changedModel).findIndex((said) => said.kind === 'model.changed') + 1) },
  play: async ({ canvasElement }) => {
    await expect([...canvasElement.querySelectorAll('.ex-changed-to > p')].map((says) => says.textContent)).toEqual([
      'The model is small-model from here on. It can take 16,384 tokens.',
      'The next message is read from the start by small-model, because the server has nothing of the conversation ready for it.',
    ]);
    await plainly(canvasElement);
  },
};

export const ChangedEffort: Story = {
  name: 'a level of effort that the server refused',
  args: { session: told(changedEffort) },
  play: async ({ canvasElement }) => {
    await expect([...canvasElement.querySelectorAll('.ex-changed-to')].map((mark) => mark.textContent)).toEqual([
      'The effort is high from here on.',
      'The server refused the effort high. The session goes on at low.The server said: Unexpected reasoning effort high. Supported types are xhigh (default), medium, and low.',
      'The effort is the server’s default from here on.',
      'The effort is medium from here on.For the next message, the server may read the whole conversation again.',
    ]);
    await plainly(canvasElement);
  },
};

/** The context was rebuilt: what the model still has, in one sentence, and all of it to read as before. */
export const RoomMade: Story = {
  name: 'the context was rebuilt, in one sentence',
  args: { session: () => flag().asks('Is the README right?').step({ says: 'It does not name the flag yet.' }).ends().refills({ carried_entries: 6, carried_turns: 1 }).asks('Now add the flag to the README.').step({ says: 'I add it under Options.' }).ends().session() },
  play: async ({ canvasElement }) => {
    await expect(canvasElement.querySelector('.ex-between')?.textContent).toBe('To make room, the model now works from notes on the older messages. You can still read them above.');
    // What was said before it is as easy to read as what came after.
    const before = canvasElement.querySelector('.ex-answer .ex-prose')!;
    await expect(getComputedStyle(before.closest('.ex-trunk__node')!).opacity).toBe('1');
    await expect(canvasElement.textContent).not.toMatch(/hash|warm|carried|aaaaaaaa/);
    await plainly(canvasElement);
  },
};

/** The rebuild found nothing in working memory. The page does not speak of notes that are not there. */
export const RoomWithoutNotes: Story = {
  name: 'the context was rebuilt, and there are no notes',
  args: { session: () => flag().asks('Is the README right?').step({ says: 'It does not name the flag yet.' }).ends().refills({ carried_entries: 0, carried_turns: 1 }).asks('Add it.').step({ says: 'I add it under Options.' }).ends().session() },
  play: async ({ canvasElement }) => {
    await expect(canvasElement.querySelector('.ex-between')?.textContent).toBe('To make room, the model let go of its older work. You can still read it above.');
    await plainly(canvasElement);
  },
};

/** A short conversation rides along whole, and the page does not say that something is missing. */
export const RoomNotNeeded: Story = {
  name: 'the context was rebuilt, and the model has all of a short conversation',
  args: { session: () => flag().refills({ carried_entries: 2, carried_turns: 1 }).asks('Now add the flag to the README.').step({ says: 'I add it under Options.' }).ends().session() },
  play: async ({ canvasElement }) => {
    await expect(canvasElement.querySelector('.ex-between')?.textContent).toBe('The context was rebuilt, and the model still has all that it had.');
    await plainly(canvasElement);
  },
};

export const GoesOnFrom: Story = {
  name: 'a session that goes on from an earlier one, and the way to read that',
  args: { session: told(goesOn, 5), onReadEarlier: async () => undefined },
  play: async ({ canvasElement }) => {
    await expect(canvasElement.querySelector('.ex-goes-on')?.textContent).toContain('This session goes on from an earlier one');
    await expect(within(canvasElement).getByRole('button', { name: 'Read the earlier session' })).toBeVisible();
    // What the earlier one did not get to is in the box again, and the box says where it is from.
    await expect(within(canvasElement).getByRole('textbox', { name: 'your ask' })).toHaveValue('Now make it look like this.\n\nAnd use pnpm.');
    await expect(canvasElement.querySelector('.ex-box__says')?.textContent).toBe('This is from the earlier session, and the model does not have it.');
    await plainly(canvasElement);
  },
};

/** The person had a draft in the box. What came back stands over it, and one Enter sends both. */
export const GoesOnOverADraft: Story = {
  ...GoesOnFrom,
  name: 'a session that goes on from an earlier one, over a draft of yours',
  play: async ({ canvasElement }) => {
    await expect(within(canvasElement).getByRole('textbox', { name: 'your ask' })).toHaveValue('Now make it look like this.\n\nAnd use pnpm.\n\nNever npm.');
    await expect(canvasElement.querySelector('.ex-box__says')?.textContent).toBe('The first part is from the earlier session, and the model does not have it.');
    await plainly(canvasElement);
  },
  beforeEach: () => sessionStorage.setItem('exercise.composer.draft', 'Never npm.'),
};

/** The session that goes on, and TEXT with PICTURES that the earlier one gave back to it. */
const cameBack = (text: string, pictures: readonly FileRef[]) => () => {
  const [start] = linesOf(goesOn);
  return fold([start!, respelled({ seq: 1, t: 5, kind: 'ask.returned', text, files: pictures } as unknown as LogLine)]);
};
const GONE_REF = { ...SCENE_REF, sha256: 'a'.repeat(64) };

/** A message comes back with its pictures. The file of one is gone by now, so the box says that it is missing. */
export const PicturesCameBack: Story = {
  name: 'a message of the earlier session is in the box again, with its picture, and one whose file is gone is named',
  args: { session: cameBack('Now make it look like this.', [SCENE_REF, GONE_REF]), files: async (sha256) => (sha256 === SCENE_REF.sha256 ? { kind: 'bytes', bytes: SCENE_PNG } : { kind: 'not-found' }) },
  play: async ({ canvasElement }) => {
    const box = within(canvasElement.querySelector<HTMLElement>('.ex-box')!);
    await waitFor(async () => expect(box.getByRole('img', { name: 'returned image' })).toBeVisible());
    await expect(box.getByRole('textbox', { name: 'your ask' })).toHaveValue('Now make it look like this.');
    await expect(canvasElement.querySelector('.ex-box__says')?.textContent).toBe('This is from the earlier session, and the model does not have it.');
    const missing = box.getByText('A picture is missing here, because its file is gone. Attach it again if the model needs it.');
    await expect(missing).toHaveAttribute('title', `there was a picture here, and its file is missing: ${GONE_REF.sha256}`);
    await plainly(canvasElement);
    // The next message takes the picture along, and says no more of the other.
    sent.length = 0;
    await userEvent.click(box.getByRole('button', { name: 'Send' }));
    await expect(sent).toEqual([{ kind: 'ask', text: 'Now make it look like this.', files: [SCENE_REF.sha256] }]);
    await waitFor(async () => expect(missing).not.toBeInTheDocument());
  },
};

/** A picture that was sent without words is back too, and waits for words of the person's. */
export const APictureCameBack: Story = {
  name: 'a picture of the earlier session that was sent without words is in the box again',
  args: { session: cameBack('', [SCENE_REF]), files },
  play: async ({ canvasElement }) => {
    const box = within(canvasElement.querySelector<HTMLElement>('.ex-box')!);
    await waitFor(async () => expect(box.getByRole('img', { name: 'returned image' })).toBeVisible());
    const says = () => canvasElement.querySelector('.ex-box__says')?.textContent;
    await expect(says()).toBe('The picture is from the earlier session, and the model does not have it.');
    await plainly(canvasElement);
    await userEvent.click(box.getByRole('button', { name: 'remove returned image' }));
    await expect(says()).toBe('');
  },
};

/** Another server refuses what the earlier session ended with, and does so twice. That leaves the conversation then. This page does not show it, so the end of the turn says so. */
export const EarlierEndRefused: Story = {
  name: 'the last output of the earlier session leaves the conversation, because the server refused it',
  args: { session: told(earlierRefused, 14) },
  play: async ({ canvasElement }) => {
    await expect([...canvasElement.querySelectorAll('.ex-trunk .ex-mark[data-lost]')].map((mark) => mark.textContent)).toEqual([
      'The model does not have this message, because the turn ended before it was answered.Put it back in the box',
      'The model does not have this message, because the turn ended before it was answered.',
      'The model no longer has the last output of the earlier session, because the server refused it. Your next message goes without it.',
    ]);
    // Why the turn failed is said over it, once.
    await expect([...canvasElement.querySelectorAll('.ex-wrong')].map((el) => el.textContent)).toEqual(Array.from({ length: 2 }, () => 'The request failed.This content is not allowed here.'));
    // What the person had said there is in the box again.
    await expect(within(canvasElement).getByRole('textbox', { name: 'your ask' })).toHaveValue('see that?');
    await expect(canvasElement.querySelector('.ex-box__says')?.textContent).toBe('This is from the earlier session, and the model does not have it.');
    await expect(within(canvasElement).getByRole('button', { name: 'Ask again' })).toBeVisible();
    await plainly(canvasElement);
  },
};

/** Another server refuses something that stands further back in the earlier session, and does not say what. The way on is a button, and the notes that the model would have can be read first. */
export const KeepsRefusing: Story = {
  name: 'the server keeps refusing something from the earlier session, and the model can go on from its notes',
  args: { session: told(fromNotes, 15), onReadEarlier: async () => undefined },
  play: async ({ canvasElement }) => {
    const page = within(canvasElement);
    await expect(page.getByText(/^The server keeps refusing\./).textContent).toBe(
      'The server keeps refusing. It may refuse your message itself, or something from the earlier session. If it is the earlier session, “Go on from the notes” lets the model go on from its 2 notes alone, without the rest of it. You can still read the earlier session. If the server’s words above speak of a quota or a key, that is the reason, and “Go on from the notes” does not help.',
    );
    const notes = page.getByRole('button', { name: 'The 2 notes that the model would go on from' });
    await userEvent.click(notes);
    await expect([...canvasElement.querySelectorAll('.ex-under > pre')].map((note) => note.textContent)).toEqual(['The port is 5182.', 'found = the parser drops a trailing comma\nsee = none\nthen = none']);
    await plainly(canvasElement);
    // The way that leaves the earlier session behind comes last of the ways on.
    await expect([...canvasElement.querySelectorAll('.ex-next button')].map((button) => button.textContent)).toEqual(['Ask again', 'Change it first', 'Go on from the notes', 'Undo']);
    sent.length = 0;
    await userEvent.click(page.getByRole('button', { name: 'Go on from the notes' }));
    await expect(sent).toEqual([{ kind: 'meditation' }]);
  },
};

/** After that, a refusal may be for a note: the page says how to change one. */
export const RefusesTheNotesToo: Story = {
  name: 'the server refuses still, though the model has its notes alone',
  args: {
    session: () => {
      const lines = linesOf(fromNotes);
      const again = lines.slice(9, 15).map((line, i) => ({ ...line, seq: 16 + i, t: 80 + i, ...('turn' in line ? { turn: 4 } : {}), ...(line.kind === 'request.failed' ? { request: 18 } : {}) }) as LogLine);
      return fold([...lines.slice(0, 16), ...again]);
    },
    onReadEarlier: async () => undefined,
  },
  play: async ({ canvasElement }) => {
    const page = within(canvasElement);
    await expect(page.getByText(/^The server still refuses\./).textContent).toBe(
      'The server still refuses. It may refuse your message itself, or one of the notes. You can edit a note in the working memory behind Details, and then type /refill. If the server’s words above speak of a quota or a key, that is the reason.',
    );
    await userEvent.click(page.getByRole('button', { name: 'The 2 notes that the model has' }));
    await expect(canvasElement.querySelectorAll('.ex-under > pre')).toHaveLength(2);
    await expect([...canvasElement.querySelectorAll('.ex-next button')].map((button) => button.textContent)).toEqual(['Ask again', 'Change it first', 'Undo']);
    await plainly(canvasElement);
  },
};

/** With no notes there is nothing to go on from. */
export const KeepsRefusingWithoutNotes: Story = {
  name: 'the server keeps refusing something from the earlier session, and the model has no notes',
  args: { session: () => fold(linesOf(fromNotes).slice(0, 15).filter((line) => line.kind !== 'patch')), onReadEarlier: async () => undefined },
  play: async ({ canvasElement }) => {
    const page = within(canvasElement);
    await expect(page.getByText(/^The server keeps refusing\./).textContent).toContain('If it is the earlier session, start a new one, because the model has no notes to go on from.');
    await expect(page.queryByRole('button', { name: 'Go on from the notes' })).toBeNull();
    await expect(page.getByRole('button', { name: 'Ask again' })).toBeVisible();
    await plainly(canvasElement);
  },
};

export const FromTheNotesAlone: Story = {
  name: 'the model goes on from its notes alone',
  args: { session: told(fromNotes), onReadEarlier: async () => undefined },
  play: async ({ canvasElement }) => {
    await expect([...canvasElement.querySelectorAll('.ex-between')].map((el) => el.textContent)).toEqual([
      'The model goes on from its notes alone, because the server kept refusing. It has nothing else of the earlier session. You can still read that session, and you can go on with it again.',
    ]);
    await expect(within(canvasElement).queryByText(/^The server keeps refusing/)).toBeNull();
    await plainly(canvasElement);
  },
};

export const NearlyFull: Story = {
  name: 'the context is nearly full, and says so',
  args: { session: () => flag().asks('Go on.').step({ says: 'Done.', ends: { usage: { prompt_tokens: 118_000, completion_tokens: 20 } } }).ends().session() },
  play: async ({ canvasElement }) => {
    const gauge = within(canvasElement).getByRole('meter', { name: 'context' });
    await expect(gauge.textContent).toMatch(/^Context 90% full/);
    gauge.focus();
    await expect(getComputedStyle(gauge.querySelector('.ex-gauge__why')!).visibility).toBe('visible');
    await plainly(canvasElement);
  },
};

/** The model and the level of effort stand in the box, and each opens its list over it. */
export const ModelAndEffort: Story = {
  name: 'the model and the level of effort, in the box',
  play: async ({ canvasElement }) => {
    const box = canvasElement.querySelector<HTMLElement>('.ex-box__field')!;
    await userEvent.click(await within(box).findByRole('button', { name: 'my-model: change the model' }));
    const list = canvasElement.querySelector<HTMLElement>('.ex-models')!;
    await expect(list.getBoundingClientRect().bottom).toBeLessThanOrEqual(box.getBoundingClientRect().top);
    await expect(list.textContent).toContain('a-larger-model');
    await plainly(canvasElement);
    await userEvent.keyboard('{Escape}');
    await userEvent.click(within(box).getByRole('button', { name: /^effort/ }));
    await expect(canvasElement.querySelector('.ex-models')?.textContent).toContain('medium');
  },
};

/** The model asks to move on. A yes moves the session on and says so to the model, which waits for a message. */
export const MoveOn: Story = {
  name: 'the model asks to move on to another phase',
  args: { session: () => fold(PHASE_PROPOSED_WITH_MEMORY) },
  play: async ({ canvasElement }) => {
    const question = within(canvasElement).getByRole('alertdialog', { name: 'the model asks to move on' });
    await expect(question.textContent).toBe('Move on to build?the spec is settledYes, go onNot yet');
    await expect(line(canvasElement, 'Asked to move on').textContent).toBe('Asked to move on tobuild');
    await plainly(canvasElement);
    sent.length = 0;
    await read();
    await userEvent.click(within(question).getByRole('button', { name: 'Not yet' }));
    await read();
    await userEvent.click(within(question).getByRole('button', { name: 'Yes, go on' }));
    await waitFor(async () =>
      expect(sent).toEqual([
        { kind: 'ratify-phase', call: 'p1', choice: 'stay' },
        { kind: 'ratify-phase', call: 'p1', choice: 'meditation' },
        { kind: 'steer', text: 'Go on.' },
      ]),
    );
  },
};

/** With no notes to rebuild the context from, a yes keeps the conversation as it is. */
export const MoveOnAsItIs: Story = {
  name: 'the model asks to move on, with no notes yet',
  args: { session: () => fold(PHASE_PROPOSED) },
  play: async ({ canvasElement }) => {
    await plainly(canvasElement);
    sent.length = 0;
    await read();
    await userEvent.click(within(canvasElement).getByRole('button', { name: 'Yes, go on' }));
    await waitFor(async () => expect(sent).toEqual([{ kind: 'ratify-phase', call: 'p1', choice: 'keep' }, { kind: 'steer', text: 'Go on.' }]));
  },
};

export const Tangent: Story = {
  name: 'a tangent is open, and the way to end it',
  args: { session: () => fold(TANGENT_OPEN) },
  play: async ({ canvasElement }) => {
    const page = within(canvasElement);
    await expect(canvasElement.querySelector('.ex-tangent')?.textContent).toContain('A tangent is open.');
    await plainly(canvasElement);
    await userEvent.click(page.getByRole('button', { name: 'End it…' }));
    const question = page.getByRole('alertdialog', { name: 'end tangent t/1' });
    await expect(question.textContent).toContain('decision: no login');
    await userEvent.click(within(within(question).getByRole('radiogroup', { name: 'what becomes of decision: a voxel arena' })).getByRole('radio', { name: 'drop' }));
    await plainly(canvasElement);
    sent.length = 0;
    await read();
    await userEvent.click(within(question).getByRole('button', { name: 'End it' }));
    await expect(sent).toEqual([{ kind: 'close-tangent', dispositions: { e1: 'keep', e2: 'drop' } }]);
  },
};

export const RoomHeld: Story = {
  name: 'a rebuild of the context that waits for you',
  args: { session: told(held, linesOf(held).findIndex((said) => said.kind === 'meditation.held') + 1) },
  play: async ({ canvasElement }) => {
    const question = within(canvasElement).getByRole('alertdialog', { name: 'a rebuild of the context waits for you' });
    await expect(question.textContent).toContain('a tracker for one team');
    await plainly(canvasElement);
    sent.length = 0;
    await read();
    await userEvent.click(within(question).getByRole('button', { name: 'Make room anyway' }));
    await expect(sent).toEqual([{ kind: 'refill-anyway' }]);
    // The drive takes no message before that.
    await expect(within(canvasElement).getByRole('textbox', { name: 'your ask' }).getAttribute('placeholder')).toBe('Answer the question first');
  },
};

/** In the desktop app the row on top is the window's edge: it moves the window, and stands clear of the three buttons. */
export const TitleBar: Story = {
  name: 'the desktop app’s window: the row on top moves it',
  decorators: [
    (Shown) => (
      <Titlebar.Provider value={78}>
        <Shown />
      </Titlebar.Provider>
    ),
  ],
  play: async ({ canvasElement }) => {
    const row = canvasElement.querySelector<HTMLElement>('.ex-top')!;
    const title = canvasElement.querySelector<HTMLElement>('.ex-top__title')!;
    await expect(title.getBoundingClientRect().left).toBeGreaterThan(78);
    // Tauri moves the window by the element that is pressed, and by no other: the row, and each part of it that is no button.
    for (const part of [row, ...row.children]) await expect(part.hasAttribute('data-tauri-drag-region'), part.className).toBe(part.querySelector('button') === null || part === row ? part.tagName !== 'BUTTON' : false);
    await plainly(canvasElement);
  },
};

export const Dropped: Story = {
  name: 'the connection dropped, and the page tries again',
  args: { link: 'reconnecting' },
  play: async ({ canvasElement }) => {
    await expect(status(canvasElement)).toBe('The connection dropped. The page tries again by itself.');
    const box = canvasElement.querySelector('.ex-box__says')!;
    await expect(box.textContent).toBe('');
    await userEvent.type(within(canvasElement).getByRole('textbox', { name: 'your ask' }), 'And the README.');
    await expect(box.textContent).toBe('What you typed is kept.');
    await plainly(canvasElement);
  },
};

const again: string[] = [];
export const Lost: Story = {
  name: 'the connection is lost, and the way to connect again',
  args: { link: 'lost', linkWhy: 'the program has stopped', onReconnect: () => void again.push('again') },
  play: async ({ canvasElement }) => {
    await expect(status(canvasElement)).toContain('The connection is lost: the program has stopped.');
    again.length = 0;
    await userEvent.click(within(canvasElement).getByRole('button', { name: 'Connect again' }));
    await expect(again).toEqual(['again']);
    await plainly(canvasElement);
  },
};

/** The page has had no connection yet. The cursor stands in the box all the same, and what is typed waits there. */
export const NoConnection: Story = {
  name: 'the first connection fails',
  args: { session: () => fold([]), link: 'lost', linkWhy: 'the drive cannot be reached', onReconnect: () => undefined },
  play: async ({ canvasElement }) => {
    await expect(status(canvasElement)).toBe('The page cannot connect: the drive cannot be reached.Connect again');
    await expect(document.activeElement).toBe(within(canvasElement).getByRole('textbox', { name: 'your ask' }));
    await userEvent.keyboard('Add a flag.');
    await expect(within(canvasElement).getByRole('textbox', { name: 'your ask' })).toHaveValue('Add a flag.');
    await expect(within(canvasElement).getByRole('button', { name: 'Send' })).toBeDisabled();
    await plainly(canvasElement);
  },
};

export const Ended: Story = {
  name: 'the session has ended',
  args: {
    session: () => {
      const day = flag();
      day.put({ kind: 'settlement', from: 'awaiting', to: 'ended' });
      return day.session();
    },
  },
  play: async ({ canvasElement }) => {
    await expect(canvasElement.querySelector('.ex-box')?.textContent).toBe('This session has ended.');
    await expect(canvasElement.querySelector('textarea')).toBeNull();
    await plainly(canvasElement);
  },
};

/** It ended while the person wrote. What they wrote stays there to be copied. */
export const EndedOverADraft: Story = {
  name: 'the session has ended, over a draft',
  args: Ended.args ?? {},
  play: async ({ canvasElement }) => {
    const box = within(canvasElement).getByRole('textbox', { name: 'your ask' });
    await expect(box).toHaveValue('And add a test for an empty file.');
    await expect(box).toHaveAttribute('readonly');
    await expect(canvasElement.querySelector('.ex-box__says')?.textContent).toBe('This session has ended. You can still copy what you typed.');
    await plainly(canvasElement);
  },
  beforeEach: () => sessionStorage.setItem('exercise.composer.draft', 'And add a test for an empty file.'),
};

export const Recording: Story = {
  name: 'a recording plays, and has no box',
  args: { playing: true },
  play: async ({ canvasElement }) => {
    await expect(canvasElement.querySelector('.ex-session__composer')?.textContent).toBe('This is a recording. It plays by itself.');
    await expect(canvasElement.querySelector('textarea')).toBeNull();
    await plainly(canvasElement);
  },
};
