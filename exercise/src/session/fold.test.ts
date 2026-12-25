import { describe, expect, it } from 'vitest';

import servers from '../../../diet/formats/log/fixtures/valid/the-tools-of-mcp-servers.jsonl?raw';
import { beatLength, scriptAt, snapshot } from '../drive/canned.ts';
import type { LogLine } from '../drive/log.ts';
import { place } from '../drive/place.ts';
import type { Unplaced } from '../drive/script.ts';
import { SPECIMEN } from '../drive/specimen.ts';
import { Day } from '../stories/day.ts';
import { fold } from './fold.ts';

/** A script placed and folded, and the node id each of its labels names: its line's `seq`. */
const folded = (script: readonly Unplaced[]) => {
  const { log, labels } = place(script);
  const id = (label: string) => String(labels.get(label) ?? log.find((l) => l.kind === 'ask' && `ask/${l.turn}` === label)?.seq);
  return Object.assign(fold(log), { id });
};
const scriptOf = (beat: number, t?: number) => scriptAt(SPECIMEN, t === undefined ? { beat } : { beat, t });
const at = (beat: number, t?: number) => folded(scriptOf(beat, t));
const beat = (n: number) => SPECIMEN[n]!;

describe('fold over the specimen', () => {
  it('opens awaiting the first ask, with one era and no nodes', () => {
    const s = at(1);
    expect(s.state).toBe('awaiting');
    expect(s.eras).toHaveLength(1);
    expect(s.eras[0]?.nodes).toHaveLength(0);
    expect(s.phase).toBe('spec');
  });

  it('is mid-turn while the trunk streams, and the slot says who holds it', () => {
    const s = at(2, 20_000);
    expect(s.state).toBe('turn');
    const last = s.eras[0]?.nodes.at(-1);
    expect(last?.kind).toBe('assistant');
    expect(last?.kind === 'assistant' && last.progress).toBe('streaming');
    expect(s.occupancy[0]).toEqual({ id: s.id('q/3'), lane: 'trunk' });
    expect(s.occupancy[1]).toBeUndefined();
  });

  it('says that a request waits for a server that limits it, until something comes back (#555)', () => {
    const { log, labels } = place(scriptOf(2, 5_000).filter((e) => e.kind !== 'progress'));
    const request = labels.get('q/3')!;
    const last = log.at(-1)!;
    const node = (more: readonly object[]) => fold([...log, ...more.map((l, i) => ({ ...l, request, seq: last.seq + 1 + i, t: last.t }))] as LogLine[]).eras[0]?.nodes.at(-1);
    const held = (more: readonly object[]) => { const n = node(more); return n?.kind === 'assistant' ? n.heldBack : 'no answer node'; };
    const first = { kind: 'request.retried', status: 429, attempt: 1, wait_ms: 2_000 };
    expect(held([])).toBeUndefined();
    expect(held([first])).toEqual({ status: 429, until: last.t + 2_000, attempt: 1 });
    expect(held([first, { ...first, attempt: 2, wait_ms: 4_000 }])).toEqual({ status: 429, until: last.t + 4_000, attempt: 2 });
    expect(held([first, { kind: 'delta', text: 'So' }])).toBeUndefined();
    // Sent again at once, without a field that the server refused: nothing waits.
    expect(held([{ ...first, status: 400, wait_ms: 0 }])).toBeUndefined();
  });

  it('tracks a generation\'s last sign of life, so silence -- not length -- is what worries', () => {
    const s = at(2, 22_000);
    const node = s.eras[0]?.nodes.at(-1);
    expect(node?.kind).toBe('assistant');
    if (node?.kind !== 'assistant') return;
    expect(node.timings).toBeUndefined();
    expect(node.lastActivityAt).toBeGreaterThan(node.startedAt);
    expect(s.now - node.lastActivityAt).toBeLessThan(1_000);
  });

  it('is in capture after settlement, with the interview in slot 1 hung off the tool call it was about', () => {
    const s = at(2, 28_000);
    expect(s.state).toBe('capture');
    expect(s.occupancy[1]).toEqual({ id: s.id('i/1'), lane: 'interview' });
    const branch = s.branches.get(s.id('t/2'))?.[0];
    expect(branch?.lane).toBe('interview');
    expect(branch?.slot).toBe(1);
  });

  it('anchors a branch named by a response to its trunk request', () => {
    const s = at(2);
    expect(s.branches.get(s.id('q/3'))?.[0]?.id).toBe(s.id('i/2'));
  });

  it('lands patches in working memory, fresh until the next ask', () => {
    const settled = at(2);
    expect(settled.state).toBe('awaiting');
    expect(settled.memory.map((m) => m.id)).toEqual(['f1', 'f2', 'f3', 'd1', 'd2', 'o1']);
    expect(settled.memory.every((m) => m.fresh)).toBe(true);
    const next = at(3, 100);
    expect(next.memory.every((m) => !m.fresh)).toBe(true);
  });

  it('supersedes an open question and retires at ratify, keeping both visible', () => {
    const s = at(4);
    const byId = new Map(s.memory.map((m) => [m.id, m]));
    expect(byId.get('o1')?.state).toBe('superseded');
    expect(byId.get('d3')?.state).toBe('live');
    expect(byId.get('f3')?.state).toBe('retired');
  });

  it('is ratifying while the meditation-time fork runs', () => {
    const s = at(4, 1000);
    expect(s.state).toBe('ratify');
    expect(s.occupancy[1]).toEqual({ id: s.id('r/1'), lane: 'ratify' });
  });

  it('opens a second era at the meditation, whose system prompt is the render', () => {
    const s = at(4);
    expect(s.eras).toHaveLength(2);
    expect(s.phase).toBe('build');
    const era = s.eras[1]!;
    expect(era.system.render).toBe('v1');
    expect(era.meditation?.phase).toEqual({ from: 'spec', to: 'build' });
    expect(era.meditation?.prefixAfter).toBeLessThan(era.meditation?.prefixBefore ?? 0);
  });

  it('prices the build turn ask against the refilled prefix, not the transcript', () => {
    const s = at(5);
    const ask = s.eras[1]?.nodes[0];
    expect(ask?.kind === 'user' && ask.prefill).toEqual({ fresh: 12, cached: 1512 });
  });

  it('runs an interview in the idle gap of a running tool call', () => {
    const s = at(5, 12_000);
    expect(s.state).toBe('turn');
    const tool = s.eras[1]?.nodes.find((n) => n.kind === 'tool' && n.id === s.id('t/5'));
    expect(tool?.kind === 'tool' && tool.running).toBe(true);
    expect(s.occupancy[1]).toEqual({ id: s.id('i/4'), lane: 'interview' });
  });

  it('ends the specimen settled, every node carrying where it came from, and an ask needing nothing diet lacks', () => {
    const s = at(SPECIMEN.length);
    expect(s.state).toBe('awaiting');
    for (const era of s.eras) {
      for (const node of era.nodes) {
        expect(node.from.length).toBeGreaterThan(0);
        // An ask is `diet`'s line, whole: nothing on it is ahead of the format (#503).
        if (node.kind === 'user') expect(node.needs).toEqual([]);
      }
    }
    // The specimen runs on declared slots, which `diet` does not write: its assistant answers say so.
    expect(s.eras.flatMap((e) => e.nodes).some((n) => n.kind === 'assistant' && n.needs.includes('slots'))).toBe(true);
    expect(beatLength(beat(4))).toBeGreaterThan(30_000);
  });
});

describe('fold over what it does not know', () => {
  /** Beat 2, and one more line: a kind the log has not got, written straight into it. */
  const withLine = (extra: Record<string, unknown>) => {
    const log = [...snapshot(SPECIMEN, { beat: 2 })];
    return fold([...log, { t: log.at(-1)!.t, seq: log.length, ...extra } as unknown as LogLine]);
  };
  /** Beat 2, and one more scripted event after it. */
  const withEvent = (extra: Record<string, unknown>) => {
    const script = scriptOf(2);
    return folded([...script, { t: script.at(-1)!.t, ...extra } as unknown as Unplaced]);
  };

  it('keeps and counts an event kind it does not know, and folds the rest as before', () => {
    const plain = fold(snapshot(SPECIMEN, { beat: 2 }));
    const s = withLine({ kind: 'gate.verdict', verdict: 'pass' });
    expect(s.unknown.get('gate.verdict')).toBe(1);
    expect(s.eras[0]?.nodes.map((n) => n.id)).toEqual(plain.eras[0]?.nodes.map((n) => n.id));
    expect(plain.unknown.size).toBe(0);
  });

  it('carries a patch op it does not know onto the entry, by name, without changing its state', () => {
    const add = scriptOf(2).find((e) => e.kind === 'patch');
    expect(add?.kind).toBe('patch');
    if (add?.kind !== 'patch') return;
    const s = withEvent({ kind: 'patch', id: 'p/pin', from: add.from, op: 'pin', entry: { ...add.entry, text: 'pinned for later' } });
    const entry = s.memory.find((m) => m.id === add.entry.id);
    expect(entry?.state).toBe('live');
    expect(entry?.op).toBe('pin');
    expect(entry?.text).toBe('pinned for later');
  });
});

describe('fold over a fork queued mid-turn (audit 7)', () => {
  /** The specimen mid-turn, and lines written straight after it. */
  const midTurn = (...extra: readonly Record<string, unknown>[]) => {
    const log = [...snapshot(SPECIMEN, { beat: 2, t: 20_000 })];
    const t = log.at(-1)!.t;
    return fold([...log, ...extra.map((line, i) => ({ t: t + i + 1, seq: log.length + i, ...line }) as unknown as LogLine)]);
  };

  it('reads the queued fork back off its line, so a reloaded page shows it', () => {
    const s = midTurn({ kind: 'fork.queued', question: 'why that file?' });
    expect(s.state).toBe('turn');
    expect(s.queuedFork?.question).toBe('why that file?');
    expect(s.unknown.size).toBe(0);
  });

  it('clears it when the fork that names its t fires', () => {
    const queued = midTurn({ kind: 'fork.queued', question: 'why that file?' });
    const posted = queued.queuedFork?.t;
    expect(posted).toBeDefined();
    const s = midTurn(
      { kind: 'fork.queued', question: 'why that file?' },
      { kind: 'fork', lane: 'interview', slot: 1, why: 'operator', trigger: 'operator', ask: 'generic', question: 'why that file?', timing: 'during_turn', queued_at: posted },
    );
    expect(s.queuedFork).toBeUndefined();
    expect(s.refusedFork).toBeUndefined();
  });

  it('says why it was refused at the gap, until the operator asks again', () => {
    const refused = [
      { kind: 'fork.queued', question: 'why that file?' },
      { kind: 'turn.settled', turn: 2, reason: 'cancelled' },
      { kind: 'refused', command: 'fork', because: 'not-on-the-trunk', during: 'awaiting' },
    ];
    const said = { question: 'why that file?', because: 'not-on-the-trunk' };
    const s = midTurn(...refused);
    expect(s.queuedFork).toBeUndefined();
    expect(s.refusedFork).toEqual(said);
    // What had waited beside it is asked at once, and a fork of the session's own is no answer to the operator.
    expect(midTurn(...refused, { kind: 'ask', turn: 3, text: 'use pnpm', steer: 1 }).refusedFork).toEqual(said);
    expect(midTurn(...refused, { kind: 'fork', lane: 'interview', slot: 1, why: 'read', trigger: 'read', ask: 'generic', question: 'what now?' }).refusedFork).toEqual(said);
    expect(midTurn(...refused, { kind: 'ask', turn: 3, text: 'go on' }).refusedFork).toBeUndefined();
    expect(midTurn(...refused, { kind: 'steer', text: 'and use pnpm', turn: 3 }).refusedFork).toBeUndefined();
    expect(midTurn(...refused, { kind: 'fork.queued', question: 'and now?' }).refusedFork).toBeUndefined();
  });

  it('is not the fork that a second page is refused while this one still waits', () => {
    const s = midTurn({ kind: 'fork.queued', question: 'why that file?' }, { kind: 'refused', command: 'fork', because: 'in-flight', during: 'capture' });
    expect(s.queuedFork?.question).toBe('why that file?');
    expect(s.refusedFork).toBeUndefined();
  });
});

describe('fold over what went wrong', () => {
  /** The specimen at a cursor, edited: the same helper stories use, without a DOM. */
  const variant = (beatNo: number, t: number | undefined, edit: (e: Unplaced) => Unplaced | readonly Unplaced[]) => folded(scriptOf(beatNo, t).flatMap((e) => edit(e)));

  it('fails a request the server gave up on: the answer so far stays, the reason and message are carried, the slot is free', () => {
    const s = variant(2, 22_000, (e) => e);
    const streaming = s.eras[0]?.nodes.at(-1);
    expect(streaming?.kind).toBe('assistant');
    if (streaming?.kind !== 'assistant') return;
    const failed: Unplaced = { kind: 'request.failed', t: 22_100, request: 'q/3', reason: 'context_overflow', message: 'the prompt no longer fits in the context' };
    const f = folded([...scriptOf(2, 22_000), failed]);
    expect(f.id('q/3')).toBe(streaming.id);
    const node = f.eras[0]?.nodes.find((n) => n.id === streaming.id);
    expect(node?.kind === 'assistant' && node.progress).toBe('failed');
    expect(node?.kind === 'assistant' && node.failure).toEqual({ reason: 'context_overflow', message: 'the prompt no longer fits in the context' });
    expect(node?.kind === 'assistant' && node.text).toBe(streaming.text);
    expect(f.occupancy[0]).toBeUndefined();
  });

  it('marks the end of a turn that did not end on its own: the step limit, a timeout', () => {
    const s = variant(2, undefined, (e) => (e.kind === 'turn.settled' ? { ...e, reason: 'max_steps' } : e));
    const last = s.eras[0]?.nodes.at(-1);
    expect(last?.kind).toBe('settled');
    expect(last?.kind === 'settled' && last.reason).toBe('max_steps');
    const plain = variant(2, undefined, (e) => e);
    expect(plain.eras[0]?.nodes.some((n) => n.kind === 'settled')).toBe(false);
  });
  it('says when each node finished: an ask when asked, a reply at its response, a tool at its end, a side call when it settled', () => {
    const s = at(2);
    const ended = Object.fromEntries((s.eras[0]?.nodes ?? []).map((n) => [n.id, n.endedAt]));
    const ask = snapshot(SPECIMEN, { beat: 2 }).find((e) => e.kind === 'ask');
    expect(ended[s.id('ask/1')]).toBe(ask?.t);
    expect(ended[s.id('t/2')]).toBeGreaterThan(0);
    // The specimen's times are from the start of the beat, which begins at the ask.
    const beatStart = ask?.t ?? 0;
    expect(ended[s.id('q/3')]).toBe(beatStart + 27_600);
    expect(s.branches.get(s.id('t/2'))?.[0]?.endedAt).toBeGreaterThan(beatStart + 27_710);
    // Still running: no end.
    const running = at(2, 22_000).eras[0]?.nodes.at(-1);
    expect(running?.endedAt).toBeUndefined();
  });

  it('keeps a fork waiting for its slot as pending: declared, not started', () => {
    const s = variant(2, 28_000, (e) => (e.kind === 'request' && e.fork === 'i/1' ? [] : e));
    const branch = s.branches.get(s.id('t/2'))?.[0];
    expect(branch?.id).toBe(s.id('i/1'));
    expect(branch?.startedAt).toBeUndefined();
    expect(branch?.progress).toBeUndefined();
    expect(s.occupancy[1]).toBeUndefined();
  });
});

describe('MCP servers (#1184)', () => {
  const lines = servers.trimEnd().split('\n').map((line) => JSON.parse(line) as LogLine);
  const nodes = (upto?: number) => fold(lines.slice(0, upto)).eras.flatMap((era) => era.nodes);

  it('are named with what they offer, or why they did not start, and which have stopped by now', () => {
    const stopped = (upto?: number) => fold(lines.slice(0, upto)).servers.map((server) => [server.name, server.failed !== undefined ? 'failed' : server.stopped ? 'stopped' : 'runs']);
    expect(stopped(10)).toEqual([['notes', 'runs'], ['old notes', 'failed'], ['maps', 'failed'], ['web', 'runs']]);
    expect(stopped()).toEqual([['notes', 'stopped'], ['old notes', 'failed'], ['maps', 'failed'], ['web', 'stopped']]);
    // No session without them has any.
    expect(at(2).servers).toEqual([]);
    expect(fold([]).servers).toEqual([]);
  });

  it('give each call of their tools its server and its title, from its first piece on', () => {
    const served = (upto?: number) => nodes(upto).flatMap((node) => (node.kind === 'tool' ? [node.served] : []));
    expect(served(5)).toEqual([{ server: 'notes', title: 'Find a note' }]);
    expect(served()).toEqual([{ server: 'notes', title: 'Find a note' }, { server: 'notes', title: 'add' }, { server: 'notes', title: 'Find a note' }]);
  });

  it('are marked where they stop, with what they wrote last', () => {
    const kinds = nodes().map((node) => (node.kind === 'server' ? `${node.name} stopped` : node.kind));
    expect(kinds).toEqual(['user', 'assistant', 'tool', 'assistant', 'tool', 'notes stopped', 'assistant', 'tool', 'assistant', 'web stopped']);
    expect(nodes().filter((node) => node.kind === 'server')).toMatchObject([{ id: '10', name: 'notes', exit: 3, said: 'The disk is full.' }, { id: '21', name: 'web' }]);
  });
});

describe('the pictures that the model did not get (log v60)', () => {
  const picture = (n: number) => ({ files: [{ path: `files/${String(n).repeat(64)}`, sha256: String(n).repeat(64), media_type: 'image/png', bytes: 48_213 }] });
  const looks = (n: number) => ({ calls: [{ name: 'read', args: { path: `${n}.png` }, gave: { shown: '', ...picture(n) } }] });
  /** Each picture that has a mark, by its number and what the server said, in the order they stand on the page. */
  const unseen = (day: Day) =>
    day.session().eras.flatMap(({ nodes }) => nodes).flatMap((node) => ((node.kind === 'user' || node.kind === 'tool') && node.unseen !== undefined ? [`${node.files![0]!.sha256[0]} ${node.unseen}`] : []));

  it('have a mark as soon as the server has refused them, and none has one that it took', () => {
    expect(unseen(new Day().asks('Look.', picture(1)).step({ says: 'I see it.', ...looks(2) }).adds('And this.', true, picture(3)).step({ says: 'So it is.' }).ends())).toEqual([]);
    const day = new Day().asks('Look.', picture(1));
    const request = day.put({ kind: 'request', lane: 'trunk', turn: 1 });
    // Another field that it does not take says nothing of a picture.
    day.put({ kind: 'request.retried', request, status: 400, attempt: 1, wait_ms: 0 });
    expect(unseen(day)).toEqual([]);
    day.put({ kind: 'request.retried', request, status: 400, attempt: 2, wait_ms: 0, image_refused: 'none' });
    expect(unseen(day)).toEqual(['1 none']);
    // The request met a second refusal, of the pictures from before.
    day.put({ kind: 'request.retried', request, status: 400, attempt: 3, wait_ms: 0, image_refused: 'none at all' });
    expect(unseen(day)).toEqual(['1 none']);
  });

  it('are the ones that came since the last answer: with a message, with one that joined the turn, and out of a call', () => {
    const day = new Day().asks('Look.', picture(1)).step({ says: 'I see it.', ...looks(2) }).adds('And this.', true, picture(3));
    expect(unseen(day.step({ refuses: 'one too many', says: 'I cannot see these two.' }).ends())).toEqual(['2 one too many', '3 one too many']);
    // The next one went, and so did one after a rebuild. What was refused keeps its mark.
    day.asks('Now this one.', picture(4)).step({ says: 'I see it.' }).ends().refills({ carried_entries: 0, carried_turns: 1 });
    expect(unseen(day.asks('And this?', picture(5)).step({ says: 'I see it.' }).ends())).toEqual(['2 one too many', '3 one too many']);
    // A message with no picture has no mark, where the server refused the ones before it.
    expect(unseen(day.asks('Go on.').step({ refuses: '', says: 'Done.' }).ends())).toHaveLength(2);
    expect(unseen(day.asks('And this?', picture(6)).step({ refuses: '', says: 'I cannot see it.' }).ends())).toEqual(['2 one too many', '3 one too many', '6 ']);
  });

  /** Each message under which the older pictures have a mark, and what the server said. */
  const older = (day: Day) =>
    day.session().eras.flatMap(({ nodes }) => nodes).flatMap((node) => (node.kind === 'user' && node.olderUnseen !== undefined ? [`${node.text} ${node.olderUnseen}`] : []));

  it('are the older ones where none had come, or where the request is refused again without the new ones', () => {
    const day = new Day().asks('Look.', picture(1)).step({ says: 'I see it.' }).ends();
    day.put({ kind: 'model.changed', from: 'my-model', to: 'small-model', window: 65_536, window_by: 'reported' });
    day.asks('And the shadow?').step({ refuses: 'none', says: 'I cannot see it.' }).ends();
    expect([unseen(day), older(day)]).toEqual([[], ['And the shadow? none']]);
    // The next model of the server takes no new one either, and says it again of the others.
    day.put({ kind: 'model.changed', from: 'small-model', to: 'a-third', window: 65_536, window_by: 'reported' });
    day.asks('And this?', picture(2));
    const request = day.put({ kind: 'request', lane: 'trunk', turn: 3 });
    for (const attempt of [1, 2]) day.put({ kind: 'request.retried', request, status: 400, attempt, wait_ms: 0, image_refused: `no ${attempt}` });
    expect([unseen(day), older(day)]).toEqual([['2 no 1'], ['And the shadow? none', 'And this? no 2']]);
  });

  it('are the older ones for a message with none, though the one before it had one and was not answered', () => {
    const day = new Day({ resumed_from: { opened: 1789990000000, turns: 2 } }).asks('Look.', picture(1)).fails('server', 'The model server failed (HTTP 503).', { status: 503 }).ends('failed');
    expect([unseen(day), older(day)]).toEqual([[], []]);
    day.asks('Go on.').step({ refuses: 'none', says: 'I cannot see any.' }).ends();
    expect([unseen(day), older(day)]).toEqual([[], ['Go on. none']]);
  });

  it('have none from a side call, whose picture the turn’s own request tries again', () => {
    const day = new Day().asks('Look.', picture(1));
    const fork = day.put({ kind: 'fork', lane: 'interview', of_turn: 1, at: 1, ask: 'generic', question: 'What stands only in your thinking?', why: 'meditation', offered: [] });
    const request = day.put({ kind: 'request', lane: 'interview', turn: 1, fork });
    day.put({ kind: 'request.retried', request, status: 400, attempt: 1, wait_ms: 0, image_refused: 'none' });
    expect(unseen(day)).toEqual([]);
    expect(unseen(day.step({ refuses: 'none', says: 'I cannot see it.' }).ends())).toEqual(['1 none']);
  });

  it('are still to be tried where the request that had them failed', () => {
    const day = new Day().asks('Look around.').step({ says: 'I look.', calls: [{ name: 'glob', args: { pattern: '*' }, gave: 'a.png' }] });
    day.adds('At this.', true, picture(2)).fails('server', 'The model server failed (HTTP 503).', { status: 503 }).ends('failed');
    expect(unseen(day)).toEqual([]);
    expect(unseen(day.asks('Go on.').step({ refuses: 'none', says: 'I cannot see it.' }).ends())).toEqual(['2 none']);
    // The request after a failure tries it again, and that is no refusal of older ones.
    day.adds('And this.', true, picture(3));
    for (const turn of [2, 3]) {
      const request = day.put({ kind: 'request', lane: 'trunk', turn });
      day.put({ kind: 'request.retried', request, status: 400, attempt: 1, wait_ms: 0, image_refused: `turn ${turn}` });
      day.put({ kind: 'request.failed', request, reason: 'server', message: 'The model server failed (HTTP 503).', status: 503, partial: '' });
      day.ends('failed');
      if (turn === 2) day.asks('Go on.');
    }
    expect([unseen(day), older(day)]).toEqual([['2 none', '3 turn 2'], []]);
    // Another model of the server takes it.
    day.put({ kind: 'model.changed', from: 'my-model', to: 'one-that-sees', window: 65_536, window_by: 'reported' });
    expect(unseen(day.asks('And you?').step({ says: 'I see it.' }).ends())).toEqual(['2 none']);
  });
});
