import { readFileSync } from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

import { describe, expect, it } from 'vitest';

import type { LogLine } from '../drive/log.ts';
import { fold } from './fold.ts';
import { oldSession } from './old.ts';

const served = readFileSync(path.join(path.dirname(fileURLToPath(import.meta.url)), '../drive/served/rehearsal-turns-1-4.log'), 'utf8');
const lines = served.trimEnd().split('\n');
const bytes = (text: string) => new TextEncoder().encode(text).buffer;

describe('an old session, from its log', () => {
  it('is what a live page folds from the same lines, and it is over', () => {
    const { session, cut } = oldSession(bytes(served));
    const live = fold(lines.map((line) => JSON.parse(line) as LogLine));
    expect(live.state).toBe('awaiting');
    expect({ ...session, state: live.state }).toEqual(live);
    expect(session.state).toBe('ended');
    expect(cut).toBe(false);
  });

  it('ends in the middle of a turn when the program was stopped there, and half a line is not one of its lines', () => {
    const upTo = lines.findIndex((line) => (JSON.parse(line) as LogLine).kind === 'response');
    const stopped = `${lines.slice(0, upTo).join('\n')}\n${lines[upTo]!.slice(0, 40)}`;
    const { session, cut } = oldSession(bytes(stopped));
    expect(cut).toBe(true);
    expect(session.state).toBe('ended');
    expect(session.events).toBe(upTo);
  });

  it('cannot be shown from a file that is no log', () => {
    for (const text of ['', 'no log\n', `${lines[1]}\n`]) expect(() => oldSession(bytes(text)), text).toThrow('does not begin as a log does');
  });
});
