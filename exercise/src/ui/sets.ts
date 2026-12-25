/**
 * The registries for the surface's open sets (see `Open` in
 * `src/drive/log.ts`): each known member and how it is drawn, and the
 * one rule for everything else -- an unknown member is drawn neutrally,
 * labelled with its own name, never as a crash or a blank.
 *
 * Adding a member is one entry here (and, for a lane, its two colour
 * tokens in `src/theme/tokens.css`).
 */

import type { CSSProperties } from 'react';

import type { ApprovalScope, Authority, FailReason, ForkLane, ForkOutcome, PatchOp, MeditationReason, SettleReason, Tool, ToolOutcome, ToolRefusal } from '../drive/log.ts';
import type { Stop } from '../session/fold.ts';
import type { Refusal } from '../drive/transport.ts';

/** How a member reads at a glance. `quiet` is the neutral every unknown member gets. */
export type Level = 'ok' | 'quiet' | 'warn' | 'bad';

/** The alarm a level raises: warn and bad do, ok and quiet do not. */
export function alarmOf(level: Level): 'warn' | 'bad' | undefined {
  return level === 'warn' || level === 'bad' ? level : undefined;
}

export interface Drawn {
  readonly label: string;
  readonly level: Level;
  /** Known to this surface. An unknown member is drawn, and marked as such. */
  readonly known: boolean;
}

function registry<K extends string>(known: Readonly<Record<string, Omit<Drawn, 'known'>>>) {
  return (member: K): Drawn => {
    const entry = Object.hasOwn(known, member) ? known[member] : undefined;
    return entry ? { ...entry, known: true } : { label: member, level: 'quiet', known: false };
  };
}

// ------------------------------------------------------------------ lanes

/** Lanes with colour tokens of their own (`--fill-<lane>`, `--ink-<lane>`). */
const LANES: ReadonlySet<string> = new Set(['interview', 'ratify', 'extraction', 'audit']);

/**
 * A lane's colours, as custom properties for whatever draws it -- a bar, a
 * slot's LED, its column head. An unknown lane gets none and falls back to
 * the neutral `--fill-lane` / `--ink-lane`.
 */
export function laneStyle(lane: ForkLane | undefined): CSSProperties | undefined {
  if (lane === undefined || !LANES.has(lane)) return undefined;
  return { ['--lane-fill' as string]: `var(--fill-${lane})`, ['--lane-ink' as string]: `var(--ink-${lane})`, ['--lane-lamp' as string]: `var(--lamp-${lane})` };
}

// ------------------------------------------------------------------ tools

export interface Call {
  /** The footer's chip: the tool's name. */
  readonly label: string;
  /** Before the call's text: `$` for a shell. */
  readonly prompt: string;
  /** The call as one copyable string: a command line, or `name(args)`. */
  readonly text: string;
  readonly known: boolean;
}

const text = (value: unknown): string | undefined => (typeof value === 'string' && value !== '' ? value : undefined);
const whole = (value: unknown): number | undefined => (typeof value === 'number' && Number.isInteger(value) && value > 0 ? value : undefined);

/** Where a search looks, unless that is the whole project folder: its PATH as the call gives it. */
function inside(path: unknown): string {
  const where = text(path) ?? '.';
  return where === '.' ? '' : ` in ${where}`;
}

/** Which lines of a file a `read` asked for: `offset` is the first, 1-based, and `limit` how many. */
function span(args: Readonly<Record<string, unknown>>): string {
  const from = whole(args['offset']);
  const many = whole(args['limit']);
  if (from !== undefined && many !== undefined) return ` · lines ${from}–${from + many - 1}`;
  if (from !== undefined) return ` · from line ${from}`;
  if (many !== undefined) return ` · the first ${many} lines`;
  return '';
}

/**
 * The standard tools read as one line each: what was read, or searched for and where. `edit` and `write` are drawn
 * as the file work they are (`FileWork.tsx`); their line here is what copies and what a call with odd arguments falls back on.
 */
const TOOLS: Readonly<Record<string, (args: Readonly<Record<string, unknown>>) => Omit<Call, 'known'> | undefined>> = {
  bash: (args) => (typeof args['command'] === 'string' ? { label: 'bash', prompt: '$', text: args['command'] } : undefined),
  read: (args) => {
    const path = text(args['path']);
    return path === undefined ? undefined : { label: 'read', prompt: '', text: `${path}${span(args)}` };
  },
  write: (args) => {
    const path = text(args['path']);
    return path === undefined || typeof args['content'] !== 'string' ? undefined : { label: 'write', prompt: '', text: path };
  },
  edit: (args) => {
    const path = text(args['file_path']) ?? text(args['path']);
    return path === undefined || typeof args['old_string'] !== 'string' || typeof args['new_string'] !== 'string' ? undefined : { label: 'edit', prompt: '', text: path };
  },
  grep: (args) => {
    const pattern = text(args['pattern']);
    if (pattern === undefined) return undefined;
    const glob = text(args['glob']);
    return { label: 'grep', prompt: '', text: `${pattern}${inside(args['path'])}${glob !== undefined ? ` · ${glob}` : ''}${whole(args['limit']) !== undefined ? ` · at most ${whole(args['limit'])}` : ''}` };
  },
  glob: (args) => {
    const pattern = text(args['pattern']);
    return pattern === undefined ? undefined : { label: 'glob', prompt: '', text: `${pattern}${inside(args['path'])}${whole(args['limit']) !== undefined ? ` · at most ${whole(args['limit'])}` : ''}` };
  },
};

/** How a tool call reads. A tool this surface does not know -- or a known one called oddly -- reads as `name(args)`. */
export function callOf(tool: Tool, args: Readonly<Record<string, unknown>>): Call {
  const known = Object.hasOwn(TOOLS, tool) ? TOOLS[tool]?.(args) : undefined;
  return known ? { ...known, known: true } : { label: tool, prompt: '', text: `${tool}(${JSON.stringify(args)})`, known: false };
}

/** What became of a call (v3, #297). `ran` draws nothing of its own: its exit says how it went. */
export const callOutcomeOf = registry<ToolOutcome>({
  ran: { label: 'ran', level: 'ok' },
  refused: { label: 'refused', level: 'warn' },
  command_failed: { label: 'failed under policy', level: 'bad' },
  cancelled: { label: 'cancelled', level: 'quiet' },
  // An old session's log says nothing of its end: the program stopped first.
  cut: { label: 'the session stopped', level: 'quiet' },
  // The answer that made it hit its output cap, and the drive runs no call of such an answer (#431).
  capped: { label: 'cut off at max tokens', level: 'warn' },
  // A result over the cap (#94): a file too large to carry is this outcome too, its sibling (#372 5983588781).
  output_too_large: { label: 'output too large', level: 'warn' },
});

/** Why the drive refused a call (v3, #297 Q2). */
export const callRefusalOf = registry<ToolRefusal>({
  not_allowed: { label: 'not on the allowlist', level: 'warn' },
  max_steps: { label: 'past the step limit', level: 'warn' },
  server_gone: { label: 'its MCP server is gone', level: 'warn' },
  unparsable: { label: 'arguments unparsable', level: 'warn' },
  unknown_tool: { label: 'no such tool', level: 'warn' },
  denylist: { label: 'on the denylist', level: 'warn' },
  declined: { label: 'declined by the operator', level: 'warn' },
});

/** What a call ran under (log v4's `approval`, #388): the operator's scope, or the pre-seeded set. */
/** Why the gate held a command (`diet`'s `Why`, `shell_gate.rs`): the waiting event's `reason`, a segment's `why`. */
export const heldOf = registry<string>({
  not_approved: { label: 'no approval covers it yet', level: 'warn' },
  dynamic: { label: 'what it runs is decided as it runs: only once can answer it', level: 'warn' },
  unparsable: { label: 'the gate cannot read it', level: 'warn' },
});

/** What the gate made of one segment of a command. */
export const verdictOf = registry<string>({
  prompt: { label: 'asks you', level: 'warn' },
  free: { label: 'free', level: 'quiet' },
  approved: { label: 'approved', level: 'ok' },
  refused: { label: 'refused', level: 'bad' },
});

export const approvalOf = registry<ApprovalScope>({
  once: { label: 'approved once', level: 'ok' },
  session: { label: 'approved for this session', level: 'ok' },
  workspace: { label: 'approved for this workspace', level: 'ok' },
  preseeded: { label: 'pre-seeded', level: 'quiet' },
  off: { label: 'approvals off', level: 'quiet' },
});

// ------------------------------------------------------------------ fork outcomes

/** `value` is the expected end and draws nothing; everything else says what happened. */
export const outcomeOf = registry<ForkOutcome>({
  value: { label: 'value', level: 'ok' },
  decline: { label: 'declined', level: 'quiet' },
  truncated: { label: 'truncated', level: 'warn' },
  output_too_large: { label: 'output too large', level: 'warn' },
  thinking_exhausted: { label: 'thinking exhausted', level: 'warn' },
  timeout: { label: 'timed out', level: 'bad' },
  mimicry: { label: 'mimicry', level: 'bad' },
  unparseable: { label: 'unparseable', level: 'bad' },
  rejected: { label: 'rejected', level: 'bad' },
  cut: { label: 'the session stopped', level: 'quiet' },
});

// ------------------------------------------------------------------ patch ops

export interface Op extends Drawn {
  readonly glyph: string;
}

const OPS: Readonly<Record<string, Omit<Op, 'known'>>> = {
  add: { glyph: '+', label: 'add', level: 'ok' },
  supersede: { glyph: '↻', label: 'supersede', level: 'warn' },
  retire: { glyph: '−', label: 'retire', level: 'quiet' },
  resolve: { glyph: '✓', label: 'resolve', level: 'ok' },
  park: { glyph: '‖', label: 'park', level: 'quiet' },
  edit: { glyph: '✎', label: 'edit', level: 'ok' },
};

export function opOf(op: PatchOp): Op {
  const entry = Object.hasOwn(OPS, op) ? OPS[op] : undefined;
  return entry ? { ...entry, known: true } : { glyph: '·', label: op, level: 'quiet', known: false };
}

// ------------------------------------------------------------------ authorities

/**
 * Who vouches for an entry (the app audit, finding 7): diet's words (`V0.AUTHORITIES`), and the surface's older
 * shape's (#117 naming 5), which placed recordings still carry.
 */
export const authorityOf = registry<Authority>({
  observed: { label: 'seen in tool output', level: 'ok' },
  'self-stated': { label: "the model's own claim", level: 'quiet' },
  'user-stated': { label: 'from your words', level: 'ok' },
  operator: { label: 'kept by you', level: 'ok' },
  stated: { label: 'stated', level: 'quiet' },
  extracted: { label: 'extracted', level: 'quiet' },
  arm: { label: 'arm', level: 'quiet' },
});

// ------------------------------------------------------------------ meditations, stops, settlements

export const meditationReasonOf = registry<MeditationReason>({
  operator: { label: 'declared by you', level: 'quiet' },
  phase: { label: 'phase', level: 'quiet' },
  cadence: { label: 'cadence', level: 'quiet' },
  budget: { label: 'over budget', level: 'warn' },
  window: { label: 'the window', level: 'warn' },
});

/** A hazard a fork was sent knowing (#637). */
export const hazardOf = registry<string>({
  'may-displace-trunk-cache': { label: 'may displace the trunk’s cache', level: 'warn' },
});

/** Why a generation stopped. The expected ones draw nothing; the rest say so. */
export const stopOf = registry<Stop>({
  stop: { label: 'stop', level: 'ok' },
  tool_calls: { label: 'tool call', level: 'ok' },
  length: { label: 'hit max tokens', level: 'warn' },
  cancelled: { label: 'cancelled', level: 'quiet' },
  cut: { label: 'the session stopped', level: 'quiet' },
});

export const settleOf = registry<SettleReason>({
  final: { label: 'final', level: 'ok' },
  cancelled: { label: 'cancelled', level: 'quiet' },
  max_steps: { label: 'stopped at the step limit', level: 'warn' },
  timeout: { label: 'timed out', level: 'bad' },
  failed: { label: 'a request failed', level: 'bad' },
  capped: { label: 'hit max tokens, so no answer', level: 'warn' },
});

/** Why a request produced no response. Every one is a failure; the label says which. */
export const failOf = registry<FailReason>({
  server: { label: 'the server failed it', level: 'bad' },
  context_overflow: { label: 'the prompt no longer fits', level: 'bad' },
  timeout: { label: 'timed out', level: 'bad' },
  transport: { label: 'the connection dropped', level: 'bad' },
  crashed: { label: 'the call\'s thread crashed', level: 'bad' },
});

// ------------------------------------------------------------------ refusals

/** What the composer says when the drive does not take a command. */
export const refusalOf = registry<Refusal>({
  busy: { label: 'not taken: something is still running', level: 'warn' },
  ended: { label: 'not taken: the session has ended', level: 'quiet' },
  'nothing-to-meditate': { label: 'nothing to refill yet: no turn has settled, or working memory holds nothing. When the server refuses every message, start a new session', level: 'quiet' },
  'nothing-to-cancel': { label: 'nothing is running', level: 'quiet' },
  'off-script': { label: 'the canned script expects something else next', level: 'quiet' },
  recording: { label: 'a recording: it plays, and takes no commands', level: 'quiet' },
  // diet's own (log v0's Refusal), and the transport's.
  'in-flight': { label: 'not taken: something is still running', level: 'warn' },
  'nothing-in-flight': { label: 'nothing is running', level: 'quiet' },
  'meditation-not-built': { label: 'not taken: the drive cannot refill yet', level: 'quiet' },
  stale: { label: 'not taken: that turn or prompt is over', level: 'quiet' },
  unreachable: { label: 'not taken: the drive cannot be reached', level: 'bad' },
  // An attachment's (`POST /files`), and an ask naming one that the drive does not have.
  'not-a-png': { label: 'not attached: the file is not a PNG', level: 'warn' },
  'too-large': { label: 'not attached: the file is over the drive\'s size cap', level: 'warn' },
  'not-uploaded': { label: 'not taken: an attachment never reached the drive', level: 'bad' },
  'upload-late': { label: 'not attached: the drive did not answer within a minute. Attach the picture again', level: 'warn' },
  // A file that a message names by its path, which ends in `.png`.
  'not-png': { label: 'not taken: a file that the message names is no PNG picture. Save it as one, or write its name without .png', level: 'warn' },
  unreadable: { label: 'not taken: a picture that the message names cannot be read. Attach the picture itself, or write its name without .png', level: 'warn' },
  secret: { label: 'not taken: a picture that the message names is where this session must not read. Attach the picture itself if the model may see it', level: 'warn' },
  'outside-read-scope': { label: 'not taken: a picture that the message names is outside the folders that this session may read. Attach the picture itself', level: 'warn' },
  'no-read-scope': { label: 'not taken: this session may read no picture by its path. Attach the picture itself', level: 'warn' },
  // The drive keeps each picture beside the log.
  'copy-conflict': { label: 'not taken: another file stands in the place of this picture in the session’s record. Start a new session, or go on without the picture', level: 'bad' },
  'copy-failed': { label: 'not taken: the picture could not be saved in the session’s record. Look whether the disk is full, and try again', level: 'bad' },
  // A tangent's (#608).
  'tangent-open': { label: 'not taken: a tangent is open -- end it first', level: 'warn' },
  'no-tangent': { label: 'not taken: no tangent is open', level: 'quiet' },
  'bad-tangent': { label: 'not taken: a tangent needs working memory, and a new id', level: 'warn' },
  'not-the-scope': { label: 'not taken: rule on exactly the tangent’s entries', level: 'warn' },
  empty: { label: 'not taken: say something -- the edit or note is empty', level: 'quiet' },
  'unknown-entry': { label: 'not taken: working memory has no such entry', level: 'warn' },
  'not-live': { label: 'not taken: that entry is no longer live', level: 'quiet' },
  'no-proposal': { label: 'not taken: no phase proposal waits on a ruling', level: 'quiet' },
  'nothing-running': { label: 'not taken: no such command is running', level: 'quiet' },
  // A command of the person's own.
  'no-commands': { label: 'not taken: this session has no project folder, so it runs no commands', level: 'quiet' },
  // The reconcile gate's (#150, #698).
  'meditation-held': { label: 'not taken: the meditation is held until your changes are addressed -- edit, flag, refill again, or refill anyway', level: 'warn' },
  'nothing-held': { label: 'not taken: no meditation is held', level: 'quiet' },
  // A meditation's phase the graph would not take (#563).
  'no-phase-graph': { label: 'not taken: this session declares no phases', level: 'quiet' },
  'not-a-phase': { label: 'not taken: that is not one of the session’s phases', level: 'warn' },
  'already-in-phase': { label: 'not taken: the session is already in that phase', level: 'quiet' },
  'no-phase-edge': { label: 'not taken: the phase graph has no move from here to there', level: 'warn' },
  // The two keys (#788).
  'not-unilateral': { label: 'not taken: this regimen lets the operator only propose a move, not take it alone', level: 'warn' },
  'already-asked': { label: 'not taken: the session has asked, so its starting phase is settled', level: 'quiet' },
  'proposal-pending': { label: 'not taken: the model’s own proposal waits on your ruling first', level: 'warn' },
  // The operator's keep and fork (#1021).
  'not-a-source': { label: 'not taken: there is no text there to keep or fork at', level: 'warn' },
  'not-in-source': { label: 'not taken: the span is not in that line exactly as logged', level: 'warn' },
  'no-working-memory': { label: 'not taken: this session keeps no working memory', level: 'quiet' },
  'not-on-the-trunk': { label: 'not taken: that point is no longer on the trunk, or a meditation has come after it', level: 'quiet' },
  'not-a-pinned-ask': { label: 'not taken: no pinned fork ask has that name', level: 'warn' },
  restates: { label: 'not taken: working memory already holds that text', level: 'quiet' },
  // A shadow's suggestion (#1031).
  'not-a-suggestion': { label: 'not taken: no chip was offered there', level: 'warn' },
  'answered-already': { label: 'not taken: that chip was already answered, or has expired', level: 'quiet' },
  // The operator's wrap (#1030).
  'wrapped-already': { label: 'not taken: that result is wrapped already, or waits for the next request', level: 'quiet' },
  // The operator's retire of their own entry (#1050).
  'not-the-operators': { label: 'not taken: only an entry of yours can be retired here', level: 'warn' },
  'anchor-not-unique': { label: 'not taken: an anchor is in that line more than once', level: 'warn' },
  // A change of model (#1182).
  'model-fixed': { label: 'not taken: this session keeps the model it started with', level: 'quiet' },
  'no-such-model': { label: 'not taken: the server no longer lists that model', level: 'warn' },
  'too-long': { label: 'not taken: the conversation is longer than that model can take -- refill first, or take a larger one', level: 'warn' },
  // A change of effort (#1182).
  'effort-fixed': { label: 'not taken: this session keeps the effort it started with', level: 'quiet' },
  // An undo (#1180).
  'nothing-to-undo': { label: 'not taken: there is no turn of this session to take back', level: 'quiet' },
  'asks-first': { label: 'not taken yet: the drive asks first what is to become of the files', level: 'quiet' },
  'not-rebuilt': { label: 'not taken: the session’s log does not say how the conversation stood before that turn', level: 'warn' },
  // An image for a model served without vision (#815), and the session's request cap reached (#555).
  'no-vision': { label: 'not taken: the model is served without vision -- remove the attachment', level: 'warn' },
  'api-cap': { label: 'not taken: the session has sent all the requests it may', level: 'bad' },
  // An answer to a prompt when none waits (`POST /approve`'s 409, #389).
  'nothing-waiting': { label: 'not taken: nothing is waiting on your answer', level: 'quiet' },
});
