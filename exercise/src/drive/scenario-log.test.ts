import { describe, expect, it } from 'vitest';

import type { LogLine } from './log.ts';
import { byLane, declarationsKept, imagesOf, laneDiff, residue, scrub } from './scenario-log.ts';

/**
 * The kitchen sink's log as a scenario writes it (#798): scrubbed of the run's own paths before it is published, and
 * compared with what the scenario writes today lane by lane -- each lane's lines in order, how the lanes interleave,
 * `t`, `opened` and `seq` itself left out, and every reference between lines read as its target's lane and place in it.
 */
const START = { seq: 0, t: 0, kind: 'session.start', version: 8, opened: 1, model: 'm', head: [{ role: 'system', content: 's' }] };
const TRUNK_ASK = [
  START,
  { seq: 1, t: 1, kind: 'ask', turn: 1, text: 'go' },
  { seq: 2, t: 2, kind: 'request', lane: 'trunk', turn: 1 },
  { seq: 3, t: 3, kind: 'fork', lane: 'interview', of_turn: 1, why: 'cadence', question: 'q', at: 2 },
  { seq: 4, t: 4, kind: 'request', lane: 'interview', fork: 3, turn: 1 },
  { seq: 5, t: 5, kind: 'response', to_request: 2, text: 'trunk answer' },
  { seq: 6, t: 6, kind: 'response', to_request: 4, text: 'fork answer' },
  { seq: 7, t: 7, kind: 'fork.settled', fork: 3, outcome: 'value' },
] as unknown as LogLine[];

/** The same session, its lanes interleaved otherwise, renumbered and on another clock. */
const INTERLEAVED = [
  { ...START, opened: 99 },
  { seq: 10, t: 50, kind: 'ask', turn: 1, text: 'go' },
  { seq: 11, t: 51, kind: 'request', lane: 'trunk', turn: 1 },
  { seq: 12, t: 52, kind: 'fork', lane: 'interview', of_turn: 1, why: 'cadence', question: 'q', at: 11 },
  { seq: 13, t: 53, kind: 'request', lane: 'interview', fork: 12, turn: 1 },
  { seq: 14, t: 54, kind: 'response', to_request: 13, text: 'fork answer' },
  { seq: 15, t: 55, kind: 'fork.settled', fork: 12, outcome: 'value' },
  { seq: 16, t: 56, kind: 'response', to_request: 11, text: 'trunk answer' },
] as unknown as LogLine[];

describe('the kitchen sink, compared lane by lane', () => {
  it('sorts lines into lanes: the session’s, the trunk’s, and one per fork', () => {
    expect(Object.keys(byLane(TRUNK_ASK)).sort()).toEqual(['fork:interview|1|cadence|q#0', 'session', 'trunk']);
  });

  it('holds two runs equal that differ only in interleaving, numbering and clock', () => {
    expect(laneDiff(TRUNK_ASK, INTERLEAVED)).toEqual([]);
  });

  it('compares a digest: a scenario shows its model the same bytes on any machine (#859)', () => {
    const digest = (hex: string) => INTERLEAVED.map((line) => (line.seq === 16 ? { ...line, text: `saved at /scenario/recording/files/${hex.repeat(64)}` } : line)) as LogLine[];
    expect(laneDiff(digest('a'), digest('a'))).toEqual([]);
    expect(laneDiff(digest('a'), digest('b')).join('\n')).toMatch(/trunk.*response/);
  });

  it('compares sizes, and leaves the build out: a scenario’s prompts and outputs are path-free (#859)', () => {
    const sized = (n: number, build: string) =>
      INTERLEAVED.map((line) =>
        line.seq === 12 ? { ...line, reserved: 900 + n, carried_tokens: 372 + n, text_bytes: 534 + n } : line.seq === 16 ? { ...line, text: `${761 + n} bytes, saved` } : line.kind === 'session.start' ? { ...line, build_commit: build, build_dirty: n > 0 } : line,
      ) as LogLine[];
    expect(laneDiff(sized(0, 'aaa'), sized(0, 'bbb'))).toEqual([]);
    expect(laneDiff(sized(0, 'aaa'), sized(2, 'aaa')).join('\n')).toMatch(/reserved/);
    // A turn is structure, not a size: it is compared.
    const moved = INTERLEAVED.map((line) => (line.seq === 12 ? { ...line, of_turn: 2 } : line)) as LogLine[];
    expect(laneDiff(INTERLEAVED, moved)).not.toEqual([]);
  });

  it('leaves a trunk wait’s length out, a clock like t, and compares what it waited at (#782)', () => {
    const waited = (lines: LogLine[], wait: number, cap: number) =>
      [...lines, { seq: 90, t: 90, kind: 'trunk.waited', turn: 1, forks: [], wait_ms: wait, window_cap: cap, cap }] as unknown as LogLine[];
    expect(laneDiff(waited(TRUNK_ASK, 2, 100), waited(INTERLEAVED, 41, 100))).toEqual([]);
    expect(laneDiff(waited(TRUNK_ASK, 2, 100), waited(INTERLEAVED, 2, 50)).join('\n')).toMatch(/session.*trunk\.waited.*cap/);
  });

  it('leaves out when a queued question was posted, a clock like t', () => {
    const queued = (lines: LogLine[], at: number, question: string) =>
      [...lines, { seq: 90, t: at, kind: 'fork.queued', question }, { seq: 91, t: at + 9, kind: 'fork', lane: 'interview', of_turn: 1, why: 'operator', question, queued_at: at }] as unknown as LogLine[];
    expect(laneDiff(queued(TRUNK_ASK, 90, 'why?'), queued(INTERLEAVED, 217, 'why?'))).toEqual([]);
    expect(laneDiff(queued(TRUNK_ASK, 90, 'why?'), queued(INTERLEAVED, 90, 'why not?'))).not.toEqual([]);
  });

  it('leaves out when a person said yes to a call, a clock like t, and compares how far it goes', () => {
    const said = (lines: LogLine[], at: number, scope: string) =>
      [...lines, { seq: 90, t: at + 9, kind: 'tool_call', request: 2, turn: 1, id: 'c1', name: 'bash', outcome: 'ran', approval: { scope, decided_at: at } }] as unknown as LogLine[];
    expect(laneDiff(said(TRUNK_ASK, 90, 'once'), said(TRUNK_ASK, 217, 'once'))).toEqual([]);
    expect(laneDiff(said(TRUNK_ASK, 90, 'once'), said(TRUNK_ASK, 90, 'session')).join('\n')).toMatch(/approval/);
  });

  it('reads a trigger that names a line by its seq as that line’s lane and place', () => {
    const triggered = (log: readonly LogLine[], at: number) => log.map((line) => (line.kind === 'fork' ? { ...line, trigger: `open:${at}` } : line)) as LogLine[];
    expect(laneDiff(triggered(TRUNK_ASK, 2), triggered(INTERLEAVED, 11))).toEqual([]);
    expect(laneDiff(triggered(TRUNK_ASK, 2), triggered(INTERLEAVED, 13)).join('\n')).toMatch(/trigger/);
  });

  it('reads the line of a person’s own command that its end names as that line’s place', () => {
    const own = (lines: LogLine[], at: number, names = at) =>
      [...lines, { seq: at - 1, t: 89, kind: 'shell', command: 'ls' }, { seq: at, t: 90, kind: 'shell', command: 'ls' }, { seq: at + 1, t: 91, kind: 'shell.ended', shell: names }] as unknown as LogLine[];
    expect(laneDiff(own(TRUNK_ASK, 90), own(INTERLEAVED, 95))).toEqual([]);
    expect(laneDiff(own(TRUNK_ASK, 90), own(INTERLEAVED, 95, 94)).join('\n')).toMatch(/shell/);
  });

  it('reads the line that a turn which was taken back began on as that line’s place', () => {
    const undone = (from: number) => [{ seq: 90, t: 90, kind: 'turn.undone', turn: 1, from }] as unknown as LogLine[];
    const asked = (log: readonly LogLine[]) => log.find((line) => line.kind === 'ask')!.seq;
    expect(asked(TRUNK_ASK)).not.toBe(asked(INTERLEAVED));
    expect(laneDiff([...TRUNK_ASK, ...undone(asked(TRUNK_ASK))], [...INTERLEAVED, ...undone(asked(INTERLEAVED))])).toEqual([]);
    expect(laneDiff([...TRUNK_ASK, ...undone(asked(TRUNK_ASK))], [...INTERLEAVED, ...undone(asked(INTERLEAVED) + 1)]).join('\n')).toMatch(/session.*turn\.undone/);
  });

  it('gives a background job its own lane: when it ends against the session is a race, not a lever', () => {
    const ended = { kind: 'background.ended', job: 'bg_1', status: 'exited' };
    const settled = { kind: 'turn.settled', turn: 1, reason: 'final' };
    const before = [...TRUNK_ASK, { seq: 8, t: 8, ...ended }, { seq: 9, t: 9, ...settled }] as LogLine[];
    const after = [...TRUNK_ASK, { seq: 8, t: 8, ...settled }, { seq: 9, t: 9, ...ended }] as LogLine[];
    expect(laneDiff(before, after)).toEqual([]);
    expect(Object.keys(byLane(before))).toContain('background:bg_1');
  });

  it('gives the files that a turn changed a lane of their own: they are compared beside the questions after it', () => {
    const changed = { kind: 'files.changed', turn: 1, changes: [{ path: 'a.md', added: 1 }] };
    const settled = { kind: 'settlement', from: 'turn', to: 'capture' };
    const before = [...TRUNK_ASK, { seq: 8, t: 8, ...changed }, { seq: 9, t: 9, ...settled }] as unknown as LogLine[];
    const after = [...TRUNK_ASK, { seq: 8, t: 8, ...settled }, { seq: 9, t: 9, ...changed }] as unknown as LogLine[];
    expect(laneDiff(before, after)).toEqual([]);
    expect(Object.keys(byLane(before))).toContain('files');
  });

  it('fails on a reference to the wrong line, naming the lane', () => {
    const misdirected = INTERLEAVED.map((line) => (line.seq === 16 ? { ...line, to_request: 13 } : line)) as LogLine[];
    expect(laneDiff(TRUNK_ASK, misdirected).join('\n')).toMatch(/trunk/);
  });

  it('fails on a lever’s line changed or gone, naming the lane and kind', () => {
    expect(laneDiff(TRUNK_ASK, INTERLEAVED.filter((line) => line.kind !== 'fork.settled')).join('\n')).toMatch(/fork:interview.*fork\.settled/);
    const said = INTERLEAVED.map((line) => (line.seq === 16 ? { ...line, text: 'another answer' } : line)) as LogLine[];
    expect(laneDiff(TRUNK_ASK, said).join('\n')).toMatch(/trunk.*response/);
  });
});

describe('the scrub', () => {
  // Built, not written: a literal home or temp path here is what the tree's hygiene gate forbids.
  const home = ['', 'Users', 'someone', 'notes.md'].join('/');
  const temp = ['', 'var', 'folders', 'ab', 'cd1234', 'T'].join('/');
  const planted = [
    START,
    { seq: 1, t: 1, kind: 'tool_call', request: 0, turn: 1, id: 'c', name: 'read', arguments: `{"path": "${home}"}`, outcome: 'ran', cwd: `${temp}/diet-scenario-worktree-74285-1792008371311169000` },
    { seq: 2, t: 2, kind: 'notice', turn: 1, text: `<pid>91758</pid> job bg_8afc88f7 (pid: 91704) wrote /private${temp}/diet-scenario-work-74285-1792008371309696000/background/shell-bg_8afc88f7.output` },
    { seq: 3, t: 3, kind: 'tool_call', request: 0, turn: 1, id: 'd', name: 'bash', arguments: '{}', outcome: 'ran', cwd: ['', 'tmp', 'diet-scenario-worktree-1-2'].join('/') },
  ] as unknown as LogLine[];

  it('finds a home path and a temp path before it, and none after', () => {
    const before = JSON.stringify(planted);
    expect(residue(before).length).toBeGreaterThanOrEqual(3);
    const after = JSON.stringify(scrub(planted));
    expect(residue(after)).toEqual([]);
    expect(after).toContain('/work/scenario-worktree');
    expect(after).toContain('/work/scenario-work/background/shell-bg_1.output');
    expect(after).toContain('/work/user/notes.md');
    expect(after).toContain('<pid>1</pid> job bg_1 (pid: 2) wrote');
  });

  it('writes a path the caller names as what it was: the worktree the run was given', () => {
    const tree = ['', 'tmp', 'ks-AbC123'].join('/');
    const given = [START, { seq: 1, t: 1, kind: 'tool_call', request: 0, turn: 1, id: 'c', name: 'bash', arguments: '{}', outcome: 'ran', cwd: tree, stdout: `${tree}/notes.md` }] as unknown as LogLine[];
    const after = JSON.stringify(scrub(given, { [tree]: '/work/scenario-worktree' }));
    expect(after).toContain('"cwd":"/work/scenario-worktree"');
    expect(after).toContain('/work/scenario-worktree/notes.md');
    expect(residue(after)).toEqual([]);
  });

  it('finds a path that a stream delivered in pieces, and leaves every delta where it was', () => {
    const home = ['', 'Users', 'a-person', 'runs', '7'].join('/');
    const delta = (seq: number, fields: object) => ({ seq, t: seq, kind: 'delta', request: 0, ...fields });
    const call = (seq: number, index: number, text: string) => delta(seq, { tool_call: { index, arguments: text } });
    const cut = [home.slice(0, 5), home.slice(5, 12), home.slice(12)];
    const log = [
      START,
      delta(1, { reasoning: `It is in ${cut[0]!}` }),
      delta(2, { reasoning: cut[1] }),
      // Two calls written at the same time are two streams, each with its own path.
      call(3, 0, `{"path":"${cut[0]!}`),
      call(4, 1, `{"path":"${home}/b"}`),
      call(5, 0, `${cut[1]!}${cut[2]!}/a"}`),
      delta(6, { reasoning: `${cut[2]!}/work, and in ${home}.` }),
      { seq: 7, t: 7, kind: 'response', to_request: 0, reasoning: `It is in ${home}/work, and in ${home}.` },
    ] as unknown as LogLine[];
    const after = scrub(log, { [home]: '/work' }) as unknown as { seq: number; reasoning?: string; tool_call?: { index: number; arguments: string } }[];
    expect(after.map((line) => line.seq)).toEqual(log.map((line) => line.seq));
    const thought = after.slice(0, 7).map((line) => line.reasoning ?? '');
    expect(thought.join('')).toBe('It is in /work/work, and in /work.');
    expect(thought.join('')).toBe(after.at(-1)!.reasoning);
    // What it becomes is in the delta that the path began in.
    expect(thought.slice(1, 3)).toEqual(['It is in /work', '']);
    const calls = (index: number) => after.flatMap((line) => (line.tool_call?.index === index ? [line.tool_call.arguments] : [])).join('');
    expect([calls(0), calls(1)]).toEqual(['{"path":"/work/a"}', '{"path":"/work/b"}']);
  });

  it('counts the ids that a program prints, and what else the caller looks for', () => {
    const id = ['0123abcd', '4567', '89ab', 'cdef', '0123456789ab'].join('-');
    const line = { seq: 1, t: 1, kind: 'tool_call', stdout: `pid=4242 socket=browser-${id}.sock\nat noon\n`, stderr: `(node:51706) pid: 4242 ${id}` };
    const [after] = scrub([line] as unknown as LogLine[], {}, [[/at (noon)/g, (match) => `past ${match[1]!}`]]) as unknown as (typeof line)[];
    expect(after!.stdout).toBe('pid=1 socket=browser-id_1.sock\npast noon\n');
    expect(after!.stderr).toBe('(node:2) pid: 1 id_1');
  });

  it('writes the folder that an undo keeps files in without when its session opened', () => {
    // On a Mac `/tmp` is really `/private/tmp`, and the drive names the real one.
    const folder = ['tmp', 'diet-scenario-work-4242-1798000000000', 'undone-1798000000001-679'];
    const undone = [[''], ['', 'private']].map((at) => ({ seq: 1, t: 1, kind: 'turn.undone', kept_in: [...at, ...folder].join('/') }));
    const after = scrub(undone as unknown as LogLine[]) as unknown as typeof undone;
    expect(after.map((line) => line.kept_in)).toEqual(['/work/scenario-work/undone-0-679', '/work/scenario-work/undone-0-679']);
  });

  it('finds what the caller names, such as this machine’s user and host', () => {
    expect(residue('ran as a-user on a-host', ['a-user', 'a-host'])).toEqual(['a-user', 'a-host']);
  });
});

describe('the files an example publishes', () => {
  const png = (hex: string) => ({ sha256: hex.repeat(64), media_type: 'image/png', bytes: 12, path: `files/${hex.repeat(64)}` });
  const text = { sha256: 'f'.repeat(64), media_type: 'text/plain', bytes: 9, path: `files/${'f'.repeat(64)}` };
  const log = [
    START,
    { seq: 1, t: 1, kind: 'ask', turn: 1, text: 'see', files: [png('a')] },
    { seq: 2, t: 2, kind: 'tool_call', request: 0, turn: 1, id: 'r', name: 'read', outcome: 'ran', files: [png('a'), text] },
    { seq: 3, t: 3, kind: 'background.ended', job: 'bg_1', files: [png('b'), text] },
  ] as unknown as LogLine[];

  it('are the images the log names, each once, in order: never the outputs saved by digest, which hold the run’s paths', () => {
    expect(imagesOf(log)).toEqual(['a'.repeat(64), 'b'.repeat(64)]);
  });
});

describe('a regenerated example keeps what a person declared', () => {
  const a = 'a'.repeat(64);
  const b = 'b'.repeat(64);
  it('keeps each Declared-clean line for an image the log still names, and drops the rest', () => {
    const before = ['Authored: x', `Declared-clean: ${a} by Someone on 2026-10-14`, `Declared-clean: ${b} by Someone on 2026-10-14`, 'retimed: y'];
    expect(declarationsKept(before, [a])).toEqual([`Declared-clean: ${a} by Someone on 2026-10-14`]);
    expect(declarationsKept([], [a])).toEqual([]);
  });
});
