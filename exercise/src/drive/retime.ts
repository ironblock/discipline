import type { LogLine } from './log.ts';
import { lanesOf } from './scenario-log.ts';

/**
 * The kitchen sink placed on a working drive's cadence (#798). A scenario's log is on the canned substrate's clock:
 * each reply after its `delay_ms`, the operator instant. This keeps every line and its order and gives each a `t`
 * from assumed rates, so that the published example is quick to watch and never stands still for long. A model reads
 * its prompt and writes its answer at the rates below, the words of an answer one after another. A person takes
 * {@link LONGEST_ASK_MS} at most before they say something, or type a command of their own, and a moment before anything
 * else that they do. A command takes what is needed to see it run, and one that ran into its timeout (#891) no more than twice
 * {@link TIMEOUT_SEEN_MS}, whatever its line says. A measured idle gap and a wait for a limited server take the time
 * that their lines name. Its `t` is ours, not measured, and reads nothing of the run's clock, so two runs of one
 * scenario place every line alike; the example says so (`timing: 'retimed'`).
 *
 * Lanes overlap as logged: each lane keeps its own clock, and a line is placed when its lane is due, never before the
 * line logged ahead of it.
 */

/** Assumed rates, tokens a second: what a server reads of a prompt past its cache -- the stand-in's own frames say the
 * same (`PREFILL_A_SECOND`, `diet/src/drive/canned.rs`) -- and what a model writes. */
export const RATES = { read: 6000, written: 80 } as const;

/** How many tokens a text is, as the stand-in counts what it writes: one for each four characters. */
export const tokensOf = (text: string): number => text.length / 4;

/** The longest that a person takes before they say something. */
export const LONGEST_ASK_MS = 1200;
/** A person's time to say something: longer for more words. */
const askTime = (text: string) => Math.min(LONGEST_ASK_MS, 500 + text.length * 10);
/** A person's time to rule, keep, flag, open, close or stop: a decision, not a sentence. */
const COMMAND_MS = 500;
/** What a request takes on its way, before its server reads the prompt. */
const SENT_MS = 100;
/** A tool's run: long enough for a command to be seen running, and less for a tool that reads or writes a file. */
const RUN_MS = { bash: 300, other: 100 } as const;
/** How long a command that runs into its timeout is seen, before the line that says it is near and again after it. */
const TIMEOUT_SEEN_MS = 900;

type Line = LogLine & Readonly<Record<string, unknown>>;

/** The parts of an idle gap that the page measured, in its line. */
const GAP_PARTS = ['notice', 'read', 'compose', 'away', 'blocked'] as const;
const ms = (value: unknown) => (typeof value === 'number' ? value : 0);
const textOf = (value: unknown) => (typeof value === 'string' ? value : '');

/** The lines that only a person's act leaves, whatever else they say. */
const ACTS = new Set(['phase.started', 'operator.note', 'flag', 'refused', 'correction', 'wrap.accepted', 'tangent.open', 'tangent.close', 'stop.asked', 'fork.queued', 'turn.undone']);
/** Where one act leaves two lines, the line that comes first, by the second. */
const FIRST_OF_ITS_ACT: Readonly<Record<string, string>> = { ask: 'idle.gap', 'phase.ruled': 'operator.note', settlement: 'phase.ruled', 'wrap.accepted': 'patch' };

/** Whether a line is what a person did: one of theirs alone, or one that says so. What sets a waiting session to work and
 * is no ask is a question of theirs, or a refill. */
function acted(line: Line): boolean {
  if (ACTS.has(line.kind)) return true;
  if (line.kind === 'phase.ruled') return line['by'] !== 'model';
  if (line.kind === 'phase.proposed') return line['by'] === 'operator';
  if (line.kind === 'patch') return line['lane'] === 'operator';
  if (line.kind === 'suggestion') return line['outcome'] === 'rejected';
  return line.kind === 'settlement' && line['from'] === 'awaiting' && line['to'] === 'capture';
}

/** The person's time before a line that they caused, from the last line before it. The second line of one act takes none:
 * the first has had it, as a measured idle gap has had that of the ask which ends it. */
function operatorTime(line: Line, before: Line | undefined): number | undefined {
  if (before !== undefined && FIRST_OF_ITS_ACT[line.kind] === before.kind) return undefined;
  if (line.kind === 'ask' || line.kind === 'steer') return askTime(textOf(line['text']));
  if (line.kind === 'shell') return askTime(textOf(line['command']));
  return acted(line) ? COMMAND_MS : undefined;
}

/** When the person said yes to a call, by the run's clock. */
const decidedAt = (line: Line) => (line['approval'] as { readonly decided_at?: number } | undefined)?.decided_at;

/** What a delta carries, as text, for the time that it takes to write. */
function deltaText(line: Line): string {
  const call = line['tool_call'] as { arguments?: string } | undefined;
  return [line['text'], line['reasoning'], call?.arguments].map(textOf).join('');
}

/** A request on its way: when its server had it, when its prompt was read, and when all that has come was written. */
interface Sent {
  readonly at: number;
  readonly read: number;
  written: number;
}

export function retime(lines: readonly LogLine[]): LogLine[] {
  const laneOf = lanesOf(lines);
  const clock = new Map<string, number>();
  const placed = new Map<number, number>();
  // The tokens that each request's server had to read of its prompt: what the answer to it says.
  const fresh = new Map(lines.flatMap((line) => (line.kind === 'response' ? [[line.to_request, ms(line.timings?.prompt_n)] as const] : [])));
  const requests = new Map<number, Sent>();
  const sent = (request: number, at: number) => {
    const read = at + SENT_MS + (ms(fresh.get(request)) / RATES.read) * 1000;
    requests.set(request, { at: at + SENT_MS, read, written: read });
  };
  // Where each queued question was placed, by when the run logged it: its fork says that time again.
  const queued = new Map<number, number>();
  // Where each yes was placed, by when the run logged it: a yes to everything stands on the line of each call after it.
  const decided = new Map<number, number>();
  let last = 0;
  /** Where a call begins: once the person has answered, where it waited for them, and when its lane is due otherwise. */
  const begins = (line: Line, own: number): number => {
    const said = decidedAt(line);
    if (line['reason'] !== 'declined' && (said === undefined || decided.has(said))) return own;
    const answered = Math.round(Math.max(own, last) + COMMAND_MS);
    if (said !== undefined) decided.set(said, answered);
    return answered;
  };
  return lines.map((original, index) => {
    const line = original as Line;
    const lane = laneOf.get(line.seq) ?? 'session';
    const own = clock.get(lane) ?? last;
    const request = requests.get((line['to_request'] ?? line['request']) as number);
    const asked = operatorTime(line, lines[index - 1] as Line | undefined);
    let due = own + 5;
    if (index === 0) due = 0;
    else if (asked !== undefined) due = last + asked;
    else if (line.kind === 'idle.gap') due = (placed.get(line['opened_by'] as number) ?? last) + GAP_PARTS.reduce((sum, part) => sum + ms(line[part]), 0);
    else if (line.kind === 'request') due = Math.max(own, last) + 20;
    else if (line.kind === 'progress') due = (request?.at ?? own) + ms(line['time_ms']);
    else if (line.kind === 'request.failed' || line.kind === 'request.retried') due = request?.at ?? own;
    else if (line.kind === 'delta' || line.kind === 'response') due = request?.written ?? own;
    else if (line.kind === 'timeout.near') due = own + TIMEOUT_SEEN_MS;
    else if (line.kind === 'shell.ended') due = (placed.get(line['shell'] as number) ?? own) + RUN_MS.bash;
    else if (line.kind === 'tool_call') due = begins(line, own) + (typeof line['timeout_ms'] === 'number' ? TIMEOUT_SEEN_MS : line['name'] === 'bash' ? RUN_MS.bash : RUN_MS.other);
    else if (line.kind === 'fork') due = last + 5;
    const t = Math.round(Math.max(last, due));
    if (line.kind === 'request') sent(line.seq, t);
    // A request that the server refused for its limit goes again only after the wait that its line names.
    if (line.kind === 'request.retried') sent(line['request'] as number, t + ms(line['wait_ms']));
    // Each piece of an answer comes when the one before it is written, and the end when the last one is.
    if (line.kind === 'delta' && request) request.written = t + (tokensOf(deltaText(line)) / RATES.written) * 1000;
    clock.set(lane, t);
    placed.set(line.seq, t);
    last = t;
    if (line.kind === 'fork.queued') queued.set(line.t, t);
    const at = queued.get(line['queued_at'] as number);
    const said = decided.get(decidedAt(line) as number);
    return { ...original, t, ...(at === undefined ? {} : { queued_at: at }), ...(said === undefined ? {} : { approval: { ...(line['approval'] as object), decided_at: said } }) } as LogLine;
  });
}
