import { act } from 'react';
import { createRoot } from 'react-dom/client';
import type { Root } from 'react-dom/client';
import { afterEach, expect, test, vi } from 'vitest';

import { App } from '../App.tsx';
import type { EventSourceLike, Web } from '../drive/http.ts';
import type { LogLine } from '../drive/log.ts';
import { placed } from '../drive/recorded.ts';
import { RECORDINGS } from '../drive/recordings.ts';
import { Block } from './Block.tsx';

vi.mock(import('./Block.tsx'), { spy: true });

/** What the page that drives a session draws again while a model writes. Each of its blocks is a `Block`, and they are counted here. */

let root: Root | undefined;
afterEach(() => {
  act(() => root?.unmount());
  root = undefined;
  document.body.replaceChildren();
});

/** The page on a drive that has said LOG so far, and a way for it to say more. */
async function driving(log: readonly LogLine[]): Promise<(more: readonly LogLine[]) => void> {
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
  act(() => root!.render(<App drive web={web} />));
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

test('while a model writes, the page draws the blocks that it writes again, and none that has finished', async () => {
  const log = placed(RECORDINGS['voxel-stress']);
  // A piece of a late answer on the trunk, which comes between two others.
  const trunk = new Set(log.flatMap((line) => (line.kind === 'request' && line.lane === 'trunk' ? [line.seq] : [])));
  const at = log.findLastIndex((line, i) => line.kind === 'delta' && trunk.has(line.request) && [log[i - 1]!, log[i + 1]!].every((beside) => beside.kind === 'delta' && beside.request === line.request));
  const { request, seq, t } = log[at] as Extract<LogLine, { kind: 'delta' }>;
  const block = (id: number) => document.getElementById(String(id))?.textContent;
  const say = await driving(log.slice(0, at));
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
});
