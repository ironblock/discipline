import type { Meta, StoryObj } from '@storybook/react-vite';
import { expect, fn, userEvent, waitFor, within } from 'storybook/test';

import { nativeShell } from '../drive/shell.ts';
import type { Kept, Models, Recommended, RecommendedServer, Shell, Tried } from '../drive/shell.ts';
import { ShellPages } from '../ui/ShellPages.tsx';
import { CONFIRM_AFTER_MS } from '../ui/typing.ts';
import { contrast } from './contrast.ts';

/** The first launch: nothing is kept, and there is no session to go back to. */
const NOTHING: Kept = { folder: null, endpoint: null, model: null, contextWindow: null, effort: null, askFirst: false, keyFor: null, servers: [], serversUnread: null, back: false, instead: null };

/** Settings…, opened over a session. */
const FILLED: Kept = {
  folder: '~/projects/my-app',
  endpoint: 'http://localhost:8000/v1',
  model: 'my-model',
  contextWindow: 131_072,
  effort: 'low',
  askFirst: false,
  keyFor: 'http://localhost:8000',
  servers: [],
  serversUnread: null,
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

/** Two MCP servers that start. */
const STARTED: Tried = {
  ok: true,
  servers: [
    { name: 'notes', titles: ['Find a note', 'Delete all notes'], tools_tokens: 412 },
    { name: 'web', titles: ['fetch'], tools_tokens: 90 },
  ],
  room: 9_100,
};
const BLOCK = '{"mcpServers": {"notes": {"command": "notes-mcp"}, "web": {"command": "npx", "args": ["-y", "web-mcp"]}}}';

/** A shell that keeps KEPT and whose server answers SAID, and what the page asks of it. */
const shellWith = (kept: Kept, said: Models | Promise<Models> = LISTED, over: Partial<Shell> = {}): Shell => ({
  ...nativeShell({}),
  kept: fn(async () => kept),
  chooseFolder: fn(async () => '~/projects/my-app'),
  listModels: fn(async () => said),
  recommended: fn(async (): Promise<Recommended> => ({ servers: [], more: 0, unread: [] })),
  declineServers: fn(async () => {}),
  tryServers: fn(async () => STARTED),
  stopTrying: fn(async () => {}),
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
    await expect(args.shell.start).toHaveBeenCalledWith({ endpoint: 'http://localhost:8000/v1', key: 'a-key', model: 'my-model', contextWindow: '', effort: '', askFirst: false, servers: '', removed: [] });
    // The window goes on to the session from here, so the page starts one alone.
    await expect(await page.findByRole('button', { name: 'Starting…' })).toHaveAttribute('aria-disabled', 'true');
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
    await expect(args.shell.start).toHaveBeenCalledWith({ endpoint: 'http://localhost:8000/v1', key: null, model: 'my-model', contextWindow: '262144', effort: 'low', askFirst: false, servers: '', removed: [] });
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
    await expect(effort).toHaveAccessibleDescription(/A lower level is quicker and fills the context more slowly, but the model may skip steps\./);
    await expect([...effort.querySelectorAll('option')].map((level) => level.textContent)).toEqual(['The server’s default', 'low', 'medium', 'high', 'Another level…']);
    await userEvent.selectOptions(effort, 'The server’s default');
    await expect(page.queryByLabelText('Another level of effort')).toBeNull();
    await userEvent.selectOptions(effort, 'Another level…');
    await userEvent.type(page.getByLabelText('Another level of effort'), 'xhigh');
    await userEvent.click(page.getByRole('button', { name: 'Start a new session' }));
    await expect(args.shell.start).toHaveBeenCalledWith({ endpoint: 'http://localhost:8000/v1', key: null, model: 'my-model', contextWindow: '', effort: 'xhigh', askFirst: false, servers: '', removed: [] });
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

const ASK_FIRST = 'Ask me before the model does something';

/** The switch that has a session ask before the model does something (#1251): off until the person turns it on. What the page says of the MCP servers goes with it. */
export const AskFirst: Story = {
  name: 'the switch to be asked first: off, and then on',
  args: { shell: shellWith(FILLED) },
  play: async ({ canvasElement, args }) => {
    const page = within(canvasElement);
    const ask = await page.findByRole('checkbox', { name: ASK_FIRST });
    await expect(ask).not.toBeChecked();
    await expect(ask).toHaveAccessibleDescription(
      'Each command, each change to a file and each tool of an MCP server then waits for your yes. The model still reads and searches files without asking. The choice counts once you start a session from this page.',
    );
    const servers = () => canvasElement.querySelector('#ex-setup-servers-hint')?.textContent;
    await expect(servers()).toContain('The model uses its tools without asking you.');
    // Its words turn it on, as the box does.
    await userEvent.click(page.getByText(ASK_FIRST));
    await expect(ask).toBeChecked();
    await expect(servers()).toMatch(/outside the project folder\. Add only servers that you trust\.$/);
    await waitFor(async () => expect(page.getByText('The server lists 2 models.')).toBeVisible());
    await userEvent.click(page.getByRole('button', { name: 'Start a new session' }));
    await expect(args.shell.start).toHaveBeenCalledWith(expect.objectContaining({ askFirst: true }));
  },
};

export const AskFirstKept: Story = {
  name: 'the switch to be asked first is on, as it was kept',
  args: { shell: shellWith({ ...FILLED, askFirst: true }) },
  play: async ({ canvasElement }) => {
    await expect(await within(canvasElement).findByRole('checkbox', { name: ASK_FIRST })).toBeChecked();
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
    await expect(args.shell.start).toHaveBeenCalledWith({ endpoint: 'http://localhost:8000/v1', key: 'wrong', model: 'my-model', contextWindow: '', effort: '', askFirst: false, servers: '', removed: [] });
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
    await expect(args.shell.start).toHaveBeenCalledWith({ endpoint: 'http://localhost:8000/v1', key: '', model: 'my-model', contextWindow: '131072', effort: 'low', askFirst: false, servers: '', removed: [] });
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

/** Unfold the MCP servers, and put TEXT into their field, as a person pastes it. */
async function paste(root: HTMLElement, text: string): Promise<void> {
  const field = await within(root).findByLabelText('MCP servers');
  // They are folded away: a session needs none.
  await expect(field).not.toBeVisible();
  await userEvent.click(within(root).getByText('MCP servers'));
  await waitFor(async () => expect(field).toBeVisible());
  await userEvent.click(field);
  await userEvent.paste(text);
}

/** The MCP servers are tried before the session starts: what each offers, and what all of them take of the window. */
export const Servers: Story = {
  name: 'MCP servers: the start tries them once and goes on when they all start, and each opens to its tools',
  args: { shell: shellWith(FILLED) },
  play: async ({ canvasElement, args }) => {
    const page = within(canvasElement);
    // The combobox is there once the model server has answered.
    await page.findByRole('combobox', { name: 'Model' });
    await expect(page.queryByRole('button', { name: 'Try the servers' })).toBeNull();
    await paste(canvasElement, BLOCK);
    // What a person allows with one is said before it starts.
    await expect(page.getByText(/The model uses its tools without asking you\. Add only servers that you trust\.$/)).toBeVisible();
    await userEvent.click(page.getByRole('button', { name: 'Start a new session' }));
    await expect(await page.findByText('Both servers start.')).toBeVisible();
    await expect(args.shell.tryServers).toHaveBeenCalledWith(BLOCK, [], {}, '131072');
    await expect(page.getByText('Their tools add about 502 tokens to every request. The context window has room for about 9,100.')).toBeVisible();
    await expect([...canvasElement.querySelectorAll('.ex-setup__servers summary')].map((line) => line.textContent)).toEqual(['notes: 2 tools, about 412 tokens', 'web: 1 tool, about 90 tokens']);
    await expect(page.getByText('Delete all notes')).not.toBeVisible();
    await userEvent.click(page.getByText(/2 tools, about 412 tokens/));
    await expect(page.getByText('Delete all notes')).toBeVisible();
    await waitFor(async () => expect(args.shell.start).toHaveBeenCalledWith({ endpoint: 'http://localhost:8000/v1', key: null, model: 'my-model', contextWindow: '131072', effort: 'low', askFirst: false, servers: BLOCK, removed: [] }));
    await expect(args.shell.tryServers).toHaveBeenCalledOnce();
  },
};

/** One MCP server does not start: the start stops once, says why, and has what the server wrote to open. The person may go on without it. */
export const ServerFails: Story = {
  name: 'MCP servers: one does not start, and the start stops once',
  args: {
    shell: shellWith(FILLED, LISTED, {
      tryServers: fn(async (): Promise<Tried> => ({
        ok: true,
        servers: [
          { name: 'notes', failed: 'It stopped before it listed its tools.', said: 'Error: Set NOTES_URL to the address of your notes.\n    at notes.js:12:9\nNode.js v26.15.1' },
          { name: 'web', failed: 'It is reached over the network, and a session starts only programs that run here. Put this in its place, with its address: {"command": "npx", "args": ["-y", "mcp-remote", "THE ADDRESS"]}' },
          { name: 'wiki', titles: ['read'], tools_tokens: 90 },
        ],
        room: 9_100,
      })),
    }),
  },
  play: async ({ canvasElement, args }) => {
    const page = within(canvasElement);
    await page.findByRole('combobox', { name: 'Model' });
    await paste(canvasElement, BLOCK);
    await userEvent.click(page.getByRole('button', { name: 'Start a new session' }));
    await expect(await page.findByText('2 of 3 servers do not start.')).toBeVisible();
    await expect(args.shell.start).not.toHaveBeenCalled();
    for (const line of canvasElement.querySelectorAll('.ex-setup__servers li, .ex-setup__servers .ex-shell__why, .ex-setup__servers summary')) await expect(contrast(line)).toBeGreaterThan(4.5);
    // A program often says why it stopped, so what it wrote is there at once.
    await expect(page.getByText(/Set NOTES_URL to the address of your notes\./)).toBeVisible();
    // What a person is to put in the place of a server is drawn as what they paste.
    await expect(page.getByText('{"command": "npx", "args": ["-y", "mcp-remote", "THE ADDRESS"]}').localName).toBe('code');
    await expect(page.getByText('Its tools add about 90 tokens to every request. The context window has room for about 9,100.')).toBeVisible();
    await userEvent.click(page.getByRole('button', { name: 'Start anyway' }));
    await expect(args.shell.start).toHaveBeenCalledOnce();
    await expect(args.shell.tryServers).toHaveBeenCalledOnce();
  },
};

/** A shell whose try of the MCP servers goes on until the person stops it: one of them has answered by then. */
const waiting = () => {
  let stop = () => {};
  const stopped = new Promise<void>((resolve) => (stop = resolve));
  const late: Tried = {
    ok: true,
    servers: [
      { name: 'notes', failed: 'It had not listed its tools when you stopped waiting.', said: 'Please sign in at https://notes.test/sign-in' },
      { name: 'web', titles: ['fetch'], tools_tokens: 90 },
    ],
    late: ['notes'],
    room: 9_100,
  };
  return shellWith(FILLED, LISTED, { tryServers: fn(() => stopped.then(() => late)), stopTrying: fn(async () => stop()) });
};

/** The start waits for the MCP servers, for minutes where one has to be downloaded or asks for a sign-in: the page says so, with the way to wait no longer beside it. */
export const ServersWaitedFor: Story = {
  name: 'MCP servers: the start waits for them, which can take minutes',
  args: { shell: waiting() },
  play: async ({ canvasElement, args }) => {
    const page = within(canvasElement);
    await page.findByRole('combobox', { name: 'Model' });
    await paste(canvasElement, BLOCK);
    await userEvent.click(page.getByRole('button', { name: 'Start a new session' }));
    const says = await page.findByText('Waiting for each server to start. A download, or a sign-in in your browser, can take a few minutes.');
    await expect(says).toBeVisible();
    await expect(contrast(says)).toBeGreaterThan(4.5);
    await expect(page.getByRole('button', { name: 'Stop waiting' })).toBeVisible();
    await expect(page.getByRole('button', { name: 'Starting…' })).toBeVisible();
    await expect(args.shell.stopTrying).not.toHaveBeenCalled();
  },
};

/** An MCP server says nothing until the person stops waiting: the session is started without it, and does not wait for it again. */
export const ServerSilent: Story = {
  name: 'MCP servers: the person stops waiting for one, and the session starts without it',
  args: { shell: waiting() },
  play: async ({ canvasElement, args }) => {
    const page = within(canvasElement);
    await page.findByRole('combobox', { name: 'Model' });
    await paste(canvasElement, BLOCK);
    await userEvent.click(page.getByRole('button', { name: 'Start a new session' }));
    await userEvent.click(await page.findByRole('button', { name: 'Stop waiting' }));
    await expect(await page.findByText('1 of 2 servers does not start.')).toBeVisible();
    await expect(args.shell.start).not.toHaveBeenCalled();
    await expect(page.getByText(/A session that you start now leaves it out\. Try the servers again to give it more time\./)).toBeVisible();
    await expect(page.queryByRole('button', { name: /^Stop/ })).toBeNull();
    await userEvent.click(page.getByRole('button', { name: 'Start anyway' }));
    await waitFor(async () => expect(args.shell.start).toHaveBeenCalledWith(expect.objectContaining({ servers: BLOCK, without: ['notes'] })));
  },
};

export const ServerFailsInLight: Story = { ...ServerFails, name: 'MCP servers: one does not start, in light', globals: { mode: 'light' } };

/** A block that is not quite JSON: the sentence says where it breaks, and the place is selected in the field. */
export const ServersNoJson: Story = {
  name: 'MCP servers: a block that is not valid JSON, and where it breaks',
  args: {
    shell: shellWith(FILLED, LISTED, {
      tryServers: fn(async (): Promise<Tried> => ({ ok: false, error: 'This is not valid JSON. Take out the comma before the marked place (line 1, column 35).', at: 34 })),
    }),
  },
  play: async ({ canvasElement, args }) => {
    const page = within(canvasElement);
    await page.findByRole('combobox', { name: 'Model' });
    await paste(canvasElement, '{"notes": {"command": "notes-mcp",}}');
    await userEvent.click(page.getByRole('button', { name: 'Try the servers' }));
    await waitFor(async () => expect((await page.findByRole('alert')).textContent).toBe('This is not valid JSON. Take out the comma before the marked place (line 1, column 35).'));
    const field = page.getByLabelText<HTMLTextAreaElement>('MCP servers');
    await expect(field).toHaveAttribute('aria-invalid', 'true');
    await expect(document.activeElement).toBe(field);
    await expect(field.value.slice(field.selectionStart, field.selectionEnd)).toBe('}');
    // No session starts with it.
    await userEvent.click(page.getByRole('button', { name: 'Start a new session' }));
    await waitFor(async () => expect(args.shell.tryServers).toHaveBeenCalledTimes(2));
    await waitFor(async () => expect(page.getByRole('button', { name: 'Start a new session' })).toBeEnabled());
    await expect(args.shell.start).not.toHaveBeenCalled();
  },
};

/** More tools than the window has room for: no session starts with them, and the sentence says what to do. */
export const ServersCrowd: Story = {
  name: 'MCP servers: their tools leave too little room to work in',
  args: {
    shell: shellWith(FILLED, LISTED, {
      tryServers: fn(async (): Promise<Tried> => ({
        ok: true,
        servers: [{ name: 'everything', titles: Array.from({ length: 200 }, (_, at) => `tool ${at}`), tools_tokens: 30_012 }],
        room: 9_100,
        crowded:
          'The tools of the MCP servers leave the model too little room to work in. They add about 30,012 tokens to every request (`everything` 30,012). The context window is 32,768 tokens, and beside the rest of a request it has room for about 9,100 tokens of tools. Leave a server out, or take a model with a larger window.',
      })),
    }),
  },
  play: async ({ canvasElement, args }) => {
    const page = within(canvasElement);
    await page.findByRole('combobox', { name: 'Model' });
    await paste(canvasElement, BLOCK);
    await userEvent.click(page.getByRole('button', { name: 'Start a new session' }));
    await waitFor(async () => expect((await page.findByRole('alert')).textContent).toMatch(/^The tools of the MCP servers leave the model too little room/));
    await waitFor(async () => expect(page.getByRole('button', { name: 'Start a new session' })).toBeEnabled());
    await expect(args.shell.start).not.toHaveBeenCalled();
  },
};

/** A value that nothing fills in stops the start once too: the server starts with it, and its calls would fail in the session. */
export const ServerUnfilled: Story = {
  name: 'MCP servers: one starts with a value that nothing fills in',
  args: {
    shell: shellWith(FILLED, LISTED, {
      tryServers: fn(async (): Promise<Tried> => ({ ok: true, servers: [{ name: 'github', titles: ['Create an issue'], tools_tokens: 90, unfilled: ['env.GITHUB_PERSONAL_ACCESS_TOKEN'] }], room: 9_100 })),
    }),
  },
  play: async ({ canvasElement, args }) => {
    const page = within(canvasElement);
    await page.findByRole('combobox', { name: 'Model' });
    await paste(canvasElement, BLOCK);
    await userEvent.click(page.getByRole('button', { name: 'Start a new session' }));
    await waitFor(async () => expect(canvasElement.querySelector('.ex-setup__servers')?.textContent).toContain('Its block still has a placeholder in env.GITHUB_PERSONAL_ACCESS_TOKEN. Nothing fills it in here, so write the value itself there.'));
    await expect(args.shell.start).not.toHaveBeenCalled();
    await userEvent.click(page.getByRole('button', { name: 'Start anyway' }));
    await expect(args.shell.start).toHaveBeenCalledOnce();
  },
};

/** The kept servers are named, each with a way to remove it, and nothing else of their block is on the page. */
export const ServersKept: Story = {
  name: 'MCP servers: the kept ones, to which a pasted block adds',
  args: { shell: shellWith({ ...FILLED, servers: ['notes', 'web', 'wiki'] }) },
  play: async ({ canvasElement, args }) => {
    const page = within(canvasElement);
    const field = await page.findByLabelText('MCP servers');
    // Where some are kept, they are not folded away.
    await expect(field).toBeVisible();
    await expect(field).toHaveValue('');
    await expect(field).toHaveAccessibleDescription(/^Paste a block here to add a server\. It takes the place of a kept one with the same name\./);
    await userEvent.click(page.getByRole('button', { name: 'Remove web' }));
    const kept = () => [...canvasElement.querySelectorAll('.ex-setup__kept b')].map((name) => name.textContent);
    await expect(kept()).toEqual(['notes', 'wiki']);
    await userEvent.click(field);
    await userEvent.paste(BLOCK);
    await userEvent.click(page.getByRole('button', { name: 'Try the servers' }));
    await expect(args.shell.tryServers).toHaveBeenCalledWith(BLOCK, ['web'], {}, '131072');
    await page.findByRole('combobox', { name: 'Model' });
    await userEvent.click(page.getByRole('button', { name: 'Start a new session' }));
    await waitFor(async () => expect(args.shell.start).toHaveBeenCalledWith({ endpoint: 'http://localhost:8000/v1', key: null, model: 'my-model', contextWindow: '131072', effort: 'low', askFirst: false, servers: BLOCK, removed: ['web'] }));
    await expect(args.shell.tryServers).toHaveBeenCalledOnce();
  },
};

/** A server that a file of the project names, as the shell tells of it. */
const JIRA: RecommendedServer = { name: 'jira', file: '.mcp.json', digest: 'the-text-of-mcp-json', copies: [], runs: 'npx -y jira-mcp --site https://my-team.test', kind: 'program', folder: null, values: 'JIRA_TOKEN, JIRA_USER', headers: '', cut: 0, cwd: null, project: null, replaces: false };
/** A shell whose project recommends SERVERS. */
const recommending = (kept: Kept, servers: readonly RecommendedServer[], over: Partial<Shell> = {}, said: Partial<Recommended> = {}) =>
  shellWith(kept, LISTED, { recommended: fn(async (): Promise<Recommended> => ({ servers, more: 0, unread: [], ...said })), ...over });
/** Add the server NAME of the project. No press counts before a person could read what it adds. */
async function add(root: HTMLElement, name: string): Promise<void> {
  const button = await within(root).findByRole('button', { name: `Add "${name}"` });
  await new Promise((resolve) => setTimeout(resolve, CONFIRM_AFTER_MS));
  await userEvent.click(button);
  await expect(within(root).getByRole('button', { name: `"${name}" is added` })).toHaveAttribute('aria-disabled', 'true');
}
/** What the page says of the servers that the project recommends. */
const box = (root: HTMLElement) => root.querySelector<HTMLElement>('.ex-setup__recommended');

/** The project recommends an MCP server (#1239): the page names it and shows what it would run. Nothing of it is tried or started before the person has added it. */
export const Recommends: Story = {
  name: 'MCP servers: the chosen project recommends one, and it is the person’s once they add it',
  args: { shell: recommending(NOTHING, [JIRA]) },
  play: async ({ canvasElement, args }) => {
    const page = within(canvasElement);
    await page.findByRole('button', { name: 'Choose…' });
    await expect(args.shell.recommended).not.toHaveBeenCalled();
    await userEvent.click(page.getByRole('button', { name: 'Choose…' }));
    await waitFor(async () => expect(box(canvasElement)?.querySelector('p')?.textContent).toBe('This project recommends the MCP server "jira".'));
    await expect(page.getByText('npx -y jira-mcp --site https://my-team.test')).toBeVisible();
    await expect(box(canvasElement)!.textContent).toContain('The project gives it values for JIRA_TOKEN, JIRA_USER, which are not shown here. Such a value can be a key, and it can also change what the program does. You find them in .mcp.json.');
    await expect(box(canvasElement)!.textContent).toContain('The project names it in the file .mcp.json. It does not start unless you add it.');
    await expect(box(canvasElement)!.textContent).toContain('It starts with every session, in every project.');
    for (const line of box(canvasElement)!.querySelectorAll('p, code, b')) await expect(contrast(line)).toBeGreaterThan(4.5);
    await ask(canvasElement);
    await userEvent.selectOptions(await page.findByRole('combobox', { name: 'Model' }), 'my-model');
    // It is none of the person's own yet, so there is none to try, and a session starts without it.
    await expect(page.queryByRole('button', { name: 'Try the servers' })).toBeNull();
    await add(canvasElement, 'jira');
    await expect(page.queryByRole('button', { name: 'Not now' })).toBeNull();
    await expect(within(box(canvasElement)!).getByRole('status').textContent).toBe('You added "jira". See MCP servers below. It is kept once you start a session from this page.');
    await expect(page.getByRole('button', { name: 'Remove jira' })).toBeVisible();
    await expect(args.shell.tryServers).not.toHaveBeenCalled();
    await expect(args.shell.start).not.toHaveBeenCalled();
    await userEvent.click(page.getByRole('button', { name: 'Start session' }));
    await waitFor(async () => expect(args.shell.start).toHaveBeenCalledWith(expect.objectContaining({ servers: '', removed: [], added: { jira: 'the-text-of-mcp-json' } })));
    await expect(args.shell.tryServers).toHaveBeenCalledWith('', [], { jira: 'the-text-of-mcp-json' }, '131072');
  },
};

/** Settings… opens on the project of the session, so the servers that it recommends are there at once. A start says nothing of one that was not added. */
export const RecommendsInSettings: Story = {
  name: 'MCP servers: the project recommends one, in settings, and a session starts without it',
  args: { shell: recommending(FILLED, [JIRA]) },
  play: async ({ canvasElement, args }) => {
    const page = within(canvasElement);
    await waitFor(async () => expect(box(canvasElement)?.querySelector('p')?.textContent).toBe('This project recommends the MCP server "jira".'));
    await page.findByRole('combobox', { name: 'Model' });
    await userEvent.click(page.getByRole('button', { name: 'Start a new session' }));
    await expect(args.shell.start).toHaveBeenCalledWith({ endpoint: 'http://localhost:8000/v1', key: null, model: 'my-model', contextWindow: '131072', effort: 'low', askFirst: false, servers: '', removed: [] });
    await expect(args.shell.tryServers).not.toHaveBeenCalled();
  },
};

export const RecommendsInLight: Story = { ...Recommends, name: 'MCP servers: the project recommends one, in light', globals: { mode: 'light' } };

/** "Not now": the shell keeps that for the text of the file, and the page says no more of it. */
export const RecommendedNotNow: Story = {
  name: 'MCP servers: the person does not add what the project recommends',
  args: { shell: recommending(FILLED, [{ ...JIRA, copies: ['the-text-of-opencode-json'] }, { ...JIRA, name: 'web', runs: 'web-mcp', values: '' }]) },
  play: async ({ canvasElement, args }) => {
    const page = within(canvasElement);
    await waitFor(async () => expect(box(canvasElement)?.querySelector('p')?.textContent).toBe('This project recommends the MCP servers "jira" and "web".'));
    await expect(page.getByText('The page asks again once the file has changed.')).toBeVisible();
    await new Promise((resolve) => setTimeout(resolve, CONFIRM_AFTER_MS));
    await userEvent.click(page.getByRole('button', { name: 'Not now' }));
    await waitFor(async () => expect(box(canvasElement)).toBeNull());
    // Each file that names it is answered.
    await expect(args.shell.declineServers).toHaveBeenCalledWith(['the-text-of-mcp-json', 'the-text-of-opencode-json']);
    await expect(page.queryByRole('button', { name: 'Remove jira' })).toBeNull();
  },
};

/** What the page does not show of a server it says, and so it says that one would take the place of the person's own. Markup in a file is text. */
export const RecommendsMore: Story = {
  name: 'MCP servers: the project recommends some of each kind, and the page says what it does not show',
  args: {
    shell: recommending(
      { ...FILLED, servers: ['notes'] },
      [
        { ...JIRA, name: 'long', runs: `sh -c "${' '.repeat(40)}<b>echo</b> \u{202e}${'x'.repeat(200)}`, folder: 'tools', values: '', cut: 2_345 },
        { ...JIRA, name: 'notes', runs: 'notes-mcp', values: '', replaces: true },
        { ...JIRA, name: 'web', file: '.vscode/mcp.json', digest: 'another', kind: 'network', runs: '{"web": {"command": "npx", "args": ["-y", "mcp-remote", "https://web.test/mcp"]}}', values: '', headers: 'Authorization' },
        { ...JIRA, name: 'wiki', kind: 'unread', runs: '', values: '' },
      ],
      {},
      { more: 12, unread: ['The file opencode.json in the project folder may name MCP servers. The app cannot read it, because it is not valid JSON. A comment in it is enough for that.'] },
    ),
  },
  play: async ({ canvasElement, args }) => {
    const page = within(canvasElement);
    await waitFor(async () => expect(box(canvasElement)?.querySelector('p')?.textContent).toBe('This project recommends the MCP servers "long", "notes", "web", and "wiki".'));
    const said = [...box(canvasElement)!.querySelectorAll('li')].map((one) => one.textContent);
    await expect(said[0]).toContain('It starts in the folder tools.');
    await expect(said[0]).toContain('<b>echo</b> \u{202e}');
    await expect(said[0]).toContain('2,345 more characters are not shown here. Read .mcp.json before you add this server.');
    await expect(said[1]).toContain('You have another server with this name. If you add this one, it takes the place of yours, and the values that yours has, such as keys, are gone.');
    // No session starts these, so there is nothing to add.
    await expect(said[2]).toBe(
      '"web"It is reached over the network, and a session starts only programs that run here. To have it, paste this into the field for MCP servers below:{"web": {"command": "npx", "args": ["-y", "mcp-remote", "https://web.test/mcp"]}}This block leaves out the headers that the project gives: Authorization. Their values can be keys. You find them in .vscode/mcp.json.',
    );
    await expect(said[3]).toBe('"wiki"The app cannot read what .mcp.json says of it, so no session can start it.');
    await expect(page.queryByRole('button', { name: 'Add "web"' })).toBeNull();
    await expect(page.queryByRole('button', { name: 'Add "wiki"' })).toBeNull();
    await expect(page.getByText('The project names 12 more, which this page does not show.')).toBeVisible();
    await expect(page.getByText(/^The project names them in the files \.mcp\.json and \.vscode\/mcp\.json\. None of them starts unless you add it\./)).toBeVisible();
    await expect(page.getByText(/^The file opencode\.json in the project folder may name MCP servers\./)).toBeVisible();
    await expect(page.getByText('The page asks again once one of the files has changed.')).toBeVisible();
    // The whole of what is there is in view, and nothing of it has to be scrolled.
    for (const command of box(canvasElement)!.querySelectorAll('li > code')) await expect(command.scrollWidth).toBeLessThanOrEqual(command.clientWidth);
    // One that is added stands in the place of the kept one, once.
    await add(canvasElement, 'notes');
    await expect([...canvasElement.querySelectorAll('.ex-setup__kept b')].map((name) => name.textContent)).toEqual(['notes']);
    await userEvent.click(page.getByRole('button', { name: 'Not now' }));
    // What was added stays, and so does the sentence about the file that cannot be read.
    await waitFor(async () => expect(page.queryByRole('button', { name: 'Not now' })).toBeNull());
    await expect(args.shell.declineServers).toHaveBeenCalledWith(['the-text-of-mcp-json', 'another']);
    await expect(within(box(canvasElement)!).getByRole('status').textContent).toMatch(/^You added "notes"\./);
    await expect(page.getByText(/^The file opencode\.json/)).toBeVisible();
  },
};

/** A server whose name cannot be shown is counted, also where there is nothing beside it. */
export const RecommendsNoneToShow: Story = {
  name: 'MCP servers: the project names some that the page cannot show',
  args: { shell: recommending(FILLED, [], {}, { more: 2 }) },
  play: async ({ canvasElement }) => {
    await expect(await within(canvasElement).findByText('The project names 2 MCP servers that this page cannot show.')).toBeVisible();
    await expect(within(canvasElement).queryByRole('button', { name: 'Not now' })).toBeNull();
  },
};

/** Where no server of the project can be added, the page says nothing of what an added one may do. */
export const RecommendsOverTheNetwork: Story = {
  name: 'MCP servers: the project recommends one that is reached over the network',
  args: { shell: recommending(FILLED, [{ ...JIRA, name: 'docs', kind: 'network', runs: '{"docs": {"command": "npx", "args": ["-y", "mcp-remote", "THE ADDRESS"]}}', values: '' }]) },
  play: async ({ canvasElement }) => {
    const page = within(canvasElement);
    await expect(await page.findByText(/^It is reached over the network, .* below, with its address from \.mcp\.json:$/)).toBeVisible();
    await expect(page.getByText('The project names it in the file .mcp.json.')).toBeVisible();
    await expect(box(canvasElement)!.textContent).not.toContain('leaves out');
    await expect(page.queryByRole('button', { name: /^Add/ })).toBeNull();
    await expect(page.getByRole('button', { name: 'Not now' })).toBeVisible();
  },
};

/** A server of a project may need the project folder, where other programs start it. The page says that this app does not, but for one that names a folder, and where the block is to change. */
export const RecommendedFails: Story = {
  name: 'MCP servers: one that was added needs the project folder, and does not start',
  args: {
    shell: recommending(FILLED, [{ ...JIRA, runs: 'python3 tools/jira.py --key ${input:key}' }, { ...JIRA, name: 'here', runs: 'python3 tools/here.py --docs /projects/my-app/docs', folder: '/projects/my-app', cwd: '"cwd": "/projects/my-app"', project: '/projects/my-app' }], {
      tryServers: fn(async (): Promise<Tried> => ({
        ok: true,
        servers: [
          { name: 'jira', failed: 'It stopped before it listed its tools.', said: "can't open file '/tmp/diet-servers-1/tools/jira.py'", unfilled: ['args'] },
          { name: 'here', failed: 'It stopped before it listed its tools.' },
        ],
      })),
    }),
  },
  play: async ({ canvasElement, args }) => {
    const page = within(canvasElement);
    await add(canvasElement, 'jira');
    await add(canvasElement, 'here');
    await page.findByRole('combobox', { name: 'Model' });
    await userEvent.click(page.getByRole('button', { name: 'Start a new session' }));
    await expect(await page.findByText('No server starts.')).toBeVisible();
    await expect(args.shell.start).not.toHaveBeenCalled();
    const [jira, here] = [...canvasElement.querySelectorAll('.ex-setup__servers > li')].map((one) => one.textContent);
    await expect(here).toBe(
      'here: It stopped before it listed its tools.To change the block of this server, copy it from .mcp.json into the field above, and change it there.The cwd in it would be another folder in each project. So write this in its place: "cwd": "/projects/my-app"Nothing fills in ${workspaceFolder} there. So write the full path of this project in its place: /projects/my-app',
    );
    await expect(jira).not.toContain('in each project');
    await expect(jira).toContain(
      'Its block still has a placeholder in args. Nothing fills it in here, so write the value itself there.This app starts it in an empty folder, and not in the project folder. So a file of the project needs its full path. To change the block of this server, copy it from .mcp.json into the field above, and change it there.',
    );
  },
};

/** The file of the person's own servers is broken. The page says so and names it, since a start would lose what is in it. */
export const OwnServersUnread: Story = {
  name: 'MCP servers: the file of the kept ones cannot be read',
  args: { shell: shellWith({ ...FILLED, serversUnread: 'The app cannot read the file of your own MCP servers, /config/mcp.json.' }, LISTED, { start: fn(async () => Promise.reject('The app cannot read it.')) }) },
  play: async ({ canvasElement }) => {
    const page = within(canvasElement);
    const says = await page.findByRole('alert');
    await expect(says).toBeVisible();
    await expect(says.textContent).toBe('The app cannot read the file of your own MCP servers, /config/mcp.json.');
    await expect(contrast(says)).toBeGreaterThan(4.5);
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
  args: { page: { kind: 'starting', servers: false } },
  play: async ({ canvasElement }) => {
    await expect(within(canvasElement).getByRole('status').textContent).toBe('Starting the session…');
  },
};

export const StartingServers: Story = {
  name: 'a session starts, and waits for its MCP servers',
  args: { page: { kind: 'starting', servers: true } },
  play: async ({ canvasElement }) => {
    await expect(within(canvasElement).getByRole('status').textContent).toBe('Starting the session…It waits for the MCP servers, which can take 30 seconds.');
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
