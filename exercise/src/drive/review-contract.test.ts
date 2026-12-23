// Review probes (#733, the adversarial review of 2026-10-11), kept as the fix's proof: contract probes between the fold and what diet's session holds.
import { describe, expect, it } from 'vitest';

import { fold } from '../session/fold.ts';
import type { LogLine } from './log.ts';
import { TANGENT_OPEN } from './served/tangent.ts';

describe('a resolved entry, as diet holds it', () => {
  // diet: `Patch::Resolve` sets EntryState::Resolved, which `is_live()` is false for (diet/src/object.rs); the tangent's
  // scope is its LIVE entries born under it (diet/src/object/tangent.rs `scope`), and a close naming any other id is
  // refused `not-the-scope`.
  const resolvedInTangent: LogLine[] = [
    ...TANGENT_OPEN,
    { seq: 21, t: 105, kind: 'patch', lane: 'self-capture', op: 'resolve', entry: { id: 'e2', text: 'decision: a voxel arena' }, tangent: 't/1' },
  ] as LogLine[];

  it('is not live in working memory', () => {
    expect(fold(resolvedInTangent).memory.find((m) => m.id === 'e2')?.state).not.toBe('live');
  });

  it("is not in the open tangent's scope, which the close map must match exactly", () => {
    expect(fold(resolvedInTangent).tangent?.entries).toEqual(['e1']);
  });
});

describe('a restated entry, as diet logs it', () => {
  // diet: an `add` whose content an entry already holds is aliased to that entry (`WorkingObject::add`, Deduped) and
  // makes none; its `patch` line still names the patch's own id (`patched` in diet/src/drive/session.rs).
  const restated: LogLine[] = [
    ...TANGENT_OPEN,
    { seq: 21, t: 105, kind: 'patch', fork: 14, op: 'add', entry: { id: 'e3', text: 'decision: no login' }, tangent: 't/1' },
  ] as LogLine[];

  it('is not a second live entry, nor in the close map', () => {
    const session = fold(restated);
    expect(session.memory.filter((m) => m.state === 'live').map((m) => m.id)).toEqual(['e1', 'e2']);
    expect(session.tangent?.entries).toEqual(['e1', 'e2']);
  });

  /** A session whose working memory PATCHES made, each `op id text`: its live entries, `id text`. */
  const liveAfter = (...patches: readonly (readonly [op: string, id: string, text: string, supersedes?: string])[]) =>
    fold([
      { seq: 0, t: 0, kind: 'session.start', version: 53, opened: 1, model: 'm', head: [] },
      ...patches.map(([op, id, text, supersedes], i) => ({ seq: i + 1, t: i + 1, kind: 'patch', lane: 'self-capture', op, entry: { id, text }, ...(supersedes !== undefined ? { supersedes } : {}) })),
    ] as unknown as LogLine[])
      .memory.filter((m) => m.state === 'live')
      .map((m) => `${m.id} ${m.text}`);

  it('is the entry that holds the text now, however its spaces fall', () => {
    expect(liveAfter(['add', 'a', 'one  fact'], ['add', 'b', ' one fact '], ['note', 'b', 'another fact'])).toEqual(['a another fact']);
  });

  it('is an entry of its own where the text left working memory, or the entry that held it says something else', () => {
    expect(liveAfter(['add', 'a', 'one fact'], ['retire', 'a', 'one fact'], ['add', 'b', 'one fact'])).toEqual(['b one fact']);
    expect(liveAfter(['add', 'a', 'one fact'], ['supersede', 'b', 'another fact', 'a'], ['add', 'c', 'one fact'])).toEqual(['b another fact', 'c one fact']);
    expect(liveAfter(['add', 'a', 'one fact'], ['note', 'a', 'another fact'], ['add', 'b', 'one fact'], ['add', 'c', 'another fact'])).toEqual(['a another fact', 'b one fact']);
  });

  it('is the first entry of several that hold the text, whichever held it first', () => {
    expect(liveAfter(['add', 'a', 'another fact'], ['add', 'b', 'one fact'], ['note', 'a', 'one fact'], ['add', 'c', 'one fact'], ['note', 'c', 'a third fact'])).toEqual(['a a third fact', 'b one fact']);
  });
});
