import { describe, expect, it } from 'vitest';

import { CHUNKED_AUDITS, LOG, MERGE, WHOLE_AUDITS, meditationAfter } from '../drive/moments.ts';
import type { BranchNode } from './fold.ts';
import { fold } from './fold.ts';

/**
 * A meditation's concurrent audit chunks (#862), folded from the kitchen sink's own log:
 * `diet/scenarios/kitchen-sink.jsonl` runs the audit two chunks at once.
 * Each moment is found by what it is (`moments.ts`, #875); the values asserted are the scenario's.
 */
const session = fold(LOG);
const branch = (seq: number): BranchNode | undefined => [...session.branches.values()].flat().find((b) => b.id === String(seq));
describe('a note merged into a live one as similar (#872)', () => {
  it('is folded into the note it names, not drawn as a new entry: the kitchen sink’s second LEARNED', () => {
    const into = session.memory.find((m) => m.id === MERGE?.merged);
    expect(into?.merges).toEqual([{ id: MERGE?.entry.id, text: 'learned: notes.md reads back as written', cosine: '0.6857', by: String(MERGE?.seq) }]);
    expect(session.memory.some((m) => m.id === MERGE?.entry.id)).toBe(false);
  });
});

describe('a meditation’s audit in concurrent chunks (#854, #862)', () => {
  it('numbers each chunk among its audit’s, and says it overlapped the other', () => {
    expect(CHUNKED_AUDITS.map((chunks) => chunks.map((fork) => branch(fork.seq)?.chunk))).toEqual(
      CHUNKED_AUDITS.map(() => [
        { n: 1, of: 2, overlapped: true },
        { n: 2, of: 2, overlapped: true },
      ]),
    );
    // Turn 14's cadence audit among them since its sizing stopped taking a fork's (#889).
    expect(CHUNKED_AUDITS).toHaveLength(4);
    // The operator's reconcile audit is not chunked.
    expect(WHOLE_AUDITS.map((fork) => branch(fork.seq)?.chunk)).toEqual([undefined]);
  });

  it('reconciles from every chunk’s answer, in chunk order, not the last one alone', () => {
    const meditation = String(meditationAfter(CHUNKED_AUDITS[0]!.at(-1)!).seq);
    const answer = session.eras.find((era) => era.meditation?.id === meditation)?.meditation?.reconcile?.answer;
    expect(answer?.split('\n').filter((line) => line.startsWith('chunk'))).toEqual(['chunk 1 of 2', 'chunk 2 of 2']);
    // Eight entries in chunk 1 and four in chunk 2, since the open warrant shadows and its fork no longer writes (F20),
    // and the failed `cat missing.txt` touches no file.
    expect(answer?.match(/KEEP/g)?.length).toBe(8 + 4);
  });
});
