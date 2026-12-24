import { act } from 'react';
import { createRoot } from 'react-dom/client';
import type { Root } from 'react-dom/client';
import { afterEach, expect, test } from 'vitest';
import { userEvent } from 'vitest/browser';

import cutOff from '../../../diet/formats/log/fixtures/valid/an-answer-cut-off-inside-a-call.jsonl?raw';
import type { LogLine } from '../drive/log.ts';
import type { Ack, Decision, Prompt } from '../drive/transport.ts';
import { fold } from '../session/fold.ts';
import { ApprovalContext, ApprovalPrompt } from './Approval.tsx';
import { ClockContext } from './surface.tsx';
import { ToolBlock } from './ToolCall.tsx';
import { CONFIRM_AFTER_MS } from './typing.ts';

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
  const waiting: Prompt = { request: 3, id: 'drive-3-0', name: 'bash', arguments: '{"command":"mkdir -p site"}', cwd: '~/projects/my-app' };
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

test('a call that waited runs from the yes on: how long the person took is said while it waits, and never of the call', async () => {
  const log = cutOff.trimEnd().split('\n').map((line) => JSON.parse(line) as LogLine);
  const running = fold(log.slice(0, log.findIndex((line) => line.kind === 'tool_call')));
  const node = running.eras.flatMap((era) => era.nodes).find((node) => node.kind === 'tool')!;
  const waiting: Prompt = { request: 3, id: 'drive-3-0', name: 'bash', arguments: '{"command":"mkdir -p site"}', cwd: '~/projects/my-app' };
  const host = document.createElement('div');
  document.body.append(host);
  root = createRoot(host);
  const at = async (ms: number, prompt: Prompt | undefined) => {
    await act(async () =>
      root!.render(
        <ApprovalContext.Provider value={{ waiting: prompt }}>
          <ClockContext.Provider value={node.startedAt + ms}>
            <ToolBlock node={node} />
          </ClockContext.Provider>
        </ApprovalContext.Provider>,
      ),
    );
    return document.querySelector('.ex-elapsed');
  };
  expect((await at(60_000, waiting))?.textContent).toBe('waiting on you · 1m 00s');
  const runs = await at(62_000, undefined);
  expect(runs?.textContent).toBe('running · 2.0 s');
  expect(runs?.getAttribute('data-level')).toBe('ok');
});

test('the keyboard reaches each answer, and an answer that was not taken can be given again', async () => {
  const waiting: Prompt = { request: 3, id: 'call-1', name: 'write', arguments: '{"path":"a.ts","content":"x"}', cwd: '~/projects/my-app' };
  const given: Decision[] = [];
  const decide = async (_call: string, scope: Decision): Promise<Ack> => {
    given.push(scope);
    return given.length > 1 ? { ok: true } : { ok: false, refused: 'unreachable' };
  };
  const host = document.createElement('div');
  document.body.append(host);
  root = createRoot(host);
  await act(async () => root!.render(<ApprovalPrompt prompt={waiting} decide={decide} />));
  const focused = async () => {
    await userEvent.tab();
    return document.activeElement;
  };
  const [yes, all, no] = [await focused(), await focused(), await focused()];
  expect([yes, all, no].map((button) => button?.textContent)).toEqual(['Yes', 'Yes to everything in this session', 'No']);
  await new Promise((resolve) => setTimeout(resolve, CONFIRM_AFTER_MS));
  await userEvent.keyboard('{Enter}');
  await expect.poll(() => document.querySelector('[role="alert"]')?.textContent).toBe('Not taken: the drive cannot be reached.');
  await new Promise((resolve) => setTimeout(resolve, CONFIRM_AFTER_MS));
  (all as HTMLElement).focus();
  await userEvent.keyboard('{Enter}');
  await expect.poll(() => given).toEqual(['decline', 'session']);
  await expect.poll(() => document.querySelector('[role="alert"]')).toBeNull();
});
