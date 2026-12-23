import { act } from 'react';
import type { ReactNode } from 'react';
import { createRoot } from 'react-dom/client';
import type { Root } from 'react-dom/client';
import { afterEach, expect, test, vi } from 'vitest';

import { App } from '../App.tsx';
import type { EventSourceLike, Web } from '../drive/http.ts';
import type { LogLine } from '../drive/log.ts';
import { placed } from '../drive/recorded.ts';
import { RECORDINGS } from '../drive/recordings.ts';
import { Block } from './Block.tsx';
import { detailed } from './detailed.tsx';
import { changedByTurn, deedOf } from './plain.ts';
import { Prose } from './Prose.tsx';

vi.mock(import('./Block.tsx'), { spy: true });
vi.mock(import('./plain.ts'), { spy: true });
vi.mock(import('./Prose.tsx'), { spy: true });

/**
 * What the page that drives a session draws again while a model writes. With the details open, each of its blocks is a
 * `Block`, and they are counted here. The plain page has a line for each call, whose words are `deedOf`, and a `Prose` for
 * each text.
 */

let root: Root | undefined;
afterEach(() => {
  act(() => root?.unmount());
  root = undefined;
  document.body.replaceChildren();
});

/** The page, drawn IN one or the other way, on a drive that has said LOG so far, and a way for it to say more. */
async function driving(log: readonly LogLine[], drawnIn: (app: ReactNode) => ReactNode): Promise<(more: readonly LogLine[]) => void> {
  let tell: ((line: LogLine) => void) | undefined;
  const web: Web = {
    EventSource: class implements EventSourceLike {
      readyState = 1;
      onopen: ((event: Event) => void) | null = null;
      onmessage: ((event: MessageEvent<string>) => void) | null = null;
      onerror: ((event: Event) => void) | null = null;
      constructor() {
        tell = (line) => this.onmessage?.(new MessageEvent('message', { data: JSON.stringify(line), lastEventId: `1790000000000-${line.seq}` }));
      }
      addEventListener(): void {}
      close(): void {}
    },
    fetch: async () => new Response('{}'),
  };
  const host = document.createElement('div');
  document.body.append(host);
  root = createRoot(host);
  act(() => root!.render(drawnIn(<App drive web={web} />)));
  const say = (more: readonly LogLine[]) => more.forEach((line) => tell!(line));
  say(log);
  return say;
}

/** The blocks drawn since the last time that this was asked, by the ids of their nodes. */
function drawn(): string[] {
  const ids = vi.mocked(Block).mock.calls.map(([{ id }]) => id ?? '');
  vi.mocked(Block).mockClear();
  return [...new Set(ids)];
}

/** A long recording, up to a piece of a late answer on the trunk that comes between two others, and that piece. */
function midAnswer() {
  const log = placed(RECORDINGS['voxel-stress']);
  const trunk = new Set(log.flatMap((line) => (line.kind === 'request' && line.lane === 'trunk' ? [line.seq] : [])));
  const at = log.findLastIndex((line, i) => line.kind === 'delta' && trunk.has(line.request) && [log[i - 1]!, log[i + 1]!].every((beside) => beside.kind === 'delta' && beside.request === line.request));
  return { before: log.slice(0, at), piece: log[at] as Extract<LogLine, { kind: 'delta' }> };
}
const block = (id: number) => document.getElementById(String(id))?.textContent;

test('while a model writes, the page draws the blocks that it writes again, and none that has finished', async () => {
  const { before, piece } = midAnswer();
  const { request, seq, t } = piece;
  const say = await driving(before, detailed);
  await expect.poll(() => block(request), { timeout: 10_000 }).toBeTruthy();
  await expect.poll(() => document.querySelectorAll('.ex-block').length).toBeGreaterThan(80);
  await new Promise((resolve) => setTimeout(resolve, 1_000));

  drawn();
  say([{ kind: 'delta', seq, t, request, text: 'and one more word' } as LogLine]);
  await expect.poll(() => block(request)).toContain('and one more word');
  expect(drawn()).toEqual([String(request)]);
  // The page's clock goes on, and only what has not finished counts with it.
  await new Promise((resolve) => setTimeout(resolve, 700));
  expect(drawn()).toEqual([String(request)]);

  // A call begins, which is a block of its own, and then it is written on.
  say([{ kind: 'delta', seq: seq + 1, t, request, tool_call: { index: 0, id: 'late', name: 'bash', arguments: '{"command":' } } as LogLine]);
  await expect.poll(() => block(seq + 1)).toBeTruthy();
  await new Promise((resolve) => setTimeout(resolve, 300));
  drawn();
  say([{ kind: 'delta', seq: seq + 2, t, request, tool_call: { index: 0, arguments: '"ls"}' } } as LogLine]);
  await expect.poll(() => block(seq + 1)).toContain('$ ls');
  expect(drawn()).toEqual([String(request), String(seq + 1)]);
  // What only the plain page shows is not worked out here, on any line of the log.
  expect(changedByTurn).not.toHaveBeenCalled();
});

test('nor does the plain page draw anything again but what the model writes, and nor does its clock', async () => {
  const { before, piece } = midAnswer();
  const { request, seq, t } = piece;
  const say = await driving(before, (app) => app);
  await expect.poll(() => document.querySelectorAll('.ex-did').length, { timeout: 10_000 }).toBeGreaterThan(20);
  await expect.poll(() => block(request)).toBeTruthy();
  await new Promise((resolve) => setTimeout(resolve, 1_000));

  /** What was drawn since the last time: the calls by their ids, and the texts. */
  const again = () => {
    const calls = vi.mocked(deedOf).mock.calls.map(([{ id }]) => id);
    const texts = vi.mocked(Prose).mock.calls.map(([{ text }]) => text);
    vi.mocked(deedOf).mockClear();
    vi.mocked(Prose).mockClear();
    return { calls: [...new Set(calls)], texts: [...new Set(texts)] };
  };
  again();
  say([{ kind: 'delta', seq, t, request, text: 'and one more word' } as LogLine]);
  await expect.poll(() => block(request)).toContain('and one more word');
  const first = again();
  expect(first.calls).toEqual([]);
  expect(first.texts).toHaveLength(1);
  expect(first.texts[0]).toContain('and one more word');
  // The clock of the plain page goes on once a second.
  await new Promise((resolve) => setTimeout(resolve, 2_200));
  const later = again();
  expect(later.calls).toEqual([]);
  expect(later.texts.filter((text) => !text.includes('and one more word'))).toEqual([]);
});
