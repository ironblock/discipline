import type { Meta, StoryObj } from '@storybook/react-vite';
import { expect, userEvent, waitFor } from 'storybook/test';

import { PHASES } from '../App.tsx';
import { AUTHORED } from '../drive/examples.ts';
import { all, CHUNKED_AUDITS, the, WHOLE_AUDITS } from '../drive/moments.ts';
import { placed, recordedAt } from '../drive/recorded.ts';
import { fold } from '../session/fold.ts';
import { SessionView } from '../ui/SessionView.tsx';
import { cableOf } from './cables.ts';
import { settled } from './settled.ts';

interface Args {
  /** Session time, ms. */
  readonly t: number;
  readonly condensed?: boolean;
}

const KITCHEN_SINK = AUTHORED['kitchen-sink'];
const log = placed(KITCHEN_SINK);
const forks = log.filter((line) => line.kind === 'fork');
/** The fork cut at a long tool output (#782), the moment its request is sent: it runs in the spare slot. */
const cut = forks.find((line) => (line as { why?: string }).why === 'evidence');
const cutSent = log.find((line) => line.kind === 'request' && (line as { fork?: number }).fork === cut?.seq);
/** The turn that the person took back (#1180), and what they asked in its place, which has the same number. */
const undone = the('turn.undone');
const [askedFirst, askedInstead] = all('ask', { turn: undone.turn });

/**
 * The kitchen sink: one of everything in one session, as `diet/scenarios/kitchen-sink.jsonl` drives it on the canned
 * scenario substrate (#798) -- every line `diet`'s own, the model's replies the scenario's. Where `Session/Recorded` is
 * what a model actually did, this shows each thing that the drive does. `diet/scenarios/README.md` says what is not in
 * it. RETIMED: its times are placed on assumed rates (`src/drive/retime.ts`), not measured -- the example's `timing`
 * says so.
 */
const meta = {
  title: 'Session/Kitchen sink',
  parameters: { layout: 'fullscreen' },
  args: { t: Number.POSITIVE_INFINITY },
  render: ({ t, condensed = false }) => (
    <SessionView trunkShown={Number.POSITIVE_INFINITY} session={fold(recordedAt(KITCHEN_SINK, t))} surface={{ curtain: true, gaps: false, condensed }} composer={{ phases: PHASES }} />
  ),
} satisfies Meta<Args>;

export default meta;
type Story = StoryObj<typeof meta>;

/** The whole session: every kind of line drawn, an era per meditation, and every fork cabled to where it came from. */
export const Whole: Story = {
  name: '1 · the whole session, every fork cabled',
  play: async ({ canvasElement }) => {
    const session = fold(log);
    await expect([...session.unknown.keys()]).toEqual([]);
    await expect(canvasElement.querySelectorAll('.ex-era')).toHaveLength(session.eras.length);
    const ids = [...canvasElement.querySelectorAll('.ex-branchcell')].map((c) => c.getAttribute('data-branch') ?? '');
    await expect(ids).toHaveLength(forks.length);
    // The layout is a fixed point (#862): a meditation's pad resizes the page, which lays it out again, so pads that a
    // pass changes are padded again on the next -- the trunk ran off the page that way. Once settled, another pass gives
    // the same pads; and none is more than every side call stacked, which a pass pinned at the browser's limit is.
    const pads = () => [...canvasElement.querySelectorAll<HTMLElement>('.ex-era__meditation')].map((m) => parseFloat(m.style.paddingTop) || 0);
    const laidOut = await settled(pads);
    await expect(ids.filter((id) => cableOf(canvasElement, id) === undefined)).toEqual([]);
    await new Promise((resolve) => setTimeout(resolve, 250));
    await expect(pads()).toEqual(laidOut);
    const stacked = [...canvasElement.querySelectorAll<HTMLElement>('.ex-branchcell')].reduce((sum, cell) => sum + cell.offsetHeight, 0);
    await expect(laidOut.filter((pad) => pad > stacked)).toEqual([]);
    // And it is a barrier: every side call settled before a meditation is drawn above it -- its audit's chunks among them,
    // stacked in their slot below one another (#854). One still running when a window meditation refilled runs across it.
    const settledAt = new Map(log.flatMap((line) => (line.kind === 'fork.settled' ? [[String(line.fork), line.seq] as const] : [])));
    const meditations = [...canvasElement.querySelectorAll<HTMLElement>('.ex-era__meditation .ex-meditation')];
    const over = meditations.flatMap((meditation) =>
      [...canvasElement.querySelectorAll<HTMLElement>('.ex-branchcell')]
        .filter((cell) => (settledAt.get(cell.dataset['branch'] ?? '') ?? Infinity) < Number(meditation.dataset['id']) && cell.getBoundingClientRect().bottom > meditation.getBoundingClientRect().top)
        .map((cell) => `${cell.dataset['branch']} over ${meditation.dataset['id']}`),
    );
    await expect(over).toEqual([]);
  },
};

/** Mid-turn: an interview cut at a tool call runs in the spare slot, beside the trunk (#782). */
export const WhileAForkRuns: Story = {
  name: '2 · a fork running beside the trunk',
  args: { t: (cutSent?.t ?? 0) + 1 },
  play: async ({ canvasElement }) => {
    const running = canvasElement.querySelector('.ex-branchcell [data-outcome="running"]')?.closest('.ex-branchcell');
    await expect(running).toBeTruthy();
    await waitFor(async () => expect(cableOf(canvasElement, running?.getAttribute('data-branch') ?? '')).toMatchObject({ live: true }));
  },
};

/** Condensed: each fork a bar that keeps its place, the whole session at a glance. */
export const Condensed: Story = {
  name: '3 · the whole session, condensed',
  args: { condensed: true },
  play: async ({ canvasElement }) => {
    await expect(canvasElement.querySelectorAll('.ex-bar')).toHaveLength(forks.length);
  },
};

/** The person took a turn back (#1180): one line says so, and the model's step is gone from the page with its command. */
export const TakenBack: Story = {
  name: '4 · a turn that the person took back, and asked in other words',
  args: { t: (askedInstead?.t ?? 0) + 1 },
  play: async ({ canvasElement }) => {
    const back = canvasElement.querySelector('.ex-undone');
    await expect(back?.querySelector('.ex-line')?.textContent).toBe(`You took back${askedFirst!.text}1 file is as before`);
    await expect(canvasElement.textContent).not.toContain('I add them to hours.csv.');
    const said = [...canvasElement.querySelectorAll('.ex-trunk [data-tone="user"]')].map((message) => message.textContent ?? '');
    await expect(said.at(-1)).toContain(askedInstead!.text);
    await expect(said.filter((text) => text.includes(askedFirst!.text))).toEqual([]);
  },
};

/** A meditation's audit in chunks (#854, #862): each numbered, two at once where they overlap, every answer reconciled. */
export const AuditChunks: Story = {
  name: '5 · an audit in concurrent chunks',
  play: async ({ canvasElement }) => {
    const chunk = (fork: { readonly seq: number }) => canvasElement.querySelector(`[data-branch="${fork.seq}"] .ex-branch__chunk`)?.textContent;
    await waitFor(async () => expect(chunk(CHUNKED_AUDITS[0]![0]!)).toBe('chunk 1 of 2 · overlapped'));
    await expect(CHUNKED_AUDITS.map((chunks) => chunks.map(chunk))).toEqual([
      ['chunk 1 of 2 · overlapped', 'chunk 2 of 2 · overlapped'],
      ['chunk 1 of 4', 'chunk 2 of 4', 'chunk 3 of 4', 'chunk 4 of 4'],
    ]);
    await expect(WHOLE_AUDITS.map(chunk)).toEqual([undefined]);
    const answers = [...canvasElement.querySelectorAll('.ex-meditation__reconcile [data-part="answer"] pre')].map((pre) => pre.textContent ?? '');
    await expect(answers.filter((answer) => answer.includes('chunk 1 of 2\n') && answer.includes('chunk 2 of 2\n'))).toHaveLength(1);
  },
};

/** The tool of an MCP server (#1184): one call reports an error, one works, and the server stops in the third. */
export const ServersTool: Story = {
  name: '6 · a tool of an MCP server: an error, an answer, and the end of the server',
  play: async ({ canvasElement }) => {
    const calls = [...canvasElement.querySelectorAll('[data-kind="tool"]')].filter((call) => call.textContent?.includes('mcp__rates__rate('));
    await expect(calls.map((call) => call.querySelector('.ex-call-outcome')?.textContent)).toEqual(['reported an error', undefined, 'gave no result']);
    await expect(calls[1]?.textContent).toContain('An hour of Ada costs 40 euros.');
    await expect(canvasElement.querySelector('[role="note"][data-server="rates"]')?.textContent).toContain('The MCP server rates has stopped');
  },
};

/** Three calls waited for the person (#1251). What they said is on each, and a yes to everything on all that came after. */
export const Answered: Story = {
  name: '7 · a no to a command, a yes to a file, and then a yes to everything',
  play: async ({ canvasElement }) => {
    const tools = [...canvasElement.querySelectorAll('[data-kind="tool"]')];
    const declined = tools.find((call) => call.textContent?.includes('git init'));
    await expect(declined?.querySelector('.ex-call-outcome')?.textContent).toBe('refused · declined by the operator');
    const calls = tools.filter((call) => call.querySelector('.ex-approval-chip'));
    const said = calls.map((call) => call.querySelector('.ex-approval-chip')?.textContent);
    await expect(said[0]).toMatch(/^approved once · .+ to decide$/);
    await expect(calls[0]?.querySelector('.ex-tool__path')?.textContent).toBe('test_hours.py');
    await expect(said[1]).toMatch(/^approved for this session · .+ to decide$/);
    // Nobody was asked again, about a change to a file or a tool of the MCP server either.
    await expect(new Set(said.slice(2))).toEqual(new Set(['approved for this session']));
    await expect(calls.at(-1)?.textContent).toContain('mcp__rates__rate(');
  },
};

// ---------------------------------------------------------------- the page audit (F7, F12, F14)

/** The page audit's own width: the header wraps here, as it did on the walk-through. */
const AT_1440 = { viewport: { options: { audit: { name: 'Audit', styles: { width: '1440px', height: '900px' } } }, defaultViewport: 'audit' } };

/** A colour's alpha, from `rgb()`/`rgba()` as a computed style gives it. */
const alpha = (colour: string) => {
  const parts = colour.match(/[\d.]+/g)?.map(Number) ?? [];
  return parts.length === 4 ? parts[3]! : parts.length === 3 ? 1 : 0;
};

/** Whether the element painted at the middle of RECT's bottom row is ELEMENT or inside it: nothing covers it there. */
const onTop = (element: Element, x: number, y: number) => {
  const hit = document.elementFromPoint(x, y);
  return hit !== null && element.contains(hit);
};

/** F7: the levers table can be read -- opaque -- and all of it reached: within the window, scrolling, above the composer. */
export const AuditLeversReadable: Story = {
  name: 'audit F7: the levers table is opaque, fits the window, and is above the composer',
  parameters: AT_1440,
  play: async ({ canvasElement }) => {
    await userEvent.click(canvasElement.querySelector('.ex-header__levers > summary')!);
    const table = canvasElement.querySelector<HTMLElement>('.ex-header__levers > dl')!;
    const style = getComputedStyle(table);
    await expect(alpha(style.backgroundColor)).toBeGreaterThan(0.9);
    const rect = table.getBoundingClientRect();
    // It lies over the session, and over none of the header's own rows: they have the way back to the plain page.
    await expect(rect.top).toBeGreaterThanOrEqual(canvasElement.querySelector('.ex-header')!.getBoundingClientRect().bottom);
    await expect(rect.bottom).toBeLessThanOrEqual(window.innerHeight);
    await expect(['auto', 'scroll']).toContain(style.overflowY);
    await expect(onTop(table, rect.left + rect.width / 2, rect.bottom - 4)).toBe(true);
  },
};

/** F12: every receipt value is inside the receipt's panel, however many values the idle row lists. */
export const AuditReceiptFits: Story = {
  name: 'audit F12: the receipt’s values stay inside its panel',
  parameters: AT_1440,
  play: async ({ canvasElement }) => {
    const panel = canvasElement.querySelector('.ex-receipt')!.getBoundingClientRect();
    const outside = [...canvasElement.querySelectorAll('.ex-receipt__value')].filter((value) => value.getBoundingClientRect().right > panel.right + 1).map((value) => value.textContent);
    await expect(outside).toEqual([]);
  },
};

/** F14: the settings panel is inside the window and nothing paints over it. */
export const AuditSettingsInView: Story = {
  name: 'audit F14: the settings panel is in the window, above the minimap',
  parameters: AT_1440,
  // With the surface's own toggles, as the app has them: the header wraps, and settings opens at its second row's left.
  render: () => <SessionView trunkShown={Number.POSITIVE_INFINITY} session={fold(recordedAt(KITCHEN_SINK, Number.POSITIVE_INFINITY))} surface={{ curtain: true, gaps: false }} onSurface={() => undefined} composer={{ phases: PHASES }} />,
  play: async ({ canvasElement }) => {
    await userEvent.click(canvasElement.querySelector('.ex-settings__button')!);
    const panel = canvasElement.querySelector<HTMLElement>('.ex-settings__panel')!;
    const rect = panel.getBoundingClientRect();
    await expect(rect.left).toBeGreaterThanOrEqual(0);
    await expect(rect.right).toBeLessThanOrEqual(window.innerWidth);
    await expect(onTop(panel, rect.left + 8, rect.top + rect.height / 2)).toBe(true);
    await expect(onTop(panel, rect.right - 8, rect.top + rect.height / 2)).toBe(true);
  },
};

// ---------------------------------------------------------------- the app audit's page walk (F8)

/** F8: a resolved entry looks other than a live one, and every entry says where it came from, a fork's included. */
export const AuditMemorySaysEachEntry: Story = {
  name: 'audit F8: resolved entries look resolved, and every entry has its source word',
  play: async ({ canvasElement }) => {
    const entries = [...canvasElement.querySelectorAll<HTMLElement>('.ex-memory__entry')];
    const resolved = entries.filter((e) => e.dataset['state'] === 'resolved');
    const live = entries.filter((e) => e.dataset['state'] === 'live');
    await expect(resolved.length).toBeGreaterThan(0);
    const opacity = (e: HTMLElement) => Number(getComputedStyle(e.querySelector('.ex-memory__text')!).opacity);
    for (const e of resolved) await expect(opacity(e)).toBeLessThan(1);
    for (const e of live) await expect(opacity(e)).toBe(1);
    // An entry you kept or pinned says so by its authority, "kept by you" or "pinned by you", in place of the source word `operator`.
    const yours = (word: string) => (word === 'kept by you' || word === 'pinned by you' ? word : '');
    const said = (e: HTMLElement) => e.querySelector('.ex-memory__source')?.textContent ?? yours(e.querySelector('.ex-memory__authority')?.textContent ?? '');
    const unsourced = entries.filter((e) => said(e) === '').map((e) => e.id);
    await expect(unsourced).toEqual([]);
  },
};
