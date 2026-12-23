import type { LogLine } from './log.ts';
import { lanesOf } from './scenario-log.ts';

/**
 * The kitchen sink placed on a working drive's cadence (#798). A scenario's log is on the canned substrate's clock:
 * each reply after its `delay_ms`, the operator instant. This keeps every line and its order and gives each a `t`
 * from assumed rates -- a person's time to ask or to say something while the model works, prefill and decode from a
 * text's tokens, a tool's run from what its line says (#891): its `timeout_ms` when it timed out, else a floor -- so
 * the published example reads at a drive's pace. A measured idle gap and a wait for a limited server take the time
 * that their lines name. Its `t` is ours, not measured, and reads nothing of the run's clock, so two runs of one
 * scenario place every line alike; the example says so (`timing: 'retimed'`).
 *
 * Lanes overlap as logged: each lane keeps its own clock, and a line is placed when its lane is due, never before the
 * line logged ahead of it.
 */

/** Assumed rates, tokens a second: prefill of new tokens, and decode on the trunk and on a side slot. */
export const RATES = { prefill: 1400, trunkDecode: 36, sideDecode: 40 } as const;

/** Roughly how many tokens a text is. */
export function tokensOf(text: string): number {
  return Math.max(1, Math.ceil(text.length / 3.8));
}

/** A person's time to ask: read what came back, then type. */
const askTime = (text: string) => Math.min(12_000, 1800 + text.length * 45);
/** A person's time to rule, flag, open or close: a decision, not a sentence. */
const COMMAND_MS = 1500;
/** Before a request's first token: its prompt read, past the cache. */
const FIRST_TOKEN_MS = { trunk: 350, side: 150 } as const;
/** A tool's run that did not time out: the canned substrate runs one in a millisecond or two. */
const TOOL_FLOOR_MS = 150;

/** A tool's run from its line (#891): the timeout it ran into, else the floor. */
const toolTime = (line: Line) => (typeof line['timeout_ms'] === 'number' ? line['timeout_ms'] : TOOL_FLOOR_MS);

type Line = LogLine & Readonly<Record<string, unknown>>;

/** The parts of an idle gap that the page measured, in its line. */
const GAP_PARTS = ['notice', 'read', 'compose', 'away', 'blocked'] as const;
const ms = (value: unknown) => (typeof value === 'number' ? value : 0);

/** Lines the operator causes: placed after the operator's time, from the last line before them. An ask that ends a
 * measured idle gap has had that time already. */
function operatorTime(line: Line, before: Line | undefined): number | undefined {
  if (line.kind === 'idle.gap') return GAP_PARTS.reduce((sum, part) => sum + ms(line[part]), 0);
  if (line.kind === 'ask' && before?.kind === 'idle.gap') return undefined;
  if (line.kind === 'ask' || line.kind === 'steer') return askTime(typeof line['text'] === 'string' ? line['text'] : '');
  if (line.kind === 'phase.started' || line.kind === 'flag' || line.kind === 'tangent.open' || line.kind === 'tangent.close') return COMMAND_MS;
  if (line.kind === 'stop.asked' || line.kind === 'fork.queued') return COMMAND_MS;
  if ((line.kind === 'phase.ruled' || line.kind === 'phase.proposed') && line['by'] === 'operator') return COMMAND_MS;
  if (line.kind === 'meditation' && line['reason'] === 'operator') return COMMAND_MS;
  return undefined;
}

/** What a delta carries, as text, for its decode time. */
function deltaText(line: Line): string {
  const call = line['tool_call'] as { arguments?: string } | undefined;
  return [line['text'], line['reasoning'], call?.arguments].filter((part): part is string => typeof part === 'string').join('');
}

export function retime(lines: readonly LogLine[]): LogLine[] {
  const laneOf = lanesOf(lines);
  const requests = new Map<number, { readonly lane: string; streamed: boolean }>();
  const clock = new Map<string, number>();
  // Where each queued question was placed, by when the run logged it: its fork says that time again.
  const queued = new Map<number, number>();
  let last = 0;
  return lines.map((original, index) => {
    const line = original as Line;
    const lane = laneOf.get(line.seq) ?? 'session';
    const side = lane !== 'trunk' && lane !== 'session';
    const decode = side ? RATES.sideDecode : RATES.trunkDecode;
    const own = clock.get(lane) ?? last;
    let due: number;
    const asked = operatorTime(line, lines[index - 1] as Line | undefined);
    if (index === 0) due = 0;
    else if (asked !== undefined) due = last + asked;
    else if (line.kind === 'request') {
      requests.set(line.seq, { lane, streamed: false });
      due = Math.max(own, last) + 60;
    } else if (line.kind === 'delta') {
      const request = requests.get(line['request'] as number);
      const first = request !== undefined && !request.streamed;
      if (request) request.streamed = true;
      due = own + (first ? FIRST_TOKEN_MS[side ? 'side' : 'trunk'] : 0) + (tokensOf(deltaText(line)) / decode) * 1000;
    } else if (line.kind === 'response') {
      const request = requests.get(line['to_request'] as number);
      const text = typeof line['text'] === 'string' ? line['text'] : '';
      due = request?.streamed ? own + 5 : own + FIRST_TOKEN_MS[side ? 'side' : 'trunk'] + (tokensOf(text) / decode) * 1000;
    } else if (line.kind === 'tool_call') due = own + toolTime(line);
    else if (line.kind === 'fork') due = last + 5;
    else due = own + 5;
    const t = Math.round(Math.max(last, due));
    // A request that the server refused for its limit goes again only after the wait that its line names.
    clock.set(lane, line.kind === 'request.retried' ? t + ms(line['wait_ms']) : t);
    last = t;
    if (line.kind === 'fork.queued') queued.set(line.t, t);
    const at = queued.get(line['queued_at'] as number);
    return { ...original, t, ...(at === undefined ? {} : { queued_at: at }) } as LogLine;
  });
}
