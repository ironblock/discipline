/**
 * What the model did to files: pure, so it is tested without a layout engine.
 * The log names the files that a turn changed once it is over, whoever wrote
 * them (`files.changed`, log v59). Of a turn that runs, and of one in an older
 * log, the calls of `edit` and `write` say what they changed. A `bash` call or a
 * server's tool changes files too, and nothing here guesses at them.
 *
 * The log does not say whether a standard tool's call failed: its result is
 * the text the tool wrote (`diet/src/drive/standard.rs`), a failure's error
 * and a success's one fixed first sentence. So a call counts as having landed
 * only when its result begins with that success sentence. Were the wording to
 * change, every call would read as failed, which is loud, never as a change
 * that did not happen.
 */

import { changesAnyFile } from '../drive/log.ts';
import type { LineOf } from '../drive/log.ts';
import type { Folded, Session, ToolNode, TrunkNode } from '../session/fold.ts';
import { diffLines, tally } from './diff.ts';

/** The path an `edit`, `write` or `read` call names: `edit` takes `file_path` (or `path`, when they agree). */
export function pathOf(args: Readonly<Record<string, unknown>>): string | undefined {
  const named = args['file_path'] ?? args['path'];
  return typeof named === 'string' && named !== '' ? named : undefined;
}

/**
 * The same file, spelled the same: no `./` or `/./` segment, no doubled or closing slash, and an absolute path
 * under the directory the call ran in (`cwd`, where the log names it) written relative to it. A `~/` path is
 * kept as written: the log does not name the home directory, so it is not guessed.
 */
export function samePath(path: string, cwd?: string): string {
  const folded = (text: string) => text.replace(/\/{2,}/g, '/').replace(/(\/\.)+(?=\/|$)/g, '').replace(/^(\.\/)+/, '').replace(/(.)\/$/, '$1');
  const there = cwd === undefined ? undefined : folded(cwd);
  const whole = folded(path);
  return there !== undefined && there !== '/' && whole.startsWith(`${there}/`) ? whole.slice(there.length + 1) : whole;
}

export interface EditCall {
  readonly path: string;
  readonly before: string;
  readonly after: string;
  /** Every occurrence was replaced, not the one. */
  readonly replaceAll: boolean;
}

/** An `edit` call's arguments, when they are the three strings it takes. */
export function editOf(args: Readonly<Record<string, unknown>>): EditCall | undefined {
  const path = pathOf(args);
  const before = args['old_string'];
  const after = args['new_string'];
  if (path === undefined || typeof before !== 'string' || typeof after !== 'string') return undefined;
  return { path, before, after, replaceAll: args['replace_all'] === true };
}

/** TEXT, which holds the lines of a file that an `edit` changes, once the edit is made. */
export function edited(text: string, { before, after, replaceAll }: EditCall): string {
  return replaceAll ? text.split(before).join(after) : text.replace(before, () => after);
}

export interface WriteCall {
  readonly path: string;
  readonly content: string;
}

/** A `write` call's arguments, when they are the two strings it takes. */
export function writeOf(args: Readonly<Record<string, unknown>>): WriteCall | undefined {
  const path = pathOf(args);
  const content = args['content'];
  return path === undefined || typeof content !== 'string' ? undefined : { path, content };
}

/**
 * What became of a file call: `pending` until it has a result, `stopped` when the drive did not run it to the
 * end (refused, cancelled), `landed` when its result is the success sentence, `failed` when it is anything else,
 * `unknown` when it ran and the log kept no result text.
 */
export type Landing = 'pending' | 'stopped' | 'landed' | 'failed' | 'unknown';

const EDITED = /^The file: .* has been updated\./;
const WROTE = /^Successfully (overwrote file|created and wrote to new file): /;

export function landing(node: Pick<ToolNode, 'tool' | 'outcome' | 'output'> & Partial<Pick<ToolNode, 'running' | 'writing' | 'waiting'>>): Landing {
  if (node.running || node.writing || node.waiting || node.outcome === undefined) return 'pending';
  if (node.outcome !== 'ran') return 'stopped';
  if (node.output === undefined || node.output === '') return 'unknown';
  const first = node.output.split('\n', 1)[0]!;
  return (node.tool === 'edit' ? EDITED : WROTE).test(first) ? 'landed' : 'failed';
}

/** A write that replaced a file says so in its result; one that made it says that. Absent when the result is not a success. */
export function overwrote(output: string | undefined): boolean | undefined {
  const found = output === undefined ? null : WROTE.exec(output);
  return found ? found[1] === 'overwrote file' : undefined;
}

/** One file the session changed. */
export interface Change {
  readonly path: string;
  /** How many calls of `edit` and `write` changed it: none, where only a command did. */
  readonly edits: number;
  readonly added: number;
  /** Lines taken out, as far as the calls say: an overwrite does not say how many lines it replaced. */
  readonly removed: number;
  /** Some call overwrote the whole file, so `removed` is not all of what left it. */
  readonly overwritten: boolean;
  /** Some `edit` replaced every occurrence: its lines are counted once, as written. */
  readonly replaceAll: boolean;
  /** The log names it and does not count its lines: it is no text, or too large. */
  readonly uncounted?: true;
  /** It is new, or it is gone. */
  readonly became?: 'new' | 'gone';
  /** The node id of the last call that changed it, or could have: where the list goes to. */
  readonly last: string;
  /** The calls of `edit` and `write` that changed it, in order. */
  readonly calls: readonly Folded<ToolNode>[];
  /** Where its changed lines are kept, by digest: a file for each turn that changed it. */
  readonly kept?: readonly string[];
}

/**
 * How many edits have their count kept: more than a session has. Were it fewer, a longer session would find none of its own
 * there. Its edits are counted in one order each time, and the store would be emptied before it came round.
 */
const KEPT = 20_000;

/** What an edit's strings come to, kept by the strings: the list is made again on every event of a session, and the same calls come back each time. */
const counted = new Map<string, Map<string, { readonly added: number; readonly removed: number }>>();

function tallyOf(before: string, after: string): { readonly added: number; readonly removed: number } {
  let row = counted.get(before);
  if (!row) {
    if (counted.size > KEPT) counted.clear();
    counted.set(before, (row = new Map()));
  }
  let found = row.get(after);
  if (!found) row.set(after, (found = tally(diffLines(before, after))));
  return found;
}

/** Lines of a text, as `lines` counts them: a closing newline ends the last one. */
function linesIn(text: string): number {
  return text === '' ? 0 : text.split('\n').length - (text.endsWith('\n') ? 1 : 0);
}

/** What the log names of the files that each turn changed, by the turn. */
type Said = ReadonlyMap<number, LineOf<'files.changed'>>;

/** The files this session changed, the most recently changed first. */
export function changesOf(session: Pick<Session, 'eras' | 'filesChanged'>): Change[] {
  return changesIn(session.eras.flatMap((era) => era.nodes), session.filesChanged);
}

/** NODES by the turn that they are of, in order. */
function byTurn(nodes: readonly TrunkNode[]): ReadonlyMap<number, readonly TrunkNode[]> {
  const turns = new Map<number, TrunkNode[]>();
  for (const node of nodes) {
    if (!('turn' in node)) continue;
    const own = turns.get(node.turn);
    if (own) own.push(node);
    else turns.set(node.turn, [node]);
  }
  return turns;
}

/** How many files the turns of NODES changed that SAID counts and does not name. */
export function unnamedIn(nodes: readonly TrunkNode[], said: Said): number {
  return [...byTurn(nodes).keys()].reduce((n, turn) => n + (said.get(turn)?.more ?? 0), 0);
}

/** Whether a command or a server's tool ran in one of NODES whose changes SAID does not name: the turn runs still, or its log says nothing of its files. */
export function leavesOut(nodes: readonly TrunkNode[], said: Said): boolean {
  return nodes.some((node) => node.kind === 'tool' && changesAnyFile(node.tool) && node.outcome !== undefined && node.outcome !== 'refused' && !said.has(node.turn));
}

/**
 * The files that NODES changed, a session's, a turn's, or one call: each place that names changed files asks here. Of a
 * turn that SAID has, the log names them, whoever wrote them. Of any other, its calls do.
 */
export function changesIn(nodes: readonly TrunkNode[], said: Said = NOTHING_SAID): Change[] {
  const by = new Map<string, Change>();
  const add = (change: Change) => {
    const before = by.get(change.path);
    by.delete(change.path);
    // One that was new and is gone was never there.
    if (before?.became === 'new' && change.became === 'gone') return;
    by.set(change.path, before ? joined(before, change) : change);
  };
  for (const [turn, own] of byTurn(nodes)) {
    const line = said.get(turn);
    const calls = changedByCalls(own);
    if (!line) {
      for (const change of calls.values()) add(change);
      continue;
    }
    const last = own.findLast((node) => node.kind === 'tool')?.id ?? own.at(-1)!.id;
    // The last one comes first in the end, and there they stand by their names.
    for (const { path, change, added, removed = 0 } of line.changes.toReversed()) {
      const made = calls.get(path);
      add({
        ...(made ?? { path, edits: 0, added: 0, removed: 0, overwritten: false, replaceAll: false, last, calls: [] }),
        // Where the log has no count, as of a file that git ignores, the calls say what they can.
        ...(added !== undefined ? { added, removed, overwritten: false, replaceAll: false } : made ? {} : { uncounted: true as const }),
        ...(change !== undefined ? { became: change } : {}),
        ...(added !== undefined && line.lines_sha256 !== undefined ? { kept: [line.lines_sha256] } : {}),
      });
    }
  }
  return [...by.values()].reverse();
}

const NOTHING_SAID: Said = new Map();

/** What BEFORE and then AFTER did to one file. */
function joined(before: Change, after: Change): Change {
  const became = before.became === 'new' ? 'new' : before.became === 'gone' && after.became === 'new' ? undefined : after.became;
  const kept = [...(before.kept ?? []), ...(after.kept ?? [])];
  return {
    path: after.path,
    edits: before.edits + after.edits,
    added: before.added + after.added,
    removed: before.removed + after.removed,
    overwritten: before.overwritten || after.overwritten,
    replaceAll: before.replaceAll || after.replaceAll,
    ...(before.uncounted || after.uncounted ? { uncounted: true as const } : {}),
    ...(became !== undefined ? { became } : {}),
    last: after.last,
    calls: [...before.calls, ...after.calls],
    ...(kept.length > 0 ? { kept } : {}),
  };
}

/**
 * The files that the calls of `edit` and `write` among NODES changed, the last changed last. A call that failed, was
 * refused, or has no result changed nothing that can be said.
 */
function changedByCalls(nodes: readonly TrunkNode[]): Map<string, Change> {
  const by = new Map<string, Change>();
  for (const node of nodes) {
    if (node.kind !== 'tool' || (node.tool !== 'edit' && node.tool !== 'write') || landing(node) !== 'landed') continue;
    const edit = node.tool === 'edit' ? editOf(node.args) : undefined;
    const write = node.tool === 'write' ? writeOf(node.args) : undefined;
    const named = edit ?? write;
    if (!named) continue;
    const path = samePath(named.path, node.cwd);
    const earlier = by.get(path);
    const counts = edit ? tallyOf(edit.before, edit.after) : { added: linesIn(write!.content), removed: 0 };
    const replaced = write !== undefined && overwrote(node.output) === true;
    by.delete(path);
    by.set(path, {
      path,
      edits: (earlier?.edits ?? 0) + 1,
      added: (earlier?.added ?? 0) + counts.added,
      removed: (earlier?.removed ?? 0) + counts.removed,
      overwritten: (earlier?.overwritten ?? false) || replaced,
      replaceAll: (earlier?.replaceAll ?? false) || edit?.replaceAll === true,
      last: node.id,
      calls: [...(earlier?.calls ?? []), node],
    });
  }
  return by;
}
