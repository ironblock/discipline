import type { Meta, StoryObj } from '@storybook/react-vite';
import { expect, userEvent, waitFor, within } from 'storybook/test';

import held from '../../../diet/formats/log/fixtures/valid/a-v4-bash-call-that-ran-under-a-once-approval.jsonl?raw';
import denied from '../../../diet/formats/log/fixtures/valid/a-v4-call-refused-by-the-denylist.jsonl?raw';
import { App, PHASES } from '../App.tsx';
import { APPROVAL, APPROVED, T1_CWD } from '../drive/approval.ts';
import { snapshot } from '../drive/canned.ts';
import type { LogLine } from '../drive/log.ts';
import { fold } from '../session/fold.ts';
import { SessionView } from '../ui/SessionView.tsx';
import { CONFIRM_AFTER_MS } from '../ui/typing.ts';

/**
 * The question before a call (#389), with details: a command waits on the operator, who says yes to it, yes to
 * everything in this session, or no, and then a change to a file. Driven on the canned transport
 * (`drive/approval.ts`), and replayed from the log alone. The plain page's questions are in `Plain.stories.tsx`.
 */
const meta = {
  title: 'Session/Approval',
  component: App,
  parameters: { layout: 'fullscreen' },
  args: { speed: 40, script: APPROVAL },
} satisfies Meta<typeof App>;

export default meta;
type Story = StoryObj<typeof meta>;

const says = (root: HTMLElement) => root.querySelector('.ex-composer__state')?.textContent;
const calls = (root: HTMLElement) => [...root.querySelectorAll<HTMLElement>('.ex-trunk [data-tone="tool"]')];
const outcome = (call: HTMLElement | undefined) => call?.querySelector('.ex-call-outcome')?.textContent;

/** The question that waits, docked over the composer. */
async function question(root: HTMLElement, title: string): Promise<HTMLElement> {
  const dock = await waitFor(async () => {
    const found = root.querySelector<HTMLElement>('.ex-session__composer > .ex-question');
    await expect(found?.querySelector('h2')?.textContent).toBe(title);
    return found!;
  });
  // The page draws the question as it comes, and the call it is about with the rest of the log, which it may put off for a
  // frame, or for as long as a longer fold took. The call is then drawn after the question.
  await waitFor(async () => expect(calls(root).at(-1)?.textContent).toContain('waiting on you'));
  // Nothing is answered before it could be read.
  await new Promise((resolve) => setTimeout(resolve, CONFIRM_AFTER_MS));
  return dock;
}

/** Ask, and wait for the first question. */
async function prompted(root: HTMLElement): Promise<HTMLElement> {
  await waitFor(async () => expect(says(root)).toBe('your turn'));
  await userEvent.type(root.querySelector('textarea') as HTMLTextAreaElement, 'Install the dependencies, and let the dev server use port 5187.{Enter}');
  const dock = await question(root, 'Run this command?');
  await expect(dock.querySelector('pre')?.textContent).toBe('npm install');
  await expect(dock.textContent).toContain(`It runs in ${T1_CWD}.`);
  await expect([...dock.querySelectorAll('button')].map((b) => b.textContent)).toEqual(['Yes', 'Yes to everything in this session', 'No']);
  return dock;
}

export const Approved: Story = {
  name: 'a command waits on you; with a yes to everything nothing after it does, and each call says so',
  play: async ({ canvasElement }) => {
    const dock = await prompted(canvasElement);
    await userEvent.click(within(dock).getByText('Yes to everything in this session'));
    await waitFor(async () => expect(canvasElement.querySelector('.ex-question')).toBeNull());
    await waitFor(async () => expect(says(canvasElement)).toBe('your turn'), { timeout: 10_000 });
    const [ran, changed, ...rest] = calls(canvasElement);
    await expect(rest).toHaveLength(0);
    await expect(ran?.querySelector('.ex-approval-chip')?.textContent).toMatch(/^approved for this session · .+ to decide$/);
    // Nobody was asked about this one.
    await expect(changed?.querySelector('.ex-approval-chip')?.textContent).toBe('approved for this session');
    await expect(ran?.textContent).toContain('added 212 packages');
    await expect(changed?.querySelector('.ex-tool__path')?.textContent).toBe('vite.config.ts');
  },
};

export const Declined: Story = {
  name: 'a yes to one command, and a no to the change that waits next: it is not made',
  play: async ({ canvasElement }) => {
    await userEvent.click(within(await prompted(canvasElement)).getByText('Yes'));
    const dock = await question(canvasElement, 'Change this file?');
    await expect(dock.textContent).toContain(`vite.config.ts in ${T1_CWD}`);
    await expect([...dock.querySelectorAll('.ex-diff__line')].map((row) => row.lastChild?.textContent)).toEqual(['export default defineConfig({});', 'export default defineConfig({', '  server: { port: 5187 },', '});']);
    await userEvent.click(within(dock).getByText('No'));
    await waitFor(async () => expect(says(canvasElement)).toBe('your turn'), { timeout: 10_000 });
    await expect(canvasElement.querySelector('.ex-question')).toBeNull();
    const [ran, declined, ...rest] = calls(canvasElement);
    await expect(rest).toHaveLength(0);
    await expect(ran?.querySelector('.ex-approval-chip')?.textContent).toMatch(/^approved once · .+ to decide$/);
    await expect(outcome(declined)).toBe('refused · declined by the operator');
    await expect(declined?.textContent).toContain('did not run');
    await expect(declined?.querySelector('.ex-diff')?.getAttribute('aria-label')).toBe('changes to vite.config.ts that were not made');
    await expect(declined?.querySelector('.ex-approval-chip')).toBeNull();
  },
};

const replay = ({ log }: { readonly log: readonly LogLine[] }) => <SessionView session={fold(log)} surface={{ curtain: true, gaps: false }} composer={{ phases: PHASES }} />;

/** Replayed from the log alone: no question waits and nothing can answer, and the calls say the same as they did live. */
export const Replayed: StoryObj<{ readonly log: readonly LogLine[] }> = {
  name: 'replayed from the log: what each call ran under, and where',
  args: { log: snapshot(APPROVED, { beat: APPROVED.length }) },
  render: replay,
  play: async ({ canvasElement }) => {
    await expect(canvasElement.querySelector('.ex-question')).toBeNull();
    const [ran, changed] = calls(canvasElement);
    await expect(ran?.querySelector('.ex-approval-chip')?.textContent).toBe('approved for this session · 4.2 s to decide');
    await expect(ran?.textContent).toContain(`in ${T1_CWD}`);
    await expect(changed?.querySelector('.ex-approval-chip')?.textContent).toBe('approved for this session');
  },
};

/** An older log says why the drive held a command, and what its denylist refused. The page has those words still. */
export const Older: StoryObj<{ readonly log: readonly LogLine[] }> = {
  name: 'an older log: why a command was held, and one that was on the denylist',
  args: { log: [] },
  render: () => (
    <>
      {[held, denied].map((log, i) => (
        <div key={i} data-log={i}>
          {replay({ log: log.trimEnd().split('\n').map((line) => JSON.parse(line) as LogLine) })}
        </div>
      ))}
    </>
  ),
  play: async ({ canvasElement }) => {
    const [ran, refused] = [0, 1].map((i) => calls(canvasElement.querySelector<HTMLElement>(`[data-log="${i}"]`)!)[0]);
    await expect(ran?.querySelector('.ex-approval-chip')?.textContent).toMatch(/^approved once/);
    await expect(ran?.textContent).toContain('held: no approval covers it yet');
    await expect(outcome(refused)).toBe('refused · on the denylist');
  },
};
