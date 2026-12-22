import type { Meta, StoryObj } from '@storybook/react-vite';
import { expect, fn, mocked, userEvent, waitFor, within } from 'storybook/test';

import { snapshot } from '../drive/canned.ts';
import type { LogLine } from '../drive/log.ts';
import { SCENE_PNG, SCENE_SHA256, SCREENSHOT } from '../drive/screenshot.ts';
import served from '../drive/served/rehearsal-turns-1-4.log?raw';
import { nativeShell } from '../drive/shell.ts';
import type { KeptSession, Shell } from '../drive/shell.ts';
import { oldSession } from '../session/old.ts';
import { SessionView } from '../ui/SessionView.tsx';
import { ShellPages } from '../ui/ShellPages.tsx';
import { contrast } from './contrast.ts';

const HOUR = 60 * 60 * 1000;

/** A kept session that began HOURS ago. */
const session = (hours: number, ask: string | null, over: Partial<KeptSession> = {}): KeptSession => ({
  id: `session-${hours}`,
  folder: '/projects/my-app',
  began: Date.now() - hours * HOUR,
  model: 'my-model',
  turns: ask === null ? 0 : 12,
  ask,
  from: null,
  whyNot: null,
  running: false,
  waits: false,
  ...over,
});

/** Why one of them cannot be gone on with. */
const GONE = 'Its project folder /projects/build-tools is not there.';

const KEPT: readonly KeptSession[] = [
  session(1, 'Write the release notes for this version, from the commits since the last tag', { running: true, turns: 2 }),
  session(26, 'Fix the parser for an empty line'),
  session(27, null),
  session(80, 'Why does the build take four minutes on the runner? Find what it spends them on and say what could go, with the numbers beside each step that you looked at', { folder: '/projects/build-tools', model: 'my-other-model', turns: 1, whyNot: GONE }),
  session(24 * 40, 'Move the settings page to the new form fields'),
];

/** A log as the shell gives it to the page. */
const bytes = (log: string) => new TextEncoder().encode(log).buffer;
const textOf = (lines: readonly LogLine[]) => lines.map((line) => `${JSON.stringify(line)}\n`).join('');

/** A shell that keeps SESSIONS, and what the page asks of it. */
const shellWith = (sessions: readonly KeptSession[] | Promise<readonly KeptSession[]>, over: Partial<Shell> = {}): Shell => ({
  ...nativeShell({}),
  sessions: fn(async () => sessions),
  read: fn(async () => {}),
  goOn: fn(async () => true),
  readEarlier: fn(async () => {}),
  showFolder: fn(async () => {}),
  goBack: fn(async () => {}),
  oldLog: fn(async () => bytes(served)),
  ...over,
});

/**
 * The kept sessions (`Sessions.tsx`, `OldSession.tsx`), on a stand-in for the shell: the list full, empty and long, as a
 * person narrows it, and one of them open to read.
 */
const meta = {
  title: 'Session/Sessions',
  component: ShellPages,
  parameters: { layout: 'fullscreen' },
  args: { page: { kind: 'sessions', from: null }, shell: shellWith(KEPT) },
} satisfies Meta<typeof ShellPages>;

export default meta;
type Story = StoryObj<typeof meta>;

const asks = (root: HTMLElement) => [...root.querySelectorAll('.ex-sessions__ask')].map((ask) => ask.textContent);

export const Full: Story = {
  name: 'the kept sessions, newest first, with the one that runs now marked',
  play: async ({ canvasElement, args }) => {
    const page = within(canvasElement);
    await expect(await page.findByText('4 sessions')).toBeVisible();
    await expect(asks(canvasElement)).toEqual(KEPT.flatMap((kept) => (kept.ask === null ? [] : [kept.ask])));
    // One in which nothing was asked is left out, and the page says so.
    await expect(page.getByText(/Sessions in which nothing was asked are not listed\.$/)).toBeVisible();
    const entries = [...canvasElement.querySelectorAll<HTMLElement>('.ex-sessions__entry')];
    await expect(entries.map((entry) => entry.querySelector('.ex-sessions__facts')?.textContent)).toEqual([
      expect.stringMatching(/^running now · my-app · .+ at .+ · my-model · 2 turns$/),
      expect.stringMatching(/^my-app · .+ at .+ · my-model · 12 turns$/),
      expect.stringMatching(/^build-tools · .+ at .+ · my-other-model · 1 turn$/),
      expect.stringMatching(/^my-app · .+ at .+ · my-model · 12 turns$/),
    ]);
    // What cannot be gone on with says why, in place of the button. What runs is not gone on with.
    await expect(entries.map((entry) => within(entry).queryByRole('button', { name: 'Go on' }) !== null)).toEqual([false, true, false, true]);
    await expect(within(entries[2]!).getByText(`It cannot go on. ${GONE}`)).toBeVisible();
    for (const words of canvasElement.querySelectorAll('.ex-sessions__ask, .ex-sessions__facts, .ex-sessions__facts strong, .ex-sessions__count')) await expect(contrast(words)).toBeGreaterThan(4.5);
    await userEvent.click(page.getByRole('button', { name: /^Fix the parser/ }));
    await expect(args.shell.read).toHaveBeenCalledWith('session-26');
    await userEvent.click(within(entries[2]!).getByRole('button', { name: 'Show in Finder' }));
    await expect(args.shell.showFolder).toHaveBeenCalledWith('session-80');
    // The session that runs now is not opened to read. It is gone back to, as Cancel does.
    await expect(args.shell.goBack).not.toHaveBeenCalled();
    await userEvent.click(page.getByRole('button', { name: /^Write the release notes/ }));
    await userEvent.click(page.getByRole('button', { name: 'Cancel' }));
    await expect(args.shell.goBack).toHaveBeenCalledTimes(2);
    await expect(args.shell.read).toHaveBeenCalledOnce();
  },
};

export const GoOn: Story = {
  name: 'Go on: a new session starts from an old one, and one start at a time',
  play: async ({ canvasElement, args }) => {
    const page = within(canvasElement);
    await userEvent.click((await page.findAllByRole('button', { name: 'Go on' }))[0]!);
    await expect(args.shell.goOn).toHaveBeenCalledWith('session-26');
    for (const button of page.getAllByRole('button', { name: 'Go on' })) await expect(button).toHaveAttribute('aria-disabled', 'true');
    await userEvent.click(page.getAllByRole('button', { name: 'Go on' })[1]!);
    await expect(args.shell.goOn).toHaveBeenCalledOnce();
  },
};

export const GoOnNot: Story = {
  name: 'Go on: the person kept the turn that runs, and then the shell says why it starts nothing',
  args: { shell: shellWith(KEPT, { goOn: fn(async () => Promise.reject(GONE)) }) },
  play: async ({ canvasElement, args }) => {
    const page = within(canvasElement);
    mocked(args.shell.goOn).mockImplementationOnce(async () => false);
    const goOn = async () => userEvent.click((await page.findAllByRole('button', { name: 'Go on' }))[0]!);
    await goOn();
    await waitFor(async () => expect(page.getAllByRole('button', { name: 'Go on' })[0]).toHaveAttribute('aria-disabled', 'false'));
    await expect(page.queryByRole('alert')).toBeNull();
    await goOn();
    await expect((await page.findByRole('alert')).textContent).toBe(GONE);
    await expect(page.getAllByRole('button', { name: 'Go on' })[0]).toHaveAttribute('aria-disabled', 'false');
  },
};

export const OnePieceOfWork: Story = {
  name: 'a session that goes on from another names it',
  args: { shell: shellWith([session(2, 'Now add the tests for it', { from: KEPT[1]!.began, turns: 15 }), ...KEPT.slice(1)]) },
  play: async ({ canvasElement }) => {
    await expect(await within(canvasElement).findByText('It goes on from “Fix the parser for an empty line”.')).toBeVisible();
  },
};

export const FullInLight: Story = { ...Full, name: 'the kept sessions, in light', args: { shell: shellWith(KEPT) }, globals: { mode: 'light' } };

export const Waits: Story = {
  name: 'the session that runs now waits for an approval, while its own page is away',
  args: { shell: shellWith([session(1, 'Clean the build folder', { running: true, waits: true })]) },
  play: async ({ canvasElement }) => {
    const said = await within(canvasElement).findByText('a command waits for your approval ·');
    await expect(said.closest('.ex-sessions__facts')?.textContent).toMatch(/^running now · a command waits for your approval · my-app · /);
    await expect(contrast(said)).toBeGreaterThan(4.5);
  },
};

export const Reading: Story = {
  name: 'the sessions are being read',
  args: { shell: shellWith(new Promise<readonly KeptSession[]>(() => {})) },
  play: async ({ canvasElement }) => {
    await expect(within(canvasElement).getByRole('status').textContent).toBe('Reading the sessions…');
    await expect(within(canvasElement).getByRole('button', { name: 'Cancel' })).toBeVisible();
  },
};

export const Empty: Story = {
  name: 'no session is kept yet',
  args: { shell: shellWith([]) },
  play: async ({ canvasElement }) => {
    await expect(await within(canvasElement).findByText('No session is kept yet. The app keeps each session that you start.')).toBeVisible();
    await expect(canvasElement.querySelector('.ex-sessions__list')).toBeNull();
  },
};

export const Long: Story = {
  name: 'three hundred sessions: the list scrolls, and what finds and leaves it stays in view',
  args: { shell: shellWith(Array.from({ length: 300 }, (_, i) => session(i + 1, `Look at topic-${i + 1}`))) },
  play: async ({ canvasElement }) => {
    const page = within(canvasElement);
    await expect(await page.findByText('300 sessions')).toBeVisible();
    const list = canvasElement.querySelector<HTMLElement>('.ex-sessions__list')!;
    await expect(list.scrollHeight).toBeGreaterThan(list.clientHeight * 5);
    const { top } = page.getByRole('searchbox').getBoundingClientRect();
    const { bottom } = page.getByRole('button', { name: 'Cancel' }).getBoundingClientRect();
    await expect(top).toBeGreaterThan(0);
    await expect(bottom).toBeLessThan(window.innerHeight);
    await userEvent.type(page.getByRole('searchbox'), 'topic-29');
    await expect(page.getByText('11 of 300 sessions')).toBeVisible();
    // The arrows bring the session that they reach into view.
    await userEvent.keyboard('{ArrowDown>11/}');
    await expect(document.activeElement?.textContent).toMatch(/^Look at topic-299/);
    const reached = document.activeElement!.getBoundingClientRect();
    await expect(reached.bottom).toBeLessThanOrEqual(list.getBoundingClientRect().bottom + 1);
    await userEvent.type(page.getByRole('searchbox'), ' nowhere');
    await expect(page.getByText('No session holds all of these words.')).toBeVisible();
  },
};

export const NotListed: Story = {
  name: 'the sessions could not be listed: why, and the way back',
  args: { shell: shellWith([], { sessions: fn(async () => Promise.reject('The folder of the sessions cannot be read.')) }) },
  play: async ({ canvasElement, args }) => {
    const page = within(canvasElement);
    await expect((await page.findByRole('alert')).textContent).toBe('The folder of the sessions cannot be read.');
    await userEvent.click(page.getByRole('button', { name: 'Cancel' }));
    await expect(args.shell.goBack).toHaveBeenCalledOnce();
  },
};

/** The page of an old session, which the shell opened from the list. */
const OLD = { kind: 'old', folder: '/projects/my-app', began: Date.now() - 26 * HOUR, whyNot: null, back: 'list' } as const;

export const Old: Story = {
  name: 'an old session, to read: a bar says so, and leads back to the list',
  args: { page: OLD },
  play: async ({ canvasElement, args }) => {
    const page = within(canvasElement);
    await waitFor(async () => expect(canvasElement.querySelectorAll('.ex-trunk [data-tone="user"]')).toHaveLength(4));
    const bar = canvasElement.querySelector<HTMLElement>('.ex-old__bar')!;
    await expect(bar.querySelector('p')?.textContent).toMatch(/^This is an old session of my-app\. It began yesterday at .+\.$/);
    await expect(contrast(bar.querySelector('p')!)).toBeGreaterThan(4.5);
    // Nothing can be asked of it, and nothing in it runs.
    await expect(page.queryByRole('textbox')).toBeNull();
    await expect(canvasElement.querySelector('.ex-session')?.getAttribute('data-state')).toBe('ended');
    // It opens at its end, and the bar and the header stay over it as it scrolls.
    await waitFor(async () => expect(window.scrollY).toBeGreaterThan(0));
    await expect(Math.round(bar.getBoundingClientRect().top)).toBe(0);
    await expect(canvasElement.querySelector('.ex-header')!.getBoundingClientRect().top).toBeCloseTo(bar.getBoundingClientRect().bottom, 0);
    await userEvent.click(page.getByRole('button', { name: 'Back to the list' }));
    await expect(args.shell.goBack).toHaveBeenCalledOnce();
  },
};

export const OldGoOn: Story = {
  name: 'an old session is gone on with from its own page, and the shell may say why not',
  args: { page: OLD, shell: shellWith([], { goOn: fn(async () => Promise.reject(GONE)) }) },
  play: async ({ canvasElement, args }) => {
    const page = within(canvasElement);
    await userEvent.click(page.getByRole('button', { name: 'Go on' }));
    // The page names no session: the shell knows which one it shows.
    await expect(args.shell.goOn).toHaveBeenCalledWith(null);
    await expect((await page.findByRole('alert')).textContent).toBe(GONE);
    await expect(page.getByRole('button', { name: 'Go on' })).toHaveAttribute('aria-disabled', 'false');
  },
};

export const OldStuck: Story = {
  name: 'an old session that cannot be gone on with is there to read, and says why',
  args: { page: { ...OLD, whyNot: GONE, back: 'page' } },
  play: async ({ canvasElement }) => {
    const page = within(canvasElement);
    await waitFor(async () => expect(canvasElement.querySelectorAll('.ex-trunk [data-tone="user"]')).toHaveLength(4));
    await expect(canvasElement.querySelector('.ex-old__bar p')?.textContent).toMatch(/\. It cannot go on\. Its project folder \/projects\/build-tools is not there\.$/);
    await expect(page.queryByRole('button', { name: 'Go on' })).toBeNull();
    // It was not opened from the list.
    await expect(page.getByRole('button', { name: 'Back' })).toBeVisible();
  },
};

export const FailedToGoOn: Story = {
  name: 'a start that could not go on: why, and the old session, still there to read',
  args: { page: { kind: 'failed', why: 'The end of its log does not read.', again: true, earlier: true } },
  play: async ({ canvasElement, args }) => {
    await userEvent.click(within(canvasElement).getByRole('button', { name: 'Read the old session' }));
    await expect(args.shell.readEarlier).toHaveBeenCalledOnce();
  },
};

/** The served session, as one that goes on from a session of twelve turns. */
const GOES_ON = served.replace('"kind":"session.start"', `"kind":"session.start","resumed_from":{"opened":${Date.now() - 50 * HOUR},"turns":12}`);
const readEarlier = fn(async () => Promise.reject('The earlier session is not among the ones that are kept.'));

export const GoesOnFrom: Story = {
  name: 'a session that goes on from an earlier one says so, and leads to it',
  render: () => <SessionView session={oldSession(bytes(GOES_ON)).session} surface={{ curtain: true, gaps: false }} onReadEarlier={readEarlier} />,
  play: async ({ canvasElement }) => {
    const page = within(canvasElement);
    const note = canvasElement.querySelector<HTMLElement>('.ex-trunk > .ex-goes-on')!;
    await expect(note.querySelector('p')?.textContent).toMatch(/^This session goes on from an earlier one, which began .+ at .+ and had 12 turns\. The model has what was said there\. This page shows what came after it\.$/);
    await expect(contrast(note)).toBeGreaterThan(4.5);
    await userEvent.click(page.getByRole('button', { name: 'Read the earlier session' }));
    await expect(readEarlier).toHaveBeenCalled();
    await expect((await page.findByRole('alert')).textContent).toBe('The earlier session is not among the ones that are kept.');
  },
};

export const OldCut: Story = {
  name: 'an old session whose program was stopped in the middle of a turn',
  args: { page: OLD, shell: shellWith([], { oldLog: fn(async () => bytes(served.slice(0, served.indexOf('"kind":"response"')))) }) },
  play: async ({ canvasElement }) => {
    await waitFor(async () => expect(canvasElement.querySelector('.ex-old__bar p')?.textContent).toMatch(/ It stopped while the model was at work\.$/));
    // What it was doing is drawn as far as it came, and nothing in it goes on.
    const last = [...canvasElement.querySelectorAll('.ex-trunk [data-tone="assistant"]')].at(-1)!;
    await expect(last.querySelector('.ex-block__foot')?.textContent).toMatch(/^wrote for .+the session stopped$/);
    await expect(canvasElement.querySelector('.ex-block--live, .ex-caret, .ex-header__slot[data-busy]')).toBeNull();
  },
};

export const OldPicture: Story = {
  name: 'an old session’s picture, drawn from the file beside its log',
  args: {
    page: OLD,
    shell: shellWith([], {
      oldLog: fn(async () => bytes(textOf(snapshot(SCREENSHOT, { beat: SCREENSHOT.length })))),
      oldFile: fn(async (sha256: string) => (sha256 === SCENE_SHA256 ? (SCENE_PNG.slice().buffer as ArrayBuffer) : Promise.reject('That is no picture of this session.'))),
    }),
  },
  play: async ({ canvasElement, args }) => {
    await waitFor(async () => expect(canvasElement.querySelector<HTMLImageElement>('.ex-trunk [data-tone="tool"] img.ex-file__image')?.naturalWidth).toBe(160));
    await expect(args.shell.oldFile).toHaveBeenCalledWith(SCENE_SHA256);
  },
};

export const OldUnreadable: Story = {
  name: 'an old session whose log cannot be read: why, and the way back',
  args: { page: { ...OLD, folder: null }, shell: shellWith([], { oldLog: fn(async () => Promise.reject('The log cannot be read: it is not there.')) }) },
  play: async ({ canvasElement, args }) => {
    const page = within(canvasElement);
    await expect((await page.findByRole('alert')).textContent).toBe('The log cannot be read: it is not there.');
    await expect(canvasElement.querySelector('.ex-old__bar p')?.textContent).toMatch(/^This is an old session\. It began yesterday at .+\.$/);
    await userEvent.click(page.getByRole('button', { name: 'Back to the list' }));
    await expect(args.shell.goBack).toHaveBeenCalledOnce();
  },
};
