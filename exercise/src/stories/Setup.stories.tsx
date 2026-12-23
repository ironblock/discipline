import type { Meta, StoryObj } from '@storybook/react-vite';
import { expect, fn, userEvent, waitFor, within } from 'storybook/test';

import { nativeShell } from '../drive/shell.ts';
import type { Kept, Models, Shell } from '../drive/shell.ts';
import { ShellPages } from '../ui/ShellPages.tsx';
import { contrast } from './contrast.ts';

/** The first launch: nothing is kept, and there is no session to go back to. */
const NOTHING: Kept = { folder: null, endpoint: null, model: null, contextWindow: null, effort: null, keyFor: null, back: false, instead: null };

/** Settings…, opened over a session. */
const FILLED: Kept = {
  folder: '~/projects/my-app',
  endpoint: 'http://localhost:8000/v1',
  model: 'my-model',
  contextWindow: 131_072,
  effort: 'low',
  keyFor: 'http://localhost:8000',
  back: true,
  instead: null,
};

const LISTED: Models = {
  ok: true,
  models: [
    { id: 'my-model', context: 131_072, session: 131_072 },
    { id: 'my-other-model', context: null, session: 128_000 },
  ],
};

/** A shell that keeps KEPT and whose server answers SAID, and what the page asks of it. */
const shellWith = (kept: Kept, said: Models | Promise<Models> = LISTED, over: Partial<Shell> = {}): Shell => ({
  ...nativeShell({}),
  kept: fn(async () => kept),
  chooseFolder: fn(async () => '~/projects/my-app'),
  listModels: fn(async () => said),
  start: fn(async () => true),
  openSettings: fn(async () => {}),
  goBack: fn(async () => {}),
  tryAgain: fn(async () => {}),
  ...over,
});

/**
 * The native shell's own pages (`ShellPages.tsx`), on a stand-in for the shell: the setup page as a person with no
 * settings meets it, while its server is asked, when that fails and when it is filled in, and the page that says why
 * there is no session.
 */
const meta = {
  title: 'Session/Setup',
  component: ShellPages,
  parameters: { layout: 'fullscreen' },
  args: { page: { kind: 'setup' }, shell: shellWith(NOTHING) },
} satisfies Meta<typeof ShellPages>;

export default meta;
type Story = StoryObj<typeof meta>;

/** Type ADDRESS as the model server's, and ask it for its models. */
async function ask(root: HTMLElement, address = 'http://localhost:8000/v1'): Promise<void> {
  await userEvent.type(await within(root).findByLabelText('Model server'), address);
  await userEvent.click(within(root).getByRole('button', { name: 'List models' }));
}

export const Empty: Story = {
  name: 'the first launch: empty',
  play: async ({ canvasElement, args }) => {
    const page = within(canvasElement);
    await expect(await page.findByRole('heading', { name: 'Start a session' })).toBeVisible();
    await expect(page.getByText('No folder is chosen yet.')).toBeVisible();
    // There is no session to go back to, and nothing was asked of a server.
    await expect(page.queryByRole('button', { name: 'Cancel' })).toBeNull();
    await expect(args.shell.listModels).not.toHaveBeenCalled();
    // The first thing to do has the focus.
    await expect(document.activeElement?.textContent).toBe('Choose…');
    await userEvent.click(page.getByRole('button', { name: 'Choose…' }));
    await expect(await page.findByText('~/projects/my-app')).toBeVisible();
    // Every line that explains a field can be read.
    for (const line of canvasElement.querySelectorAll('.ex-setup__hint, .ex-setup__label')) await expect(contrast(line)).toBeGreaterThan(4.5);
  },
};

export const EmptyInLight: Story = { ...Empty, name: 'the first launch: empty, in light', globals: { mode: 'light' } };

export const Asking: Story = {
  name: 'the server is asked for its models',
  args: { shell: shellWith(NOTHING, new Promise<Models>(() => {})) },
  play: async ({ canvasElement, args }) => {
    await ask(canvasElement);
    await expect(await within(canvasElement).findByText('Asking the server for its models…')).toBeVisible();
    await expect(args.shell.listModels).toHaveBeenCalledWith('http://localhost:8000/v1', '');
  },
};

export const Chosen: Story = {
  name: 'the server lists its models, and one is chosen with its window',
  args: { shell: shellWith(NOTHING) },
  play: async ({ canvasElement, args }) => {
    const page = within(canvasElement);
    await userEvent.click(await page.findByRole('button', { name: 'Choose…' }));
    await userEvent.type(page.getByLabelText('API key'), 'a-key');
    await ask(canvasElement);
    await expect(await page.findByText('The server lists 2 models.')).toBeVisible();
    await expect(args.shell.listModels).toHaveBeenCalledWith('http://localhost:8000/v1', 'a-key');
    await userEvent.selectOptions(page.getByLabelText('Model'), 'my-model');
    await expect(page.getByLabelText('Context window')).toHaveValue('131072');
    await expect(page.getByText('The server says that this model holds 131,072.')).toBeVisible();
    await userEvent.click(page.getByRole('button', { name: 'Start session' }));
    // Nobody typed the number, so the session takes it by itself and says who gave it.
    await expect(args.shell.start).toHaveBeenCalledWith({ endpoint: 'http://localhost:8000/v1', key: 'a-key', model: 'my-model', contextWindow: '', effort: '' });
    // The window goes on to the session from here, so the page starts one alone.
    await expect(await page.findByRole('button', { name: 'Starting…' })).toBeDisabled();
  },
};

/** A model that is kept with no window that a person typed, on a server that says CONTEXT of it and gives a session SESSION. */
const holding = (context: number | null, session: number) => shellWith({ ...FILLED, contextWindow: null }, { ok: true, models: [{ id: 'my-model', context, session }] });

/** A server that offers a very large window: the field holds the default, the server's own stands beside it, and a person can type it. */
export const OffersMore: Story = {
  name: 'the server offers more than a session takes by default',
  args: { shell: holding(262_144, 131_072) },
  play: async ({ canvasElement, args }) => {
    const page = within(canvasElement);
    const window = await page.findByLabelText('Context window');
    await waitFor(async () => expect(window).toHaveValue('131072'));
    await expect(page.getByText('131,072 is the default. The server offers 262,144. Type a larger number to use more of it.')).toBeVisible();
    await userEvent.clear(window);
    await userEvent.type(window, '262144');
    await userEvent.click(page.getByRole('button', { name: 'Start a new session' }));
    await expect(args.shell.start).toHaveBeenCalledWith({ endpoint: 'http://localhost:8000/v1', key: null, model: 'my-model', contextWindow: '262144', effort: 'low' });
  },
};

/** A server that does not say how much its model holds: the field holds what the session assumes, until a person knows better. */
export const SaysNoWindow: Story = {
  name: 'the server does not say how much the model can hold',
  args: { shell: holding(null, 128_000) },
  play: async ({ canvasElement }) => {
    const page = within(canvasElement);
    const window = await page.findByLabelText('Context window');
    await waitFor(async () => expect(window).toHaveValue('128000'));
    await expect(page.getByText('The server does not say how much this model can hold, so the session assumes 128,000. Type the number if you know it.')).toBeVisible();
    await userEvent.clear(window);
    await expect(page.getByText(/so the session assumes 128,000\./)).toBeVisible();
    await userEvent.type(window, '32768');
    // Nothing is assumed of it now.
    await expect(page.getByText('The server does not say how much this model can hold.')).toBeVisible();
  },
};

/** The level of effort: the server's own default until the person chooses one, the usual ones, and a field for another, since no server lists its levels. */
export const Effort: Story = {
  name: 'how much the model is asked to think',
  args: { shell: holding(131_072, 131_072) },
  play: async ({ canvasElement, args }) => {
    const page = within(canvasElement);
    const effort = await page.findByLabelText('Effort');
    await expect(effort).toHaveValue('low');
    await expect(effort).toHaveAccessibleDescription(/On a small context window, try low first\./);
    await expect([...effort.querySelectorAll('option')].map((level) => level.textContent)).toEqual(['The server’s default', 'low', 'medium', 'high', 'Another level…']);
    await userEvent.selectOptions(effort, 'The server’s default');
    await expect(page.queryByLabelText('Another level of effort')).toBeNull();
    await userEvent.selectOptions(effort, 'Another level…');
    await userEvent.type(page.getByLabelText('Another level of effort'), 'xhigh');
    await userEvent.click(page.getByRole('button', { name: 'Start a new session' }));
    await expect(args.shell.start).toHaveBeenCalledWith({ endpoint: 'http://localhost:8000/v1', key: null, model: 'my-model', contextWindow: '', effort: 'xhigh' });
  },
};

/** A level that is kept and is none of the usual ones stands in its field. */
export const EffortKept: Story = {
  name: 'a kept level that is not a usual one',
  args: { shell: shellWith({ ...FILLED, effort: 'xhigh' }) },
  play: async ({ canvasElement }) => {
    const page = within(canvasElement);
    await expect(await page.findByLabelText('Another level of effort')).toHaveValue('xhigh');
    await expect(page.getByRole('option', { name: 'Another level…', selected: true })).toBeTruthy();
  },
};

/** The server did not give a list: one sentence says why, the field it is about is marked, and a model can be typed. */
const failing = (error: string, kind: string, field: string, said = error): Pick<Story, 'args' | 'play'> => ({
  args: { shell: shellWith(NOTHING, { ok: false, error, kind }) },
  play: async ({ canvasElement }) => {
    const page = within(canvasElement);
    await ask(canvasElement);
    await waitFor(async () => expect((await page.findByRole('alert')).textContent).toContain(said));
    await expect(contrast(page.getByRole('alert'))).toBeGreaterThan(4.5);
    await expect(page.getByLabelText(field)).toHaveAttribute('aria-invalid', 'true');
    await userEvent.type(page.getByLabelText('Model'), 'by-hand');
    await expect(page.getByLabelText('Model')).toHaveValue('by-hand');
    // The address typed over, the failure is about a server that is there no more.
    await userEvent.type(page.getByLabelText('Model server'), '/');
    await expect(page.queryByRole('alert')).toBeNull();
  },
});

export const Unreachable: Story = {
  name: 'the server did not answer',
  ...failing('The server at http://localhost:8000 did not answer. Start it, or correct the address.', 'unreachable', 'Model server'),
};

export const KeyAsked: Story = {
  name: 'the server asks for a key',
  ...failing('The model server asks for a key (HTTP 401), so give one (--key-file).', 'refused', 'API key', 'The server asks for a key. Type it in the field for the API key.'),
};

export const StartedUnasked: Story = {
  name: 'a start with a server that was not asked yet: it is asked first, and a wrong key stops the start once',
  args: { shell: shellWith(NOTHING, { ok: false, error: 'why', kind: 'refused' }) },
  play: async ({ canvasElement, args }) => {
    const page = within(canvasElement);
    await userEvent.click(await page.findByRole('button', { name: 'Choose…' }));
    await userEvent.type(page.getByLabelText('Model server'), 'http://localhost:8000/v1');
    await userEvent.type(page.getByLabelText('API key'), 'wrong');
    await userEvent.type(page.getByLabelText('Model'), 'my-model');
    await userEvent.click(page.getByRole('button', { name: 'Start session' }));
    await waitFor(async () => expect((await page.findByRole('alert')).textContent).toMatch(/^The server refused the key\. Type the key again\./));
    await expect(args.shell.listModels).toHaveBeenCalledWith('http://localhost:8000/v1', 'wrong');
    await expect(args.shell.start).not.toHaveBeenCalled();
    // Not every server lists its models, so the person may go on.
    await userEvent.click(page.getByRole('button', { name: 'Start anyway' }));
    await expect(args.shell.start).toHaveBeenCalledWith({ endpoint: 'http://localhost:8000/v1', key: 'wrong', model: 'my-model', contextWindow: '', effort: '' });
    await expect(args.shell.listModels).toHaveBeenCalledOnce();
  },
};

export const NoModels: Story = {
  name: 'the server lists no models',
  args: { shell: shellWith(NOTHING, { ok: true, models: [] }) },
  play: async ({ canvasElement }) => {
    const page = within(canvasElement);
    await ask(canvasElement);
    await waitFor(async () => expect((await page.findByRole('alert')).textContent).toBe('The server lists no models. Type the name of the model.'));
    await userEvent.type(page.getByLabelText('Model'), 'by-hand');
    await expect(page.getByLabelText('Model')).toHaveValue('by-hand');
  },
};

export const Filled: Story = {
  name: 'settings, filled in with what is kept',
  args: { shell: shellWith(FILLED) },
  play: async ({ canvasElement, args }) => {
    const page = within(canvasElement);
    await expect(await page.findByRole('heading', { name: 'Settings' })).toBeVisible();
    // The server is asked at once, with the kept key, so that another of its models is a choice away.
    await expect(await page.findByRole('combobox', { name: 'Model' })).toHaveValue('my-model');
    await expect(args.shell.listModels).toHaveBeenCalledWith('http://localhost:8000/v1', null);
    // The key is not on the page: whose it is, is.
    await expect(page.getByLabelText('API key')).toHaveValue('');
    await expect(page.getByText('The key for this server is kept. Leave this empty to use it.')).toBeVisible();
    await userEvent.click(page.getByRole('button', { name: 'Cancel' }));
    await expect(args.shell.goBack).toHaveBeenCalledOnce();
    // Removed, it is no longer what an empty field stands for.
    await userEvent.click(page.getByRole('button', { name: 'Remove the key' }));
    await expect(page.queryByRole('button', { name: 'Remove the key' })).toBeNull();
    await userEvent.click(page.getByRole('button', { name: 'Start a new session' }));
    // The window that is kept is one that the person typed.
    await expect(args.shell.start).toHaveBeenCalledWith({ endpoint: 'http://localhost:8000/v1', key: '', model: 'my-model', contextWindow: '131072', effort: 'low' });
  },
};

export const AnotherServer: Story = {
  name: 'settings: the address of another server, which the kept key does not go to',
  args: { shell: shellWith(FILLED) },
  play: async ({ canvasElement }) => {
    const page = within(canvasElement);
    await expect(await page.findByRole('combobox', { name: 'Model' })).toHaveValue('my-model');
    await userEvent.clear(page.getByLabelText('Model server'));
    await userEvent.type(page.getByLabelText('Model server'), 'https://HOST/v1');
    await expect(page.getByText(/^The key that is kept is for http:\/\/localhost:8000, and it goes to no other server\./)).toBeVisible();
    // The list was the first server's, and the model that was chosen from it can be typed over.
    await expect(page.getByRole('textbox', { name: 'Model' })).toHaveValue('my-model');
  },
};

export const InsteadOfAProfile: Story = {
  name: 'settings that name a profile: a start here takes its place, and says so',
  args: { shell: shellWith({ ...NOTHING, back: true, instead: 'the profile floor' }) },
  play: async ({ canvasElement }) => {
    await expect(await within(canvasElement).findByText('The app now uses the profile floor. If you start a session here, what this page holds takes its place.')).toBeVisible();
  },
};

export const NotStarted: Story = {
  name: 'a part is missing: the shell’s sentence, and the page is still there to correct',
  args: { shell: shellWith(NOTHING, LISTED, { start: fn(async () => Promise.reject('Choose a project folder.')) }) },
  play: async ({ canvasElement }) => {
    const page = within(canvasElement);
    await userEvent.click(await page.findByRole('button', { name: 'Start session' }));
    await waitFor(async () => expect((await page.findByRole('alert')).textContent).toBe('Choose a project folder.'));
    await expect(page.getByRole('button', { name: 'Start session' })).toBeEnabled();
  },
};

export const TurnKept: Story = {
  name: 'the person kept the turn that runs: the page is as it was',
  args: { shell: shellWith(FILLED, LISTED, { start: fn(async () => false) }) },
  play: async ({ canvasElement, args }) => {
    const page = within(canvasElement);
    await userEvent.click(await page.findByRole('button', { name: 'Start a new session' }));
    await expect(args.shell.start).toHaveBeenCalledOnce();
    await waitFor(async () => expect(page.getByRole('button', { name: 'Start a new session' })).toBeEnabled());
    await expect(page.queryByRole('alert')).toBeNull();
  },
};

export const Starting: Story = {
  name: 'a session starts',
  args: { page: { kind: 'starting' } },
  play: async ({ canvasElement }) => {
    await expect(within(canvasElement).getByRole('status').textContent).toBe('Starting the session…');
  },
};

export const Failed: Story = {
  name: 'a start that failed: why, and two ways on',
  args: { page: { kind: 'failed', why: 'The model server at http://localhost:8000 did not answer. Start it, or correct its address in Settings.', again: true, earlier: false } },
  play: async ({ canvasElement, args }) => {
    const page = within(canvasElement);
    await expect(page.getByRole('alert').textContent).toMatch(/did not answer/);
    await expect(document.activeElement?.textContent).toBe('Try again');
    await userEvent.click(page.getByRole('button', { name: 'Try again' }));
    await expect(args.shell.tryAgain).toHaveBeenCalledOnce();
    await userEvent.click(page.getByRole('button', { name: 'Settings…' }));
    await expect(args.shell.openSettings).toHaveBeenCalledOnce();
  },
};

export const NoCredential: Story = {
  name: 'a session’s page that got no credential: Settings… says the other way there',
  args: {
    page: { kind: 'failed', why: 'the shell did not hand over the drive’s credential: not allowed', again: false, earlier: false },
    shell: shellWith(NOTHING, LISTED, { openSettings: fn(async () => Promise.reject('Open Settings… from the menu.')) }),
  },
  play: async ({ canvasElement }) => {
    const page = within(canvasElement);
    await userEvent.click(page.getByRole('button', { name: 'Settings…' }));
    await expect(await page.findByText('Open Settings… from the menu.')).toBeVisible();
  },
};

export const StoppedProfile: Story = {
  name: 'a profile’s session that stopped: no second start, which would empty its log',
  args: { page: { kind: 'failed', why: 'The session’s program, diet-drive, stopped with exit code 101.', again: false, earlier: false } },
  play: async ({ canvasElement, args }) => {
    const page = within(canvasElement);
    await expect(page.queryByRole('button', { name: 'Try again' })).toBeNull();
    await expect(document.activeElement?.textContent).toBe('Settings…');
    await userEvent.click(page.getByRole('button', { name: 'Settings…' }));
    await expect(args.shell.openSettings).toHaveBeenCalledOnce();
  },
};
