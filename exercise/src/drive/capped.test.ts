import { readFileSync } from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

import { describe, expect, it } from 'vitest';

import { fold } from '../session/fold.ts';
import type { LogLine } from './log.ts';

/**
 * A turn that hit its output cap, as `diet`'s drive logs it: a `response`
 * with `capped`, then `turn.settled` with `failed` (#290, ruled 5969297103).
 * The fixture is track three's (`diet/drive/fixtures/a-capped-turn.jsonl`),
 * held equal to what a capped session logs by `session.rs`'s own test. The
 * pair is the record; neither half alone is: an older log has `capped` on a
 * turn settled `final`, and a request that failed has `failed` and no cap.
 *
 * Read line by line: the file ends in a newline, so no final line is torn
 * (the case `diet`'s own reader sets aside, #230).
 */
const here = path.dirname(fileURLToPath(import.meta.url));
const read = (file: string) => {
  const text = readFileSync(path.join(here, '../../../diet', file), 'utf8');
  expect(text.endsWith('\n')).toBe(true);
  return text.trimEnd().split('\n').map((line) => JSON.parse(line) as LogLine);
};
const nodesOf = (file: string) => fold(read(file)).eras.flatMap((era) => era.nodes);

describe('a capped turn (#290)', () => {
  it('ends on a mark that says it hit max tokens, from capped on a failed settle', () => {
    const end = nodesOf('drive/fixtures/a-capped-turn.jsonl').find((n) => n.kind === 'settled');
    expect(end?.kind === 'settled' && end.reason).toBe('failed');
    expect(end?.kind === 'settled' && end.capped).toBe(true);
  });

  it('keeps its answer and its ask out of the model’s context, as the drive does (ruled 5969941559)', () => {
    const marks = nodesOf('drive/fixtures/a-capped-turn.jsonl')
      .filter((n) => n.kind === 'user' || n.kind === 'assistant')
      .map((n) => [n.kind, 'outOfContext' in n ? n.outOfContext : undefined]);
    expect(marks).toEqual([
      ['user', 'failed'],
      ['assistant', 'failed'],
    ]);
  });

  it('carries the cap on the answer that hit it, with what it wrote', () => {
    const answer = nodesOf('drive/fixtures/a-capped-turn.jsonl').find((n) => n.kind === 'assistant');
    expect(answer?.kind === 'assistant' && answer.capped).toBe(true);
    expect(answer?.kind === 'assistant' && answer.text).toBe('The answer');
  });

  it('is read from the turn’s latest trunk response: a step capped before one that failed is not a capped turn', () => {
    const log = read('drive/fixtures/a-capped-turn.jsonl');
    const settle = log.findIndex((l) => l.kind === 'turn.settled');
    const at = log[settle]!.t;
    // A second step on the trunk after the capped one, whose request then failed.
    const step = [
      { kind: 'request', lane: 'trunk', seq: 100, t: at, turn: 1 },
      { kind: 'request.failed', message: 'the server went away', partial: '', reason: 'transport', request: 100, seq: 101, t: at },
    ] as unknown as LogLine[];
    const end = fold([...log.slice(0, settle), ...step, ...log.slice(settle)]).eras.flatMap((era) => era.nodes).find((n) => n.kind === 'settled');
    expect(end?.kind === 'settled' && end.reason).toBe('failed');
    expect(end?.kind === 'settled' && 'capped' in end).toBe(false);
  });

  it('is not read from the settle word alone: a failed request is not capped', () => {
    const end = nodesOf('formats/log/fixtures/valid/a-turn-whose-connection-failed.jsonl').find((n) => n.kind === 'settled');
    expect(end?.kind === 'settled' && end.reason).toBe('failed');
    expect(end?.kind === 'settled' && 'capped' in end).toBe(false);
  });

  it('leaves no call running that the cap cut off, or that came before the one it cut (#431)', () => {
    const log = read('formats/log/fixtures/valid/an-answer-cut-off-inside-a-call.jsonl');
    const calls = (lines: readonly LogLine[]) => fold(lines).eras.flatMap((era) => era.nodes).filter((n) => n.kind === 'tool');
    const ended = calls(log).map((call) => [call.tool, call.outcome, call.running]);
    expect(ended).toEqual([
      ['bash', 'ran', false],
      ['bash', 'ran', false],
      ['bash', 'capped', false],
      ['write', 'capped', false],
    ]);
    expect(calls(log)[3]).toMatchObject({ arguments: '{"path":"site/index.html","content":"<!doctype html>\\n<p>The first', args: {} });
    // A log that an earlier drive wrote has no line for such a call. It ended with its answer.
    const answer = log.find((l) => l.kind === 'response' && l.capped === true)!;
    const older = calls(log.filter((l) => l.kind !== 'tool_call' || l.outcome === 'ran'));
    expect(older.map((call) => [call.tool, call.outcome, call.running])).toEqual(ended);
    expect(older[3]).toMatchObject({ endedAt: answer.t });
    // One that a person cancelled is cancelled, whatever ended the answer before it.
    const cancelled = log.map((l) => (l === answer ? { ...l, capped: undefined } : l) as LogLine);
    expect(calls(cancelled)[3]).toMatchObject({ outcome: 'cancelled' });
  });

  it('goes on with a turn whose model was told that its calls were cut off (#1205)', () => {
    const nodes = nodesOf('formats/log/fixtures/valid/a-turn-that-goes-on-after-a-cut-answer.jsonl');
    const calls = nodes.filter((n) => n.kind === 'tool').map((call) => [call.tool, call.outcome, call.running]);
    expect(calls).toEqual([
      ['bash', 'capped', false],
      ['write', 'capped', false],
      ['write', 'ran', false],
    ]);
    const answers = nodes.filter((n) => n.kind === 'assistant');
    expect(answers.map((answer) => 'capped' in answer)).toEqual([true, false, false]);
    // All of it stands in the model's context, and no mark says that the turn failed.
    expect(nodes.filter((n) => 'outOfContext' in n || n.kind === 'settled')).toEqual([]);
  });

  it('keeps the cut answers of a turn that fails out of the model’s context, and what ran in it (#1205)', () => {
    const log = read('formats/log/fixtures/valid/a-turn-that-goes-on-after-a-cut-answer.jsonl');
    // The turn as it is up to its request REQUEST, which the server then refuses as too long.
    const refusedAt = (request: number) =>
      [
        ...log.slice(0, request + 1),
        { kind: 'request.failed', message: 'too long', partial: '', reason: 'context_overflow', request, seq: request + 1, t: 100 },
        { kind: 'turn.settled', reason: 'failed', seq: request + 2, t: 100, turn: 1 },
      ] as LogLine[];
    const marks = (lines: readonly LogLine[]) =>
      fold(lines)
        .eras.flatMap((era) => era.nodes)
        .filter((n) => n.kind === 'user' || n.kind === 'assistant')
        .map((n) => ('outOfContext' in n ? n.outOfContext : undefined));
    // The ask, the cut answer, the one whose `write` ran, and the refused request.
    expect(marks(refusedAt(13))).toEqual([undefined, 'failed', undefined, 'failed']);
    expect(marks(refusedAt(9))).toEqual(['failed', 'failed', 'failed']);
    // The same turn, cancelled once the last answer had begun, or before.
    const cancelledAt = (request: number, partial: string) =>
      refusedAt(request).map((l) => (l.kind === 'request.failed' ? { ...l, kind: 'cancelled', partial } : l.kind === 'turn.settled' ? { ...l, reason: 'cancelled' } : l) as LogLine);
    expect(marks(cancelledAt(13, 'Well'))).toEqual([undefined, 'cancelled', undefined, undefined]);
    expect(marks(cancelledAt(9, ''))).toEqual(['cancelled', 'cancelled', 'cancelled']);
  });

  it('marks what was said after a cut answer that no other one followed, where the server refuses it (#1205)', () => {
    const log = read('formats/log/fixtures/valid/a-turn-that-goes-on-after-a-cut-answer.jsonl');
    // Its first answer is whole here, and its second is cut off.
    const whole = log.slice(0, 13).map((l) => {
      if (l.kind === 'session.start') return { ...l, version: 56 };
      if (l.kind === 'response') return { ...l, capped: l.to_request === 9 || undefined };
      return l.kind === 'tool_call' ? { ...l, outcome: l.request === 9 ? 'cancelled' : 'ran' } : l;
    });
    const refused = [
      { kind: 'steer', text: 'In parts.', seq: 13, t: 100, turn: 1 },
      { kind: 'steered', steer: 13, seq: 14, t: 101, turn: 1 },
      { kind: 'request', lane: 'trunk', seq: 15, t: 102, turn: 1 },
      { kind: 'request.failed', message: 'too long', partial: '', reason: 'server', status: 413, request: 15, seq: 16, t: 103 },
      { kind: 'turn.settled', reason: 'failed', seq: 17, t: 104, turn: 1 },
    ];
    const nodes = fold([...whole, ...refused] as LogLine[]).eras.flatMap((era) => era.nodes);
    const marks = nodes.flatMap((n) => (n.kind === 'user' || n.kind === 'assistant' ? [n.outOfContext] : []));
    // The ask, the whole answer, the cut one, what was said, and the refused request.
    expect(marks).toEqual([undefined, undefined, 'failed', 'refused', 'failed']);
    // No line stands in place of a result: the whole answer's were taken, and the cut one's left with it.
    expect(nodes.filter((n) => n.kind === 'tool' && n.leftOut)).toEqual([]);
  });

  it('draws a call once that came with no id, under the one that the drive gave it (#431)', () => {
    const log = read('formats/log/fixtures/valid/an-answer-cut-off-inside-a-call.jsonl');
    const calls = (lines: readonly LogLine[]) => fold(lines).eras.flatMap((era) => era.nodes).filter((n) => n.kind === 'tool');
    expect(calls(log).slice(0, 2)).toMatchObject([
      { args: { command: 'mkdir -p site' }, output: '', call: { request: 3, id: 'drive-3-0' } },
      { args: { command: 'ls' }, output: 'site\n', call: { request: 3, id: 'drive-3-1' } },
    ]);
    // While the first runs, a warning that names it is its own, and the second waits.
    const first = log.findIndex((l) => l.kind === 'tool_call');
    const near = { kind: 'timeout.near', seq: 7, t: 35, request: 3, call: 'drive-3-0', timeout_ms: 1000 } as LogLine;
    const [running, waiting] = calls([...log.slice(0, first), near]);
    expect(running).toMatchObject({ running: true, nearTimeout: { timeoutMs: 1000, at: 35 } });
    expect(waiting).toMatchObject({ running: false, waiting: true });
    expect(waiting).not.toHaveProperty('nearTimeout');
  });

  it('is not read from capped alone: a capped response on a turn settled final stays in the model’s context', () => {
    const nodes = nodesOf('formats/log/fixtures/valid/a-v2-capped-response.jsonl');
    expect(nodes.filter((n) => n.kind === 'user' || n.kind === 'assistant').map((n) => 'outOfContext' in n)).toEqual([false, false]);
  });
});
