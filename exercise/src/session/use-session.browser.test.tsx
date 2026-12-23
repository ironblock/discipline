import { act } from 'react';
import { createRoot } from 'react-dom/client';
import type { Root } from 'react-dom/client';
import { afterEach, expect, test } from 'vitest';

import { HttpTransport } from '../drive/http.ts';
import type { EventSourceLike } from '../drive/http.ts';
import type { LogLine } from '../drive/log.ts';
import rehearsal from '../drive/served/rehearsal-turns-1-4.log?raw';
import type { DriveTransport } from '../drive/transport.ts';
import { fold } from './fold.ts';
import type { Session } from './fold.ts';
import { useSession } from './useSession.ts';

let root: Root | undefined;
afterEach(() => {
  act(() => root?.unmount());
  root = undefined;
});

/** A long session's log as its page meets it when it is loaded again: the whole of it at once, then its tail. */
const PIECES = 200_000;
const LOG = [
  { kind: 'session.start', seq: 0, t: 0, version: 53, opened: 1, model: 'my-model', head: [] },
  { kind: 'ask', seq: 1, t: 1, turn: 1, text: 'Write a long answer.' },
  { kind: 'request', seq: 2, t: 2, turn: 1, lane: 'trunk' },
  ...Array.from({ length: PIECES }, (_, i) => ({ kind: 'delta', seq: i + 3, t: i + 3, request: 2, text: 'word ' })),
] as unknown as readonly LogLine[];

test('a long log that comes at once is drawn at once, and so is what comes after it', async () => {
  let tell: ((line: LogLine) => void) | undefined;
  const transport: DriveTransport = {
    subscribe: (listener) => {
      tell = listener;
      for (const line of LOG) listener(line);
      return () => {};
    },
    dispatch: async () => ({ ok: true }),
  };
  let session: Session | undefined;
  const Shown = () => ((session = useSession(transport)), null);
  root = createRoot(document.createElement('div'));
  act(() => root!.render(<Shown />));
  await expect.poll(() => session?.events, { timeout: 5_000 }).toBe(LOG.length);
  expect(session?.eras[0]?.nodes.at(-1)).toMatchObject({ kind: 'assistant', text: 'word '.repeat(PIECES) });
  tell!({ kind: 'delta', seq: LOG.length, t: LOG.length, request: 2, text: 'end' } as unknown as LogLine);
  await expect.poll(() => session?.events, { timeout: 5_000 }).toBe(LOG.length + 1);
});

/** A stream of `serve`'s lines, by hand. */
class Stream implements EventSourceLike {
  readyState = 1;
  onopen: ((event: Event) => void) | null = null;
  onmessage: ((event: MessageEvent<string>) => void) | null = null;
  onerror: ((event: Event) => void) | null = null;
  constructor(readonly url: string) {}
  addEventListener(): void {}
  send(lines: readonly LogLine[], opened: number): void {
    for (const line of lines) this.onmessage?.(new MessageEvent('message', { data: JSON.stringify(line), lastEventId: `${opened}-${line.seq}` }));
  }
  breakOff(): void {
    this.readyState = 2;
    this.onerror?.(new Event('error'));
  }
  close(): void {
    this.readyState = 2;
  }
}

test('a stream that breaks off in an answer and comes again, and a drive that starts over, leave what their lines fold into', async () => {
  const log = rehearsal.trimEnd().split('\n').map((line) => JSON.parse(line) as LogLine);
  // What a drive that starts over writes: another session, line for line like the first but for what was asked.
  const other = log.map((line) => (line.kind === 'session.start' ? { ...line, opened: line.opened + 1 } : line.kind === 'ask' ? { ...line, text: 'Another question.' } : line));
  const streams: Stream[] = [];
  let answer = 200;
  const transport = new HttpTransport('', {
    EventSource: class extends Stream {
      constructor(url: string) {
        super(url);
        streams.push(this);
      }
    },
    fetch: async () => new Response(null, { status: answer }),
  });
  let session: Session | undefined;
  const Shown = () => ((session = useSession(transport)), null);
  root = createRoot(document.createElement('div'));
  act(() => root!.render(<Shown />));
  /** The lines of OF from FROM to TO come on the latest stream, and the page then holds what all of them fold into. */
  const come = async (of: readonly LogLine[], from: number, to: number) => {
    streams.at(-1)!.send(of.slice(from, to), fold(of.slice(0, 1)).opened);
    await expect.poll(() => session?.events, { timeout: 5_000 }).toBe(to);
    expect(session).toStrictEqual(fold(of.slice(0, to)));
  };

  // The page is loaded while the fourth answer is written, and its pieces come one at a time, and some together.
  await come(log, 0, 1250);
  await come(log, 1250, 1251);
  await come(log, 1251, 1252);
  await come(log, 1252, 1280);
  // The stream breaks off, and the next one begins with lines that the page has.
  streams.at(-1)!.breakOff();
  await expect.poll(() => streams.length).toBe(2);
  await come(log, 1275, 1290);
  await come(log, 1290, 1291);
  // The drive starts over, and the page comes to it in an answer too.
  answer = 410;
  streams.at(-1)!.breakOff();
  await expect.poll(() => streams.length).toBe(3);
  await come(other, 0, 1300);
  await come(other, 1300, 1301);
  await come(other, 1301, other.length);
});
