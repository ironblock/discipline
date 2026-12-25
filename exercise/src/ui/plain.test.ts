import { describe, expect, it } from 'vitest';

import fromNotes from '../../../diet/formats/log/fixtures/valid/a-session-that-goes-on-from-its-notes-alone.jsonl?raw';
import stoppedBefore from '../../../diet/formats/log/fixtures/valid/a-v3-call-cancelled-before-it-started.jsonl?raw';
import stoppedInAScript from '../../../diet/formats/log/fixtures/valid/a-v3-placed-cancelled-bash-call.jsonl?raw';
import stoppedAtIt from '../../../diet/formats/log/fixtures/valid/a-v3-tool-call-cancelled.jsonl?raw';
import yesTo from '../../../diet/formats/log/fixtures/valid/what-the-operator-said-yes-to.jsonl?raw';
import { AUTHORED } from '../drive/examples.ts';
import type { LogLine, McpServer } from '../drive/log.ts';
import { placed } from '../drive/recorded.ts';
import { fold } from '../session/fold.ts';
import type { AssistantNode, EffortNode, ModelNode, Session, ShellNode, ToolNode } from '../session/fold.ts';
import { Day, EDITED, flag, MADE } from '../stories/day.ts';
import type { Call } from '../stories/day.ts';
import type { TurnChanges } from './plain.ts';
import { asSentence, changedByTurn, deedOf, doingOf, effortChanged, endedBecause, endedOf, failedBecause, failureOf, fullness, gaveOf, heardOf, inTheBackground, keepsRefusing, lasted, leftAsAsked, leftAsItIs, leftOut, linesOf, linkSays, modelChanged, nextOf, noPicture, noSuchFile, OLDER_REFUSED, picturesGiven, picturesRefused, roomMade, serverGone, serverOffers, serversThere, staysElsewhere, stoppedBecause, titleOf, toldOf, underAnswer, undoableIn } from './plain.ts';
import { refusalOf } from './sets.ts';

const nodes = (session: Session) => session.eras.flatMap((era) => era.nodes);
const tools = (session: Session) => nodes(session).filter((node): node is typeof node & ToolNode => node.kind === 'tool');
/** The start of a session with one MCP server, whose first tool has a title of its own. */
const SERVERS = {
  version: 60,
  tools: ['bash', 'mcp__notes__find', 'mcp__notes__add'],
  mcp_servers: [{ name: 'notes', tools: ['mcp__notes__find', 'mcp__notes__add'], titles: ['Find a note', 'add'], tools_sha256: 'a'.repeat(64), tools_tokens: 1_240 }] as [McpServer],
};
/** The one call of a day in which the model makes CALL. */
const called = (call: Call) => tools(new Day().asks('Go on.').step({ calls: [call] }).session())[0]!;
/** What its line says. */
const line = (call: Call, asks = false) => {
  const { did, what, ended } = deedOf(called(call), asks);
  return [did, what, ended].filter((part) => part !== undefined).join(' ');
};

it('counts time in whole seconds, and then in minutes and hours', () => {
  expect([-5, 0, 999, 14_200, 60_000, 109_000, 3_600_000, 5_430_000].map(lasted)).toEqual(['0 s', '0 s', '0 s', '14 s', '1 min', '1 min 49 s', '1 h', '1 h 30 min']);
});

it('says of the connection what is true: that it is lost, or that there has been none yet', () => {
  expect(linkSays('reconnecting', undefined, true)).toBe('The connection dropped. The page tries again by itself.');
  expect(linkSays('reconnecting', 'the drive cannot be reached', true)).toBe('The connection dropped: the drive cannot be reached. The page tries again by itself.');
  expect(linkSays('lost', 'the drive cannot be reached', true)).toBe('The connection is lost: the drive cannot be reached.');
  // A page that has only just opened is told the same as one whose connection dropped, and has no session yet.
  expect(linkSays('reconnecting', undefined, false)).toBe('Connecting…');
  expect(linkSays('reconnecting', 'the drive restarted: a new session', false)).toBe('Connecting… The drive restarted: a new session.');
  expect(linkSays('lost', 'the drive cannot be reached', false)).toBe('The page cannot connect: the drive cannot be reached.');
});

it('makes a sentence of what another part of the page writes in small letters', () => {
  expect(asSentence('not taken: something is still running')).toBe('Not taken: something is still running.');
  expect(asSentence('Is it?')).toBe('Is it?');
});

it('names a session after the first line that the person said in it', () => {
  expect(titleOf(new Day().session())).toBeUndefined();
  expect(titleOf(new Day().asks('\n  Fix the parser.\nIt fails.').ends().asks('And the lexer.').session())).toBe('Fix the parser.');
});

describe('what a call did, in one line', () => {
  it('says what the model does while it runs, what it did, and what it could not do', () => {
    const args = { file_path: 'a.ts', old_string: 'x', new_string: 'y' };
    expect(line({ name: 'edit', args })).toBe('Editing a.ts');
    expect(line({ name: 'edit', args, gave: EDITED('a.ts') })).toBe('Edited a.ts');
    // Why not is said on the line, in other words than the tool has for the model, and nothing stands under it then.
    const failed = (gave: string) => [line({ name: 'edit', args, gave }), failureOf(called({ name: 'edit', args, gave }))];
    expect(failed('Failed to edit, 0 occurrences found for old_string in a.ts. No edits made.')).toEqual(['Could not edit a.ts the text to change is not in the file', '']);
    expect(failed('Failed to edit. Found 2 occurrences for old_string in a.ts but replace_all was not enabled.')).toEqual(['Could not edit a.ts the text to change is there more than once', '']);
    expect(failed('No changes to apply. The old_string and new_string are identical in file: a.ts')).toEqual(['Could not edit a.ts the new text is the same as the old one', '']);
    expect(failed('Error executing edit: File not found: a.ts')).toEqual(['Could not edit a.ts', 'Error executing edit: File not found: a.ts']);
    // One that lacks what it takes says so too.
    expect(line({ name: 'write', args: { path: 'a.ts' }, gave: "params must have required property 'content'" })).toBe('Could not write a.ts');
    expect(line({ name: 'write', args: { path: 'b.ts', content: 'x' }, gave: MADE('b.ts') })).toBe('Wrote b.ts');
    expect(line({ name: 'bash', args: { command: 'ls' } })).toBe('Running ls');
    expect(line({ name: 'bash', args: { command: 'ls' }, gave: 'a.ts' })).toBe('Ran ls');
    expect(line({ name: 'grep', args: { pattern: 'fn print', path: 'src' }, gave: 'a match' })).toBe('Searched for fn print in src');
    // Where it looks through the whole project folder, there is no more to say.
    for (const where of [{}, { path: '.' }]) expect(line({ name: 'glob', args: { pattern: '**/*.rs', ...where }, gave: 'a match' })).toBe('Looked for **/*.rs');
    // A tool that this page does not know is named.
    expect(line({ name: 'web_search', args: { query: 'jq' }, gave: 'a page' })).toBe('Used web_search');
  });

  it('says how it ended, where it did not end well', () => {
    const ended = (more: Record<string, unknown>) => {
      const { ended, failed } = deedOf(called({ name: 'bash', args: { command: 'npm test' }, gave: { stdout: '', stderr: '', ...more } }));
      return [ended, failed];
    };
    expect(ended({ exit: 0 })).toEqual([undefined, false]);
    expect(ended({ exit: 101 })).toEqual(['failed, exit 101', true]);
    expect(ended({ timeout_ms: 20_000 })).toEqual(['it was stopped after 20 s, the longest it may run', true]);
    expect(ended({ outcome: 'command_failed' })).toEqual(['it failed in the sandbox', true]);
    expect(ended({ outcome: 'refused', reason: 'declined' })).toEqual(['you said no', true]);
    // One that this page has no words for is said as the log names it, and not hidden.
    expect(ended({ outcome: 'refused', reason: 'on_the_moon' })[0]).toContain('on_the_moon');
  });

  it('says what waits for a yes, and what became of each call after a yes and after a no', () => {
    expect(line({ name: 'bash', args: { command: 'npm install' } }, true)).toBe('Wants to run npm install');
    expect(line({ name: 'edit', args: { file_path: 'a.ts', old_string: 'x', new_string: 'y' } }, true)).toBe('Wants to edit a.ts');
    expect(line({ name: 'write', args: { path: 'b.ts', content: 'x' } }, true)).toBe('Wants to write b.ts');
    const session = fold(yesTo.trimEnd().split('\n').map((l) => JSON.parse(l) as LogLine));
    const told = tools(session).map((node) => {
      const { did, tool, what, ended } = deedOf(node);
      return [did, tool?.title, what, ended].filter((part) => part).join(' ');
    });
    expect(told).toEqual([
      'Did not run rm -r old you said no',
      'Did not write TODO.md you said no',
      'Edited notes.txt',
      'Ran ls',
      'Used Write a note Buy bread.',
      'Wrote TODO.md',
    ]);
    const served = tools(session)[4]!;
    expect(deedOf({ ...served, running: true }, true)).toMatchObject({ did: 'Wants to use', tool: { title: 'Write a note', server: 'notes' } });
    expect(deedOf({ ...served, outcome: 'refused', refusal: 'declined' })).toMatchObject({ did: 'Did not use', ended: 'you said no' });
  });

  it('says that a call ran only where the drive began it: a stop, a refusal or a cut-off answer may come first', () => {
    const stopped = (more: Record<string, unknown>, call: Omit<Call, 'gave'> = { name: 'bash', args: { command: 'rm -rf build' } }) => line({ ...call, gave: { outcome: 'cancelled', ...more } });
    expect(stopped({ confined: ['sandbox-exec', 'bash', '-c', 'rm -rf build'] })).toBe('Ran rm -rf build it was stopped');
    expect(stopped({})).toBe('Did not run rm -rf build the turn was stopped');
    expect(stopped({}, { name: 'edit', args: { file_path: 'src/cli.rs', old_string: 'x', new_string: 'y' } })).toBe('Did not edit src/cli.rs the turn was stopped');
    // The format's own cases of it, from before the log had approvals.
    const told = (log: string) => tools(fold(log.trim().split('\n').map((l) => JSON.parse(l) as LogLine))).map((node) => deedOf(node).did);
    expect([told(stoppedBefore), told(stoppedAtIt), told(stoppedInAScript)]).toEqual([['Did not run'], ['Ran'], ['Ran']]);
    for (const gave of [{ outcome: 'refused', reason: 'denylist' }, { outcome: 'refused', reason: 'max_steps' }, { outcome: 'cancelled' }])
      for (const [name, args] of [['bash', { command: 'ls' }], ['read', { path: 'a.ts' }], ['write', { path: 'a.ts', content: 'x' }], ['grep', { pattern: 'x' }]] as const) expect(line({ name, args, gave })).toMatch(/^Did not (run|read|write|search for) /);
  });

  it('does not say whether a call ran where the log does not: a tool that this page does not know, and a session that was cut', () => {
    expect(line({ name: 'web_search', args: { query: 'jq' }, gave: { outcome: 'cancelled' } })).toBe('Did not finish web_search the turn was stopped');
    const { log } = new Day().asks('Clean up, and build it.').step({ calls: [{ name: 'bash', args: { command: 'rm -rf build' } }, { name: 'bash', args: { command: 'npm run build' } }] });
    const lines = tools(fold(log, { over: true })).map((node) => Object.values(deedOf(node)).filter((said) => typeof said === 'string').join(' '));
    expect(lines).toEqual(['Did not finish rm -rf build the session stopped first', 'Did not finish npm run build the session stopped first']);
  });

  it('asks for a yes, says what a proposal came to, and leaves out what it cannot read', () => {
    expect(line({ name: 'bash', args: { command: 'npm install' } }, true)).toBe('Wants to run npm install');
    const moves = called({ name: 'propose_phase_transition', args: { to: 'build' }, gave: 'proposed: plan -> build' });
    expect(deedOf(moves)).toEqual({ did: 'Asked to move on to', what: 'build', failed: false });
    expect(deedOf({ ...moves, ruled: { choice: 'stay', to: 'build' } })).toMatchObject({ ended: 'you said not yet' });
    expect(deedOf({ ...moves, ruled: { choice: 'keep', to: 'build' } })).toMatchObject({ ended: 'you said yes' });
    expect(deedOf({ ...called({ name: 'bash', args: {}, gave: { outcome: 'refused', reason: 'unparsable' } }), arguments: '{"command": ls', args: {} })).toEqual({ did: 'Did not use', what: 'bash', ended: 'what the model wrote could not be read', failed: true });
  });

  it('names the file of a call that was cut off as it was written, where the path had come', () => {
    const cut = (args: string) => deedOf({ ...called({ name: 'write', args: {}, gave: { outcome: 'cancelled' } }), outcome: 'capped', arguments: args, args: {} });
    expect(cut('{"path":"site/index.html","content":"<!doctype html>\\n<p>The fi')).toEqual({ did: 'Did not write', what: 'site/index.html', ended: 'the answer was cut off before it could run', failed: true });
    expect(cut('{"path":"site/ind')).toMatchObject({ did: 'Did not use', what: 'write' });
  });

  it('names a server’s tool by what the server calls it for a person, and the server', () => {
    const said = (name: string, gave?: Call['gave'], args: Call['args'] = { text: 'milk' }) => {
      const [node] = tools(new Day(SERVERS).asks('Go on.').step({ calls: [{ name, args, ...(gave !== undefined ? { gave } : {}) }] }).session());
      const { did, tool, what, ended, failed } = deedOf(node!);
      return [[did, ...(tool ? [tool.title, `in ${tool.server}:`] : []), what, ended].filter((part) => part !== undefined && part !== '').join(' '), failed, gaveOf(node!)];
    };
    expect(said('mcp__notes__find')).toEqual(['Using Find a note in notes: milk', false, '']);
    expect(said('mcp__notes__find', 'Buy milk.')).toEqual(['Used Find a note in notes: milk', false, 'Buy milk.']);
    // One that has no title has its name.
    expect(said('mcp__notes__add', 'Done.')).toEqual(['Used add in notes: milk', false, 'Done.']);
    // What it is about is the first short text that it was given. A long one, or one of several lines, says too much for a line.
    expect(said('mcp__notes__add', 'Done.', { times: 2, open: true, body: 'Milk.\nBread.', all: 'x'.repeat(201), title: 'Shopping', tag: 'home' })[0]).toBe('Used add in notes: Shopping');
    for (const args of [{}, { times: 2, text: ' ' }]) expect(said('mcp__notes__add', 'Done.', args)[0]).toBe('Used add in notes:');
    // What the tool says of its error stands under the line without the words that the model reads before it.
    expect(said('mcp__notes__find', 'MCP tool \'find\' reported an error: There is no such note.\nTry another word.')).toEqual(['Used Find a note in notes: milk it reported an error', true, 'There is no such note.\nTry another word.']);
    expect(said('mcp__notes__find', 'MCP tool \'find\' reported an error.')).toEqual(['Used Find a note in notes: milk it reported an error', true, '']);
    const stopped = '(the MCP server `notes` stopped before it answered this call. What the call was to do may be done, or a part of it.)\n';
    expect(said('mcp__notes__find', stopped)).toEqual(['Used Find a note in notes: milk it gave no result', true, 'The MCP server notes stopped before it answered this call. What the call was to do may be done, or a part of it.']);
    expect(said('mcp__notes__find', { outcome: 'refused', reason: 'server_gone' })[0]).toBe('Did not use Find a note in notes: milk its server has stopped');
    expect(said('mcp__notes__find', { outcome: 'cancelled' })[0]).toBe('Did not finish Find a note in notes: milk the turn was stopped');
    // A name that no server has is as the model wrote it, and only a server's tool is read for such words.
    expect(said('mcp__notes__fnd', { outcome: 'refused', reason: 'unknown_tool' })[0]).toBe('Did not use mcp__notes__fnd there is no such tool');
    expect(line({ name: 'bash', args: { command: 'cat log' }, gave: 'MCP tool \'find\' reported an error: no.' })).toBe('Ran cat log');
  });

  it('says that a server’s tool did nothing where nobody had said yes to it, in a session that asks', () => {
    const stopped = (more: Record<string, unknown>) => {
      const day = new Day({ ...SERVERS, version: 61, levers: { approval: 'ask' } }).asks('Go on.');
      return deedOf(tools(day.step({ calls: [{ name: 'mcp__notes__add', args: { text: 'milk' }, gave: { outcome: 'cancelled', ...more } }] }).session())[0]!).did;
    };
    expect(stopped({})).toBe('Did not use');
    // After a yes, a part of it may be done.
    expect(stopped({ approval: { scope: 'once', decided_at: 9_000 } })).toBe('Did not finish');
  });

  it('shows a part of a long output without the notice on it, which tells the model how to read the rest', () => {
    // As a drive wrote it: the recorded example has one.
    const [cut] = placed(AUTHORED['kitchen-sink']).flatMap((line) => (line.kind === 'tool_call' && line.shown?.startsWith('Tool output was too large') ? [line.shown] : []));
    const gave = gaveOf(called({ name: 'read', args: { path: 'shifts.csv' }, gave: cut! }));
    expect(gave).toMatch(/^Worker 1;Mon;1,5\n[^]*\n\n… A part is left out here\. …\n\n[^]*\n/);
    expect(gave).not.toMatch(/truncated/i);
    expect(gaveOf(called({ name: 'read', args: { path: 'a.txt' }, gave: 'Tool output was too large.' }))).toBe('Tool output was too large.');
  });

  it('shows of a failure where a command says it, which is at its end, and where a server’s tool does, which is at the beginning', () => {
    const under = (name: string, gave: Call['gave']) => failureOf(tools(new Day(SERVERS).asks('Go on.').step({ calls: [{ name, args: { command: 'npm test' }, gave: gave! }] }).session())[0]!);
    const error = (text: string) => under('mcp__notes__add', `MCP tool 'add' reported an error: ${text}`);
    expect(under('bash', { exit: 1, stdout: 'one\ntwo\n', stderr: '\nthree\nfour\n' })).toBe('two\nthree\nfour');
    // After an error in JavaScript comes where it was thrown from, which nobody asks for first.
    const thrown = 'test.mjs:5\n  throw new Error(why);\n        ^\n\nError: one line for each file\n    at run (test.mjs:5:9)\n    at async node:internal/modules/esm/loader:639:26\n\nNode.js v26.15.1\n';
    expect(under('bash', { exit: 1, stdout: '', stderr: thrown })).toBe('test.mjs:5\n  throw new Error(why);\nError: one line for each file');
    expect(under('bash', { exit: 1, stdout: '', stderr: '    at run (test.mjs:5:9)\n' })).toBe('    at run (test.mjs:5:9)');
    expect(error('You are not signed in.\n\nOpen tickets.test first.')).toBe('You are not signed in.\nOpen tickets.test first.');
    // As the most used library of such servers says it, where the model gave wrong arguments.
    expect(error(`Invalid arguments for tool add: ${JSON.stringify([{ code: 'invalid_type', path: ['text'], message: 'Required' }], null, 2)}`)).toBe('Invalid arguments for tool add: [\n  {\n    "code": "invalid_type",…');
    const long = error(`502 from the gateway: ${'😀'.repeat(400)}`);
    expect([[...long].length, long.endsWith('😀…')]).toEqual([301, true]);
  });

  it('says of an MCP server that it is not there and why, and what the others take', () => {
    expect(serverGone({ name: 'notes', failed: 'It did not list its tools within 30 seconds.' })).toEqual(['The MCP server notes did not start, so the model has none of its tools.', 'It did not list its tools within 30 seconds.']);
    expect(serverGone({ name: 'notes' })).toEqual(['The MCP server notes has stopped, so the model cannot use its tools any more.', 'A new session starts it again.']);
    const [notes] = SERVERS.mcp_servers;
    const gone = { name: 'maps', failed: 'It stopped before it listed its tools.' };
    expect(serversThere([notes, gone, { ...notes, name: 'web' }, { ...notes, name: 'wiki', stopped: true }, { name: 'bare', tools: [], titles: [], tools_tokens: 0 }])).toEqual(['notes', 'web']);
    expect(serverOffers(notes)).toBe('2 tools, about 1,240 tokens in every request');
    expect(serverOffers({ ...notes, stopped: true })).toBe('stopped. It had 2 tools, about 1,240 tokens in every request');
    expect(serverOffers({ name: 'bare', tools: [], titles: [], tools_tokens: 0 })).toBe('no tools');
    expect(serverOffers({ name: 'maps', failed: 'The program `maps-mcp` was not found on the PATH.' })).toBe('did not start: The program `maps-mcp` was not found on the PATH.');
  });

  it('says how a command in the background goes on, and which run now', () => {
    const left = called({ name: 'bash', args: { command: 'npm run dev' }, gave: 'started' });
    const at = (background: NonNullable<ToolNode['background']>) => ({ ...left, background });
    expect(deedOf(at({ job: 'b1' }))).toMatchObject({ did: 'Started', ended: 'runs in the background', failed: false });
    expect(deedOf(at({ job: 'b1', status: 'completed', exit: 0 }))).toMatchObject({ ended: 'ended in the background', failed: false });
    expect(deedOf(at({ job: 'b1', status: 'completed', exit: 1 }))).toMatchObject({ ended: 'ended in the background, exit 1', failed: true });
    expect(deedOf(at({ job: 'b1', status: 'cancelled' }))).toMatchObject({ ended: 'was stopped in the background', failed: false });
    expect(deedOf(at({ job: 'b1', status: 'cancelled', outgrown: true }))).toMatchObject({ ended: 'was stopped in the background, because it had printed more than 1 GB' });
    const session = (background: NonNullable<ToolNode['background']>) => ({ eras: [{ nodes: [at(background)] }] }) as unknown as Session;
    expect(inTheBackground(session({ job: 'b1' }))).toHaveLength(1);
    expect(inTheBackground(session({ job: 'b1', status: 'completed', exit: 0 }))).toEqual([]);
  });
});

describe('what goes on now', () => {
  const now = (day: Day, ms = 0) => {
    const session = day.session();
    return doingOf(session, session.now + ms)?.says;
  };
  const wrote = (more: Record<string, unknown>) => {
    const day = new Day().asks('Go on.');
    const request = day.put({ kind: 'request', lane: 'trunk', turn: 1 });
    day.put({ kind: 'delta', request, ...more });
    return day;
  };

  it('is nothing while it is the person’s turn, and is counted from their message while it is the model’s', () => {
    expect(now(new Day())).toBeUndefined();
    expect(now(flag())).toBeUndefined();
    const session = flag(4).session();
    expect(doingOf(session, session.now)).toEqual({ says: 'Working', since: 4_000 });
  });

  it('is the first copy of the project’s files, for as long as a call waits for it', () => {
    const day = new Day().asks('Run it.').step({ calls: [{ name: 'bash', args: { command: 'npm test' } }] });
    const waits = { kind: 'files.awaited', request: day.log.findLast((line) => line.kind === 'request')!.seq, call: 'call-1' };
    const did = () => deedOf(nodes(day.session()).findLast((node) => node.kind === 'tool') as ToolNode).did;
    day.put(waits);
    expect([now(day), did()]).toEqual(['Copying the project’s files first, so that this turn can be taken back', 'Waiting to run']);
    day.put({ ...waits, wait_ms: 4_012 });
    expect([now(day), did()]).toEqual(['Working', 'Running']);
  });

  it('is of the turn that runs, whatever an earlier one left open', () => {
    const day = new Day().asks('Write it.').step({ so: 'writes', calls: [{ name: 'write', args: { path: 'src/slow.rs', content: 'x\n'.repeat(20) } }] });
    expect(now(day)).toBe('Writing src/slow.rs, 21 lines');
    day.ends('cancelled');
    expect(now(day)).toBeUndefined();
    day.asks('Explain it.');
    expect(now(day)).toBe('Working');
    const request = day.put({ kind: 'request', lane: 'trunk', turn: 2 });
    day.put({ kind: 'delta', request, text: 'It is' });
    expect(now(day)).toBe('Writing');
  });

  it('is heard once as the model begins and once as it ends, however often the words of the row change', () => {
    const heard = (day: Day, asks = false) => heardOf(day.session(), asks);
    expect(heard(new Day())).toBe('');
    const whole = 'fn a() {}\n'.repeat(80);
    const each = Array.from({ length: 80 }, (_, lines) => {
      const day = new Day().asks('Write it.').step({ so: 'writes', calls: [{ name: 'write', args: { path: 'src/a.rs', content: whole.slice(0, 10 * lines) } }] });
      return [now(day), heard(day)] as const;
    });
    expect(new Set(each.map(([row]) => row)).size).toBeGreaterThan(70);
    expect(new Set(each.map(([, heard]) => heard))).toEqual(new Set(['The model works.']));
    expect(heard(flag())).toBe('It is your turn.');
    expect(heard(flag(4), true)).toBe('A question waits for you.');
    const over = flag();
    over.put({ kind: 'settlement', from: 'awaiting', to: 'ended' });
    expect(heard(over)).toBe('This session has ended.');
  });

  it('says how far a long read is, and nothing of a short one', () => {
    expect(now(flag(2).step({ so: { reads: 5_900, of: 16_400 } }))).toBe('Reading, 35%');
    expect(now(flag(2).step({ so: { reads: 900, of: 1_400 } }))).toBe('Working');
  });

  it('says what the model writes: a thought, an answer, a file and how much of it', () => {
    expect(now(wrote({ reasoning: 'They want' }))).toBe('Thinking');
    expect(now(wrote({ text: 'Done' }))).toBe('Writing');
    const writes = (name: string, args: Record<string, unknown>) => now(new Day().asks('Go on.').step({ so: 'writes', calls: [{ name, args }] }));
    expect(writes('write', { path: 'a.ts', content: 'x\n'.repeat(1_200) })).toBe('Writing a.ts, 1,201 lines');
    expect(writes('edit', { file_path: 'a.ts', old_string: 'x', new_string: 'y' })).toBe('Editing a.ts');
    expect(writes('bash', { command: 'ls' })).toBe('Writing a command');
    expect(writes('web_search', { query: 'jq' })).toBe('Writing the next step');
  });

  it('names a file once its path is written whole, and does not take that back, wherever the call breaks off', () => {
    const said = (name: string, args: string) => {
      const day = new Day().asks('Go on.');
      const request = day.put({ kind: 'request', lane: 'trunk', turn: 1 });
      day.put({ kind: 'delta', request, tool_call: { index: 0, id: 'c', name, arguments: args } });
      return now(day);
    };
    const each = (name: string, args: Record<string, string>) => {
      const whole = JSON.stringify(args);
      const all = Array.from({ length: whole.length }, (_, to) => said(name, whole.slice(0, to + 1)));
      return all.filter((words, i) => words !== all[i - 1]);
    };
    expect(each('edit', { file_path: 'src/a "b".ts', old_string: 'x, "path": "y"', new_string: 'z' })).toEqual(['Writing the next step', 'Editing src/a "b".ts']);
    expect(each('write', { path: 'a.ts', content: 'one\n\\n is no line\ntwo' })).toEqual(['Writing the next step', 'Writing a.ts', 'Writing a.ts, 2 lines', 'Writing a.ts, 3 lines']);
    // An escape that JSON does not have.
    expect(said('edit', '{"file_path": "src\\main.rs", "old_string": "x')).toBe('Writing the next step');
  });

  it('says how long the wait is where the server limits how often it is asked, until that is over', () => {
    const day = new Day().asks('Go on.');
    const request = day.put({ kind: 'request', lane: 'trunk', turn: 1 });
    day.put({ kind: 'request.retried', request, status: 429, attempt: 1, wait_ms: 8_000 });
    expect(now(day)).toBe('The model server limits how often it is asked. The next try is in 8 s');
    expect(now(day, 7_500)).toBe('The model server limits how often it is asked. The next try is in 1 s');
    expect(now(day, 9_000)).toBe('Working');
  });
});

describe('what a turn changed', () => {
  it('stands at the end of each turn that is over, with its own files', () => {
    const day = flag().asks('Now the README.').step({ calls: [{ name: 'edit', args: { file_path: 'README.md', old_string: 'x', new_string: 'y\nz' }, gave: EDITED('README.md') }] });
    const paths = () => [...changedByTurn(day.session()).values()].map(({ changes }) => changes.map(({ path }) => path));
    expect(paths()).toEqual([['src/report.rs', 'src/json.rs', 'src/cli.rs']]);
    day.step({ says: 'Done.' }).ends();
    expect(paths()).toEqual([['src/report.rs', 'src/json.rs', 'src/cli.rs'], ['README.md']]);
    const session = day.session();
    expect([...changedByTurn(session).keys()].at(-1)).toBe(nodes(session).at(-1)!.id);
  });

  it('counts its lines, and does not where a call does not say them all', () => {
    const [{ changes }] = [...changedByTurn(flag().session()).values()] as [TurnChanges];
    expect(linesOf(changes)).toEqual({ added: 22, removed: 0 });
    expect(linesOf([{ ...changes[0]!, overwritten: true }])).toBeUndefined();
    expect(linesOf([{ ...changes[0]!, uncounted: true }])).toBeUndefined();
  });

  it('is what the log says once it says it, also of a turn whose files only a command changed', () => {
    const day = new Day().asks('Format it.').step({ calls: [{ name: 'bash', args: { command: 'npm run format' }, gave: '' }] }).step({ says: 'Done.' }).ends();
    expect(changedByTurn(day.session()).size).toBe(0);
    day.changes([{ path: 'a.ts', added: 1, removed: 1 }], { more: 1_203 });
    const [came] = changedByTurn(day.session()).values();
    expect([came!.changes.length, came!.more]).toEqual([1, 1_203]);
  });
});

describe('what an undo takes back', () => {
  it('is the last turn, with all that the person had said in it, while nothing works', () => {
    expect(undoableIn(new Day().session())).toBeUndefined();
    const day = flag(2).adds('Also be brief.', true);
    expect(undoableIn(day.session()), 'the model works').toBeUndefined();
    day.step({ says: 'Done.' }).ends();
    const session = day.session();
    expect(undoableIn(session)).toMatchObject({ turn: 1, last: nodes(session).at(-1)!.id });
    expect(undoableIn(session)!.text).toMatch(/^Add a --json flag .* as the default\.\n\nAlso be brief\.$/);
    day.asks('Now the README.').step({ says: 'Done.' }).ends();
    // A command of their own stands under the turn, and is not of it.
    day.put({ kind: 'shell', command: 'ls', cwd: '~/projects/tally', isolation: 'sandbox', network: 'host' });
    expect(undoableIn(day.session())).toMatchObject({ turn: 2, text: 'Now the README.', again: false });
    // After an undo it is one more, until they ask something new.
    expect(undoableIn(day.undoes().session())).toMatchObject({ turn: 1, again: true });
    expect(undoableIn(day.asks('And now?').step({ says: 'Done.' }).ends().session())).toMatchObject({ turn: 2, again: false });
    expect(undoableIn(day.undoes().undoes().session()), 'all of it is taken back').toBeUndefined();
    // Under one that ended short there is no answer that the button could stand beside.
    expect([undoableIn(session), undoableIn(new Day().asks('Test it.').fails('server', 'It is busy.').ends('failed').session())].map((undo) => undo?.short)).toEqual([false, true]);
  });

  it('is not what a server’s tool did elsewhere, and names the servers whose tools ran', () => {
    const add = { name: 'mcp__notes__add', args: { text: 'Buy milk.' }, gave: 'It is noted.' };
    const day = new Day(SERVERS).asks('Note it, twice.').step({ calls: [add, add, { name: 'bash', args: { command: 'ls' }, gave: 'a.ts' }] }).step({ says: 'Noted.' }).ends();
    expect(undoableIn(day.session())).toMatchObject({ servers: ['notes'] });
    expect(nodes(day.undoes().session())[0]).toMatchObject({ kind: 'undone', servers: ['notes'] });
    // One that never ran did nothing.
    const refused = { ...add, gave: { outcome: 'refused', refusal: 'server_gone', shown: 'It has stopped.' } };
    day.asks('Once more.').step({ calls: [refused] }).step({ says: 'It has stopped.' }).ends();
    expect(undoableIn(day.session())).toMatchObject({ servers: [] });
    expect(nodes(day.undoes().session()).at(-1)).toMatchObject({ kind: 'undone', servers: [] });
    expect([[], ['notes'], ['notes', 'tickets']].map(staysElsewhere)).toEqual([
      undefined,
      'What the tools of notes did outside the project folder, such as making a ticket, stays as it is.',
      'What the tools of notes and tickets did outside the project folder, such as making a ticket, stays as it is.',
    ]);
  });

  it('is told of afterwards with the last thing that the model said, as far as it came, and whether a command or a server’s tool ran', () => {
    const undone = (day: Day) => nodes(day.undoes().session()).findLast((node) => node.kind === 'undone')!;
    const bash = { name: 'bash', args: { command: 'npm test' }, gave: '12 passed' };
    const day = new Day().asks('Test it.').step({ says: 'I run them.', calls: [bash] });
    expect(undone(new Day().asks('Test it.').step({ says: 'I run them.', calls: [bash] }).step({ says: 'They pass.' }).ends())).toMatchObject({ answer: 'They pass.', ran: true });
    day.put({ kind: 'cancelled', request: day.put({ kind: 'request', lane: 'trunk', turn: 1 }), partial: 'They all' });
    expect(undone(day.ends('cancelled'))).toMatchObject({ answer: 'They all', ran: true });
    const add = { name: 'mcp__notes__add', args: { text: 'Buy milk.' }, gave: 'It is noted.' };
    expect(undone(new Day(SERVERS).asks('Note it.').step({ calls: [add] }).step({ says: 'It is noted.' }).ends())).toMatchObject({ ran: true });
    expect(undone(new Day().asks('Test it.').fails('http', 'It is busy.').ends('failed'))).toMatchObject({ answer: '', ran: false });
  });

  it('leaves files that a person must know of, each with why, and the others by their number', () => {
    const none = { left: [], leftMore: 0 };
    const left = (...whys: string[]) => whys.map((why, i) => ({ path: `${i}.ts`, why })) as never;
    expect(leftAsItIs(none)).toEqual([]);
    expect(leftAsItIs({ ...none, left: left('changed-since', 'ignored') })).toEqual(['0.ts stays as it is, because it was changed after the turn.', '1.ts stays as it is, because git ignores it, so there is no copy of what it was.']);
    expect(leftAsItIs({ ...none, left: left('changed-meanwhile') })).toEqual(['0.ts stays as it is, because you or another program changed it too while the turn ran.']);
    expect(leftAsItIs({ ...none, left: left('older', 'older', 'older', 'older') }).at(-1)).toBe('1 more file stays as it is.');
    expect(leftAsItIs({ left: left('older', 'older', 'older', 'older'), leftMore: 1_000 }).at(-1)).toBe('1,001 more files stay as they are.');
    // The ones that they wanted to stay are nothing to warn them of, and have a sentence of their own.
    const asked = { left: left('as-asked', 'ignored', 'as-asked'), leftMore: 0 };
    expect(leftAsItIs(asked)).toEqual(['1.ts stays as it is, because git ignores it, so there is no copy of what it was.']);
    expect([asked, { ...asked, leftMore: 98 }, { ...none, left: left('as-asked') }, { ...none, left: left('ignored') }].map(leftAsAsked)).toEqual(['2 files stay as they are, as you asked.', '100 files stay as they are, as you asked.', '0.ts stays as it is, as you asked.', undefined]);
    expect(leftAsItIs({ ...asked, leftMore: 98 })).toHaveLength(1);
    expect(leftAsItIs({ ...none, commit: 'abcdef0123' })).toEqual(['The turn’s commits stay, and the last one is abcdef0.']);
    // Where one reason holds for all, they are named all the same, as far as they are known.
    const [allStay, all] = ['There is no git here.', (n: number) => Array.from({ length: n }, (_, i) => ({ path: `${i}.ts` })) as never];
    const said = ([0, 1, 3, 4] as const).map((n) => leftAsItIs({ left: all(n), leftMore: 0, allStay })).concat([leftAsItIs({ left: all(1), leftMore: 1_000, allStay })]);
    expect(said).toEqual([
      ['The files stay as the turn left them. There is no git here.'],
      ['0.ts stays as the turn left it. There is no git here.'],
      ['0.ts, 1.ts and 2.ts stay as the turn left them. There is no git here.'],
      ['0.ts, 1.ts, 2.ts and 1 more stay as the turn left them. There is no git here.'],
      ['0.ts and 1,000 more stay as the turn left them. There is no git here.'],
    ]);
    // A word that a later diet has is not hidden.
    expect(leftAsItIs({ ...none, left: left('of-a-new-kind') })).toEqual(['0.ts stays as it is, because of-a-new-kind.']);
  });
});

describe('what a rebuild of the context left the model', () => {
  const WHOLE = 'The context was rebuilt, and the model still has all that it had.';
  const LESS = 'To make room, the model now works from notes on the older messages. You can still read them above.';
  const NO_NOTES = 'To make room, the model let go of its older work. You can still read it above.';
  const turn = (day: Day) => day.asks('Go on.').step({ says: 'Done.' }).ends();
  const said = (day: Day) => {
    const session = day.session();
    return session.eras.slice(1).map((_, i) => roomMade(session, i + 1));
  };

  it('is all of a short conversation, and less than all once a turn was left out, whatever a later rebuild keeps', () => {
    expect(said(turn(turn(new Day())).refills({ carried_entries: 1, carried_turns: 2 }))).toEqual([WHOLE]);
    const day = turn(turn(new Day())).refills({ carried_entries: 1, carried_turns: 1 });
    expect(said(day)).toEqual([LESS]);
    // The second one keeps all that still stood: the turn that the first one left out is gone.
    expect(said(turn(day).refills({ carried_entries: 1, carried_turns: 2 }))).toEqual([LESS, LESS]);
    // A log that does not say what was kept.
    expect(said(turn(new Day()).refills())).toEqual([NO_NOTES]);
  });

  it('speaks of notes only where there are some', () => {
    const day = (carried_entries: number) => turn(turn(new Day())).refills({ carried_entries, carried_turns: 1 });
    expect(said(day(3))).toEqual([LESS]);
    expect(said(day(0))).toEqual([NO_NOTES]);
    // A summary that the model wrote is notes too, and stands in place of working memory.
    expect(said(turn(turn(new Day())).refills({ carry: 'native_summary', carried_entries: 0, carried_turns: 0 }))).toEqual([LESS]);
  });

  it('counts the steps of a turn that runs, and those whose outputs were cut', () => {
    const running = () => turn(new Day()).asks('And the tests.').step({ calls: [{ name: 'bash', args: { command: 'ls' }, gave: 'a.ts' }] }).step({ calls: [{ name: 'bash', args: { command: 'npm test' }, gave: 'ok' }] });
    const kept = (more: Record<string, number>) => said(running().refills({ at_turn: 2, carried_entries: 1, carried_turns: 1, turn_steps_kept: 2, turn_steps_compacted: 0, ...more }));
    expect(kept({})).toEqual([WHOLE]);
    expect(kept({ turn_steps_collapsed: 1 })).toEqual([LESS]);
    expect(kept({ turn_steps_kept: 1, turn_steps_compacted: 1 })).toEqual([LESS]);
    expect(kept({ carried_turns: 0 })).toEqual([LESS]);
  });

  it('is its notes alone, where the server kept refusing what came from an earlier session', () => {
    const session = fold(fromNotes.trimEnd().split('\n').map((line) => JSON.parse(line) as LogLine));
    expect(roomMade(session, 1)).toBe('The model goes on from its notes alone, because the server kept refusing. It has nothing else of the earlier session. You can still read that session, and you can go on with it again.');
  });

  it('says that the model moved on to another phase', () => {
    const phase = { from: 'plan', to: 'build' };
    expect(said(turn(new Day()).refills({ reason: 'phase', phase, carried_entries: 1, carried_turns: 1 }))).toEqual([`The model moved on to build. ${WHOLE}`]);
  });

  it('counts the turns of the session that this one goes on from, and says where they are to read', () => {
    const after = (day: Day) => roomMade({ ...day.session(), goesOnFrom: { opened: 1, turns: 12 } }, 1);
    const kept = (carried_turns: number, carried_entries = 1) => after(turn(new Day()).refills({ carried_entries, carried_turns }));
    expect(kept(13)).toBe(WHOLE);
    expect(kept(12)).toBe('To make room, the model now works from notes on the older messages. You can still read them, here or in an earlier session.');
    expect(kept(12, 0)).toBe('To make room, the model let go of its older work. You can still read it, here or in an earlier session.');
    // A rebuild while a turn of this session runs.
    const running = (steps: Record<string, number>) => after(new Day().asks('And the tests.').step({ calls: [{ name: 'bash', args: { command: 'ls' }, gave: 'a.ts' }] }).refills({ at_turn: 1, carried_entries: 1, carried_turns: 12, turn_steps_compacted: 0, ...steps }));
    expect(running({ turn_steps_kept: 1 })).toBe(WHOLE);
    expect(running({ turn_steps_kept: 1, turn_steps_collapsed: 1 })).toContain('notes on the older messages');
  });
});

it('says which model and which effort hold from here on, and what the next message costs until one has gone', () => {
  const model = (node: Partial<ModelNode>) => modelChanged({ to: 'small-model', ...node } as ModelNode, 'it can take 16,384 tokens');
  expect(model({})).toEqual(['The model is small-model from here on. It can take 16,384 tokens.']);
  expect(model({ unread: true })[1]).toContain('is read from the start by small-model');
  expect(model({ again: true })).toEqual(['The model is still small-model. It can take 16,384 tokens.']);
  const effort = (node: Partial<EffortNode>) => effortChanged(node as EffortNode);
  expect(effort({ to: 'high' })).toEqual(['The effort is high from here on.']);
  expect(effort({ unread: true })).toEqual(['The effort is the server’s default from here on.', 'For the next message, the server may read the whole conversation again.']);
  expect(effort({ was: 'high', to: 'low', refused: { said: 'No.' } })).toEqual(['The server refused the effort high. The session goes on at low.', 'The server said: No.']);
  // A side question that asked another model: its name is written as it is.
  expect(effort({ was: 'high', refused: { by: 'small-model' } })).toEqual(['small-model refused the effort high. It was asked again at the server’s default.']);
});

it('says how full the context is from three quarters of where it is rebuilt', () => {
  const at = (prompt_tokens: number) => fullness(new Day().asks('Go on.').step({ says: 'Done.', ends: { usage: { prompt_tokens, completion_tokens: 0 } } }).ends().session());
  expect(at(90_000)).toBeUndefined();
  expect(at(118_000)?.percent).toBe(90);
  expect(at(118_000)?.said).toContain('131,072');
  expect(at(200_000)?.percent).toBe(100);
});

describe('what a person must know, as a sentence', () => {
  const isSentence = (text: string) => expect(text).toMatch(/^[A-Z][^·;]*\.$/);

  it('is there for each reason that the log has', () => {
    for (const why of ['cancelled', 'failed', 'timeout', 'api_cap', 'stopped', 'summary_failed', 'rolled-back', 'refused'] as const) isSentence(leftOut(why));
    for (const why of ['server', 'timeout', 'transport', 'crashed', 'context_overflow', 'refusal', 'api_cap', 'one-of-tomorrow']) isSentence(failedBecause({ reason: why, message: 'It is busy.' })[0]);
    for (const reason of ['max_steps', 'timeout', 'failed', 'capped', 'api_cap', 'summary_failed', 'stopped', 'one-of-tomorrow']) isSentence(endedBecause({ reason }));
    for (const stop of ['length', 'cancelled', 'cut', 'content_filter', 'one-of-tomorrow']) isSentence(stoppedBecause({ stop } as AssistantNode)!);
    for (const stop of ['stop', 'tool_calls']) expect(stoppedBecause({ stop } as AssistantNode)).toBeUndefined();
    isSentence(stoppedBecause({ stop: 'tool_calls', capped: true } as AssistantNode)!);
  });

  it('tells a server that is not there from a connection that dropped, and leaves the server’s own words as they are', () => {
    const failed = (reason: string, message: string) => failedBecause({ reason, message });
    expect(failed('transport', 'could not connect: Connection refused (os error 61)')).toEqual(['The model server cannot be reached. Check that it is running.', 'Could not connect: Connection refused (os error 61).']);
    expect(failed('transport', 'could not read the reply: Connection reset by peer (os error 54)')).toEqual(['The connection to the model server dropped.', 'Could not read the reply: Connection reset by peer (os error 54).']);
    expect(failed('server', 'model not loaded')).toEqual(['The request failed.', 'model not loaded']);
  });

  it('is there for the pictures that an earlier session gave back', () => {
    for (const count of [1, 2]) isSentence(picturesGiven(count));
    for (const why of ['gone', 'elsewhere', 'unread'] as const) for (const name of [undefined, 'mock.png']) isSentence(noPicture(why, name));
    for (const words of [['icon.png'], ['a.png', 'b.png'], ['a.png', 'b.png', 'c.png']]) isSentence(noSuchFile(words));
    expect(noSuchFile(['a.png', 'b.png', 'c.png'])).toBe('No pictures went along for “a.png”, “b.png” and “c.png”, because there are no such files.');
  });

  it('is there for the pictures that the model did not get', () => {
    expect([1, 2].map(picturesRefused)).toEqual(['The model did not get this picture, because the model server refused it.', 'The model did not get these pictures, because the model server refused them.']);
    isSentence(OLDER_REFUSED);
  });

  it('is there where the server keeps refusing what came from an earlier session', () => {
    const five = ['a', 'b', 'c', 'd', 'e'];
    for (const refuses of [{ notes: [] }, { notes: ['a'] }, { notes: five }, {}, { notes: five, alone: true }] as const) isSentence(keepsRefusing(refuses));
    expect(keepsRefusing({ notes: five })).toContain('It may refuse your message itself, or something from the earlier session. If it is the earlier session, /refill lets the model go on from its 5 notes alone');
    // The log of a carried session does not tell them.
    expect(keepsRefusing({})).toContain('/refill lets the model go on from its notes alone');
    expect(keepsRefusing({}, '“Go on from the notes”')).toMatch(/“Go on from the notes” lets the model go on from its notes alone.* and “Go on from the notes” does not help\.$/);
    expect(keepsRefusing({ notes: [] })).toContain('start a new one');
    // The model has its notes alone by now.
    expect(keepsRefusing({ notes: five, alone: true })).toContain('It may refuse your message itself, or one of the notes. You can edit a note');
  });

  it('is there for each way that a command of the person’s own ends, and for whether the model knows of it', () => {
    const ran = (node: Partial<ShellNode>) => node as ShellNode;
    expect((['stopped', 'killed', 'not-run', 'cut'] as const).map((outcome) => endedOf(ran({ outcome })))).toEqual(['you stopped it', 'a signal ended it', 'it could not run', 'the session stopped before it ended']);
    expect(endedOf(ran({ outcome: 'timed-out', timeoutMs: 120_000 }))).toBe('it was stopped after 2 min, the longest it may run');
    expect([0, 2].map((exit) => endedOf(ran({ outcome: 'exited', exit })))).toEqual([undefined, 'failed, exit 2']);
    expect(toldOf(ran({ told: '7' }), false)).toBeUndefined();
    expect(toldOf(ran({}), false)).toEqual({ says: 'The model gets this with your next message.', lost: false });
    expect(toldOf(ran({}), true)).toMatchObject({ lost: false });
    expect(toldOf(ran({ refused: '7' }), false)).toMatchObject({ lost: true });
    expect(toldOf(ran({ rolledBack: '7' }), false)).toMatchObject({ lost: true });
  });

  it('is there for each reason that the drive has for not taking a picture, and says what the person can do', () => {
    for (const reason of ['not-png', 'unreadable', 'secret', 'outside-read-scope', 'no-read-scope', 'copy-conflict', 'copy-failed', 'upload-late']) {
      const { known, label } = refusalOf(reason);
      expect([reason, known]).toEqual([reason, true]);
      isSentence(asSentence(label));
      expect(asSentence(label).split('. ')).toHaveLength(2);
    }
  });
});

describe('what stands under an answer', () => {
  const under = (day: Day) => underAnswer(nodes(day.session()).findLast((node) => node.kind === 'assistant')!);
  const half = (ends: Record<string, unknown>) => new Day().asks('Explain it.').step({ says: 'The first half of it', ends });

  it('is nothing where the answer is whole and the model has it', () => {
    expect(under(flag())).toBeUndefined();
  });

  it('is why it stopped, and that the model does not have it where that is so', () => {
    const cut = 'The answer was cut off here, because it was as long as the model may write at once.';
    expect(under(half({ finish_reason: 'length' }).ends())).toEqual({ says: cut, lost: false });
    expect(under(half({ finish_reason: 'length', capped: true }).ends('failed'))).toEqual({ says: `${cut} The model does not have it.`, lost: true });
    // A request that failed says why itself.
    const day = new Day().asks('Explain it.');
    const request = day.put({ kind: 'request', lane: 'trunk', turn: 1 });
    day.put({ kind: 'delta', request, text: 'The first half of it' });
    day.put({ kind: 'request.failed', request, reason: 'transport', message: 'the line is dead', partial: 'The first half of it' });
    expect(under(day.ends('failed'))).toEqual({ says: 'The model does not have this answer.', lost: true });
  });
});

describe('the next step after a turn that ended short', () => {
  const FILE = { path: 'files/a', sha256: 'a'.repeat(64), media_type: 'image/png', bytes: 8 };
  const next = (day: Day) => nextOf(day.session());

  it('is none where nothing is wrong, and none while something runs', () => {
    expect(next(new Day())).toBeUndefined();
    expect(next(flag())).toBeUndefined();
    expect(next(flag(3).fails('server', 'out of memory'))).toBeUndefined();
  });

  it('is the same message again, with its pictures, where the model has nothing of the turn', () => {
    const failed = new Day().asks('Look at this.', { files: [FILE] }).fails('server', 'out of memory').ends('failed');
    expect(next(failed)).toMatchObject({ label: 'Ask again', command: { kind: 'ask', text: 'Look at this.', files: [FILE.sha256] }, ask: { text: 'Look at this.' } });
    expect(next(failed.asks('Now?').step({ says: 'Yes.' }).ends())).toBeUndefined();
  });

  it('is the same message again after a first answer that was cut off, since the model has neither, and to go on after a later one', () => {
    const cut = (day: Day) => day.step({ says: 'The first half of it', ends: { finish_reason: 'length', capped: true } }).ends('failed');
    expect(next(cut(new Day().asks('Explain it.')))).toMatchObject({ label: 'Ask again', command: { text: 'Explain it.' } });
    expect(next(cut(flag(2)))).toMatchObject({ label: 'Go on' });
  });

  it('is none for a message of a tangent that the person has ended', () => {
    const session = new Day().asks('What if it were a game?').fails('server', 'out of memory').ends('failed').session();
    const eras = session.eras.map((era) => ({ ...era, nodes: era.nodes.map((node) => (node.kind === 'user' ? { ...node, outOfContext: 'rolled-back' as const } : node)) }));
    expect(nextOf(session)).toMatchObject({ label: 'Ask again' });
    expect(nextOf({ ...session, eras })).toBeUndefined();
  });

  it('is to go on, where the model has what it did', () => {
    const goesOn = { label: 'Go on', command: { kind: 'ask', text: 'Go on.' } };
    expect(next(flag(3).fails('server', 'out of memory').ends('failed'))).toMatchObject(goesOn);
    expect(next(flag(3).ends('max_steps'))).toMatchObject(goesOn);
    expect(next(new Day().asks('Go on.').step({ says: 'It was', ends: { finish_reason: 'length' } }).ends())).toMatchObject(goesOn);
  });

  it('has the way without the earlier session last, where the server keeps refusing in one that goes on from it, until that is done', () => {
    const lines = fromNotes.trimEnd().split('\n').map((line) => JSON.parse(line) as LogLine);
    const at = (upto: number, notes = true) => nextOf(fold(lines.slice(0, upto).filter((line) => notes || line.kind !== 'patch')));
    const ask = { label: 'Ask again', ask: { text: 'And now?' } };
    const also = { label: 'Go on from the notes', command: { kind: 'meditation' } };
    expect(at(15)).toMatchObject({ ...ask, also });
    const { resumed_from: from, ...begun } = lines[0] as LogLine & { readonly resumed_from: object };
    expect(nextOf(fold([{ ...begun, carried_from: from } as unknown as LogLine, ...lines.slice(1, 15).filter((line) => line.kind !== 'patch')]))).toMatchObject({ ...ask, also });
    // After one refusal, with no notes, and once it is done, there is no such way.
    for (const next of [at(9), at(15, false), at(16)]) {
      expect(next).toMatchObject({ label: 'Ask again' });
      expect(next).not.toHaveProperty('also');
    }
    expect(at(lines.length)).toBeUndefined();
    // A message after it met a busy server, or was too long: the way is there still, and it is what a rebuild does.
    const later = (failure: object) => lines.slice(9, 15).map((line, i) => ({ ...line, seq: 15 + i, ...('turn' in line ? { turn: 4 } : {}), ...(line.kind === 'request.failed' ? { request: 17, ...failure } : {}) }) as LogLine);
    for (const failure of [{ status: 503 }, { status: 400, reason: 'context_overflow' }]) expect(nextOf(fold([...lines.slice(0, 15), ...later(failure)]))).toMatchObject({ ...ask, also });
  });

  it('is to make room, where the conversation is too long, until that is done', () => {
    const tooLong = flag().asks('Go on.').fails('context_overflow', 'it is too long').ends('failed');
    expect(next(tooLong)).toMatchObject({ label: 'Make room', command: { kind: 'meditation' } });
    expect(next(tooLong.refills())).toMatchObject({ label: 'Ask again' });
  });

  it('is none where another request changes nothing', () => {
    expect(next(new Day().asks('Go on.').fails('refusal', 'the model refused').ends('failed'))).toBeUndefined();
    expect(next(new Day().asks('Go on.').fails('api_cap', 'no more requests').ends('api_cap'))).toBeUndefined();
    expect(next(new Day().asks('Go on.').ends('stopped'))).toBeUndefined();
  });
});
