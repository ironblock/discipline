import { describe, expect, it } from 'vitest';

import { LONGEST_ASK_MS, RATES, retime, tokensOf } from './retime.ts';
import type { LogLine } from './log.ts';

/** A scenario's log on its own clock is a canned substrate's: replies after their `delay_ms`, all their words at once, the
 * operator instant. */
const WORDS = ['A long answer, ', 'the kind a person reads ', 'before they ask again.'];
const RAN = [
  { seq: 0, t: 0, kind: 'session.start', version: 8, opened: 1, model: 'm', head: [{ role: 'system', content: 's' }] },
  { seq: 1, t: 2, kind: 'ask', turn: 1, text: 'Scope: a notes file' },
  { seq: 2, t: 3, kind: 'request', lane: 'trunk', turn: 1 },
  { seq: 3, t: 403, kind: 'delta', request: 2, text: WORDS[0] },
  { seq: 4, t: 403, kind: 'delta', request: 2, text: WORDS[1] },
  { seq: 5, t: 403, kind: 'delta', request: 2, text: WORDS[2] },
  { seq: 6, t: 404, kind: 'response', to_request: 2, text: WORDS.join(''), timings: { prompt_n: 2000, cache_n: 0, predicted_n: 16 } },
  { seq: 7, t: 405, kind: 'turn.settled', turn: 1, reason: 'final' },
  { seq: 8, t: 406, kind: 'ask', turn: 2, text: 'Now write it. '.repeat(20) },
  { seq: 9, t: 407, kind: 'request', lane: 'trunk', turn: 2 },
  { seq: 10, t: 900, kind: 'response', to_request: 9, text: 'Written.' },
] as unknown as LogLine[];

describe('the kitchen sink on the compose clock (#798)', () => {
  const placed = retime(RAN);
  const t = (seq: number) => placed.find((line) => line.seq === seq)!.t;

  it('keeps every line, in order, and changes nothing but `t`', () => {
    const untimed = (log: readonly LogLine[]) => log.map((line) => ({ ...line, t: 0 }));
    expect(untimed(placed)).toEqual(untimed(RAN));
  });

  it('never runs backwards', () => {
    for (let i = 1; i < placed.length; i++) expect(placed[i]!.t).toBeGreaterThanOrEqual(placed[i - 1]!.t);
  });

  it('gives the operator time to ask, and never more than the longest that nothing may move for', () => {
    expect(t(1) - t(0)).toBeGreaterThanOrEqual(500);
    expect(t(8) - t(7)).toBe(LONGEST_ASK_MS);
    expect(LONGEST_ASK_MS).toBe(1200);
  });

  it('reads a prompt and writes an answer at the assumed rates, each word when the one before it is written', () => {
    const takes = (words: string) => (tokensOf(words) / RATES.written) * 1000;
    const near = (a: number, b: number) => expect(Math.abs(a - b)).toBeLessThanOrEqual(1);
    near(t(3) - t(2), 100 + (2000 / RATES.read) * 1000);
    near(t(4) - t(3), takes(WORDS[0]!));
    near(t(5) - t(4), takes(WORDS[1]!));
    near(t(6) - t(5), takes(WORDS[2]!));
  });
});

/** A person who types while the model works, stops it, and comes back after a measured gap to a server at its limit. */
const WORKED = [
  { seq: 0, t: 0, kind: 'session.start', version: 53, opened: 1, model: 'm', head: [{ role: 'system', content: 's' }] },
  { seq: 1, t: 1, kind: 'ask', turn: 1, text: 'Run it' },
  { seq: 2, t: 2, kind: 'request', lane: 'trunk', turn: 1 },
  { seq: 3, t: 3, kind: 'steer', turn: 1, text: 'And the big file, too.' },
  { seq: 4, t: 4, kind: 'stop.asked', turn: 1 },
  { seq: 5, t: 5, kind: 'cancelled', request: 2, partial: '' },
  { seq: 6, t: 6, kind: 'turn.settled', turn: 1, reason: 'cancelled' },
  { seq: 7, t: 7, kind: 'settlement', from: 'turn', to: 'awaiting' },
  { seq: 8, t: 8, kind: 'idle.gap', opened_by: 6, notice: 100, read: 500, compose: 700, away: 0, blocked: 0, ended_by: 'ask' },
  { seq: 9, t: 9, kind: 'ask', turn: 2, text: 'Only the last line, please.' },
  { seq: 10, t: 10, kind: 'request', lane: 'trunk', turn: 2 },
  { seq: 11, t: 11, kind: 'request.retried', request: 10, status: 429, attempt: 1, retry_after: 1, wait_ms: 1000 },
  { seq: 12, t: 12, kind: 'delta', request: 10, text: 'It says so.' },
] as unknown as LogLine[];

describe('what a person does while the model works, and a wait', () => {
  const placed = retime(WORKED);
  const t = (seq: number) => placed.find((line) => line.seq === seq)!.t;

  it('gives a message and a stop the time that they take', () => {
    expect(t(3) - t(2)).toBeGreaterThanOrEqual(500);
    expect(t(4) - t(3)).toBeGreaterThanOrEqual(500);
  });

  it('takes a measured idle gap as it was, from the turn’s end, and adds no other time to the ask that ends it', () => {
    expect(t(8) - t(6)).toBe(1300);
    expect(t(9) - t(8)).toBeLessThan(100);
  });

  it('places a queued question once, and its fork says the same time', () => {
    const asked = [
      ...WORKED.slice(0, 3),
      { seq: 3, t: 41, kind: 'fork.queued', question: 'why?' },
      { seq: 4, t: 77, kind: 'fork', lane: 'interview', of_turn: 1, at: 2, why: 'operator', question: 'why?', queued_at: 41 },
    ] as unknown as LogLine[];
    const [posted, fork] = retime(asked).slice(3) as unknown as readonly { readonly t: number; readonly queued_at?: number }[];
    expect(fork!.queued_at).toBe(posted!.t);
    expect(posted!.t).not.toBe(41);
  });

  it('has a moment for each answer to a question, before the call runs, and says a yes to everything again as it was', () => {
    const call = (seq: number, t: number, more: object) => ({ seq, t, kind: 'tool_call', request: 2, turn: 1, id: `c${seq}`, name: 'bash', arguments: '{}', outcome: 'ran', ...more });
    const answered = [
      ...WORKED.slice(0, 3),
      call(3, 1041, { outcome: 'refused', reason: 'declined' }),
      call(4, 2077, { approval: { scope: 'once', decided_at: 2070 } }),
      call(5, 3099, { approval: { scope: 'session', decided_at: 3080 } }),
      call(6, 3120, { approval: { scope: 'session', decided_at: 3080 } }),
    ] as unknown as LogLine[];
    const lines = retime(answered).slice(2) as unknown as readonly { readonly t: number; readonly approval?: { readonly scope: string; readonly decided_at: number } }[];
    const [, declined, once, all, after] = lines;
    expect(declined!.t - lines[0]!.t).toBeGreaterThanOrEqual(500);
    expect(once!.approval!.decided_at - declined!.t).toBe(500);
    expect(once!.t).toBeGreaterThan(once!.approval!.decided_at);
    expect(all!.approval!.decided_at - once!.t).toBe(500);
    expect(after!.approval).toEqual(all!.approval);
    // The one that nobody was asked about begins at once.
    expect(after!.t - all!.t).toBeLessThan(500);
  });

  it('waits for the server as long as the line says', () => {
    expect(t(12) - t(11)).toBeGreaterThanOrEqual(1000);
  });
});

/** A person who does what takes no words, among what the model and the session do. */
const DONE = [
  { seq: 0, t: 0, kind: 'session.start', version: 53, opened: 1, model: 'm', head: [{ role: 'system', content: 's' }] },
  { seq: 1, t: 1, kind: 'settlement', from: 'capture', to: 'awaiting' },
  { seq: 2, t: 2, kind: 'suggestion', shadow: 1, outcome: 'rejected' },
  { seq: 3, t: 3, kind: 'patch', lane: 'operator', op: 'add', entry: { id: 'user-3', text: 'kept' } },
  { seq: 4, t: 4, kind: 'wrap.accepted', call: 1, from: 1, entry: 'user-3', text: 'kept' },
  { seq: 5, t: 5, kind: 'operator.note', command: 'ratify-phase', note: 'not yet' },
  { seq: 6, t: 6, kind: 'phase.ruled', call: 'c1', choice: 'stay', from: 'plan', to: 'build' },
  { seq: 7, t: 7, kind: 'phase.ruled', by: 'model', choice: 'keep', from: 'plan', to: 'build' },
  { seq: 8, t: 8, kind: 'patch', lane: 'self-capture', op: 'add', entry: { id: 'r1/c1/note', text: 'noted' } },
  { seq: 9, t: 9, kind: 'settlement', from: 'awaiting', to: 'capture' },
  { seq: 10, t: 10, kind: 'refused', command: 'undo', because: 'asks-first', during: 'awaiting' },
  { seq: 11, t: 11, kind: 'turn.undone', turn: 1, from: 1 },
  { seq: 12, t: 12, kind: 'files.changed', turn: 1, changes: [] },
] as unknown as LogLine[];

describe('what a person does without a word', () => {
  const placed = retime(DONE);
  const after = (seq: number) => placed[seq]!.t - placed[seq - 1]!.t;

  it('has a moment for each act, once where the act leaves two lines', () => {
    for (const seq of [2, 3, 5, 9, 10, 11]) expect(after(seq), DONE[seq]!.kind).toBeGreaterThanOrEqual(400);
    for (const seq of [4, 6]) expect(after(seq), DONE[seq]!.kind).toBeLessThan(50);
  });

  it('has none for what the model or the session does', () => {
    for (const seq of [1, 7, 8, 12]) expect(after(seq), DONE[seq]!.kind).toBeLessThan(50);
  });
});

describe('a command of a person’s own (#1197)', () => {
  it('has the time to type it, and then to be seen running', () => {
    const own = [
      { seq: 0, t: 0, kind: 'settlement', from: 'capture', to: 'awaiting' },
      { seq: 1, t: 1, kind: 'shell', command: 'python3 -B hours.py', cwd: '~' },
      { seq: 2, t: 90, kind: 'shell.ended', shell: 1, outcome: 'exited', exit: 0, shown: '' },
    ] as unknown as LogLine[];
    const [awaiting, shell, ended] = retime(own);
    expect(shell!.t - awaiting!.t).toBe(500 + 'python3 -B hours.py'.length * 10);
    expect(ended!.t - shell!.t).toBe(300);
  });
});

/** Two runs of one scenario: the same lines, each tool's wall-clock run its own (#891). */
const RUN = (wall: (seq: number) => number) =>
  [
    { seq: 0, t: 0, kind: 'session.start', version: 8, opened: 1, model: 'm', head: [{ role: 'system', content: 's' }] },
    { seq: 1, t: 2, kind: 'ask', turn: 1, text: 'Build it' },
    { seq: 2, t: 3, kind: 'request', lane: 'trunk', turn: 1 },
    { seq: 3, t: 5, kind: 'delta', request: 2, tool_call: { index: 0, id: 'c1', name: 'bash', arguments: '{"command":"make"}' } },
    { seq: 4, t: 6 + wall(4), kind: 'tool_call', request: 2, turn: 1, id: 'c1', name: 'bash', arguments: '{"command":"make"}', outcome: 'ran', exit: 0 },
    { seq: 5, t: 7 + wall(4), kind: 'request', lane: 'trunk', turn: 1 },
    { seq: 6, t: 9 + wall(4), kind: 'delta', request: 5, tool_call: { index: 0, id: 'c2', name: 'bash', arguments: '{"command":"make slow"}' } },
    { seq: 7, t: 1010 + wall(4), kind: 'timeout.near', request: 5, call: 'c2', timeout_ms: 16000 },
    { seq: 8, t: 10 + wall(4) + wall(8), kind: 'tool_call', request: 5, turn: 1, id: 'c2', name: 'bash', arguments: '{"command":"make slow"}', outcome: 'ran', timeout_ms: 16000 },
    { seq: 9, t: 11 + wall(4) + wall(8), kind: 'request', lane: 'trunk', turn: 1 },
    { seq: 10, t: 12 + wall(4) + wall(8), kind: 'response', to_request: 9, text: 'Built, slowly.' },
  ] as unknown as LogLine[];

describe('a tool’s run placed from its line, not its wall clock (#891)', () => {
  const once = retime(RUN((seq) => (seq === 4 ? 3 : 15990)));
  const again = retime(RUN((seq) => (seq === 4 ? 912 : 16007)));
  const t = (log: readonly LogLine[], seq: number) => log.find((line) => line.seq === seq)!.t;

  it('places two runs of one scenario on the same `t`s', () => {
    expect(again.map((line) => line.t)).toEqual(once.map((line) => line.t));
  });

  it('runs a command long enough to be seen, and one that timed out no longer than two seconds, whatever its timeout', () => {
    const ran = t(once, 4) - t(once, 3);
    expect(ran).toBeGreaterThanOrEqual(300);
    expect(ran).toBeLessThan(1000);
    expect(t(once, 7) - t(once, 6)).toBeGreaterThanOrEqual(500);
    expect(t(once, 8) - t(once, 7)).toBeGreaterThanOrEqual(500);
    expect(t(once, 8) - t(once, 6)).toBeLessThanOrEqual(2000);
  });
});
