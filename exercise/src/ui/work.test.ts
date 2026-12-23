import { describe, expect, it, vi } from 'vitest';

import type { Session } from '../session/fold.ts';
import { diffLines } from './diff.ts';
import { changesOf, editOf, landing, overwrote, pathOf, samePath, writeOf } from './work.ts';

vi.mock(import('./diff.ts'), { spy: true });

const EDITED = (path: string) => `The file: ${path} has been updated. Here is the relevant snippet…`;

/** A tool node as far as these functions read one. */
function call(id: string, tool: 'edit' | 'write' | 'bash', args: Record<string, unknown>, output: string | undefined, outcome: string | undefined = 'ran') {
  return { kind: 'tool', id, tool, args, output, outcome, running: false } as never;
}

const session = (...nodes: unknown[]): Pick<Session, 'eras'> => ({ eras: [{ index: 0, system: {} as never, nodes: nodes as never }] });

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
