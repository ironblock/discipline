import { describe, expect, it } from 'vitest';

import type { LogLine } from '../drive/log.ts';
import { PHASE_RULED_CONTINUE } from '../drive/served/phase-proposal.ts';
import { fold } from './fold.ts';

/** Two turns whose calls carry the same id, as a model may write (#733): a ruling names only one of them. */
const turn = (n: number, at: number): LogLine[] =>
  [
    { seq: at, t: at, kind: 'ask', turn: n, text: `ask ${n}` },
    { seq: at + 1, t: at, kind: 'settlement', from: 'awaiting', to: 'turn' },
    { seq: at + 2, t: at, kind: 'request', lane: 'trunk', turn: n },
    { seq: at + 3, t: at, kind: 'response', to_request: at + 2, text: '', finish_reason: 'tool_calls' },
    { seq: at + 4, t: at, kind: 'tool_call', request: at + 2, turn: n, id: 'call_0', name: 'propose_phase_transition', arguments: '{"to":"build"}', outcome: 'ran', stdout: 'proposed' },
    { seq: at + 5, t: at, kind: 'turn.settled', turn: n, reason: 'final' },
    { seq: at + 6, t: at, kind: 'settlement', from: 'turn', to: 'awaiting' },
  ] as LogLine[];

const LOG: LogLine[] = [
  { seq: 0, t: 0, kind: 'session.start', version: 8, opened: 1790000000000, model: 'm', head: [{ role: 'system', content: 's' }], phases: ['plan', 'build'], phase_transitions: [{ from: 'plan', to: 'build' }], opening_phase: 'plan' },
  ...turn(1, 1),
  ...turn(2, 8),
  { seq: 15, t: 15, kind: 'phase.ruled', call: 'call_0', choice: 'stay', from: 'plan', to: 'build' },
] as LogLine[];

describe('a call id reused across turns (#733)', () => {
  const tools = fold(LOG).eras.flatMap((era) => era.nodes).filter((node) => node.kind === 'tool');

  it('rules only the latest call with that id before the ruling', () => {
    expect(tools.map((t) => (t.kind === 'tool' ? (t.ruled?.choice ?? null) : null))).toEqual([null, 'stay']);
  });

  it('gives the line of a call to the one of its own answer, though one before it never ran', () => {
    const answer = (n: number, at: number, end: object): object[] => [
      { seq: at, kind: 'ask', turn: n, text: `ask ${n}` },
      { seq: at + 1, kind: 'request', lane: 'trunk', turn: n },
      { seq: at + 2, kind: 'delta', request: at + 1, tool_call: { index: 0, id: 'call_0', name: 'bash', arguments: '{"command":"ls"}' } },
      { seq: at + 3, ...end },
    ];
    const lines = [LOG[0]!, ...answer(1, 1, { kind: 'cancelled', request: 2, partial: '' }), ...answer(2, 5, { kind: 'response', to_request: 6, text: '' }), { seq: 9, kind: 'tool_call', request: 6, turn: 2, id: 'call_0', name: 'bash', arguments: '{"command":"ls"}', outcome: 'ran', stdout: '' }];
    const calls = fold(lines.map((line) => ({ t: 0, ...line })) as LogLine[]).eras.flatMap((era) => era.nodes).filter((node) => node.kind === 'tool');
    expect(calls.map((node) => node.kind === 'tool' && node.outcome)).toEqual([undefined, 'ran']);
  });
});

describe('a proposal whose call came with no id (#431)', () => {
  // The drive gave it an id of its own, and logs what the proposal came to before the call's own line.
  const named = (line: LogLine) => JSON.parse(JSON.stringify(line).replaceAll('"p1"', '"drive-3-0"')) as LogLine;
  const [start, ...rest] = PHASE_RULED_CONTINUE.map((line) => (line.kind === 'delta' ? ({ ...line, tool_call: { index: 0, name: 'propose_phase_transition', arguments: '{"to":"build","reason":"the spec is settled"}' } } as LogLine) : named(line)));
  const own = (kind: LogLine['kind']) => rest.find((line) => line.kind === kind)!;
  const until = rest.slice(0, rest.indexOf(own('tool_call')));

  it('says its reason while it waits, and how it was ruled on', () => {
    expect(fold([start!, ...until, own('capture')]).proposal).toMatchObject({ call: 'drive-3-0', to: 'build', reason: 'the spec is settled' });
    // The model's own move is ruled on before its call has its line.
    const moved = fold([start!, ...until, own('capture'), own('phase.ruled'), own('tool_call')]);
    const calls = moved.eras.flatMap((era) => era.nodes).filter((node) => node.kind === 'tool');
    expect(calls).toMatchObject([{ ruled: { choice: 'continue', to: 'build' } }]);
  });
});
