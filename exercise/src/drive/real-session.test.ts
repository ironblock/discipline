import { describe, expect, it } from 'vitest';

import type { LogLine } from './log.ts';
import { laidOut, recordingOf } from './real-session.ts';
import { residue } from './scenario-log.ts';

/**
 * A recording made from the log of a real session: what is private goes, a long wait is cut short, a picture becomes a
 * smaller copy, and every other thing in every line stays as it was.
 */
const HOME = ['', 'Users', 'a-person', 'runs', '7', 'home'].join('/');
const KEPT = ['', 'Users', 'a-person', 'runs', '7', 'hidden'].join('/');
const TEMPORARY = ['', 'private', 'var', 'folders', '85', 'abc0000gn', 'T', 'diet-session-77-1768469419'].join('/');
const OPENED = Date.UTC(2026, 0, 15, 9, 30, 20);
const [picture, copy, output] = ['a', 'b', 'c'].map((hex) => hex.repeat(64)) as [string, string, string];
const file = (sha256: string, media_type: string, bytes: number) => ({ path: `files/${sha256}`, sha256, media_type, bytes });

const LINES = [
  { seq: 0, t: 400, kind: 'session.start', version: 53, opened: OPENED, model: 'm', head: [] },
  { seq: 1, t: 500, kind: 'ask', turn: 1, text: `Look in ${HOME}/notes.` },
  { seq: 2, t: 600, kind: 'request', lane: 'trunk', turn: 1, head_sha256: 'f'.repeat(64) },
  { seq: 3, t: 10_600, kind: 'delta', request: 2, text: `I look in ${HOME.slice(0, 9)}` },
  { seq: 4, t: 10_700, kind: 'delta', request: 2, text: `${HOME.slice(9)}/notes.` },
  { seq: 5, t: 10_800, kind: 'response', to_request: 2, text: `I look in ${HOME}/notes.` },
  {
    seq: 6,
    t: 110_800,
    kind: 'tool_call',
    request: 2,
    turn: 1,
    name: 'bash',
    confined: ['/usr/bin/sandbox-exec', '-D', `HOME=${HOME}`, '-D', 'SECRET=/a/place/of/its/own', '--', 'bash', '-c', `ls ${HOME}/notes`],
    stdout: `${KEPT}/browser of 2026-01-15T09:30:13.500Z, built on 2024-01-05T08:00:00Z, pid=4242, saved to ${TEMPORARY}/shot.png`,
    files: [file(picture, 'image/png', 3_000_000), file(output, 'text/plain', 900)],
  },
  { seq: 7, t: 125_800, kind: 'turn.settled', turn: 1, reason: 'final' },
] as unknown as LogLine[];

const made = (before?: readonly string[]) =>
  recordingOf(LINES, {
    title: 'A session',
    folders: { [HOME]: '/work', [KEPT]: '/tmp/session' },
    copies: new Map([[picture, { sha256: copy, bytes: 20_000, media_type: 'image/webp' }]]),
    width: 1200,
    before,
  });

describe('a recording made from the log of a real session', () => {
  const { log, migration, timing, carried } = made();
  const line = (seq: number) => log[seq] as unknown as Record<string, unknown>;

  it('takes out the folders of the machine, also where a stream delivered one in pieces, and leaves every line in its place', () => {
    expect(log.map(({ seq, kind }) => [seq, kind])).toEqual(LINES.map(({ seq, kind }) => [seq, kind]));
    expect(residue(JSON.stringify(log)).filter((left) => !left.startsWith('/tmp/session'))).toEqual([]);
    expect(line(1)['text']).toBe('Look in /work/notes.');
    expect([line(3)['text'], line(4)['text']]).toEqual(['I look in /work', '/notes.']);
    expect(line(5)['text']).toBe('I look in /work/notes.');
    // What the model was sent is named by the digest that it had.
    expect(line(2)['head_sha256']).toBe('f'.repeat(64));
  });

  it('says noon of its day for the time at which it opened, and for a date that a program printed while it ran', () => {
    expect(line(0)['opened']).toBe(Date.UTC(2026, 0, 15, 12));
    expect(line(6)['stdout']).toBe('/tmp/session/browser of 2026-01-15T12:00:00.000Z, built on 2024-01-05T08:00:00Z, pid=1, saved to /tmp/session/shot.png');
  });

  it('keeps the times, and cuts a stretch of more than ten seconds without a line to ten', () => {
    // 10 seconds before the first delta stay. The call's 100 seconds and the 15 after it are cut.
    expect(log.map(({ t }) => t)).toEqual([400, 500, 600, 10_600, 10_700, 10_800, 20_800, 30_800]);
    expect(timing).toBe('measured');
    expect(migration.join(' ')).toContain('The number of such stretches is 2, and together they were 115 seconds long.');
  });

  it('cuts the command line of the sandbox to the command of the call', () => {
    expect(line(6)['confined']).toEqual(['/usr/bin/sandbox-exec', '(4 words are cut here)', '--', 'bash', '-c', 'ls /work/notes']);
  });

  it('names a picture by its smaller copy, and an output that is not published as it was', () => {
    expect(line(6)['files']).toEqual([file(copy, 'image/webp', 20_000), file(output, 'text/plain', 900)]);
    expect(migration.filter((said) => said.startsWith('Its pictures (1) are smaller copies, at most 1200 pixels wide.'))).toHaveLength(1);
    expect(migration.filter((said) => said.startsWith('The log also names outputs that were saved whole as files (1).'))).toHaveLength(1);
  });

  it('says in one line what was scrubbed, and keeps what a person declared about a picture that it still names', () => {
    expect(migration.filter((said) => said.startsWith('Scrubbed:'))).toEqual([
      'Scrubbed: the folders of the run (now /work and /tmp/session), and the ids of its programs, its browser and its background jobs (now counted from 1).',
    ]);
    expect(migration.filter((said) => said.startsWith('Declared-clean:'))).toEqual([]);
    const declared = (sha256: string) => `Declared-clean: ${sha256} by Someone on 2026-12-23`;
    expect(made([declared(copy), declared(picture)]).migration.filter((said) => said.startsWith('Declared-clean:'))).toEqual([declared(copy)]);
  });

  it('is laid out with one line of the file for each line of the log', () => {
    const text = laidOut(made());
    expect(JSON.parse(text)).toEqual({ title: 'A session', migration, carried, timing, log });
    const from = text.split('\n').indexOf('  "log": [');
    expect(text.split('\n').slice(from + 1, -2).map((written) => (JSON.parse(written.replace(/,$/, '')) as { seq: number }).seq)).toEqual(LINES.map(({ seq }) => seq));
  });
});
