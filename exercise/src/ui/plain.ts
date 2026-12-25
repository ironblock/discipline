/**
 * What the plain page says of a session (`Plain.tsx`): what each call did, what the model does now, which files a turn
 * changed, how full the context is, and what a person can do next where a turn ended short. Pure, so that each is a case in
 * a test.
 */

import type { FileRef, FileStays } from '../drive/log.ts';
import { BACKGROUND_OUTPUT_MOST } from '../drive/log.ts';
import type { Command, Link } from '../drive/transport.ts';
import type { AssistantNode, EffortNode, Folded, ModelNode, OffTrunk, ServerNode, Session, SettledNode, ShellNode, ToolNode, TrunkNode, UndoneNode, UserNode } from '../session/fold.ts';
import { count } from './format.ts';
import { gaugeOf, gaugeSaid } from './gauge.ts';
import { DEFAULT_EFFORT } from './levels.ts';
import { callOf, callRefusalOf, settleOf, stopOf } from './sets.ts';
import { capturingOf } from './stateWords.ts';
import { changesIn, editOf, landing, unnamedIn, writeOf } from './work.ts';
import type { Change } from './work.ts';

/** How long something took, or has taken so far, in whole seconds: a count that a person reads, and that seldom moves. */
export function lasted(ms: number): string {
  const s = Math.max(0, Math.floor(ms / 1000));
  if (s < 60) return `${s} s`;
  const m = Math.floor(s / 60);
  if (m < 60) return s % 60 === 0 ? `${m} min` : `${m} min ${s % 60} s`;
  return m % 60 === 0 ? `${m / 60} h` : `${Math.floor(m / 60)} h ${m % 60} min`;
}

/** TEXT, which another part of the page writes in small letters and with no end, as a sentence. */
export function asSentence(text: string): string {
  const begun = text.charAt(0).toUpperCase() + text.slice(1);
  return /[.!?…]$/.test(begun) ? begun : `${begun}.`;
}

/** What a session is called: the first line of the first thing that the person said in it. */
export function titleOf(session: Pick<Session, 'eras'>): string | undefined {
  for (const era of session.eras)
    for (const node of era.nodes)
      if (node.kind === 'user') return node.text.split('\n').find((line) => line.trim() !== '')?.trim();
  return undefined;
}

/** From how much of what the context may hold it is said how full it is: before that it is no concern of the person's. */
const MATTERS = 0.75;

/** How full the context is, once that matters, and the sentence behind the number. */
export function fullness(session: Pick<Session, 'eras' | 'levers' | 'window' | 'windowBy'>): { readonly percent: number; readonly said: string } | undefined {
  const gauge = gaugeOf(session);
  const most = gauge?.rebuildAt ?? gauge?.window;
  if (gauge === undefined || most === undefined || gauge.used < most * MATTERS) return undefined;
  return { percent: Math.min(100, Math.round((100 * gauge.used) / most)), said: gaugeSaid(gauge) };
}

// ------------------------------------------------------------------ what a call did

/** The words for a tool: while it runs, once it ran, and what "did not" and "could not" go before. */
const WORDS: Readonly<Record<string, readonly [doing: string, done: string, verb: string]>> = {
  bash: ['Running', 'Ran', 'run'],
  read: ['Reading', 'Read', 'read'],
  edit: ['Editing', 'Edited', 'edit'],
  write: ['Writing', 'Wrote', 'write'],
  grep: ['Searching for', 'Searched for', 'search for'],
  glob: ['Looking for', 'Looked for', 'look for'],
};

/** Why a call did not run, where the drive refused it. */
const NOT_RUN: Readonly<Record<string, string>> = {
  not_allowed: 'it is not allowed here',
  max_steps: 'the turn had taken all the steps that it may',
  unparsable: 'what the model wrote could not be read',
  unknown_tool: 'there is no such tool',
  denylist: 'it is on the list of what is never run',
  declined: 'you said no',
  server_gone: 'its server has stopped',
};

/** How a command that was left running in the background goes on. */
const IN_THE_BACKGROUND: Readonly<Record<string, string>> = {
  completed: 'ended in the background',
  failed: 'failed in the background',
  cancelled: 'was stopped in the background',
  cut: 'still ran when the session stopped',
};

/** How much a command may print in the background, as a person reads it. */
export const OUTPUT_LIMIT = `${BACKGROUND_OUTPUT_MOST / 1024 ** 3} GB`;

/** What a call did, as its one line says it. */
export interface Deed {
  /** What was done, and what to: a command, a path. Nothing, where a server's tool was given no short text. */
  readonly did: string;
  readonly what: string;
  /** The tool of an MCP server that did it, as the server calls it for a person, and the server. */
  readonly tool?: { readonly title: string; readonly server: string };
  /** What is said after that of how it ended, when there is something to say. */
  readonly ended?: string;
  /** It did not do what it was asked to. */
  readonly failed: boolean;
}

/**
 * Whether a call that was stopped had begun, as far as the log says. The log says how a command was confined only if it had
 * (`outcome_keys`, diet/src/formats/log.rs), and a script that is played says `unrecorded` of one that it stops while it
 * runs. The other tools here do all of their work or none. Nothing says it of a tool that this page does not know, or of a
 * call that the session ended over.
 */
export function hadBegun(node: Pick<ToolNode, 'tool' | 'outcome' | 'confinement' | 'unanswered'>): boolean | undefined {
  if (node.outcome !== 'cancelled') return undefined;
  if (node.unanswered) return false;
  if (node.confinement?.confined || node.confinement?.isolation === 'unrecorded') return true;
  return Object.hasOwn(WORDS, node.tool) ? false : undefined;
}

/** How long a text may be that a call was given, to stand in its line. */
const SHORT = 200;

/** What a call to a server's tool was given, a line for each argument. As the model wrote it, where that is no object. */
export function givenOf({ args, arguments: written }: Pick<ToolNode, 'args' | 'arguments'>): string {
  const names = Object.keys(args);
  if (names.length === 0) return /^\s*\{\s*\}\s*$/.test(written) ? '' : written;
  return names.map((name) => `${name}: ${typeof args[name] === 'string' ? args[name] : JSON.stringify(args[name], null, 2)}`).join('\n');
}

/** The first short text that a call to a server's tool was given, which most often names what it is about. */
const aboutOf = ({ args }: Pick<ToolNode, 'args'>): string | undefined =>
  Object.values(args).find((value): value is string => typeof value === 'string' && value.trim() !== '' && value.length <= SHORT && !value.includes('\n'));

/** What NODE's line says. ASKS: it waits for the person's yes. */
export function deedOf(node: ToolNode, asks = false): Deed {
  return node.served ? { ...saidOf(node, asks), tool: node.served } : saidOf(node, asks);
}

function saidOf(node: ToolNode, asks: boolean): Deed {
  const call = node.arguments === '' || Object.keys(node.args).length > 0 ? callOf(node.tool, node.args) : undefined;
  const file = node.tool === 'edit' ? editOf(node.args) : node.tool === 'write' ? writeOf(node.args) : undefined;
  // A long file may be cut off as it is written, and its path is whole by then.
  const path = file?.path ?? (node.tool === 'edit' || node.tool === 'write' ? pathSoFar(node.arguments) : undefined);
  const said = path ?? (call?.known === true && Object.hasOwn(WORDS, node.tool) ? call.text : undefined);
  const known = said !== undefined;
  const [doing, done, verb] = known ? WORDS[node.tool]! : (['Using', 'Used', 'use'] as const);
  const what = said ?? (node.served ? (aboutOf(node) ?? '') : node.tool);
  if (asks) return { did: `Wants to ${verb}`, what, failed: false };
  if (node.tool === 'propose_phase_transition') {
    const to = node.args['to'];
    const ruled = node.ruled === undefined ? {} : { ended: node.ruled.choice === 'stay' ? 'you said not yet' : 'you said yes' };
    return { did: 'Asked to move on to', what: typeof to === 'string' ? to : 'another phase', ...ruled, failed: false };
  }
  if (node.running) return { did: node.copying ? `Waiting to ${verb}` : doing, what, failed: false };
  const { background } = node;
  if (background) {
    const status = background.status;
    const went = status === undefined ? 'runs in the background' : (IN_THE_BACKGROUND[status] ?? `${status} in the background`);
    const how = background.outgrown ? `${went}, because it had printed more than ${OUTPUT_LIMIT}` : went;
    const bad = status === 'failed' || (background.exit !== undefined && background.exit !== 0);
    return { did: 'Started', what, ended: bad && background.exit !== undefined ? `${how}, exit ${background.exit}` : how, failed: bad };
  }
  // What the drive never began did not happen, and is never said to have. Where the log leaves it open, so does the line.
  const never = `Did not ${verb}`;
  const unsure = 'Did not finish';
  switch (node.outcome) {
    case 'refused':
      return { did: never, what, ended: node.refusal === undefined ? 'it was refused' : (NOT_RUN[node.refusal] ?? callRefusalOf(node.refusal).label), failed: true };
    case 'capped':
      return { did: never, what, ended: 'the answer was cut off before it could run', failed: true };
    case 'cancelled': {
      const begun = hadBegun(node);
      if (begun) return { did: done, what, ended: 'it was stopped', failed: false };
      return { did: begun === false ? never : unsure, what, ended: 'the turn was stopped', failed: false };
    }
    case 'cut':
      return { did: unsure, what, ended: 'the session stopped first', failed: false };
    case 'command_failed':
      return { did: done, what, ended: 'it failed in the sandbox', failed: true };
    case 'output_too_large':
      return { did: done, what, ended: 'what it gave was too large to keep', failed: true };
    default:
  }
  if ((node.tool === 'edit' || node.tool === 'write') && landing(node) === 'failed') {
    const why = notEdited(node);
    return { did: `Could not ${verb}`, what, ...(why !== undefined ? { ended: why } : {}), failed: true };
  }
  const wrong = servedBadly(node);
  if (wrong !== undefined) return { did: done, what, ended: `it ${wrong}`, failed: true };
  if (node.timedOutMs !== undefined) return { did: done, what, ended: `it was stopped after ${lasted(node.timedOutMs)}, the longest it may run`, failed: true };
  if (node.exit !== undefined && node.exit !== 0) return { did: done, what, ended: `failed, exit ${node.exit}`, failed: true };
  return { did: done, what, failed: false };
}

/** How the tool begins that tells the model why it changed nothing (`diet/src/drive/standard.rs`), and that for a person. */
const NOT_EDITED: readonly (readonly [begins: RegExp, says: string])[] = [
  [/^Failed to edit, 0 occurrences found /, 'the text to change is not in the file'],
  [/^Failed to edit\. Found \d+ occurrences /, 'the text to change is there more than once'],
  [/^No changes to apply\. /, 'the new text is the same as the old one'],
];

/** Why an edit was not made, where that is said in a few words. */
const notEdited = ({ tool, output = '' }: Pick<ToolNode, 'tool' | 'output'>): string | undefined => (tool === 'edit' ? NOT_EDITED.find(([begins]) => begins.test(output))?.[1] : undefined);

/**
 * The words that `diet` puts before an error that a server's tool reports, and how each sentence begins that it gives in the
 * place of a result that did not come (`diet/src/drive/mcp_servers.rs`). The log does not say in another way that such a
 * call failed.
 */
const REPORTED = /^MCP tool '[^\n]*?' reported an error(?:: |\.$)/;
const NO_RESULT = '(the MCP server `';

/** That a call to a server's tool failed, as far as what it gave says so. */
export function servedBadly({ served, output = '' }: Pick<ToolNode, 'served' | 'output'>): string | undefined {
  if (!served) return undefined;
  return REPORTED.test(output) ? 'reported an error' : output.startsWith(NO_RESULT) ? 'gave no result' : undefined;
}

/** How many lines of a failure stand under its line, and how much of them at the most where no command gave it. */
const FAILURE_SHOWN = 3;
const FAILURE_LONGEST = 300;

/** Where an error came from, which JavaScript and Java write after the error, the line that Node ends with, and the mark under a place in the code. */
const TRACED = /^\s+at .+(?:\)|:\d+)$|^Node\.js v\d|^\s*[\^~]+\s*$/;

/**
 * What stands of a failure under its line, from all that the call gave: nothing where the line says why. A command says what
 * went wrong at its end, where the error stream is. A server's tool says it first, and often in one long line.
 */
export function failureOf(node: Pick<ToolNode, 'tool' | 'output' | 'stderr' | 'served'>): string {
  if (notEdited(node) !== undefined) return '';
  const lines = gaveOf(node).split('\n').filter((line) => line.trim() !== '');
  if (!node.served) {
    const said = lines.filter((line) => !TRACED.test(line));
    return (said.length > 0 ? said : lines).slice(-FAILURE_SHOWN).join('\n');
  }
  const first = [...lines.slice(0, FAILURE_SHOWN).join('\n')];
  return first.length > FAILURE_LONGEST || lines.length > FAILURE_SHOWN ? `${first.slice(0, FAILURE_LONGEST).join('').trimEnd()}…` : first.join('');
}

/**
 * How the notice begins and ends that the drive puts before an output of which it shows a part, and what stands where the rest
 * was (`diet/src/drive/output.rs`).
 */
const CUT_BEGINS = 'Tool output was too large and has been truncated.\n';
const CUT_ENDS = 'Truncated part of the output:\n';
const CUT_HERE = '\n\n---\n... [CONTENT TRUNCATED] ...\n---\n\n';

/** OUTPUT without that notice, which tells the model how to read the rest, and with a word of the page's own where that was. */
export function withoutNotice(output: string): string {
  const end = output.startsWith(CUT_BEGINS) ? output.indexOf(CUT_ENDS) : -1;
  return end < 0 ? output : output.slice(end + CUT_ENDS.length).replace(CUT_HERE, '\n\n… A part is left out here. …\n\n');
}

/**
 * All that a call gave: its output, and then what it wrote to the error stream. An error of a server's tool stands in the
 * tool's own words, and what the model is told where no result came is a sentence.
 */
export function gaveOf(node: Pick<ToolNode, 'output' | 'stderr' | 'served'>): string {
  let output = node.output === undefined ? undefined : withoutNotice(node.output);
  if (node.served && output !== undefined) output = output.startsWith(NO_RESULT) ? asSentence(output.trim().replace(/^\(|\)$/g, '').replaceAll('`', '')) : output.replace(REPORTED, '');
  return [output, node.stderr].filter((text) => text !== undefined && text !== '').join('\n');
}

/** The path that a call names, from where the model has written all of it: its ARGUMENTS may break off anywhere. */
function pathSoFar(args: string): string | undefined {
  const [, path] = /"(?:file_path|path)"\s*:\s*("(?:[^"\\]|\\.)*")/.exec(args) ?? [];
  try {
    return path === undefined ? undefined : (JSON.parse(path) as string);
  } catch {
    return undefined;
  }
}

/** How many lines of text a call's ARGUMENTS hold so far: a line's end is written as an escape there. */
const linesSoFar = (args: string): number => [...args.matchAll(/\\(.)/g)].filter(([, escaped]) => escaped === 'n').length + 1;

// ------------------------------------------------------------------ the connection

/** What is said while there is no connection, and WHY where that is known. BEGUN: there has been one, and the session is here. */
export function linkSays(link: Exclude<Link, 'live'>, why: string | undefined, begun: boolean): string {
  const because = why === undefined ? '' : `: ${why}`;
  if (link === 'lost') return `${begun ? 'The connection is lost' : 'The page cannot connect'}${because}.`;
  if (begun) return `The connection dropped${because}. The page tries again by itself.`;
  return why === undefined ? 'Connecting…' : `Connecting… ${asSentence(why)}`;
}

// ------------------------------------------------------------------ what the model does now

/** What goes on now, in a few words; and since when, where a person waits for it. */
export interface Doing {
  readonly says: string;
  readonly since?: number;
}

/** From how many new tokens a request is long to read, so that how far it is says something. */
const LONG_READ = 2_000;

/** What the session does now, at NOW on its clock. Nothing where it is the person's turn. */
export function doingOf(session: Pick<Session, 'state' | 'eras' | 'openTurn' | 'occupancy' | 'branches' | 'trunkSlot'>, now: number): Doing | undefined {
  // What an earlier turn left open, such as a call that was still being written as it was stopped, is over.
  const nodes = session.eras.flatMap((era) => era.nodes.filter((node) => 'turn' in node && node.turn === session.openTurn));
  const asked = nodes.findLast((node) => node.kind === 'user' && node.steered === undefined);
  const since = asked?.kind === 'user' ? { since: asked.endedAt } : {};
  const makesRoom = 'Making room for new messages';
  switch (session.state) {
    case 'connecting':
      return { says: 'Connecting…' };
    case 'ratify':
      return { says: makesRoom };
    case 'capture': {
      const capturing = capturingOf(session);
      return { says: capturing === 'refill' ? makesRoom : capturing === 'fork' ? 'Answering your side question' : 'The model takes notes' };
    }
    case 'turn':
      break;
    default:
      return undefined;
  }
  if (nodes.some((node) => node.kind === 'tool' && node.running && node.copying)) return { says: 'Copying the project’s files first, so that this turn can be taken back', ...since };
  const written = nodes.findLast((node) => node.kind === 'tool' && node.writing === true);
  if (written?.kind === 'tool') return { says: writes(written), ...since };
  const last = nodes.findLast((node): node is Folded<AssistantNode> => node.kind === 'assistant');
  if (last?.heldBack && now < last.heldBack.until)
    return { says: `The model server limits how often it is asked. The next try is in ${Math.ceil((last.heldBack.until - now) / 1000)} s` };
  if (last?.progress === 'prefill') {
    const fresh = last.meter ? last.meter.total - last.meter.cache : 0;
    if (last.meter && fresh >= LONG_READ) return { says: `Reading, ${Math.min(100, Math.floor((100 * (last.meter.processed - last.meter.cache)) / fresh))}%`, ...since };
  }
  if (last?.progress === 'streaming') return { says: last.text === '' && last.reasoning !== '' ? 'Thinking' : 'Writing', ...since };
  // Nothing of the turn's own runs, and a side call does: the context is being rebuilt under it.
  const rests = last !== undefined && last.progress !== 'prefill' && !nodes.some((node) => node.kind === 'tool' && node.running);
  if (rests && session.occupancy.some((holder, slot) => holder !== undefined && slot !== session.trunkSlot)) return { says: makesRoom, ...since };
  return { says: 'Working', ...since };
}

/**
 * What someone hears who does not see the page: that the model begins, that it is their turn again, and what waits for them.
 * The row's own words change many times in a minute, and are there to be read.
 */
export function heardOf(session: Pick<Session, 'state' | 'eras' | 'openTurn' | 'occupancy' | 'branches' | 'trunkSlot' | 'proposal' | 'held'>, asks: boolean): string {
  if (asks || (session.state === 'awaiting' && (session.proposal || session.held))) return 'A question waits for you.';
  switch (session.state) {
    case 'turn':
      return 'The model works.';
    case 'awaiting':
      return session.eras.some((era) => era.nodes.length > 0) ? 'It is your turn.' : '';
    case 'ended':
      return 'This session has ended.';
    default:
      return doingOf(session, 0)?.says ?? '';
  }
}

/** What the model writes, where that is a call: a file and how much of it, since a long one takes its time. */
function writes(node: ToolNode): string {
  const path = node.tool === 'write' || node.tool === 'edit' ? pathSoFar(node.arguments) : undefined;
  if (path === undefined) return node.tool === 'bash' ? 'Writing a command' : 'Writing the next step';
  const lines = linesSoFar(node.arguments);
  return node.tool === 'edit' ? `Editing ${path}` : `Writing ${path}${lines > 1 ? `, ${count(lines)} lines` : ''}`;
}

/** The commands that run in the background now. */
export function inTheBackground(session: Pick<Session, 'eras'>): readonly ToolNode[] {
  return session.eras.flatMap((era) => era.nodes.filter((node) => node.kind === 'tool' && node.background !== undefined && node.background.status === undefined)) as readonly Folded<ToolNode>[];
}

// ------------------------------------------------------------------ what a turn changed

/** The files that a turn changed, and how many more there are that the log does not name. */
export interface TurnChanges {
  readonly changes: readonly Change[];
  readonly more: number;
}

/** The files that each finished turn changed, by the last node of the turn: under it stands what came of the turn. */
export function changedByTurn(session: Pick<Session, 'eras' | 'openTurn' | 'filesChanged'>): ReadonlyMap<string, TurnChanges> {
  const turns = new Map<number, { nodes: TrunkNode[]; last: string }>();
  for (const era of session.eras)
    for (const node of era.nodes) {
      if (!('turn' in node) || node.turn === session.openTurn) continue;
      const turn = turns.get(node.turn) ?? { nodes: [], last: node.id };
      turn.nodes.push(node);
      turn.last = node.id;
      turns.set(node.turn, turn);
    }
  return new Map([...turns.values()].map(({ nodes, last }) => [last, { changes: changesIn(nodes, session.filesChanged), more: unnamedIn(nodes, session.filesChanged) }] as const).filter(([, { changes }]) => changes.length > 0));
}

/** How many lines CHANGES put in and took out; nothing where that is not known of each of them: a call replaced a whole file or every place, or the log does not count it. */
export function linesOf(changes: readonly Change[]): { readonly added: number; readonly removed: number } | undefined {
  if (changes.some((change) => change.overwritten || change.replaceAll || change.uncounted)) return undefined;
  return { added: changes.reduce((n, change) => n + change.added, 0), removed: changes.reduce((n, change) => n + change.removed, 0) };
}

// ------------------------------------------------------------------ a turn that is taken back

/** The turn that an undo takes back now, by its number; what the person had said in it, with the pictures; and its last node. */
export interface Undoable {
  readonly turn: number;
  readonly text: string;
  readonly files: readonly FileRef[];
  readonly last: string;
  /** The MCP servers whose tools ran in it, by their names. */
  readonly servers: readonly string[];
  /** It ended short, and with no answer that the button could stand beside. */
  readonly short: boolean;
  /** The person has taken back the turn after it, and has asked nothing since. */
  readonly again: boolean;
}

/** What an undo takes back now, while it is the person's turn: the last turn. None where nothing was asked in this session, or all of it is taken back. */
export function undoableIn(session: Pick<Session, 'state' | 'eras'>): Undoable | undefined {
  if (session.state !== 'awaiting') return undefined;
  const nodes = session.eras.flatMap((era) => era.nodes);
  const asked = nodes.findLastIndex((node) => node.kind === 'user' && node.steered === undefined);
  if (asked < 0) return undefined;
  const { turn } = nodes[asked] as Folded<UserNode>;
  const own = nodes.filter((node) => 'turn' in node && node.turn === turn);
  const said = own.filter((node): node is Folded<UserNode> => node.kind === 'user');
  return {
    turn,
    text: said.map(({ text }) => text).join('\n\n'),
    files: said.flatMap(({ files = [] }) => files),
    last: own.at(-1)!.id,
    servers: [...new Set(own.flatMap((node) => (node.kind === 'tool' && node.served && node.outcome !== 'refused' && node.outcome !== 'capped' ? [node.served.server] : [])))],
    short: own.at(-1)!.kind === 'settled',
    again: nodes.slice(asked).some((node) => node.kind === 'undone'),
  };
}

/** What an undo passes over, where a command or a server's tool ran: the page has to say it, since it cannot say which files these were. */
export const NOT_LOOKED_AT = 'Files that git ignores, such as .env or node_modules, are not looked at. They stay as they are.';

/** What an undo cannot take back where the tools of SERVERS ran, by the servers' names: nobody here knows what these did elsewhere. Nothing where none ran. */
export function staysElsewhere(servers: readonly string[]): string | undefined {
  if (servers.length === 0) return undefined;
  return `What the tools of ${new Intl.ListFormat('en').format(servers)} did outside the project folder, such as making a ticket, stays as it is.`;
}

/** Why a file stays as it is though the turn that changed it is taken back. */
const STAYS: Readonly<Record<FileStays, string>> = {
  'changed-since': 'it was changed after the turn',
  'not-the-turns': 'nothing shows that the model changed it',
  'changed-meanwhile': 'you or another program changed it too while the turn ran',
  older: 'it is older than the turn, and there is no other copy of it',
  'no-copy': 'there is no copy of what it was',
  'in-the-way': 'something else stands in its place now',
  unwritable: 'it could not be written',
  ignored: 'git ignores it, so there is no copy of what it was',
  outside: 'it is outside the project folder',
  'as-asked': 'you asked for that',
};

export const staysBecause = (why: FileStays): string => STAYS[why] ?? why;

/** How many files that stay have a sentence of their own under a turn that was taken back. */
export const STAYS_SHOWN = 3;

/** How many files stay as they are because the person asked for that. The ones that have no name are counted here: a command can change so many. */
const asAsked = ({ left, leftMore }: Pick<UndoneNode, 'left' | 'leftMore'>): number => {
  const named = left.filter(({ why }) => why === 'as-asked').length;
  return named > 0 ? named + leftMore : 0;
};

/** What the page says of the files that stay because the person asked for that. */
export function leftAsAsked(node: Pick<UndoneNode, 'left' | 'leftMore'>): string | undefined {
  const files = asAsked(node);
  if (files === 0) return undefined;
  return `${files === 1 ? `${node.left.find(({ why }) => why === 'as-asked')!.path} stays as it is` : `${count(files)} files stay as they are`}, as you asked.`;
}

/** That all files of a turn stay, the first of them by their PATHS, where these are known, and how many MORE there are. */
function allAsTheyAre(paths: readonly string[], more: number): string {
  const others = Math.max(0, paths.length - STAYS_SHOWN) + more;
  const names = [...paths.slice(0, STAYS_SHOWN), ...(others > 0 ? [`${count(others)} more`] : [])];
  if (names.length === 0) return 'The files stay as the turn left them.';
  if (names.length === 1) return `${names[0]} stays as the turn left it.`;
  return `${names.slice(0, -1).join(', ')} and ${names.at(-1)} stay as the turn left them.`;
}

/** What a person must know of the files of a turn that they took back: which stay as they are, and why. Nothing where each is as it was before, or as they asked. */
export function leftAsItIs({ left: all, leftMore, commit, allStay }: Pick<UndoneNode, 'left' | 'leftMore' | 'commit' | 'allStay'>): readonly string[] {
  if (allStay !== undefined) return [`${allAsTheyAre(all.map(({ path }) => path), leftMore)} ${allStay}`];
  const left = all.filter(({ why }) => why !== 'as-asked');
  const more = Math.max(0, left.length - STAYS_SHOWN) + (left.length < all.length ? 0 : leftMore);
  return [
    ...left.slice(0, STAYS_SHOWN).map(({ path, why }) => `${path} stays as it is${why === undefined ? '' : `, because ${staysBecause(why)}`}.`),
    ...(more > 0 ? [`${count(more)} more ${more === 1 ? 'file stays as it is' : 'files stay as they are'}.`] : []),
    ...(commit !== undefined ? [`The turn’s commits stay, and the last one is ${commit.slice(0, 7)}.`] : []),
  ];
}

// ------------------------------------------------------------------ what the model still has

/**
 * What the rebuild of the context that opens ERA left the model. The newest turns ride along whole, as many as a budget
 * holds, and notes stand in place of the turns before them. A short conversation stays whole.
 */
export function roomMade(session: Pick<Session, 'eras' | 'goesOnFrom'>, era: number): string {
  const made = session.eras[era]?.meditation;
  const moved = made?.phase && made.phase.from !== made.phase.to ? `The model moved on to ${made.phase.to}. ` : '';
  if (made?.notesAlone) return `${moved}The model goes on from its notes alone, because the server kept refusing. It has nothing else of the earlier session. You can still read that session, and you can go on with it again.`;
  if (rodeWhole(session, era)) return `${moved}The context was rebuilt, and the model still has all that it had.`;
  // What was said in an earlier session is not on this page. That one may go on from another.
  const there = session.goesOnFrom ? ', here or in an earlier session' : ' above';
  // The notes are what working memory holds, or a summary that the model wrote. There may be neither.
  return made?.summary || (made?.carried?.entries ?? 0) > 0
    ? `${moved}To make room, the model now works from notes on the older messages. You can still read them${there}.`
    : `${moved}To make room, the model let go of its older work. You can still read it${there}.`;
}

/**
 * Whether all that the model had rode along: each turn since the session began, and each step of the one that runs. An
 * output that an earlier rebuild cut to a line rode as that line.
 */
function rodeWhole({ eras, goesOnFrom }: Pick<Session, 'eras' | 'goesOnFrom'>, era: number): boolean {
  const made = eras[era]?.meditation;
  if (!made?.carried) return false;
  const before = eras.slice(0, era).flatMap(({ nodes }) => nodes);
  // The turns of the session that this one goes on from are not on this page, and the drive counts them too.
  const turns = (goesOnFrom?.turns ?? 0) + before.filter((node) => node.kind === 'user' && !node.steered && !node.outOfContext).length;
  if (!made.steps) return made.carried.turns === turns;
  // The drive counts the turn that runs by its steps, and not among the turns.
  const steps = before.filter((node) => node.kind === 'assistant' && node.turn === made.atTurn).length;
  return made.carried.turns === turns - 1 && made.steps.kept === steps && made.steps.collapsed === 0;
}

// ------------------------------------------------------------------ another model, another level of effort

/** Which model answers from here on, which HOLDS so much; and what the next message costs, until one has gone to it. */
export function modelChanged(node: ModelNode, holds: string): readonly [string, string?] {
  const what = `The model is ${node.again ? `still ${node.to}` : `${node.to} from here on`}. ${asSentence(holds)}`;
  return node.unread ? [what, `The next message is read from the start by ${node.to}, because the server has nothing of the conversation ready for it.`] : [what];
}

/** Which level of effort is asked for from here on, or which one the server refused; and what the next message may cost. */
export function effortChanged(node: EffortNode): readonly [string, string?] {
  const after = node.to ?? DEFAULT_EFFORT;
  if (node.refused) {
    const { by, said } = node.refused;
    const what = `${by ?? 'The server'} refused the effort ${node.was}. ${by === undefined ? 'The session goes on' : 'It was asked again'} at ${after}.`;
    return said === undefined ? [what] : [what, `The server said: ${said}`];
  }
  const what = `The effort is ${after} from here on.`;
  return node.unread ? [what, 'For the next message, the server may read the whole conversation again.'] : [what];
}

// ------------------------------------------------------------------ an MCP server that is not there

/** That a server did not start, or has stopped: what that means for the session, and what more is known of it. */
export function serverGone(server: { readonly name: string; readonly failed: string } | Pick<ServerNode, 'name'>): readonly [string, string] {
  if ('failed' in server) return [`The MCP server ${server.name} did not start, so the model has none of its tools.`, server.failed];
  return [`The MCP server ${server.name} has stopped, so the model cannot use its tools any more.`, 'A new session starts it again.'];
}

/** What a person can do in the desktop app about a server that did not start: a try waits for minutes, and a session for 30 seconds. */
export const TRY_THEM = 'If it needs a download or a sign-in, open Settings… from the menu and press “Try the servers”. It has more time there.';

/** The servers whose tools the model can use now, by their names. */
export const serversThere = (servers: Session['servers']): readonly string[] => servers.filter(({ failed, stopped, tools = [] }) => failed === undefined && !stopped && tools.length > 0).map(({ name }) => name);

/** What a server offers and what that takes, in a few words. */
export function serverOffers(server: Session['servers'][number]): string {
  if (server.failed !== undefined) return `did not start: ${server.failed}`;
  const tools = server.tools?.length ?? 0;
  const offers = tools === 0 ? 'no tools' : `${count(tools)} ${tools === 1 ? 'tool' : 'tools'}, about ${count(server.tools_tokens ?? 0)} tokens in every request`;
  return server.stopped ? `stopped. It had ${offers}` : offers;
}

// ------------------------------------------------------------------ what did not reach the model, and what to do next

/** Why the model does not have a message of the person's: said under it. */
export function leftOut(why: OffTrunk): string {
  if (why === 'rolled-back') return 'The model does not have this any more, because you ended the tangent that it was said in.';
  if (why === 'refused') return 'The model does not have this message, because the server refused it.';
  if (why === 'cancelled') return 'The model does not have this message, because you stopped it before it answered.';
  return 'The model does not have this message, because the turn ended before it was answered.';
}

/** What is said under a message, or a call, that the model has without its COUNT pictures (log v60). Both pages say it in these words. */
export const picturesRefused = (count: number): string =>
  count === 1 ? 'The model did not get this picture, because the model server refused it.' : 'The model did not get these pictures, because the model server refused them.';

/** What is said under the message that found it out, where the model has none of the pictures from before it. */
export const OLDER_REFUSED = 'The model does not have the older pictures, because the model server refused them.';

/** What the box says of COUNT pictures in it that an earlier session gave back, where no words of that session stand with them. */
export const picturesGiven = (count: number): string =>
  count === 1 ? 'The picture is from the earlier session, and the model does not have it.' : 'The pictures are from the earlier session, and the model does not have them.';

/** What the box says of a message that went: each of its WORDS ends in `.png` and names no file, so no picture went along for it. */
export function noSuchFile(words: readonly string[]): string {
  const [last, ...before] = words.map((word) => `“${word}”`).reverse();
  if (before.length === 0) return `No picture went along for ${last}, because there is no such file.`;
  return `No pictures went along for ${before.reverse().join(', ')} and ${last}, because there are no such files.`;
}

/** Why a picture is not in the box again: its file is gone, another session has it, or nothing came of reading it. NAME is what its file was called, where the person attached it from this tab. */
export function noPicture(why: 'gone' | 'elsewhere' | 'unread', name?: string): string {
  const because = { gone: 'its file is gone', elsewhere: 'this session does not have it', unread: 'its file cannot be read' }[why];
  return `${name === undefined ? 'A picture' : `The picture “${name}”`} is missing here, because ${because}. Attach it again if the model needs it.`;
}

/** What the model knows of a command of the person's own, where a person must know that. OVER: the session has ended. */
export function toldOf(node: ShellNode, over: boolean): { readonly says: string; readonly lost: boolean } | undefined {
  if (node.told !== undefined) return undefined;
  if (node.refused !== undefined) return { says: 'The model does not know of this, because the server refused the message that told it. Say in your own words what it needs to know.', lost: true };
  if (node.rolledBack !== undefined) return { says: 'The model does not know of this any more, because you ended the tangent that it was told in. Say in your own words what it needs to know.', lost: true };
  if (over) return { says: 'The model was not told of this, because the session ended first.', lost: false };
  return { says: 'The model gets this with your next message.', lost: false };
}

/** How a command of the person's own ended, where it did not end by itself and well. */
export function endedOf(node: ShellNode): string | undefined {
  switch (node.outcome) {
    case 'stopped':
      return 'you stopped it';
    case 'killed':
      return 'a signal ended it';
    case 'timed-out':
      return `it was stopped after ${lasted(node.timeoutMs ?? 0)}, the longest it may run`;
    case 'not-run':
      return 'it could not run';
    case 'cut':
      return 'the session stopped before it ended';
    default:
      return node.exit !== undefined && node.exit !== 0 ? `failed, exit ${node.exit}` : undefined;
  }
}

/** How the message begins of a request that found no server (`diet/src/client/transport.rs`). */
const NO_SERVER = 'could not connect: ';

/** Why a request failed, before the words of the server or the drive. */
const FAILED: Readonly<Record<string, string>> = {
  context_overflow: 'The conversation is longer than the model can take.',
  timeout: 'The model server took too long to answer.',
  transport: 'The connection to the model server dropped.',
  refusal: 'The model refused to answer.',
  api_cap: 'This session has sent all the requests that it may.',
};

/** Why a request FAILED, and what is known of that beside the reason. The client's own words begin small, and the server's stay as they are. */
export function failedBecause({ reason, message }: NonNullable<AssistantNode['failure']>): readonly [string, string] {
  if (reason !== 'transport') return [FAILED[reason] ?? 'The request failed.', message];
  return [message.startsWith(NO_SERVER) ? 'The model server cannot be reached. Check that it is running.' : FAILED[reason]!, asSentence(message)];
}

/**
 * What left the conversation as a turn ended: the last OUTPUTS of the earlier session, which this page does not show. The
 * server refused what held them twice in a row (log v58, #1214). Both pages say it in these words.
 */
export function earlierGone(outputs: number): string {
  const [last, them] = outputs === 1 ? ['output', 'it'] : [`${outputs} outputs`, 'them'];
  return `The model no longer has the last ${last} of the earlier session, because the server refused ${them}. Your next message goes without ${them}.`;
}

/**
 * What is said where the server keeps refusing in a session that goes on from an earlier one, and has answered nothing in it
 * (#1223): what it may refuse, the way on, and what else it can be. The model has that many NOTES, and a log may not tell how
 * many. ALONE: it has nothing else of the earlier session any more. Both pages say it in these words, each with the name that
 * the way on has there.
 */
export function keepsRefusing({ notes, alone }: NonNullable<SettledNode['refusesEarlier']>, way = '/refill'): string {
  const other = 'If the server’s words above speak of a quota or a key, that is the reason';
  if (alone) return `The server still refuses. It may refuse your message itself, or one of the notes. You can edit a note in the working memory behind Details, and then type /refill. ${other}.`;
  const refuses = 'The server keeps refusing. It may refuse your message itself, or something from the earlier session.';
  const readable = 'You can still read the earlier session.';
  if (notes?.length === 0) return `${refuses} If it is the earlier session, start a new one, because the model has no notes to go on from. ${readable} ${other}, and a new session does not help.`;
  const its = notes === undefined ? 'its notes' : notes.length === 1 ? 'its one note' : `its ${notes.length} notes`;
  return `${refuses} If it is the earlier session, ${way} lets the model go on from ${its} alone, without the rest of it. ${readable} ${other}, and ${way} does not help.`;
}

/** What is said under an answer: why it stopped before its end, and whether the model has it. Nothing where all is well. */
export function underAnswer(node: Pick<AssistantNode, 'stop' | 'capped' | 'failure' | 'text' | 'outOfContext'>): { readonly says: string; readonly lost: boolean } | undefined {
  const stopped = node.failure ? undefined : stoppedBecause(node);
  // Of a tangent that was ended, the message over the answer says it.
  const lost = node.text !== '' && node.outOfContext !== undefined && node.outOfContext !== 'rolled-back';
  if (stopped === undefined) return lost ? { says: 'The model does not have this answer.', lost } : undefined;
  return { says: lost ? `${stopped} The model does not have it.` : stopped, lost };
}

/** Where an answer stopped before its end, and why. Nothing where it ended by itself. */
export function stoppedBecause(node: Pick<AssistantNode, 'stop' | 'capped'>): string | undefined {
  const stop = node.capped ? 'length' : (node.stop ?? 'stop');
  if (stop === 'length') return 'The answer was cut off here, because it was as long as the model may write at once.';
  if (stop === 'cancelled') return 'You stopped it here.';
  if (stop === 'cut') return 'The session stopped here.';
  const { level, label, known } = stopOf(stop);
  return level === 'ok' ? undefined : known ? asSentence(label) : `It ended here: ${label}.`;
}

/** Why a turn ended short of an answer. */
const ENDED: Readonly<Record<string, string>> = {
  max_steps: 'The model stopped, because the turn had taken all the steps that it may.',
  timeout: 'The turn was stopped, because it took too long.',
  failed: 'The turn failed.',
  api_cap: 'This session has sent all the requests that it may.',
  summary_failed: 'The turn was stopped, because the model could not sum up the older messages.',
  stopped: 'The session was set to stop here.',
};

export const endedBecause = (node: Pick<SettledNode, 'reason'>): string => ENDED[node.reason] ?? `The turn ended: ${settleOf(node.reason).label}.`;

/** What a person can do next with one press, and what that sends. */
export interface Next {
  readonly label: string;
  readonly title: string;
  readonly command: Command;
  /** The message that it sends once more, where it does: a person may want to change it first. */
  readonly ask?: Folded<UserNode>;
  /** Another way on, which costs more: it comes last. */
  readonly also?: Pick<Next, 'label' | 'title' | 'command'>;
}

const GO_ON: Next = { label: 'Go on', title: 'Sends “Go on.” to the model', command: { kind: 'ask', text: 'Go on.' } };

/** Why the context cannot be rebuilt yet, where the person asks for that. */
export const NO_NOTES = 'The model has no notes to go on from yet. Type /pin and what it must keep, and then try again.';

/** The way that leaves the earlier session behind, where the server keeps refusing (#1223). */
export const FROM_THE_NOTES: NonNullable<Next['also']> = { label: 'Go on from the notes', title: 'The model goes on from its notes alone, without the rest of the earlier session. Then ask again', command: { kind: 'meditation' } };

/** The next step after a turn that ended short, while it is the person's turn. None where nothing is wrong, or nothing helps. */
export function nextOf(session: Pick<Session, 'state' | 'eras'>): Next | undefined {
  if (session.state !== 'awaiting') return undefined;
  const nodes = session.eras.flatMap((era) => era.nodes);
  const ask = nodes.findLast((node): node is Folded<UserNode> => node.kind === 'user' && node.steered === undefined);
  if (!ask) return undefined;
  const own = nodes.filter((node) => 'turn' in node && node.turn === ask.turn);
  const last = own.findLast((node): node is Folded<AssistantNode> => node.kind === 'assistant');
  const settled = own.findLast((node): node is Folded<SettledNode> => node.kind === 'settled');
  const files = ask.files?.map((file) => file.sha256) ?? [];
  const again: Next = { label: 'Ask again', title: 'Sends your last message once more', command: { kind: 'ask', text: ask.text, ...(files.length > 0 ? { files } : {}) }, ask };
  // From the turn on that says so, a rebuild carries the notes alone. But the server may refuse the message itself, or take it now.
  const offered = nodes.some((node) => node.kind === 'settled' && node.refusesEarlier && !node.refusesEarlier.alone && node.refusesEarlier.notes?.length !== 0);
  if (offered) return { ...(ask.outOfContext === undefined ? GO_ON : again), also: FROM_THE_NOTES };
  if (last?.failure?.reason === 'context_overflow' && !session.eras.slice(session.eras.findIndex((era) => era.nodes.includes(last)) + 1).some((era) => era.meditation))
    return { label: 'Make room', title: 'The model goes on from notes on the older messages. Then ask again', command: { kind: 'meditation' } };
  // A turn that ended by itself has no mark at its end. An answer may be cut off where one has none.
  if (settled === undefined && last?.capped !== true && last?.stop !== 'length') return undefined;
  if (settled?.reason === 'api_cap' || settled?.reason === 'stopped' || last?.failure?.reason === 'refusal' || ask.outOfContext === 'rolled-back') return undefined;
  // Where the model has the message, it has the steps that it took on it too, and goes on. Where it does not, whatever the
  // turn ended with, there is nothing to go on from: the message goes again as it was.
  return ask.outOfContext === undefined ? GO_ON : again;
}
