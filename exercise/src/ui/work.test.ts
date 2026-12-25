import { describe, expect, it, vi } from 'vitest';

import type { Session } from '../session/fold.ts';
import { diffLines } from './diff.ts';
import { changesOf, edited, editOf, landing, leavesOut, overwrote, pathOf, samePath, unnamedIn, writeOf } from './work.ts';

vi.mock(import('./diff.ts'), { spy: true });

const EDITED = (path: string) => `The file: ${path} has been updated. Here is the relevant snippet…`;

/** A tool node as far as these functions read one. */
function call(id: string, tool: 'edit' | 'write' | 'bash' | 'mcp__notes__add', args: Record<string, unknown>, output: string | undefined, outcome: string | undefined = 'ran') {
  return { kind: 'tool', id, turn: 1, tool, args, output, outcome, running: false } as never;
}

const session = (...nodes: unknown[]): Pick<Session, 'eras' | 'filesChanged'> => ({ eras: [{ index: 0, system: {} as never, nodes: nodes as never }], filesChanged: new Map() });

describe('what an edit or write call names', () => {
  it('takes the path from file_path or path, and the strings from the arguments alone', () => {
    expect(pathOf({ file_path: 'a.ts' })).toBe('a.ts');
    expect(pathOf({ path: 'b.ts' })).toBe('b.ts');
    expect(editOf({ file_path: 'a.ts', old_string: 'x', new_string: 'y', replace_all: true })).toEqual({ path: 'a.ts', before: 'x', after: 'y', replaceAll: true });
    expect(editOf({ file_path: 'a.ts', old_string: 'x' })).toBeUndefined();
    expect(writeOf({ path: 'a.ts', content: '' })).toEqual({ path: 'a.ts', content: '' });
    expect(writeOf({ path: 'a.ts' })).toBeUndefined();
  });

  it('reads ./a, a//b, a/./b and a closing slash as the files they are', () => {
    expect(samePath('./src//a.ts')).toBe('src/a.ts');
    expect(samePath('src/./a.ts')).toBe('src/a.ts');
    expect(samePath('src/')).toBe('src');
  });

  it('writes an absolute path under the call’s directory relative to it, and guesses at no other', () => {
    expect(samePath('/work/p/src/a.ts', '/work/p')).toBe('src/a.ts');
    expect(samePath('/work/p/./src/a.ts', '/work/p/')).toBe('src/a.ts');
    expect(samePath('/elsewhere/a.ts', '/work/p')).toBe('/elsewhere/a.ts');
    expect(samePath('/work/p/src/a.ts')).toBe('/work/p/src/a.ts');
    expect(samePath('~/p/src/a.ts', '/work/p')).toBe('~/p/src/a.ts');
  });
});

describe('the lines of a file once an edit is made', () => {
  const edit = (before: string, after: string, replaceAll = false) => ({ path: 'a.ts', before, after, replaceAll });

  it('changes the one place, or each place where the call says so', () => {
    expect(edited('a b a', edit('a', 'c'))).toBe('c b a');
    expect(edited('a b a', edit('a', 'c', true))).toBe('c b c');
  });

  it('joins two lines where the new text lacks the line break of the old one, and takes a $ as it is', () => {
    expect(edited('line 1\nline 2\nline 3\n', edit('line 2\n', 'second line'))).toBe('line 1\nsecond lineline 3\n');
    expect(edited('pay', edit('pay', "$& $' $$"))).toBe("$& $' $$");
  });
});

describe('whether a file call landed', () => {
  it('says so for the sentence the tool writes on success, and failed for any other result', () => {
    expect(landing({ tool: 'edit', outcome: 'ran', output: EDITED('a.ts') })).toBe('landed');
    expect(landing({ tool: 'edit', outcome: 'ran', output: 'Failed to edit, 0 occurrences found for old_string in a.ts.' })).toBe('failed');
    expect(landing({ tool: 'write', outcome: 'ran', output: 'Successfully created and wrote to new file: a.ts.' })).toBe('landed');
    expect(landing({ tool: 'write', outcome: 'ran', output: 'Error writing file: read-only' })).toBe('failed');
  });

  it('is pending without a result, stopped when the drive did not run it, unknown when the log kept no text', () => {
    expect(landing({ tool: 'edit', running: true })).toBe('pending');
    expect(landing({ tool: 'edit' })).toBe('pending');
    expect(landing({ tool: 'edit', outcome: 'refused', output: '' })).toBe('stopped');
    expect(landing({ tool: 'edit', outcome: 'ran', output: '' })).toBe('unknown');
  });

  it('knows an overwrite from a new file by the write result', () => {
    expect(overwrote('Successfully overwrote file: a.ts.')).toBe(true);
    expect(overwrote('Successfully created and wrote to new file: a.ts.')).toBe(false);
    expect(overwrote('Error writing')).toBeUndefined();
  });
});

describe('the count of an edit’s lines', () => {
  it('is made once, however many edits a session has: its list is made again on every line of the log', () => {
    const many = Array.from({ length: 1_000 }, (_, i) => call(`t/${i}`, 'edit', { file_path: `f-${i % 90}.ts`, old_string: `old ${i}`, new_string: `new ${i}\nand more` }, EDITED(`f-${i % 90}.ts`)));
    vi.mocked(diffLines).mockClear();
    expect(changesOf(session(...many))).toHaveLength(90);
    expect(vi.mocked(diffLines)).toHaveBeenCalledTimes(1_000);
    changesOf(session(...many));
    expect(vi.mocked(diffLines)).toHaveBeenCalledTimes(1_000);
  });
});

describe('the files a session changed', () => {
  const edit = (id: string, path: string, before: string, after: string, extra: Record<string, unknown> = {}) =>
    call(id, 'edit', { file_path: path, old_string: before, new_string: after, ...extra }, EDITED(path));

  it('counts each file’s calls and lines, and links to the last call that changed it', () => {
    const changes = changesOf(session(edit('t/1', 'a.ts', 'x', 'y\nz'), call('t/2', 'write', { path: 'b.ts', content: '1\n2\n3\n' }, 'Successfully created and wrote to new file: b.ts.'), edit('t/3', './a.ts', 'q', 'r')));
    expect(changes.map(({ calls, ...change }) => ({ ...change, calls: calls.map(({ id }) => id) }))).toEqual([
      { path: 'a.ts', edits: 2, added: 3, removed: 2, overwritten: false, replaceAll: false, last: 't/3', calls: ['t/1', 't/3'] },
      { path: 'b.ts', edits: 1, added: 3, removed: 0, overwritten: false, replaceAll: false, last: 't/2', calls: ['t/2'] },
    ]);
  });

  it('joins an absolute path with the relative one when the log names the directory the call ran in', () => {
    const at = (id: string, path: string) => ({ ...(edit(id, path, 'x', 'y') as object), cwd: '/work/p' }) as never;
    expect(changesOf(session(at('t/1', '/work/p/src/a.ts'), at('t/2', 'src/./a.ts'))).map((c) => [c.path, c.edits])).toEqual([['src/a.ts', 2]]);
  });

  it('leaves out a call that failed, was refused, has no result, or is a bash command', () => {
    const changes = changesOf(
      session(
        call('t/1', 'edit', { file_path: 'a.ts', old_string: 'x', new_string: 'y' }, 'Failed to edit, 0 occurrences found'),
        call('t/2', 'edit', { file_path: 'a.ts', old_string: 'x', new_string: 'y' }, '', 'refused'),
        call('t/3', 'edit', { file_path: 'a.ts', old_string: 'x', new_string: 'y' }, undefined, undefined),
        call('t/4', 'bash', { command: 'sed -i s/x/y/ a.ts' }, ''),
      ),
    );
    expect(changes).toEqual([]);
  });

  it('says when lines are not all counted: an overwrite does not say what it took out, a replace-all counts once', () => {
    const [all, file] = changesOf(session(call('t/1', 'write', { path: 'a.ts', content: 'x' }, 'Successfully overwrote file: a.ts.'), edit('t/2', 'b.ts', 'x', 'y', { replace_all: true })));
    expect(file).toMatchObject({ path: 'a.ts', overwritten: true });
    expect(all).toMatchObject({ path: 'b.ts', replaceAll: true });
  });
});

describe('the files that the log names of a turn', () => {
  type File = Readonly<Record<string, unknown>>;
  /** A session whose log names CHANGES of each turn, and in which NODES ran. */
  const logged = (turns: Readonly<Record<number, readonly File[]>>, nodes: readonly unknown[], more: File = {}) => {
    const lines = Object.entries(turns).map(([turn, changes]) => [Number(turn), { seq: 90, t: 90, kind: 'files.changed', turn: Number(turn), changes, lines_sha256: `lines-${turn}`, ...more }] as const);
    return { ...session(...nodes), filesChanged: new Map(lines) as never };
  };
  const at = (turn: number, node: unknown) => ({ ...(node as object), turn });
  const make = (id: string, turn: number) => at(turn, call(id, 'bash', { command: 'make' }, ''));
  const edit = (id: string, path: string, turn = 1) => at(turn, call(id, 'edit', { file_path: path, old_string: 'x', new_string: 'y\nz' }, EDITED(path)));

  it('are all of them, whoever wrote them, by their names; and where it has no count, a call says what it can', () => {
    const files = [{ path: '.env' }, { path: 'a.ts', added: 1, removed: 0 }, { path: 'made.ts', change: 'new', added: 40, removed: 0 }, { path: 'logo.png' }, { path: 'old.ts', change: 'gone', added: 0, removed: 7 }];
    const changes = changesOf(logged({ 1: files }, [edit('t/1', './a.ts'), edit('t/2', '.env'), make('t/3', 1)]));
    const of = (path: string) => changes.find((change) => change.path === path);
    expect(changes.map(({ path }) => path)).toEqual(files.map(({ path }) => path));
    // A command changed the file after the edit did: the log has what came of both.
    expect(of('a.ts')).toMatchObject({ added: 1, removed: 0, edits: 1, last: 't/1', kept: ['lines-1'] });
    expect(of('.env')).toMatchObject({ added: 2, removed: 1, edits: 1, last: 't/2' });
    expect(of('.env')).not.toHaveProperty('kept');
    expect(of('.env')).not.toHaveProperty('uncounted');
    expect(of('made.ts')).toMatchObject({ became: 'new', added: 40, edits: 0, last: 't/3', calls: [] });
    expect(of('logo.png')).toMatchObject({ uncounted: true });
    expect(of('old.ts')).toMatchObject({ became: 'gone', removed: 7 });
  });

  it('are one list over the turns, the last changed first, and a file that came and went is in it no more', () => {
    const first = [{ path: 'a.ts', added: 1, removed: 0 }, { path: 'came.ts', change: 'new', added: 9, removed: 0 }, { path: 'tmp.ts', change: 'new', added: 3, removed: 0 }, { path: 'went.ts', change: 'gone', added: 0, removed: 5 }];
    const second = [{ path: 'came.ts', added: 1, removed: 2 }, { path: 'tmp.ts', change: 'gone', added: 0, removed: 3 }, { path: 'went.ts', change: 'new', added: 5, removed: 0 }];
    const changes = changesOf(logged({ 1: first, 2: second }, [make('t/1', 1), make('t/2', 2)]));
    expect(changes.map(({ path, became, added, removed, kept }) => [path, became, added, removed, kept])).toEqual([
      ['came.ts', 'new', 10, 2, ['lines-1', 'lines-2']],
      ['went.ts', undefined, 5, 5, ['lines-1', 'lines-2']],
      ['a.ts', undefined, 1, 0, ['lines-1']],
    ]);
  });

  it('are counted where there are too many to name, and a command’s or a server’s tool’s are left out where the log says nothing of its turn', () => {
    const [ran, runs] = [make('t/1', 1), make('t/2', 2)];
    const nodes = (...of: unknown[]) => of as never;
    const { filesChanged } = logged({ 1: [{ path: 'a.ts', added: 1, removed: 0 }] }, [], { more: 1_004 });
    expect(unnamedIn(nodes(ran, runs), filesChanged)).toBe(1_004);
    expect(unnamedIn(nodes(runs), filesChanged)).toBe(0);
    expect([leavesOut(nodes(ran), filesChanged), leavesOut(nodes(ran, runs), filesChanged)]).toEqual([false, true]);
    expect(leavesOut(nodes(edit('t/3', 'a.ts', 2)), filesChanged)).toBe(false);
    expect(leavesOut(nodes(at(2, call('t/4', 'mcp__notes__add', {}, ''))), filesChanged)).toBe(true);
  });
});
