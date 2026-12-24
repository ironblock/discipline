import { describe, expect, it } from 'vitest';

import { CHUNKED_AUDITS, LOG, WHOLE_AUDITS, meditationAfter } from '../drive/moments.ts';
import type { BranchNode } from './fold.ts';
import { fold } from './fold.ts';

/**
 * A meditation's concurrent audit chunks (#862), folded from the kitchen sink's own log:
 * `diet/scenarios/kitchen-sink.jsonl` runs the audit in chunks of four notes, two at once where the window has room.
 * Each moment is found by what it is (`moments.ts`, #875); the values asserted are the scenario's.
 */
const session = fold(LOG);
const branch = (seq: number): BranchNode | undefined => [...session.branches.values()].flat().find((b) => b.id === String(seq));
describe('a meditation’s audit in concurrent chunks (#854, #862)', () => {
  it('numbers each chunk among its audit’s, and says whether it overlapped another', () => {
    // The first refill's five notes, two chunks at once. The last one's sixteen, one chunk after another: beside a
    // longer conversation, two do not fit the window.
    expect(CHUNKED_AUDITS.map((chunks) => chunks.map((fork) => branch(fork.seq)?.chunk))).toEqual([
      [1, 2].map((n) => ({ n, of: 2, overlapped: true })),
      [1, 2, 3, 4].map((n) => ({ n, of: 4, overlapped: false })),
    ]);
    // The note that the operator flagged is asked about once more, by itself: that audit is not chunked.
    expect(WHOLE_AUDITS.map((fork) => branch(fork.seq)?.chunk)).toEqual([undefined]);
  });

  it('reconciles from every chunk’s answer, in chunk order, not the last one alone', () => {
    const meditation = String(meditationAfter(CHUNKED_AUDITS[0]!.at(-1)!).seq);
    const answer = session.eras.find((era) => era.meditation?.id === meditation)?.meditation?.reconcile?.answer;
    expect(answer?.split('\n').filter((line) => line.startsWith('chunk'))).toEqual(['chunk 1 of 2', 'chunk 2 of 2']);
    // Four entries in chunk 1, one of them updated, and one in chunk 2.
    expect(answer?.match(/KEEP|UPDATE/g)).toEqual(['UPDATE', 'KEEP', 'KEEP', 'KEEP', 'KEEP']);
  });
});
