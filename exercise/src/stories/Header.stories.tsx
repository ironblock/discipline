import type { Meta, StoryObj } from '@storybook/react-vite';
import { expect, userEvent, waitFor, within } from 'storybook/test';

import { contrast } from './contrast.ts';
import { MOMENTS, variantAt } from './moments.ts';
import type { Labelled } from './moments.ts';
import { AUTHORED } from '../drive/examples.ts';
import { placed } from '../drive/recorded.ts';
import { fold } from '../session/fold.ts';
import type { Session } from '../session/fold.ts';
import { SessionHeader } from '../ui/SessionHeader.tsx';

/**
 * What the header says of the model and its work: its name, where another of the server's models can be taken, the files
 * this session changed through `edit` and `write`, and how full the context is. The calls are the specimen's own `bash` calls with the tool, its arguments and its result swapped for
 * what `diet` logs for a standard tool: the text the model was shown, and no exit.
 */
const meta = {
  title: 'Session/Header work and context',
  parameters: { layout: 'padded' },
} satisfies Meta;

export default meta;
type Story = StoryObj<typeof meta>;

interface Spec {
  readonly tool: string;
  readonly args: Readonly<Record<string, unknown>>;
  readonly output: string;
}

/** The finished specimen with some of its calls (by id) made as standard tools' calls. */
function withCalls(specs: Readonly<Record<string, Spec>>): Labelled {
  return variantAt(MOMENTS.done, (e) => {
    const spec = specs[e['id'] as string];
    if (!spec) return e;
    if (e['kind'] === 'tool.begin') return { ...e, tool: spec.tool, args: spec.args };
    if (e['kind'] === 'tool.end') return { ...e, output: spec.output, standard: true };
    return e;
  });
}

const updated = (path: string) => `The file: ${path} has been updated. Here is the updated code:\n...`;

/** Two files changed, one by two edits, and a third edit that failed. */
const WORKED = withCalls({
  't/1': { tool: 'edit', args: { file_path: 'src/report.rs', old_string: 'a\nb', new_string: 'a\nB\nC' }, output: updated('src/report.rs') },
  't/2': { tool: 'write', args: { path: 'src/parts.rs', content: 'x\ny\nz\n' }, output: 'Successfully created and wrote to new file: src/parts.rs.' },
  't/3': { tool: 'edit', args: { file_path: './src/report.rs', old_string: 'q', new_string: 'r' }, output: updated('src/report.rs') },
  't/4': { tool: 'edit', args: { file_path: 'src/cli.rs', old_string: 'nothing', new_string: 'something' }, output: 'Failed to edit, 0 occurrences found for old_string in src/cli.rs.' },
});

const WINDOWED = (session: Session, table: Readonly<Record<string, string>>): Session => ({ ...session, levers: { ...session.levers, table } });

/** The files the session changed, from the header: each with its edits and lines, a link to its last call, and what is not counted. */
export const ChangedList: Story = {
  name: 'Header · the files this session changed',
  render: () => <SessionHeader session={WORKED} surface={{ curtain: true, gaps: false }} />,
  play: async ({ canvasElement }) => {
    const summary = canvasElement.querySelector('.ex-changed > summary') as HTMLElement;
    await expect(summary.textContent).toBe('2 files changed');
    const details = canvasElement.querySelector('.ex-changed') as HTMLDetailsElement;
    await expect(details.open).toBe(false);
    // A disclosure, so the keyboard has it: the summary takes focus, and the browser opens it on Enter or Space.
    summary.focus();
    await expect(document.activeElement).toBe(summary);
    await userEvent.click(summary);
    await expect(details.open).toBe(true);
    const rows = [...canvasElement.querySelectorAll<HTMLElement>('.ex-changed__row')].map((row) => row.textContent);
    // Most recently changed first; the failed edit of src/cli.rs is not there.
    await expect(rows).toEqual(['src/report.rs2 edits+3 −23 lines added, 2 lines taken out', 'src/parts.rs1 edit+3 −03 lines added, 0 lines taken out']);
    await expect(canvasElement.querySelector('.ex-changed__lines[aria-label]')).toBeNull();
    const link = canvasElement.querySelector('.ex-changed__path') as HTMLAnchorElement;
    await expect(link.getAttribute('href')).toBe(`#${WORKED.idOf('t/3')}`);
    await expect(canvasElement.querySelector('.ex-changed__note')?.textContent).toBe('Only calls to edit and write are listed. A change made through bash is not.');
    await expect(canvasElement.querySelector('.ex-changed__list')?.getAttribute('aria-label')).toBe('files changed through edit and write');
    // Following it closes the list; the page's own deep-link handling does the going (SessionView), so not here.
    link.addEventListener('click', (e) => e.preventDefault(), { once: true });
    await userEvent.click(link);
    await expect(details.open).toBe(false);
  },
};

/** A session that only runs commands has no list, and its header is as it was. */
export const ChangedNone: Story = {
  name: 'Header · no list for a session that only ran bash',
  render: () => <SessionHeader session={variantAt(MOMENTS.done, (e) => e)} surface={{ curtain: true, gaps: false }} />,
  play: async ({ canvasElement }) => {
    await expect(canvasElement.querySelector('.ex-changed')).toBeNull();
  },
};

const WINDOW_37K = { step_and_output_limits: 'max_steps:4:regimen:output_cap:512:regimen:clamped:37615:declared' };

/** The context gauge: tokens the last request held, out of the window, a tick where the log says it is rebuilt. */
export const Gauge: Story = {
  name: 'Header · the context gauge, with its window',
  render: () => <SessionHeader session={WINDOWED(variantAt(MOMENTS.done, (e) => e), WINDOW_37K)} surface={{ curtain: true, gaps: false }} />,
  play: async ({ canvasElement }) => {
    const gauge = canvasElement.querySelector('.ex-gauge') as HTMLElement;
    await expect(gauge.textContent).toMatch(/^context \d[\d.]*k? \/ 37\.6k/);
    await expect(gauge.getAttribute('role')).toBe('meter');
    await expect(gauge.getAttribute('aria-valuemax')).toBe('37615');
    const why = gauge.querySelector('.ex-gauge__why') as HTMLElement;
    await expect(getComputedStyle(why).visibility).toBe('hidden');
    // By the keyboard (hover shows it by the same rule), and read as the gauge's description.
    await expect(gauge.tabIndex).toBe(0);
    gauge.focus();
    await expect(getComputedStyle(why).visibility).toBe('visible');
    await expect(why.textContent).toMatch(/^The last request held [\d,]+ tokens of the 37,615 the model can take\./);
    await expect(gauge.getAttribute('aria-describedby')).toBe(why.id);
    await expect(contrast(gauge)).toBeGreaterThanOrEqual(4.5);
  },
};

/** The kitchen sink's own log: its window is 37,615 and its meditation lines say what they keep free, so the tick is where the context is rebuilt. */
export const GaugeRebuild: Story = {
  name: 'Header · the gauge marks where the log says the context is rebuilt',
  render: () => <SessionHeader session={fold(placed(AUTHORED['kitchen-sink']))} surface={{ curtain: true, gaps: false }} />,
  play: async ({ canvasElement }) => {
    const gauge = canvasElement.querySelector('.ex-gauge') as HTMLElement;
    await expect(gauge.querySelector('.ex-gauge__why')?.textContent).toContain('of the 37,615 the model can take. The context is rebuilt before a request would hold more than 16,084.');
    await expect(gauge.querySelector('.ex-gauge__tick')).not.toBeNull();
  },
};

/** A session that names no window shows the count alone, and says so. */
export const GaugeNoWindow: Story = {
  name: 'Header · with no window named, the count alone',
  render: () => <SessionHeader session={WINDOWED(variantAt(MOMENTS.done, (e) => e), {})} surface={{ curtain: true, gaps: false }} />,
  play: async ({ canvasElement }) => {
    const gauge = canvasElement.querySelector('.ex-gauge') as HTMLElement;
    await expect(gauge.textContent).toMatch(/^context [\d.]+k?This session does not name|^context [\d.]+k?The last request held/);
    await expect(gauge.querySelector('.ex-gauge__bar')).toBeNull();
    await expect(gauge.getAttribute('role')).toBe('group');
    await expect(gauge.querySelector('.ex-gauge__why')?.textContent).toMatch(/does not name the model’s window\.$/);
  },
};

/** A gateway's list, as `GET /models` gives it: a window where the server says one. */
const LISTED = [
  { id: 'claude-sonnet-5', context: 200_000 },
  { id: 'vendor/coder-32b', context: 131_072 },
  { id: 'vendor/coder-7b', context: 32_768 },
  { id: 'vendor/writer-32b', context: null },
];
const PICKING = { list: async () => LISTED, change: async () => ({ ok: true }) as const, effort: async () => ({ ok: true }) as const };
/** The header over the list, opened: the field that narrows it has the focus. */
const opened = async (canvasElement: HTMLElement) => {
  const session = within(canvasElement);
  await userEvent.click(await session.findByRole('button', { name: /change the model$/ }));
  const field = await session.findByRole('combobox', { name: 'Find a model' });
  await waitFor(() => expect(document.activeElement).toBe(field));
  return { session, field };
};
const names = (canvasElement: HTMLElement) => [...canvasElement.querySelectorAll('.ex-models__name')].map((name) => name.textContent);
const DONE = variantAt(MOMENTS.done, (e) => e);

/** The server lists several models: the name opens them, each with its window where the server says one, the one in use marked. */
export const ModelList: Story = {
  name: 'Header · the model, and the server’s others',
  render: () => <SessionHeader session={{ ...DONE, model: 'vendor/coder-32b', state: 'awaiting' }} surface={{ curtain: true, gaps: false }} picking={PICKING} />,
  play: async ({ canvasElement }) => {
    const { session, field } = await opened(canvasElement);
    await expect(names(canvasElement)).toEqual(LISTED.map(({ id }) => id));
    const inUse = session.getByRole('option', { name: /in use/ });
    await expect(inUse.textContent).toBe('vendor/coder-32bin use131,072');
    await expect(field.getAttribute('aria-activedescendant')).toBe(inUse.id);
    await expect(contrast(inUse)).toBeGreaterThanOrEqual(4.5);
  },
};

/** Typed words narrow the list, in any order; the first that is left is the one Enter takes. */
export const ModelListNarrowed: Story = {
  name: 'Header · the server’s models, narrowed by typing',
  render: ModelList.render!,
  play: async ({ canvasElement }) => {
    const { session, field } = await opened(canvasElement);
    await userEvent.type(field, '32b vendor');
    await expect(names(canvasElement)).toEqual(['vendor/coder-32b', 'vendor/writer-32b']);
    await userEvent.clear(field);
    await userEvent.type(field, 'gemini');
    await expect(names(canvasElement)).toEqual([]);
    await expect(session.getByRole('status').textContent).toBe('The server lists no model with that in its name.');
  },
};

/** While a turn runs the list can be read, and says when a model can be taken. */
export const ModelListInATurn: Story = {
  name: 'Header · the server’s models, while a turn runs',
  render: () => <SessionHeader session={{ ...DONE, model: 'vendor/coder-32b', state: 'turn' }} surface={{ curtain: true, gaps: false }} picking={PICKING} />,
  play: async ({ canvasElement }) => {
    const { session } = await opened(canvasElement);
    await expect(session.getByRole('status').textContent).toBe('You can change the model when it is your turn again.');
    await expect(session.getByRole('listbox').getAttribute('aria-disabled')).toBe('true');
  },
};

/** On a server that nobody registered, the level of effort stands beside the model. It opens the usual levels, the server's own default first, and a person can type another. */
export const EffortList: Story = {
  name: 'Header · the level of effort, and the others',
  render: () => <SessionHeader session={{ ...DONE, model: 'vendor/coder-32b', effort: { level: 'xhigh' }, levers: { approvals: 'off' }, state: 'awaiting' }} surface={{ curtain: true, gaps: false }} picking={PICKING} />,
  play: async ({ canvasElement }) => {
    const session = within(canvasElement);
    const button = await session.findByRole('button', { name: 'effort xhigh: change how much the model is asked to think' });
    await expect(contrast(button)).toBeGreaterThanOrEqual(4.5);
    // The lever for reasoning would say less of the same.
    await expect(canvasElement.querySelector('[data-lever="reasoning"]')).toBeNull();
    await userEvent.click(button);
    await expect(names(canvasElement)).toEqual(['the server’s default', 'low', 'medium', 'high', 'xhigh']);
    await expect(session.getByRole('option', { name: /in use/ }).textContent).toBe('xhighin use');
    await userEvent.type(session.getByRole('combobox', { name: 'Find a level of effort' }), 'max');
    await expect(names(canvasElement)).toEqual(['max']);
    await expect(session.getByRole('option').textContent).toBe('maxas you typed it');
  },
};

/** The page of a log, and a session that has ended: the level is a name, as the model is. */
export const EffortNameOnly: Story = {
  name: 'Header · the level of effort is only a name, where nothing can be asked',
  render: () => (
    <>
      <SessionHeader session={{ ...DONE, effort: { level: 'low' }, state: 'ended' }} surface={{ curtain: true, gaps: false }} picking={PICKING} />
      <SessionHeader session={{ ...DONE, effort: {} }} surface={{ curtain: true, gaps: false }} />
    </>
  ),
  play: async ({ canvasElement }) => {
    await expect([...canvasElement.querySelectorAll('.ex-header__effort')].map((level) => level.textContent)).toEqual(['effort low', 'effort the server’s default']);
    await expect(within(canvasElement).queryByRole('button', { name: /^effort/ })).toBeNull();
  },
};

/** A server of one model, and a replay: the model is a name. */
export const ModelNameOnly: Story = {
  name: 'Header · the model is only a name, with no other to take',
  render: () => (
    <>
      <SessionHeader session={{ ...DONE, state: 'awaiting' }} surface={{ curtain: true, gaps: false }} picking={{ ...PICKING, list: async () => LISTED.slice(0, 1) }} />
      <SessionHeader session={DONE} surface={{ curtain: true, gaps: false }} />
    </>
  ),
  play: async ({ canvasElement }) => {
    await expect([...canvasElement.querySelectorAll('.ex-header__model')].map((name) => name.textContent)).toEqual([DONE.model, DONE.model]);
    await expect(within(canvasElement).queryByRole('button', { name: /change the model$/ })).toBeNull();
  },
};
