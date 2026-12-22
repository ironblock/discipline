import { act } from 'react';
import { createRoot } from 'react-dom/client';
import type { Root } from 'react-dom/client';
import { afterEach, expect, test } from 'vitest';

import cutOff from '../../../diet/formats/log/fixtures/valid/an-answer-cut-off-inside-a-call.jsonl?raw';
import type { LogLine } from '../drive/log.ts';
import type { Prompt } from '../drive/transport.ts';
import { fold } from '../session/fold.ts';
import { ApprovalContext } from './Approval.tsx';
import { ToolBlock } from './ToolCall.tsx';

let root: Root | undefined;
afterEach(() => {
  act(() => root?.unmount());
  root = undefined;
  document.body.replaceChildren();
});

test('a call that came with no id waits on you in its own row, under the id that the drive gave it', async () => {
  const log = cutOff.trimEnd().split('\n').map((line) => JSON.parse(line) as LogLine);
  const running = fold(log.slice(0, log.findIndex((line) => line.kind === 'tool_call')));
  const calls = running.eras.flatMap((era) => era.nodes).filter((node) => node.kind === 'tool');
  const waiting: Prompt = { request: 3, id: 'drive-3-0', command: 'mkdir -p site', cwd: '~/projects/my-app', reason: 'not_approved', segments: [] };
  const host = document.createElement('div');
  document.body.append(host);
  root = createRoot(host);
  await act(async () =>
    root!.render(
      <ApprovalContext.Provider value={{ waiting }}>
        {calls.map((node) => (
          <ToolBlock key={node.id} node={node} />
        ))}
      </ApprovalContext.Provider>,
    ),
  );
  const rows = [...document.querySelectorAll('[data-tone="tool"]')].map((row) => row.textContent);
  expect(rows).toHaveLength(2);
  expect(rows[0]).toContain('waiting on you');
  expect(rows[1]).toContain('waiting for the call before it');
});
