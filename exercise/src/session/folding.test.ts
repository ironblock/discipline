import { readdirSync, readFileSync } from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { isDeepStrictEqual } from 'node:util';

import { describe, expect, it } from 'vitest';

import { APPROVED } from '../drive/approval.ts';
import { snapshot } from '../drive/canned.ts';
import type { LogLine } from '../drive/log.ts';
import { placed } from '../drive/recorded.ts';
import { REPLAY_ONLY } from '../drive/replay-only.ts';
import { SCREENSHOT } from '../drive/screenshot.ts';
import { SESSIONS } from '../drive/sessions.ts';
import { SPECIMEN } from '../drive/specimen.ts';
import { fold, folding } from './fold.ts';
import type { Session } from './fold.ts';

/**
 * A log folded as it grows, a piece of an answer onto the session that is there, against the same log folded whole: one
 * session, whatever the log and however its lines come.
 */
const here = path.dirname(fileURLToPath(import.meta.url));
const linesOf = (text: string) => text.trimEnd().split('\n').map((line) => JSON.parse(line) as LogLine);

/** Every log in the tree that a page shows. */
const LOGS: Readonly<Record<string, readonly LogLine[]>> = {
  ...Object.fromEntries(Object.entries({ ...SESSIONS, ...REPLAY_ONLY }).map(([name, recording]) => [name, placed(recording)])),
  specimen: snapshot(SPECIMEN, { beat: SPECIMEN.length }),
  approval: snapshot(APPROVED, { beat: APPROVED.length }),
  screenshot: snapshot(SCREENSHOT, { beat: SCREENSHOT.length }),
  rehearsal: linesOf(readFileSync(path.join(here, '../drive/served/rehearsal-turns-1-4.log'), 'utf8')),
};

/** Every valid log of the format, as `diet` reads it: each kind of line there is. */
const valid = path.join(here, '../../../diet/formats/log/fixtures/valid');
const FIXTURES = Object.fromEntries(
  readdirSync(valid)
    .filter((file) => file.endsWith('.expected.json'))
    .map((file) => [file.replace('.expected.json', ''), (JSON.parse(readFileSync(path.join(valid, file), 'utf8')) as { events: LogLine[] }).events] as const),
);

/** LOG, with the first three pieces of each answer's reasoning, of its text and of each of its calls: the rest do the same again. */
function shortened(log: readonly LogLine[]): readonly LogLine[] {
  const come = new Map<string, number>();
  return log.filter((line) => {
    if (line.kind !== 'delta') return true;
    const into = `${line.request} ${line.tool_call ? line.tool_call.index : line.text !== undefined ? 'text' : 'reasoning'}`;
    come.set(into, (come.get(into) ?? 0) + 1);
    return come.get(into)! <= 3;
  });
}

/** LOG, with more of every answer that is being written after each line, so that a piece comes after every kind of line. */
function woven(log: readonly LogLine[]): readonly LogLine[] {
  const open = new Map<number, number>();
  return log.flatMap((line): LogLine[] => {
    if (line.kind === 'request') open.set(line.seq, 0);
    if (line.kind === 'response') open.delete(line.to_request);
    if (line.kind === 'cancelled' || line.kind === 'request.failed') open.delete(line.request);
    const more = [...open].flatMap(([request, so]) => {
      open.set(request, so + 1);
      // And a call of its own. Its name and its id come late, and then again, as some servers send them.
      const call = { index: 9, arguments: so === 0 ? '{"path":"' : 'a', ...(so % 3 === 1 ? { name: 'read' } : {}), ...(so % 3 === 2 ? { id: 'woven' } : {}) };
      return [{ request, reasoning: 'think ' }, { request, text: 'say ' }, { request, tool_call: call }];
    });
    return [line, ...more.map((piece, i) => ({ kind: 'delta', seq: line.seq + (i + 1) / (more.length + 1), t: line.t, ...piece }) as LogLine)];
  });
}

/** Folds LOG as it comes, SIZE lines at a time after its first BEGUN, and holds each session to the fold of all that has come. */
function agrees(name: string, log: readonly LogLine[], size: () => number = () => 1, begun = 1): void {
  const grown = folding();
  for (let n = begun; ; n = Math.min(log.length, n + size())) {
    const come = log.slice(0, n);
    const session = grown(come);
    const whole = fold(come);
    if (!isDeepStrictEqual(session, whole)) expect(session, `${name}, after ${n} lines, the last a ${log[n - 1]?.kind}`).toStrictEqual(whole);
    if (n === log.length) return;
  }
}

/** Numbers from 1 to MOST that look like chance and are the same each time. */
function sizes(most: number): () => number {
  let x = 7;
  return () => 1 + ((x = (x * 48_271) % 2_147_483_647) % most);
}

describe('a log folded as it grows is the log folded whole', () => {
  it.each(Object.entries(LOGS))('%s: after each line', (name, log) => {
    agrees(name, shortened(log));
  }, 60_000);

  it.each(Object.entries(LOGS))('%s: whole, however many lines come together', (name, log) => {
    agrees(name, log, sizes(Math.ceil(log.length / 100)));
  }, 60_000);

  it.each(Object.entries(LOGS).filter(([, log]) => log.length > 3_000))('%s: on a page that is loaded in the middle of it', (name, log) => {
    const step = sizes(Math.ceil(log.length / 15));
    for (let begun = step(); begun < log.length; begun += step()) agrees(name, log.slice(0, begun + 3), () => 1, begun);
  }, 60_000);

  it('every valid log of the format: after each line', () => {
    expect(Object.keys(FIXTURES).length).toBeGreaterThan(0);
    for (const [name, log] of Object.entries(FIXTURES)) agrees(name, log);
  }, 60_000);

  it('where a piece of an answer comes after every kind of line', () => {
    for (const [name, log] of Object.entries({ ...FIXTURES, 'kitchen-sink': LOGS['kitchen-sink']! })) agrees(name, woven(log));
  }, 60_000);

  it('where another log comes after it, a shorter one, the same one, or none', () => {
    const one = LOGS['rehearsal']!;
    // As a drive that started over writes it: line for line like the first, but for what was asked. At line 1,300 both are in an answer.
    const other = one.map((line) => (line.kind === 'ask' ? { ...line, text: 'Another question.' } : { ...line }));
    const grown = folding();
    for (const log of [one.slice(0, 1300), other.slice(0, 1310), one.slice(0, 1200), one.slice(0, 1201), [], other, other, one]) expect(isDeepStrictEqual(grown(log), fold(log))).toBe(true);
  });
});

describe('a piece of an answer', () => {
  // The log of a real session, with every piece as it came.
  const { log } = Object.values(REPLAY_ONLY)[0]!;
  const nodesOf = ({ eras, branches }: Session) => [...eras.flatMap((era) => [era.system, ...era.nodes]), ...[...branches.values()].flat()];
  const lane = new Map(log.flatMap((line) => (line.kind === 'request' ? [[line.seq, line.lane] as const] : [])));
  /** The nodes that the last piece of LOG that IS so makes anew, where the one before it went into the same place. */
  const madeAnewBy = (is: (piece: Extract<LogLine, { kind: 'delta' }>) => boolean) => {
    const n = log.findLastIndex((line, i) => line.kind === 'delta' && is(line) && [log[i - 1]!].every((before) => before.kind === 'delta' && before.request === line.request && is(before)));
    expect(n).toBeGreaterThan(0);
    const grown = folding();
    const [before, after] = [nodesOf(grown(log.slice(0, n))), nodesOf(grown(log.slice(0, n + 1)))];
    expect(after).toHaveLength(before.length);
    return after.filter((node, i) => node !== before[i]).map((node) => node.kind);
  };

  it('is not looked at again once its answer has ended, but for the first of each', () => {
    const looked = new Set<number>();
    const piece = (seq: number, request: number) => ({ get kind() { return looked.add(seq), 'delta'; }, seq, t: seq, request, text: 'word ' });
    // An answer on the trunk, and beside it the answer of a side call, which ends after it.
    const [trunk, side] = [3, 5];
    const lines = [
      { kind: 'session.start', seq: 0, t: 0, version: 53, opened: 1, model: 'my-model', head: [] },
      { kind: 'ask', seq: 1, t: 1, turn: 1, text: 'Go on.' },
      { kind: 'settlement', seq: 2, t: 2, from: 'awaiting', to: 'turn' },
      { kind: 'request', seq: trunk, t: 3, turn: 1, lane: 'trunk' },
      { kind: 'fork', seq: 4, t: 4, lane: 'interview', of_turn: 1, at: trunk, why: 'evidence', question: 'What did you learn?' },
      { kind: 'request', seq: side, t: 5, turn: 1, lane: 'interview', fork: 4 },
      ...Array.from({ length: 40 }, (_, i) => piece(6 + i, i % 2 === 0 ? trunk : side)),
      { kind: 'response', seq: 46, t: 46, to_request: trunk, text: 'word '.repeat(20) },
      ...Array.from({ length: 20 }, (_, i) => piece(47 + i, side)),
      { kind: 'response', seq: 67, t: 67, to_request: side, text: 'word '.repeat(40) },
      { kind: 'turn.settled', seq: 68, t: 68, turn: 1, reason: 'final' },
    ] as unknown as readonly LogLine[];
    const grown = folding();
    lines.forEach((_, i) => i < lines.length - 1 && grown(lines.slice(0, i + 1)));
    looked.clear();
    grown(lines);
    expect([...looked]).toEqual([6, 7]);
  });

  it('makes the node anew that it goes into, and leaves every other the one that it was', () => {
    expect(madeAnewBy((piece) => piece.reasoning !== undefined && lane.get(piece.request) === 'trunk')).toEqual(['assistant']);
    expect(madeAnewBy((piece) => piece.text !== undefined && lane.get(piece.request) === 'trunk')).toEqual(['assistant']);
    expect(madeAnewBy((piece) => piece.tool_call !== undefined && lane.get(piece.request) === 'trunk')).toEqual(['assistant', 'tool']);
    expect(madeAnewBy((piece) => piece.text !== undefined && lane.get(piece.request) !== 'trunk')).toEqual(['branch']);
  });
});
