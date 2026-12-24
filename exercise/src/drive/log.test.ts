import { readdirSync, readFileSync } from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

import { describe, expect, it } from 'vitest';

import { fold } from '../session/fold.ts';
import type { TrunkNode } from '../session/fold.ts';
import type { LogLine } from './log.ts';
import { PHASE_PROPOSED, PHASE_RULED_CONTINUE } from './served/phase-proposal.ts';
import { SELF_CAPTURE } from './served/self-capture.ts';
import { TANGENT_CLOSED, TANGENT_OPEN } from './served/tangent.ts';
import { holding, needsOf } from './log.ts';
import { respelled } from './spelling.ts';

/**
 * `diet`'s own valid logs (`diet/formats/log/fixtures/valid/`), folded. A
 * line's shape is `diet`'s -- its types generated from the format (#144) and
 * checked in its CI -- so what is left to hold here is the surface's half:
 * every fixture folds, into a session, with no line the fold counts as
 * unknown. A kind `diet` gains fails here before it fails in a session.
 *
 * The events are READ BY `diet`: each fixture's `.expected.json` is what
 * `diet check-log` projects from it, pinned by the conformance corpus. A
 * second reader here, splitting the raw text, would need a second rule for
 * a torn final line (#230), which `diet`'s reader sets aside and counts.
 */
const valid = path.join(path.dirname(fileURLToPath(import.meta.url)), '../../../diet/formats/log/fixtures/valid');
const fixtures = readdirSync(valid).filter((f) => f.endsWith('.jsonl')).sort();

// Read as the surface reads them: a v7 log's `seam` is this vocabulary's `meditation` (#583).
const logOf = (file: string): LogLine[] =>
  (
    JSON.parse(readFileSync(path.join(valid, file.replace(/\.jsonl$/, '.expected.json')), 'utf8')) as {
      events: LogLine[];
    }
  ).events.map(respelled);

describe("diet's valid v0 logs, as the surface reads them", () => {
  it('finds the fixtures', () => {
    expect(fixtures.length).toBeGreaterThan(0);
  });

  for (const file of fixtures) {
    it(file, () => {
      const session = fold(logOf(file));
      expect([...session.unknown.keys()], `${file}: kinds the fold does not know`).toEqual([]);
      expect(session.state).not.toBe('connecting');
    });
  }

  it('folds an answered turn into an ask and its answer', () => {
    const session = fold(logOf('an-answered-turn.jsonl'));
    const nodes = session.eras[0]?.nodes ?? [];
    expect(nodes.map((n) => n.kind)).toEqual(['user', 'assistant']);
    const answer = nodes[1];
    const response = logOf('an-answered-turn.jsonl').find((l) => l.kind === 'response');
    expect(answer?.kind === 'assistant' && answer.progress).toBe('done');
    expect(answer?.kind === 'assistant' && answer.text).toBe(response?.kind === 'response' ? response.text : undefined);
  });

  it("carries the operator's edit and flag onto working memory (v7, #150)", () => {
    const file = 'a-v7-operator-edit-and-flag-carried-by-a-seam.jsonl';
    const lines = logOf(file);
    const memory = fold(lines).memory;
    const edited = memory.find((entry) => entry.id === 'd2');
    expect(edited?.lane).toBe('operator');
    // Its meditation left the flag unaddressed, so it stays pending to the next one (#749).
    expect(edited?.flag).toBe('is one team enough?');
    expect(memory.find((entry) => entry.id === 'd1')?.state).toBe('superseded');
  });

  it("opens a second era at a served meditation (v6, #493): its system prompt is the head's and the render, and it says what it carried", () => {
    const file = 'a-v6-seam-the-operator-declared.jsonl';
    const line = logOf(file).find((l) => l.kind === 'meditation');
    const session = fold(logOf(file));
    expect(session.eras).toHaveLength(2);
    const era = session.eras[1]!;
    const head = logOf(file).find((l) => l.kind === 'session.start');
    const system = head?.kind === 'session.start' ? head.head.find((m) => m.role === 'system')?.content : undefined;
    // The head's system message, a blank line, then the render: what `refill` sends.
    expect(era.system.text).toBe(line?.kind === 'meditation' ? `${system}\n\n${line.render}` : undefined);
    expect(era.system.render).toBe('placeholder');
    expect(era.meditation?.carried).toEqual({ entries: 1, turns: 0 });
    expect(era.nodes.map((n) => n.kind)).toEqual(['user', 'assistant']);
  });

  it('a meditation since #597 leaves the system prompt alone: the era opens on the user message carrying the render', () => {
    const file = 'a-v7-seam-whose-refill-is-a-message.jsonl';
    const line = logOf(file).find((l) => l.kind === 'meditation');
    const era = fold(logOf(file)).eras[1]!;
    expect(era.system.placement).toBe('message');
    expect(era.system.text).toBe(line?.kind === 'meditation' ? `<summary>\n${line.render}\n</summary>` : undefined);
  });

  it('folds a stopped call as cancelled, keeping what arrived', () => {
    const answer = fold(logOf('a-cancelled-turn.jsonl')).eras[0]?.nodes.find((n) => n.kind === 'assistant');
    expect(answer?.kind === 'assistant' && answer.progress).toBe('cancelled');
    expect(answer?.kind === 'assistant' && answer.text).toBe('Hel');
  });

  it('keeps a cancelled turn that had said something in the model’s context, as diet now does (#575), and marks one cancelled before a word out', () => {
    const marks = (log: LogLine[]) => (fold(log).eras[0]?.nodes ?? []).filter((n) => n.kind === 'user' || n.kind === 'assistant').map((n) => [n.kind, 'outOfContext' in n ? n.outOfContext : false]);
    const said = logOf('a-cancelled-turn.jsonl');
    expect(marks(said)).toEqual([['user', false], ['assistant', false]]);
    const silent = said.map((line) => (line.kind === 'cancelled' ? { ...line, partial: '' } : line)) as LogLine[];
    expect(marks(silent)).toEqual([['user', 'cancelled'], ['assistant', 'cancelled']]);
  });

  it('marks a failed or timed-out turn’s ask and answer as out of the model’s context, by its settle word, and an answered one’s not (#289)', () => {
    const marks = (file: string) => (fold(logOf(file)).eras[0]?.nodes ?? []).filter((n) => n.kind === 'user' || n.kind === 'assistant').map((n) => [n.kind, 'outOfContext' in n ? n.outOfContext : false]);
    expect(marks('a-turn-whose-connection-failed.jsonl')).toEqual([['user', 'failed'], ['assistant', 'failed']]);
    expect(marks('a-turn-that-ran-out-of-time.jsonl')).toEqual([['user', 'timeout'], ['assistant', 'timeout']]);
    expect(marks('an-answered-turn.jsonl')).toEqual([['user', false], ['assistant', false]]);
  });

  it('keeps a turn that failed after its tool steps on the trunk, as diet now does (#541): only its failing step is out of context', () => {
    // diet's own turn of one call that ran, then a second request that failed: the step a later request followed stays.
    const ran = logOf('a-v3-tool-call-that-ran.jsonl');
    const at = ran.length;
    const failedAfter: LogLine[] = [
      ...ran,
      { kind: 'request', lane: 'trunk', seq: at, t: 95, turn: 1 },
      { kind: 'request.failed', reason: 'transport', message: 'could not connect: refused', request: at, seq: at + 1, t: 100 },
      { kind: 'turn.settled', reason: 'failed', seq: at + 2, t: 105, turn: 1 },
    ] as LogLine[];
    const marks = (log: LogLine[]) => (fold(log).eras[0]?.nodes ?? []).filter((n) => n.kind === 'user' || n.kind === 'assistant').map((n) => [n.kind, 'outOfContext' in n ? n.outOfContext : false]);
    expect(marks(failedAfter)).toEqual([
      ['user', false],
      ['assistant', false],
      ['assistant', 'failed'],
    ]);
    // A turn that failed on its first request ran nothing and keeps nothing: ask and answer both out, as before.
    expect(marks(logOf('a-turn-whose-connection-failed.jsonl'))).toEqual([['user', 'failed'], ['assistant', 'failed']]);
  });

  it('marks the ask of each turn that left nothing in the conversation, however it ended, since no rebuild lists it (#1200)', () => {
    const log = logOf('a-turn-whose-connection-failed.jsonl');
    const upTo = (kind: string) => log.slice(0, log.findIndex((line) => line.kind === kind));
    const askOf = (lines: readonly object[], reason: string) => {
      const session = fold([...lines, { kind: 'turn.settled', reason, seq: 90, t: 900, turn: 1 }] as LogLine[]);
      return session.eras[0]!.nodes.flatMap((n) => (n.kind === 'user' ? [n.outOfContext] : []));
    };
    const [asked, sent] = [upTo('request'), upTo('request.failed')];
    const request = sent.at(-1)!.seq;
    const answered = [...sent, { kind: 'response', text: '', to_request: request, seq: 80, t: 800 }];
    // Stopped while the question before its first request ran, or never sent.
    for (const reason of ['cancelled', 'stopped']) expect([reason, askOf(asked, reason)]).toEqual([reason, [reason]]);
    for (const reason of ['failed', 'timeout', 'api_cap', 'summary_failed']) expect([reason, askOf(sent, reason)]).toEqual([reason, [reason]]);
    // A step that ran stays when nothing was sent after it, and so does the ask. One that the turn failed in does not.
    for (const reason of ['cancelled', 'stopped', 'summary_failed', 'max_steps']) expect([reason, askOf(answered, reason)]).toEqual([reason, [undefined]]);
    for (const reason of ['failed', 'timeout']) expect([reason, askOf(answered, reason)]).toEqual([reason, [reason]]);
  });

  it('says of a command the person ran which message told the model of it, and that the model lost it with a closed tangent', () => {
    const log = logOf('a-command-told-in-a-tangent-that-was-closed.jsonl');
    const saidOf = (lines: readonly object[]) => {
      const command = fold(lines as LogLine[]).eras[0]!.nodes.find((n) => n.kind === 'shell');
      return command?.kind === 'shell' && { told: command.told, refused: command.refused, rolledBack: command.rolledBack };
    };
    const nothing = { told: undefined, refused: undefined, rolledBack: undefined };
    const ask = log.find((line) => line.kind === 'ask')!.seq;
    expect(saidOf(log.filter((line) => line.kind !== 'tangent.close' && line.kind !== 'tangent.open'))).toEqual({ ...nothing, told: String(ask) });
    expect(saidOf(log)).toEqual({ ...nothing, rolledBack: String(ask) });
    // A message whose turn left nothing told nothing, however the turn ended: the next one does.
    const sent = log.slice(0, 8);
    for (const reason of ['cancelled', 'failed', 'timeout', 'api_cap', 'stopped', 'summary_failed']) {
      expect([reason, saidOf([...sent, { kind: 'turn.settled', reason, seq: 8, t: 40, turn: 1 }])]).toEqual([reason, nothing]);
    }
  });

  it('leaves the ask of a cut turn unmarked though its first request here failed, since the steps that rode along stay (v58, #1209)', () => {
    const log = logOf('a-v50-ask-resuming-a-cut-turn.jsonl');
    const askOf = (version: number, kept: number) => {
      const begun = log.slice(0, 5).map((line) => (line.kind === 'session.start' ? { ...line, version } : line.kind === 'ask' ? { ...line, resumed_turn_steps_kept: kept } : line));
      const failed = { kind: 'request.failed', reason: 'server', status: 503, message: 'busy', request: 4, seq: 5, t: 20 };
      const session = fold([...begun, failed, { kind: 'turn.settled', reason: 'failed', seq: 6, t: 25, turn: 1 }] as LogLine[]);
      return session.eras[0]!.nodes.flatMap((n) => (n.kind === 'user' ? [n.outOfContext] : []));
    };
    expect(askOf(58, 1)).toEqual([undefined]);
    // With no step, or in an older session, nothing of the turn stayed.
    expect([askOf(58, 0), askOf(57, 1)]).toEqual([['failed'], ['failed']]);
  });

  it('marks the ask of a turn that finished no step, though its request went twice: refused as too long, and sent again (#1200)', () => {
    // diet's own turn two, whose request the server refused as too long: the context was rebuilt, and the same step went again.
    const log = logOf('a-question-asked-after-the-new-model-refused-the-length.jsonl');
    const again = log.findLast((line) => line.kind === 'request' && line.lane === 'trunk')!;
    const refused = (request: number, seq: number) => ({ kind: 'request.failed', reason: 'context_overflow', status: 400, message: 'too long', request, seq, t: again.t });
    const marks = (reason: string, ...lines: object[]) => {
      const turn = [...log.slice(0, again.seq + 1), ...lines, { kind: 'turn.settled', reason, seq: again.seq + lines.length + 1, t: again.t, turn: 2 }] as LogLine[];
      return fold(turn).eras.flatMap((era) => era.nodes).flatMap((n) => (n.kind === 'user' && n.turn === 2 ? [n.outOfContext] : []));
    };
    expect(marks('failed', refused(again.seq, again.seq + 1))).toEqual(['failed']);
    expect(marks('cancelled', { kind: 'cancelled', partial: '', request: again.seq, seq: again.seq + 1, t: again.t })).toEqual(['cancelled']);
    // Once an answer came and a later request followed it, the turn keeps that step, and its ask.
    const step = [
      { kind: 'response', text: '', to_request: again.seq, seq: again.seq + 1, t: again.t },
      { ...again, seq: again.seq + 2 },
      refused(again.seq + 2, again.seq + 3),
    ];
    expect(marks('failed', ...step)).toEqual([undefined]);
  });

  it('folds a reasoning delta as reasoning, not answer', () => {
    const log = logOf('a-reasoning-delta.jsonl');
    const answer = fold(log).eras[0]?.nodes.find((n) => n.kind === 'assistant');
    expect(answer?.kind === 'assistant' && answer.reasoning).toBe('thinking\nstill');
    expect(answer?.kind === 'assistant' && answer.text).toBe('ok');
  });

  it("reads a failure by its reason, never its message: two failures differing only in message fold alike (ruled on #140)", () => {
    const log = logOf('a-turn-whose-connection-failed.jsonl');
    const withMessage = (message: string) => fold(log.map((l) => (l.kind === 'request.failed' ? { ...l, message } : l)));
    const [bare, told] = [withMessage(''), withMessage('The server did not answer within 5s. It may be loading a model, out of memory, or gone; the transport gave up waiting and dropped the connection after one attempt.')];
    // The message is shown, verbatim, and read for nothing: take it out and the two sessions are the same.
    const unsaid = (session: typeof bare) =>
      JSON.stringify({
        state: session.state,
        receipt: session.receipt,
        eras: session.eras.map((era) => era.nodes.map((n) => (n.kind === 'assistant' && n.failure ? { ...n, failure: { ...n.failure, message: '' } } : n))),
      });
    expect(log.some((l) => l.kind === 'request.failed')).toBe(true);
    expect(unsaid(told)).toBe(unsaid(bare));
    const failed = told.eras[0]?.nodes.find((n) => n.kind === 'assistant');
    expect(failed?.kind === 'assistant' && failed.failure?.reason).toBe('transport');
  });

  it("draws diet's forks off the trunk: a fork line names no slot, so each goes to a side slot, and the session has one (v5)", () => {
    const file = 'a-v5-scoping-fork-that-patched-and-a-read-fork-that-declined.jsonl';
    const session = fold(logOf(file));
    const branches = [...session.branches.values()].flat();
    expect(branches).toHaveLength(logOf(file).filter((l) => l.kind === 'fork').length);
    for (const b of branches) {
      expect(b.slot).not.toBe(session.trunkSlot);
      expect(b.slot).toBeLessThan(session.slots);
    }
  });

  it('needs nothing ahead of the format on any line diet writes: the gaps overlay outlines none of it (#503)', () => {
    for (const file of fixtures) for (const line of logOf(file)) expect(needsOf(line), `${file}: seq ${line.seq} (${line.kind})`).toEqual([]);
  });

  it('reads the lever states a session declares off its first line, and leaves out what it does not declare (#573)', () => {
    const levers = (file: string) => fold(logOf(file)).levers;
    expect(levers('a-v7-call-that-ran-with-approvals-off.jsonl')).toEqual({ approvals: 'off' });
    expect(levers('a-v7-imperative-delivery-after-an-ask.jsonl')).toEqual({ approvals: 'gate', forkDelivery: 'imperative' });
    expect(levers('a-v7-session-sending-thinking-off.jsonl')).toEqual({ approvals: 'gate', reasoning: 'thinking off' });
    expect(levers('a-v7-session-sending-a-reasoning-effort.jsonl')).toEqual({ approvals: 'gate', reasoning: 'effort medium' });
    expect(levers('what-the-operator-said-yes-to.jsonl')).toMatchObject({ approvals: 'ask' });
    // Before v7 the log has no approval lever to declare: undeclared, not assumed.
    expect(levers('an-answered-turn.jsonl')).toEqual({});
  });

  it('folds a tangent: open, its entries are its own; closed, they are ruled on and its turns rolled back (#608)', () => {
    const open = fold([...TANGENT_OPEN]);
    expect(open.tangent).toEqual({ id: 't/1', entries: ['e1', 'e2'] });
    expect(open.tangentsOpened).toBe(1);
    const closed = fold([...TANGENT_CLOSED]);
    expect(closed.tangent).toBeUndefined();
    expect(closed.memory.map((e) => [e.id, e.state])).toEqual([
      ['e1', 'live'],
      ['e2', 'retired'],
    ]);
    // The turn asked inside the tangent left the trunk at its close; the one before it did not.
    const marks = (closed.eras[0]?.nodes ?? []).filter((n) => n.kind === 'user' || n.kind === 'assistant').map((n) => [n.kind, n.turn, 'outOfContext' in n ? n.outOfContext : false]);
    expect(marks).toEqual([
      ['user', 1, false],
      ['assistant', 1, false],
      ['user', 2, 'rolled-back'],
      ['assistant', 2, 'rolled-back'],
    ]);
  });

  it('reads the phase graph off the first line, opens in its opening phase, and moves with each meditation that moved (#563)', () => {
    const log = logOf('a-v7-seam-that-moved-a-phase.jsonl');
    const opened = fold(log.slice(0, 1));
    expect(opened.phase).toBe('plan');
    expect(opened.phaseMoves).toEqual(['build']);
    const moved = fold(log);
    expect(moved.phase).toBe('build');
    expect(moved.phaseMoves).toEqual(['review']);
    // A log with no graph offers no move.
    expect(fold(logOf('an-answered-turn.jsonl')).phaseMoves).toEqual([]);
  });

  it('folds the harness’s notes onto the ask they followed, and a self-capture call’s outcome onto the call (#574)', () => {
    const userOf = (log: LogLine[], turn: number) => fold(log).eras[0]?.nodes.find((n) => n.kind === 'user' && n.turn === turn);
    const delivered = userOf(logOf('a-v7-imperative-delivery-after-an-ask.jsonl'), 2);
    expect(delivered?.kind === 'user' && delivered.delivered?.framing).toBe('imperative');
    const recalled = userOf(logOf('a-v7-recall-after-an-ask.jsonl'), 2);
    expect(recalled?.kind === 'user' && recalled.recalled?.recall).toBe('literal');
    const session = fold([...SELF_CAPTURE]);
    expect([...session.unknown.keys()]).toEqual([]);
    const reminded = session.eras[0]?.nodes.find((n) => n.kind === 'user' && n.turn === 2);
    expect(reminded?.kind === 'user' && reminded.reminded).toBe('If this turn settled anything worth keeping, record it with update_record.');
    const call = session.eras[0]?.nodes.find((n) => n.kind === 'tool');
    expect(call?.kind === 'tool' && call.capture).toEqual({ outcome: 'recorded', entries: ['r10/c1/fact'] });
  });

  it('keeps the whole lever table session.start declares, as given, and none for a log from before it (#573, #623)', () => {
    const declared = logOf('a-v7-session-declaring-its-levers.jsonl');
    const start = declared[0];
    expect(fold(declared).levers.table).toEqual(start?.kind === 'session.start' ? start.levers : undefined);
    expect(fold(declared).levers.table).not.toBeUndefined();
    expect(fold(logOf('an-answered-turn.jsonl')).levers.table).toBeUndefined();
  });

  it('folds the imperative a v6 operator fork was sent with onto its branch, before its question (audit 9)', () => {
    const file = 'a-v49-an-operator-fork-naming-its-imperative.jsonl';
    const [branch] = [...fold(logOf(file)).branches.values()].flat();
    expect(branch?.question).toBe('Why that file?');
    expect(branch?.imperative).toBe('Answer from this turn alone. No tool can run here: answer in text, from what you have already read.');
    const [plain] = [...fold(logOf('a-v48-a-queued-fork-logged-as-it-is-posted.jsonl')).branches.values()].flat();
    expect(plain?.imperative).toBeUndefined();
  });

  it('draws the trunk’s own working-memory changes from their patch lines, each with its lane (#574, #627)', () => {
    const session = fold(logOf('a-v7-self-capture-patch-named-by-its-lane.jsonl'));
    expect([...session.unknown.keys()]).toEqual([]);
    expect(session.memory.map((e) => [e.id, e.text, e.state, e.lane])).toEqual([['r3/call-1/fact', 'The parser drops blank lines before it tokenizes.', 'live', 'self-capture']]);
  });

  describe('what the server refused in a turn that stays (v56, #1200)', () => {
    const log = logOf('a-command-whose-message-the-server-refused.jsonl');
    /** Of turn three: why each message is out, whether its call's output is, and whether what was told of a command is. */
    const outOf = (change: (line: LogLine) => object, ...more: object[]) => marksOf(fold([...log.map((line) => ({ ...line, ...change(line) })), ...more] as LogLine[]).eras[0]!.nodes);
    const marksOf = (nodes: readonly TrunkNode[]) => {
      const call = nodes.find((n) => n.kind === 'tool');
      const command = nodes.find((n) => n.kind === 'shell' && n.id === '25');
      return {
        said: nodes.flatMap((n) => (n.kind === 'user' && n.turn === 3 ? [[n.text, n.outOfContext]] : [])),
        output: call?.kind === 'tool' && { leftOut: call.leftOut, wrapWaiting: call.wrapWaiting },
        told: command?.kind === 'shell' && command.refused === undefined,
      };
    };
    const left = { said: [['Go on now.', undefined], ['My notes say more.', 'refused']], output: { leftOut: true, wrapWaiting: undefined }, told: false };
    const kept = { said: [['Go on now.', undefined], ['My notes say more.', undefined]], output: { leftOut: undefined, wrapWaiting: undefined }, told: true };

    it('is out: what was said since the last step, and that step’s output', () => {
      expect(outOf(() => ({}))).toEqual(left);
    });

    it('is out for a wrap too, which finds nothing to take the place of', () => {
      expect(outOf(() => ({}), { kind: 'wrap.accepted', call: 28, from: 28, seq: log.length, t: 900 })).toEqual(left);
    });

    it('stayed in an older log, but for what was told of a command', () => {
      expect(outOf((line) => (line.kind === 'session.start' ? { version: 55 } : {}))).toEqual({ ...kept, told: false });
    });

    /** The refusal of turn three is a busy server, and turn four's one request ends as END says. */
    const then = (...end: object[]) => {
      const lines = log.flatMap((line) => (line.seq === 32 ? [{ ...line, status: 503 }] : line.seq < 38 ? [line] : line.seq === 38 ? end : []));
      return fold(lines as LogLine[]).eras[0]!.nodes;
    };
    const settled = (reason: string) => ({ kind: 'turn.settled', reason, seq: 41, t: 500, turn: 4 });

    it('is out where a busy server ended its turn and the next message was refused, which holds it too', () => {
      const refused = [{ kind: 'request.failed', reason: 'server', status: 400, message: 'no', request: 37, seq: 40, t: 490 }, settled('failed')];
      expect(marksOf(then(...refused))).toEqual(left);
      // A server that is busy again refuses nothing.
      expect(marksOf(then({ ...refused[0], status: 503 }, settled('failed')))).toEqual(kept);
    });

    /** Turn five, whose one request is refused. */
    const later = [
      { kind: 'ask', text: 'And this?', seq: 42, t: 510, turn: 5 },
      { kind: 'request', lane: 'trunk', seq: 43, t: 520, turn: 5 },
      { kind: 'request.failed', reason: 'server', status: 400, message: 'no', request: 43, seq: 44, t: 530 },
      { ...settled('failed'), seq: 45, turn: 5 },
    ];

    it('stays once a request that held it was answered, also in part, whatever is refused later', () => {
      expect(marksOf(then({ kind: 'response', text: 'Yes.', to_request: 37, seq: 40, t: 490 }, settled('final'), ...later))).toEqual(kept);
      expect(marksOf(then({ kind: 'cancelled', partial: 'Yes', request: 37, seq: 40, t: 490 }, settled('cancelled'), ...later))).toEqual(kept);
    });

    it('is no output of a step that the turn ended in, for a failure or past its limit: the conversation never held it', () => {
      const ran = log.find((line) => line.kind === 'tool_call')!;
      const answered = [
        { kind: 'response', text: '', finish_reason: 'tool_calls', to_request: 37, seq: 39, t: 490 },
        { ...ran, id: 'call-2', request: 37, turn: 4, seq: 40, t: 495 },
      ];
      for (const reason of ['failed', 'max_steps']) {
        const calls = then(...answered, settled(reason), ...later).flatMap((n) => (n.kind === 'tool' ? [n.leftOut] : []));
        expect([reason, calls]).toEqual([reason, [undefined, undefined]]);
      }
    });

    it('is nothing of a turn that ended before it sent a request, after one that was refused', () => {
      const [ran, ended, note] = [25, 26, 30].map((seq) => log.find((line) => line.seq === seq)!);
      const lines = [
        ...log.filter((line) => line.seq <= 35),
        { ...ran, seq: 36 },
        { ...ended, shell: 36, seq: 37 },
        { ...note, shell: 36, seq: 38, turn: 4 },
        { ...settled('cancelled'), seq: 39 },
      ];
      const refused = fold(lines as LogLine[]).eras[0]!.nodes.flatMap((n) => (n.kind === 'shell' ? [n.refused !== undefined] : []));
      expect(refused).toEqual([true, false, true, false]);
    });

    it('is told by each way that a request can end, as diet tells it', () => {
      const failed = (end: object) => outOf((line) => (line.kind === 'request.failed' ? end : {}));
      const refused = [400, 403, 413, 422];
      for (const status of [...refused, 401, 404, 429, 500, 503]) expect([status, failed({ status })]).toEqual([status, refused.includes(status) ? left : kept]);
      expect(failed({ reason: 'refusal', status: 200 })).toEqual(left);
      expect(failed({ reason: 'transport', status: undefined })).toEqual(kept);
      const cancelled = outOf((line) => (line.seq === 32 ? { kind: 'cancelled', partial: '' } : line.seq === 33 ? { reason: 'cancelled' } : {}));
      expect(cancelled).toEqual(kept);
    });

    it('is nothing where serve only inferred an overflow, from the size of a prompt that met a busy server', () => {
      const overflow = (inferred: boolean) => outOf((line) => (line.kind === 'request.failed' ? { reason: 'context_overflow', status: 503, prompt_tokens: 24_000, window: 32_768, inferred } : {}));
      expect(overflow(true)).toEqual(kept);
      expect(overflow(false)).toEqual(left);
    });
  });

  it('folds what the operator said while a turn ran: waiting, then at its place in the turn, the next turn’s ask, or returned (v53)', () => {
    const log = logOf('a-v53-messages-sent-while-a-turn-ran.jsonl');
    const at = (seq: number) => fold(log.filter((line) => line.seq <= seq));
    const waits = (seq: number) => at(seq).waiting.map((said) => said.text);
    expect(waits(7)).toEqual(['Use pnpm.', 'Never mind that.']);
    // One taken back, and the other joined after the call's result.
    expect(at(8).returned).toEqual([{ steer: 7, text: 'Never mind that.' }]);
    // The page may not have the pictures that its line names, when it was loaded since it was said.
    const files = [{ path: `files/${'f'.repeat(64)}`, sha256: 'f'.repeat(64), media_type: 'image/png', bytes: 48_213 }];
    const pictured = log.filter((line) => line.seq <= 8).map((line) => (line.seq === 7 ? ({ ...line, files } as LogLine) : line));
    expect(fold(pictured).returned).toEqual([{ steer: 7, text: 'Never mind that.', files }]);
    expect(waits(10)).toEqual(['Use pnpm.']);
    const joined = at(13);
    expect(joined.waiting).toEqual([]);
    const nodes = joined.eras[0]!.nodes.map((n) => (n.kind === 'user' ? [n.kind, n.turn, n.text, n.steered, n.noticed] : [n.kind]));
    expect(nodes).toEqual([
      ['user', 1, 'Start the dev server.', undefined, undefined],
      ['assistant'],
      ['tool'],
      ['user', 1, 'Use pnpm.', true, 'The user pinned a fact: The port is 5182.'],
      ['assistant'],
    ]);
    // The turn over first: the oldest is the next turn's ask, and the rest stands after it.
    expect(waits(19)).toEqual(['And be brief.', 'No emoji.']);
    const session = fold(log);
    expect([...session.unknown.keys()]).toEqual([]);
    expect(session.waiting).toEqual([]);
    const second = session.eras[0]!.nodes.flatMap((n) => (n.kind === 'user' && n.turn === 2 ? [[n.text, n.steered]] : []));
    expect(second).toEqual([
      ['And be brief.', undefined],
      ['No emoji.', true],
    ]);
    expect(session.returned.map((back) => back.text)).toEqual(['Never mind that.', 'Stop there.']);
  });

  it('counts the turns of a session that goes on from an earlier one on from there, in the trunk and in the receipt (v55)', () => {
    const log = logOf('a-session-that-goes-on-from-anothers-end.jsonl');
    const session = fold(log);
    expect([...session.unknown.keys()]).toEqual([]);
    const nodes = session.eras.flatMap((era) => era.nodes).map((n) => (n.kind === 'user' ? [n.kind, n.turn] : [n.kind]));
    expect(nodes).toEqual([['user', 13], ['assistant']]);
    // What came along with the conversation is no patch of this session's.
    expect(session.receipt).toMatchObject({ asks: 1, patches: 0, liveEntries: 2, gapsTotal: 1 });
    expect(fold(log.filter((line) => line.seq <= 6))).toMatchObject({ state: 'turn', openTurn: 13 });
  });

  it('folds what came along from the earlier session: its entries as nothing new, and the tangent still open (v55)', () => {
    const log = logOf('a-session-that-goes-on-from-anothers-end.jsonl').filter((line) => line.seq < 5);
    const session = fold(log);
    expect(session.state).toBe('awaiting');
    expect(session.memory.map((e) => [e.id, e.state, e.fresh, e.pinned])).toEqual([
      ['user-pin-9', 'live', false, true],
      ['row-00000001', 'live', false, undefined],
    ]);
    expect(session).toMatchObject({ tangentsOpened: 2, tangent: { id: 't/2', entries: ['row-00000001'] } });
    // The conversation is there before the first ask, so another model reads it from the start.
    const changed = { seq: 5, t: 25, kind: 'model.changed', from: 'a-model', to: 'another', window: 65_536, window_by: 'reported' } as LogLine;
    expect(fold([...log, changed]).eras[0]?.nodes).toMatchObject([{ kind: 'model', unread: true }]);
    // An entry that this session changes is new.
    const parked = { seq: 5, t: 25, kind: 'patch', lane: 'operator', op: 'park', entry: { id: 'row-00000001', text: '' } } as unknown as LogLine;
    expect(fold([...log, parked]).memory.filter((e) => e.fresh).map((e) => e.id)).toEqual(['row-00000001']);
  });

  it('gives back what the earlier session never sent, with its pictures, until something is said here (v55)', () => {
    const log = logOf('a-session-that-goes-on-from-anothers-end.jsonl');
    const { returned } = fold(log.filter((line) => line.seq < 5));
    expect(returned.map(({ text, given }) => [text, given?.session, given?.files.length])).toEqual([
      ['Now make it look like this.', 1790000000000, 1],
      ['And use pnpm.', 1790000000000, 0],
    ]);
    expect(fold(log.filter((line) => line.seq <= 5)).returned).toEqual([]);
  });

  it('still gives that back where a cut turn goes on by itself, since nobody has said anything here (#1209)', () => {
    const [start, given] = logOf('a-carried-session-that-gives-words-back.jsonl');
    const goesOn = { seq: 2, t: 10, kind: 'ask', turn: 1, text: 'Build it.', resumed_meditation_seq: 9, resumed_turn_steps_kept: 1, resumed_steps_sha256: 'a'.repeat(64) };
    const texts = (...more: object[]) => fold([start!, given!, ...(more as LogLine[])]).returned.map((back) => back.text);
    expect(texts()).toHaveLength(1);
    expect(texts(goesOn)).toEqual(texts());
    expect(texts(goesOn, { seq: 3, t: 15, kind: 'steer', turn: 1, text: 'Use pnpm.' })).toEqual([]);
  });

  it('says which turn took the end of the earlier session out of the conversation, and gives back what was said there (v58, #1214)', () => {
    const log = logOf('a-session-that-goes-on-without-the-end-of-the-one-before.jsonl');
    const upTo = (seq: number) => fold(log.filter((line) => line.seq <= seq));
    const ends = (session: ReturnType<typeof fold>) => session.eras[0]!.nodes.flatMap((n) => (n.kind === 'settled' ? [[n.turn, n.earlierOutputs]] : []));
    expect(ends(upTo(5))).toEqual([[2, undefined]]);
    expect(upTo(5).returned).toEqual([]);
    expect(ends(upTo(12))).toEqual([[2, undefined], [3, 1]]);
    const sha256 = 'f'.repeat(64);
    const picture = { path: `files/${sha256}`, sha256, media_type: 'image/png', bytes: 48213 };
    expect(upTo(12).returned).toEqual([{ steer: 11, text: 'see that?', given: { session: 1790000000000, files: [picture] } }]);
    expect(upTo(14).returned).toEqual([]);
    expect([...fold(log).unknown.keys()]).toEqual([]);
    const carried = fold(logOf('a-carried-session-that-goes-on-without-two-outputs.jsonl'));
    expect([ends(carried), carried.returned]).toEqual([[[1, 2]], []]);
  });

  it('says that the server may refuse something further back in the earlier session, as long as that can be so (v58, #1223)', () => {
    const settled = (log: readonly LogLine[]) => fold(log).eras.flatMap((era) => era.nodes.flatMap((n) => (n.kind === 'settled' ? [n.refusesEarlier && (n.refusesEarlier.notes?.length ?? 'some')] : [])));
    /** LOG, and turns TURNS of it that its server ends with STATUS, for REASON. */
    const refusing = (log: readonly LogLine[], turns: readonly number[], status = 403, reason = 'server'): readonly LogLine[] =>
      turns.reduce<readonly LogLine[]>((so, turn) => {
        const [seq, t] = [so.length, so.at(-1)!.t];
        const lines = [
          { kind: 'ask', turn, text: 'Once more.' },
          { kind: 'settlement', from: 'awaiting', to: 'turn' },
          { kind: 'request', lane: 'trunk', turn },
          { kind: 'request.failed', request: seq + 2, reason, status, message: 'No.', partial: '' },
          { kind: 'turn.settled', turn, reason: 'failed' },
          { kind: 'settlement', from: 'turn', to: 'awaiting' },
        ];
        return [...so, ...lines.map((line, i) => ({ seq: seq + i, t, ...line }) as unknown as LogLine)];
      }, log);
    const log = logOf('a-session-that-goes-on-from-its-notes-alone.jsonl');
    const before = log.filter((line) => line.seq < 15);
    expect(settled(before.slice(0, 9))).toEqual([undefined]);
    expect(settled(before)).toEqual([undefined, 2]);
    const [, last] = fold(before).eras[0]!.nodes.filter((n) => n.kind === 'settled');
    expect(last).toMatchObject({ turn: 3, refusesEarlier: { notes: ['The port is 5182.', 'found = the parser drops a trailing comma\nsee = none\nthen = none'] } });
    // It is said once, at the last such turn, and a busy server says nothing of it.
    expect(settled(refusing(before, [4]))).toEqual([undefined, undefined, 2]);
    expect(settled(refusing(before, [4], 503))).toEqual([undefined, 2, undefined]);
    expect(settled(refusing(before.slice(0, 9), [3], 503))).toEqual([undefined, undefined]);
    // One that was too long may go once the context is rebuilt. Where it does not, it counts.
    const long = (log: readonly LogLine[], turns: readonly number[]) => refusing(log, turns, 400, 'context_overflow');
    const once = before.slice(0, 9);
    expect(settled(long(once, [3, 4]))).toEqual([undefined, undefined, undefined]);
    expect(settled(refusing(long(once, [3]), [4]))).toEqual([undefined, undefined, 2]);
    const made = { ...log[15]!, seq: 9, at_turn: 2, earlier_left_out: undefined } as unknown as LogLine;
    expect(settled(long([...once, made], [3]))).toEqual([undefined, 2]);
    // A note that was taken out is none that the model would go on from.
    const retired = { seq: 15, t: 75, kind: 'patch', op: 'retire', lane: 'operator', entry: { id: 'user-pin-9', text: 'The port is 5182.', authority: 'operator' } };
    expect(settled([...before, retired as unknown as LogLine])).toEqual([undefined, 1]);
    // The server has answered something here, or had begun to: then it is not the earlier session that it refuses.
    for (const [ends, reason] of [
      [{ kind: 'response', to_request: 17, text: 'Yes.', finish_reason: 'stop' }, 'final'],
      [{ kind: 'cancelled', request: 17, partial: 'Ye' }, 'cancelled'],
    ] as const) {
      const lines = [{ kind: 'ask', turn: 4, text: 'And?' }, { kind: 'settlement', from: 'awaiting', to: 'turn' }, { kind: 'request', lane: 'trunk', turn: 4 }, ends, { kind: 'turn.settled', turn: 4, reason }, { kind: 'settlement', from: 'turn', to: 'awaiting' }];
      const heard = [...before, ...lines.map((line, i) => ({ seq: 15 + i, t: 75, ...line }) as unknown as LogLine)];
      expect(settled(refusing(heard, [5, 6]))).toEqual([undefined, undefined, undefined, undefined]);
    }
    // The rebuild that the person asks for leaves the model its notes alone, and an answer shows that it was something else.
    const rebuilt = fold(log);
    expect([rebuilt.eras[1]?.meditation?.notesAlone, [...rebuilt.unknown.keys()]]).toEqual([true, []]);
    expect([fold(before), rebuilt].map((session) => session.goesOnFrom?.notesAlone)).toEqual([undefined, true]);
    expect(settled(log)).toEqual([undefined, undefined]);
    expect(settled(refusing(log, [5, 6]))).toEqual([undefined, undefined, undefined, undefined]);
    // Once it is made, nothing is said until the server refuses after it too: then it may be a note.
    expect(settled(log.slice(0, 16))).toEqual([undefined, undefined]);
    const alone = fold(refusing(log.slice(0, 16), [4])).eras.at(-1)!.nodes.find((n) => n.kind === 'settled');
    expect(alone).toMatchObject({ turn: 4, refusesEarlier: { notes: [expect.any(String), expect.any(String)], alone: true } });
    expect(last).not.toHaveProperty('refusesEarlier.alone');
    // Nobody asks for a rebuild in a session that is over.
    expect(fold(before, { over: true }).eras[0]!.nodes.flatMap((n) => (n.kind === 'settled' ? [n.refusesEarlier] : []))).toEqual([undefined, undefined]);
    expect(settled([...before, { seq: 15, t: 75, kind: 'settlement', from: 'awaiting', to: 'ended' }])).toEqual([undefined, undefined]);
    // The end of the earlier session goes first. One that was stopped in its first turn left nothing, unless it had begun
    // with a refill, and a session of its own has none.
    const left = logOf('a-session-that-goes-on-without-the-end-of-the-one-before.jsonl').filter((line) => line.seq < 14);
    expect(settled(left)).toEqual([undefined, undefined]);
    expect(settled(refusing(left, [4]))).toEqual([undefined, undefined, 0]);
    const begun = before[0] as LogLine & { readonly resumed_from: object };
    const from = (resumed_from: object | undefined) => settled([{ ...begun, resumed_from } as LogLine, ...before.slice(1)]);
    for (const nothing of [{ ...begun.resumed_from, turns: 0 }, undefined]) expect(from(nothing)).toEqual([undefined, undefined]);
    expect(from({ ...begun.resumed_from, turns: 0, refilled: true })).toEqual([undefined, 2]);
    // A cut turn that went on here stands with its steps, until the notes go alone. A carried session's log does not tell its
    // notes.
    const [start] = logOf('a-carried-session-that-gives-words-back.jsonl');
    const cut = refusing([start!], [1, 2, 3]).map((line) => (line.seq === 1 ? ({ ...line, resumed_meditation_seq: 9, resumed_turn_steps_kept: 1, resumed_steps_sha256: 'a'.repeat(64) } as unknown as LogLine) : line));
    const asked = (log: readonly LogLine[]) => fold(log).eras[0]!.nodes.flatMap((n) => (n.kind === 'user' ? [n.outOfContext] : []));
    expect([asked(cut), settled(cut)]).toEqual([[undefined, 'failed', 'failed'], [undefined, undefined, 'some']]);
    expect(asked([...cut, { ...log[15]!, seq: cut.length } as LogLine])).toEqual(['failed', 'failed', 'failed']);
  });

  it('folds the operator’s pins as theirs, an edit of one too, and every notice a turn’s ask carried (v52)', () => {
    const session = fold(logOf('a-v52-the-operators-pin-told-edited-and-retired.jsonl'));
    expect([...session.unknown.keys()]).toEqual([]);
    expect(session.keepsMemory).toBe(true);
    expect(session.memory.map((e) => [e.id, e.text, e.state, e.pinned])).toEqual([
      ['user-pin-1', 'The port is 5182.\nNever 5173.', 'superseded', true],
      ['user-pin-10', 'The port is 5183.', 'retired', true],
    ]);
    const noticed = session.eras[0]?.nodes.flatMap((n) => (n.kind === 'user' ? [n.noticed] : []));
    expect(noticed).toEqual([
      'The user pinned a fact: The port is 5182.\nNever 5173.',
      'The user no longer pins this: The port is 5182.\nNever 5173.\n\nThe user pinned a fact: The port is 5183.',
    ]);
    // A keep is the operator's too, and no pin; and a session that forks nothing and records nothing keeps no memory.
    expect(fold(logOf('a-v39-note-vouched-user-stated-and-a-keep-from-the-ask.jsonl')).memory.filter((e) => e.pinned)).toEqual([]);
    expect(fold(logOf('an-answered-turn.jsonl')).keepsMemory).toBe(false);
  });

  it('folds an overflow with its sizes and who told it, a window meditation with its size, and a fork refused for the pool (#628, #633, #637)', () => {
    const answerOf = (file: string) => fold(logOf(file)).eras.flatMap((e) => e.nodes).find((n) => n.kind === 'assistant');
    const inferred = answerOf('a-v7-overflow-told-from-the-prompts-size.jsonl');
    expect(inferred?.kind === 'assistant' && inferred.failure?.overflow).toEqual({ promptTokens: 161840, window: 163840, inferred: true });
    const reported = answerOf('a-context-overflow.jsonl');
    expect(reported?.kind === 'assistant' && reported.failure?.reason).toBe('context_overflow');
    expect(reported?.kind === 'assistant' && reported.failure?.overflow).toBeUndefined();
    const windowed = fold(logOf('a-v7-window-seam-under-the-turn-it-makes-fit.jsonl'));
    expect(windowed.eras[1]?.meditation).toMatchObject({ reason: 'window', size: { promptTokens: 150000, window: 163840 } });
    const [refused] = [...fold(logOf('a-v7-fork-refused-for-the-pool-and-one-that-may-displace-the-trunk-cache.jsonl')).branches.values()].flat();
    expect([refused?.outcome, refused?.refused, refused?.hazard]).toEqual(['refused', 'pool', 'may-displace-trunk-cache']);
  });

  it('folds a call moved to the background with its job and how it ended, the harness’s notice, and a fork’s trigger (#614, #620)', () => {
    const session = fold(logOf('a-v7-call-started-in-the-background.jsonl'));
    expect([...session.unknown.keys()]).toEqual([]);
    const calls = session.eras[0]?.nodes.filter((n) => n.kind === 'tool') ?? [];
    expect(calls.map((c) => c.kind === 'tool' && c.background)).toEqual([
      { job: 'bg_0123abcd', status: 'completed', exit: 0 },
      { job: 'bg_4567cdef', status: 'cancelled' },
    ]);
    const asked = session.eras[0]?.nodes.find((n) => n.kind === 'user' && n.turn === 2);
    expect(asked?.kind === 'user' && asked.noticed).toBe('<task-notification>\n<task-id>bg_0123abcd</task-id>\n</task-notification>');
    const triggers = [...fold(logOf('a-v7-gap-with-two-triggered-forks.jsonl')).branches.values()].flat().map((b) => b.trigger);
    expect(triggers).toEqual(['call:document-read:c1', 'turn_end']);
  });

  it('folds a meditation’s audit on its own lane: the entries it kept, updated and removed (#646)', () => {
    const [audit] = [...fold(logOf('a-v7-seam-audited-on-its-lane-and-warmed.jsonl')).branches.values()].flat().filter((b) => b.lane === 'audit');
    expect(audit?.outcome).toBe('value');
    expect(audit?.audit).toEqual({ kept: [], updated: ['d1'], removed: [] });
  });

  it('folds the model’s phase proposal as pending until the operator rules on it, and a “continue” moves the phase (#124, #651)', () => {
    const pending = fold([...PHASE_PROPOSED]);
    expect(pending.proposal).toEqual({ call: 'p1', from: 'plan', to: 'build', reason: 'the spec is settled' });
    expect(pending.phase).toBe('plan');
    const ruled = fold([...PHASE_RULED_CONTINUE]);
    expect([...ruled.unknown.keys()]).toEqual([]);
    expect(ruled.proposal).toBeUndefined();
    expect(ruled.phase).toBe('build');
    const call = ruled.eras[0]?.nodes.find((n) => n.kind === 'tool' && n.tool === 'propose_phase_transition');
    expect(call?.kind === 'tool' && call.ruled).toEqual({ choice: 'continue', to: 'build' });
  });

  it('folds the operator’s edit and flag, the model writes refused over that entry, and the meditation’s account of them (#150, #655)', () => {
    const session = fold(logOf('a-v7-operator-edit-and-flag-carried-by-a-seam.jsonl'));
    expect([...session.unknown.keys()]).toEqual([]);
    const d2 = session.memory.find((e) => e.id === 'd2');
    // The meditation left the flag unaddressed, so it stays pending to the next one (#749).
    expect([d2?.lane, d2?.flag, d2?.refusedWrites]).toEqual([
      'operator',
      'is one team enough?',
      [
        { op: 'retire', by: 'self-capture' },
        { op: 'supersede', by: 'fork 7' },
      ],
    ]);
    expect(session.eras[1]?.meditation).toMatchObject({ operatorChanges: [{ entry: 'd2', kind: 'edit' }, { entry: 'd2', kind: 'flag' }], unaddressed: ['d2'] });
  });

  it('folds a meditation’s list of the background commands still running, each job’s id, command, since-state and output file (#614, #667)', () => {
    const session = fold(logOf('a-v7-seam-that-listed-a-running-background-command.jsonl'));
    expect([...session.unknown.keys()]).toEqual([]);
    const meditation = session.eras.find((era) => era.meditation)?.meditation;
    expect(meditation?.background).toEqual([
      { id: 'bg_0123abcd', command: 'python3 -m http.server 8765', since: 'no output since it started', output: 'background/shell-bg_0123abcd.output' },
    ]);
  });

  it('folds a meditation held for the operator, and the refill that overrode it (#150’s gate, #698)', () => {
    const log = logOf('a-v7-seam-held-for-the-operator-then-refilled-anyway.jsonl');
    const atHold = log.findIndex((line) => line.kind === 'meditation.held') + 1;
    const held = fold(log.slice(0, atHold));
    expect([...held.unknown.keys()]).toEqual([]);
    expect(held.held).toEqual({ atTurn: 1, reason: 'operator', unaddressed: ['d2'] });
    const refilled = fold(log);
    expect(refilled.held).toBeUndefined();
    expect(refilled.eras.find((era) => era.meditation)?.meditation?.refilledAnyway).toBe(true);
  });

  it('folds a tail that kept no turn as its warning’s two sizes, and a tail that kept one as none (#693)', () => {
    const none = fold(logOf('a-v7-seam-whose-tail-kept-no-turn.jsonl'));
    expect([...none.unknown.keys()]).toEqual([]);
    expect(none.eras.find((era) => era.meditation)?.meditation?.zeroTurns).toEqual({ newest: 27, budget: 20 });
    const kept = fold(logOf('a-v7-seam-that-kept-a-tail.jsonl'));
    expect(kept.eras.find((era) => era.meditation)?.meditation?.zeroTurns).toBeUndefined();
  });

  it('folds the project’s folder that a session began in, and nothing where its start names none', () => {
    expect(fold(logOf('a-session-that-goes-on-from-anothers-end.jsonl')).folder).toBe('~/projects/my-app');
    expect(fold(logOf('a-v7-call-its-timeout-ended.jsonl')).folder).toBeUndefined();
  });

  it('folds after how long a call was stopped, where its timeout ended it', () => {
    const stopped = (name: string) => fold(logOf(name)).eras.flatMap((era) => era.nodes.flatMap((node) => (node.kind === 'tool' ? [node.timedOutMs] : [])));
    expect(stopped('a-v7-call-its-timeout-ended.jsonl')).toEqual([20_000]);
    expect(stopped('a-v7-seam-that-carried-tool-outputs.jsonl').every((ms) => ms === undefined)).toBe(true);
  });

  it('folds the steps of a running turn that a refill kept, and how many of them it kept collapsed', () => {
    const stepsOf = (name: string) => fold(logOf(name)).eras.find((era) => era.meditation)?.meditation?.steps;
    expect(stepsOf('a-v51-refill-that-keeps-a-step-collapsed.jsonl')).toEqual({ kept: 2, collapsed: 1 });
    expect(stepsOf('a-v8-window-meditation-under-the-turn-it-makes-fit.jsonl')).toEqual({ kept: 1, collapsed: 0 });
    // Between two turns there is no step to keep.
    expect(stepsOf('a-v7-seam-that-kept-a-tail.jsonl')).toBeUndefined();
  });

  it('folds a meditation’s reconcile as one interstitial: working memory before, the operator’s changes, the answer, after (#150 DoD 4)', () => {
    const session = fold(logOf('a-v8-meditation-right-after-a-meditation-audits-its-refill.jsonl'));
    expect([...session.unknown.keys()]).toEqual([]);
    const second = session.eras.filter((era) => era.meditation).map((era) => era.meditation!)[1];
    const three = [
      { id: 'interview-t1-0', text: 'decision: a tracker' },
      { id: 'interview-t1-1', text: 'decision: for one team' },
      { id: 'interview-t1-2', text: 'decision: no login' },
    ];
    expect(second?.reconcile).toEqual({
      before: three,
      changes: [{ entry: 'interview-t1-0', kind: 'flag', detail: 'still so?' }],
      answer: '1. KEEP\n2. KEEP\n3. KEEP',
      after: three,
    });
  });

  it('keeps a flag its meditation left unaddressed, as diet keeps the change pending to the next one (#749)', () => {
    const session = fold(logOf('a-v8-meditation-held-for-the-operator-then-refilled-anyway.jsonl'));
    const meditation = session.eras.find((era) => era.meditation)?.meditation;
    expect(meditation?.unaddressed).toEqual(['d2']);
    expect(session.memory.find((entry) => entry.id === 'd2')?.flag).toBe('is one team enough?');
  });

  it('folds the phase document in force: the opening one, then the one each move names (#787, #789)', () => {
    const log = logOf('a-v8-session-in-a-phase-library.jsonl');
    const ruled = log.findIndex((line) => line.kind === 'phase.ruled');
    expect(fold(log.slice(0, ruled)).phaseDocument).toEqual({
      name: 'plan',
      groundRules: 'Settle the approach before any change.',
      transitions: [{ to: 'build', kind: 'suggested' }],
    });
    expect(fold(log).phaseDocument).toEqual({ name: 'build', groundRules: 'Make the change the plan settled.', transitions: [] });
    // A log before v8 names none.
    expect(fold(logOf('an-answered-turn.jsonl')).phaseDocument).toBeUndefined();
  });

  it('takes the state from the log: an ended session is ended', () => {
    expect(fold(logOf('an-ended-session.jsonl')).state).toBe('ended');
  });
});

describe('the operator\u2019s gestures, as the fold names their lines (#1021)', () => {
  const session = fold(logOf('a-v32-operator-keep-fork-and-shadow.jsonl'));
  const nodes = session.eras.flatMap((era) => era.nodes);

  it('names each node\u2019s logged line exactly as serve matches a keep or a fork', () => {
    const user = nodes.find((n) => n.kind === 'user');
    expect(user?.kind === 'user' && user.logged).toEqual({ seq: 1, text: 'look around' });
    const tool = nodes.find((n) => n.kind === 'tool');
    expect(tool?.kind === 'tool' && tool.logged?.seq).toBe(6);
    const answer = nodes.find((n) => n.kind === 'assistant' && n.id === '7');
    expect(answer?.kind === 'assistant' && answer.logged).toEqual({ seq: 9, text: 'Read it. Next, the schema.' });
    const branch = [...session.branches.values()].flat().find((b) => b.why === 'operator');
    expect(branch?.logged).toEqual({ seq: 19, text: 'It holds a note.\n\nAlso: ports.' });
  });

  it('puts a shadow warrant\u2019s would-be fork on the step it would have fired at, quietly', () => {
    const answer = nodes.find((n) => n.kind === 'assistant' && n.id === '7');
    expect(answer?.kind === 'assistant' && answer.shadowed).toEqual([
      { seq: 12, why: 'read', trigger: 'call:document-read:call-1', ask: 'finding', offered: false },
    ]);
  });
});

describe('the operator\u2019s wrap, as the fold names it (#1030)', () => {
  const session = fold(logOf('a-v35-operator-wrap.jsonl'));
  const nodes = session.eras.flatMap((era) => era.nodes);

  it('puts the wrap on the call whose result it replaced', () => {
    const tool = nodes.find((n) => n.kind === 'tool');
    expect(tool?.kind === 'tool' && tool.wrapped).toEqual({ text: 'It holds a note.', turn: 2, bytesBefore: 7, bytesAfter: 16, tailTokens: 11 });
  });

  it('marks a wrap accepted and never applied as waiting', () => {
    const waiting = fold(logOf('a-v35-wrap-accepted-never-applied.jsonl'))
      .eras.flatMap((era) => era.nodes)
      .find((n) => n.kind === 'tool');
    expect(waiting?.kind === 'tool' && [waiting.wrapWaiting, waiting.wrapped]).toEqual([true, undefined]);
  });

  it('names the tool call the operator\u2019s fork was cut at, what a wrap from its answer wraps', () => {
    const branch = [...session.branches.values()].flat().find((b) => b.why === 'operator');
    expect(branch?.cut).toBe(6);
  });
});

describe('the shadows offered as suggestions, as the fold names their answers (#1031)', () => {
  const session = fold(logOf('a-v34-shadow-suggestions.jsonl'));
  const nodes = session.eras.flatMap((era) => era.nodes);
  const shadowsAt = (id: string) => {
    const node = nodes.find((n) => n.kind === 'assistant' && n.id === id);
    return node?.kind === 'assistant' ? node.shadowed : undefined;
  };

  it('puts each answer on the shadow it answers, with the question it would have asked', () => {
    expect(shadowsAt('7')).toEqual([
      { seq: 12, why: 'read', trigger: 'call:document-read:call-1', ask: 'finding', question: 'What did the read find?', offered: false, answer: 'accepted' },
      { seq: 13, why: 'open', trigger: 'open:7', ask: 'open_next', question: 'What is open next?', offered: false, answer: 'rejected' },
    ]);
    expect(shadowsAt('3')).toEqual([{ seq: 14, why: 'trouble', trigger: 'trouble:3', ask: 'gotchas', question: 'What went wrong?', offered: false, answer: 'unanswered' }]);
  });

  it('offers them only where the start line says chips', () => {
    const chips = logOf('a-v34-shadow-suggestions.jsonl').map((line) => (line.kind === 'session.start' ? { ...line, levers: { interview_shadow_offer: 'chips' } } : line));
    const offered = fold(chips).eras.flatMap((era) => era.nodes).flatMap((n) => (n.kind === 'assistant' ? (n.shadowed ?? []) : []));
    expect(offered.map((shadow) => shadow.offered)).toEqual([true, true, true]);
  });
});

describe('a change of model, as the fold names it (#1182)', () => {
  const log = logOf('a-change-of-model-and-back.jsonl');
  const changes = log.flatMap((line, at) => (line.kind === 'model.changed' ? [at] : []));
  /** The session as it stood after the line at AT. */
  const after = (at: number) => fold(log.slice(0, at + 1));
  const nodes = (at: number) => after(at).eras.flatMap((era) => era.nodes);

  it('names the model and the window of the last change, and the start’s model before one', () => {
    const named = [0, ...changes].map((at) => [after(at).model, after(at).window]);
    expect(named).toEqual([
      ['my-model', undefined],
      ['small-model', 16_384],
      ['my-model', 65_536],
      ['my-model', 32_768],
    ]);
  });

  it('says who gave the window, and that the model in use was taken again', () => {
    const marks = nodes(changes.at(-1)!).filter((node) => node.kind === 'model');
    expect(marks.map(({ windowBy, again }) => [windowBy, again])).toEqual([
      ['reported', undefined],
      ['flag', undefined],
      ['reported', true],
    ]);
  });

  it('stands where it was made, and says that the next message is read from the start until a request has gone', () => {
    const [first] = changes as [number];
    expect(nodes(first).at(-1)).toMatchObject({ kind: 'model', to: 'small-model', window: 16_384, unread: true });
    // The question before a rebuild goes to the model that read the conversation, so the new one has read nothing yet.
    const asked = log.findIndex((line, at) => at > first && line.kind === 'request' && line.lane === 'interview');
    expect(nodes(asked).find((node) => node.kind === 'model')).toMatchObject({ unread: true });
    const sent = log.findIndex((line, at) => at > first && line.kind === 'request' && line.lane === 'trunk');
    expect(nodes(sent).find((node) => node.kind === 'model')).not.toHaveProperty('unread');
  });

  it('has nothing to read again when nothing was said before it, or when the model read it last', () => {
    const early = [log[0]!, { ...log[changes[0]!]!, seq: 1 }] as LogLine[];
    expect(fold(early).eras[0]?.nodes[0]).not.toHaveProperty('unread');
    const [first] = changes as [number];
    const back = { ...log[changes[1]!]!, seq: first + 1 } as LogLine;
    const there = fold([...log.slice(0, first + 1), back]).eras.flatMap((era) => era.nodes);
    expect(there.filter((node) => node.kind === 'model').map((node) => node.unread)).toEqual([undefined, undefined]);
  });

  it('names the model that a side call asked, when it is not the session’s', () => {
    const [branch] = [...fold(log).branches.values()].flat();
    expect(branch?.model).toBe('my-model');
  });
});

describe('a turn that was taken back (#1180)', () => {
  const log = logOf('a-turn-that-was-taken-back.jsonl');
  const undone = log.flatMap((line, at) => (line.kind === 'turn.undone' ? [at] : []));
  const [first, second, third] = undone as [number, number, number];

  it('holds no more, but for what it says stays, as diet has it', () => {
    const holds = (until: number) => holding(log.slice(0, until)).map(({ seq }) => seq);
    const upto = (to: number, ...more: number[]) => [...Array.from({ length: to + 1 }, (_, seq) => seq), ...more];
    // `what_was_taken_back_holds_no_more` in `diet/src/formats/log.rs` has the same lists.
    expect(holds(first)).toEqual(upto(19));
    expect(holds(first + 1)).toEqual(upto(7, 16, 18, 19, 20));
    expect(holds(second + 1)).toEqual(upto(7, 16, 18, 19, 20, 28));
    expect(holds(third + 1)).toEqual(upto(0, 16, 18, 19, third));
    expect(holds(log.length)).toEqual(upto(0, 16, 18, 19, ...log.slice(third).map(({ seq }) => seq)));
  });

  it('leaves no message waiting that it had taken', () => {
    const held = logOf('an-undo-of-a-turn-that-a-held-message-began.jsonl');
    const at = held.findIndex((line) => line.kind === 'turn.undone');
    expect(holding(held.slice(0, at + 1)).map(({ seq }) => seq)).toEqual([0, 1, 2, 3, 6, 7, 8, 16]);
    expect(fold(held.slice(0, 6)).waiting).toHaveLength(2);
    const session = fold(held.slice(0, at + 1));
    expect(session.waiting).toEqual([]);
    // They had said both while the turn before ran: the one that began this turn, and the one that joined it.
    expect(session.eras.flatMap((era) => era.nodes).at(-1)).toMatchObject({ kind: 'undone', text: 'On port 5182.\n\nAnd open the page.' });
  });

  it('leaves an MCP server stopped that had stopped in it, since nothing starts that again', () => {
    const { servers, eras } = fold(logOf('a-server-that-stopped-in-a-turn-that-was-taken-back.jsonl'));
    expect(servers).toMatchObject([{ name: 'notes', stopped: true }]);
    const nodes = eras.flatMap((era) => era.nodes);
    expect(nodes.map((node) => node.kind)).toEqual(['undone', 'server', 'user', 'assistant', 'tool', 'assistant']);
    expect(nodes[0]).toMatchObject({ ran: true, mayBeTheirs: true, back: ['notes.txt'] });
    expect(nodes[4]).toMatchObject({ outcome: 'refused', refusal: 'server_gone' });
  });

  it('is one line where it stood, with what they had said in it; and the operator’s own is there', () => {
    const nodes = (until: number) => fold(log.slice(0, until)).eras.flatMap((era) => era.nodes);
    const drawn = (until: number) => nodes(until).map((node) => node.kind);
    expect(drawn(first)).toEqual(['user', 'assistant', 'user', 'assistant', 'shell']);
    expect(drawn(first + 1)).toEqual(['user', 'assistant', 'undone', 'shell']);
    // The command that they ran after the second turn stands between the two that had its number.
    expect(drawn(third + 1)).toEqual(['undone', 'undone', 'shell', 'undone']);
    const undone = nodes(third + 1).filter((node) => node.kind === 'undone');
    expect(undone.map(({ text }) => text)).toEqual(['Start the dev server.', 'Now open the page.', 'Open it on port 5182.']);
    expect(undone[0]).toMatchObject({ left: [{ path: 'app.js', why: 'as-asked' }], stopped: ['npm run dev'] });
    expect(undone.map(({ answer }) => answer)).toEqual(['Started.', 'It is open.', 'It is open there.']);
    // A command had changed one of the files that went back with the second one.
    expect(undone.map(({ mayBeTheirs }) => mayBeTheirs)).toEqual([false, true, false]);
    expect(undone[1]).toMatchObject({
      stopped: [],
      back: ['docs/page.md', 'old.md'],
      backMore: 11,
      left: [{ path: '.env', why: 'ignored' }, { path: '/tmp/page.html', why: 'outside' }, { path: 'src/page.ts', why: 'changed-since' }],
      leftMore: 1,
      commit: 'b'.repeat(40),
      keptIn: '~/drives/undone-1790000000000-8',
    });
    expect(undone[2]).toMatchObject({ back: [], left: [{ path: 'src/page.ts' }], leftMore: 0, allStay: 'There is no git here to keep copies of the files.' });
    expect(nodes(log.length).map((node) => node.kind)).toEqual(['undone', 'undone', 'shell', 'undone', 'user', 'assistant']);
    const session = fold(log);
    // The files of a turn that holds no more are no files of the session's.
    expect([...fold(log.slice(0, first)).filesChanged.keys()]).toEqual([1, 2]);
    expect([...session.filesChanged.keys()]).toEqual([]);
    expect(session.memory.map(({ text, state }) => [text, state])).toEqual([['The port is 5182.', 'live']]);
    // They pinned it in a tangent that went with the turn, so it is in none.
    expect(fold(log.slice(0, first)).memory[0]).toHaveProperty('tangent', 't/1');
    expect(session.memory[0]).not.toHaveProperty('tangent');
    const [said] = session.eras.flatMap((era) => era.nodes).filter((node) => node.kind === 'user');
    expect(said).toMatchObject({ turn: 1, text: 'Start the test server.' });
    // The next fold goes on from this one by how many lines the log has.
    expect(session.events).toBe(log.length);
  });
});

describe('a change of effort, as the fold names it (#1182)', () => {
  const log = logOf('a-change-of-effort-and-a-refused-one.jsonl');
  const changes = log.flatMap((line, at) => (line.kind === 'effort.changed' ? [at] : []));
  const marks = (lines: readonly LogLine[]) => fold(lines).eras.flatMap((era) => era.nodes).filter((node) => node.kind === 'effort');

  it('names the level that the next request asks for, the start’s before a change, and none for the server’s own', () => {
    const levels = [0, ...changes].map((at) => fold(log.slice(0, at + 1)).effort);
    // The change that the server refused leaves the level that the session had.
    expect(levels).toEqual([{ level: 'low' }, { level: 'high' }, { level: 'low' }, {}, { level: 'medium' }]);
    // It has a place of its own, so the levers do not name the start's beside it.
    expect(fold(log).levers.reasoning).toBeUndefined();
  });

  it('leaves the levers to name it on any other server, whose sessions keep the level they started with', () => {
    const { substrate, registry_sha256, ...start } = log[0] as Extract<LogLine, { kind: 'session.start' }> & { substrate?: string; registry_sha256?: string };
    expect([substrate, registry_sha256?.length]).toEqual(['own-server', 64]);
    const elsewhere = fold([start as LogLine, ...log.slice(1, changes[0])]);
    expect(elsewhere).not.toHaveProperty('effort');
    expect(elsewhere.levers.reasoning).toBe('effort low');
  });

  it('stands where it was made, and a refused level before the answer that came without it', () => {
    const nodes = fold(log).eras.flatMap((era) => era.nodes);
    expect(nodes.map((node) => node.kind)).toEqual(['user', 'assistant', 'effort', 'user', 'effort', 'assistant', 'effort', 'effort']);
    const said = 'Unexpected reasoning effort high. Supported types are xhigh (default), medium, and low.';
    expect(marks(log).map(({ was, to, refused }) => ({ was, to, refused }))).toEqual([
      { was: 'low', to: 'high', refused: undefined },
      { was: 'high', to: 'low', refused: { said } },
      { was: 'low', to: undefined, refused: undefined },
      { was: undefined, to: 'medium', refused: undefined },
    ]);
  });

  it('says that the conversation can be read again until a message has gone, for the last change and one that changes something', () => {
    const ahead = (lines: readonly LogLine[]) => marks(lines).map((mark) => mark.unread);
    const [asked, , cleared] = changes as [number, number, number];
    expect(ahead(log.slice(0, asked + 1))).toEqual([true]);
    const sent = log.findIndex((line, at) => at > asked && line.kind === 'request');
    expect(ahead(log.slice(0, sent + 1))).toEqual([undefined]);
    expect(ahead(log)).toEqual([undefined, undefined, undefined, true]);
    // Nor is it still ahead where the server refused the level of the message that went.
    expect(ahead(log.slice(0, cleared))).toEqual([undefined, undefined]);
    // Back at the level that the last message was answered at, which was not the refused one that it asked for.
    const back = { ...log[cleared]!, to: 'low' } as LogLine;
    expect(ahead([...log.slice(0, cleared), back])).toEqual([undefined, undefined, undefined]);
    // Nothing was read before the first message, and another model reads all of it whatever the level.
    const first = { ...log[asked]!, seq: 1 } as LogLine;
    expect(ahead([log[0]!, first])).toEqual([undefined]);
    // A session that goes on has a conversation before its own first message.
    const { resumed_from } = logOf('a-session-that-goes-on-from-anothers-end.jsonl')[0] as Extract<LogLine, { kind: 'session.start' }>;
    expect(ahead([{ ...log[0]!, resumed_from } as LogLine, first])).toEqual([true]);
    const model = { kind: 'model.changed', seq: asked + 1, t: 36, from: 'my-model', to: 'other', window: 32_768, window_by: 'reported' } as LogLine;
    expect(ahead([...log.slice(0, asked + 1), model])).toEqual([undefined]);
  });

  it('keeps the session’s level where another model refused it, and names that model', () => {
    const [start, ...rest] = logOf('a-change-of-model-and-back.jsonl');
    const at = rest.findIndex((line) => line.kind === 'request' && line.lane === 'interview');
    const { seq: request } = rest[at]!;
    const own = { ...start!, substrate: 'own-server', registry_sha256: '0'.repeat(64), template_kwargs: { reasoning_effort: 'high' } } as LogLine;
    const refused = { kind: 'effort.changed', seq: 900, t: 60, from: 'high', request, said: 'No.' } as LogLine;
    const session = [own, ...rest.slice(0, at + 1), refused];
    expect(fold(session).effort).toEqual({ level: 'high' });
    expect(marks(session)).toMatchObject([{ was: 'high', refused: { by: 'my-model', said: 'No.' } }]);
  });
});
