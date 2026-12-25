import { describe, expect, it } from 'vitest';

import { fold } from '../session/fold.ts';
import type { Folded, ToolNode } from '../session/fold.ts';
import { APPROVAL, T1_CWD } from './approval.ts';
import { CannedTransport } from './canned.ts';
import type { LogLine } from './log.ts';
import type { Prompt } from './transport.ts';

/**
 * The canned drive holding a call on the operator (#389), as `serve` does
 * (#298 point 8): the rest of the turn waits on the answer; a yes plays it
 * on, the call carrying the decision (log v4's `approval`, #388), and a yes to
 * everything answers for the calls that come; a decline refuses the call; a
 * cancel cuts it off. And the replay of what it logged draws the decision from
 * the log alone.
 */
async function asked() {
  const transport = new CannedTransport(APPROVAL, { speed: 1_000_000 });
  const lines: LogLine[] = [];
  const prompts: (Prompt | undefined)[] = [];
  transport.subscribe((line) => lines.push(line));
  transport.watchPrompt((prompt) => prompts.push(prompt));
  await transport.dispatch({ kind: 'ask', text: 'Install the dependencies, and let the dev server use port 5187.' });
  await new Promise((resolve) => setTimeout(resolve, 50));
  return { transport, lines, prompts };
}

const settle = () => new Promise((resolve) => setTimeout(resolve, 50));
const calls = (lines: readonly LogLine[]) => lines.filter((l): l is Extract<LogLine, { kind: 'tool_call' }> => l.kind === 'tool_call');
const tools = (lines: readonly LogLine[]) => fold(lines).eras.flatMap((era) => era.nodes).filter((n): n is Folded<ToolNode> => n.kind === 'tool');

describe('a call waiting on the operator, canned (#389)', () => {
  it('holds the turn on the prompt: the call is drawn running, nothing after it is logged, and the session is busy', async () => {
    const { transport, lines, prompts } = await asked();
    expect(prompts.at(-1)).toMatchObject({ id: 't/1', name: 'bash', arguments: '{"command":"npm install"}', cwd: T1_CWD });
    expect(prompts.at(-1)?.request).toBe(lines.find((l) => l.kind === 'request')?.seq);
    expect(calls(lines)).toEqual([]);
    expect(lines.at(-1)?.kind).toBe('response');
    expect(tools(lines)[0]).toMatchObject({ running: true, call: { id: 't/1' } });
    await expect(transport.dispatch({ kind: 'ask', text: 'again' })).resolves.toEqual({ ok: false, refused: 'busy' });
    transport.close();
  });

  it('plays on with a yes: the call ran under it, decided when the answer came, and the next one asks again', async () => {
    const { transport, lines, prompts } = await asked();
    await expect(transport.dispatch({ kind: 'approve', call: 't/1', scope: 'once' })).resolves.toEqual({ ok: true });
    await settle();
    expect(prompts.at(-1)).toMatchObject({ id: 't/2', name: 'edit', cwd: T1_CWD });
    const [ran] = calls(lines);
    expect(ran).toMatchObject({ id: 't/1', outcome: 'ran', argv: ['sh', '-c', 'npm install'], cwd: T1_CWD, approval: { scope: 'once' } });
    expect(ran?.approval).not.toHaveProperty('why');
    expect(ran?.approval?.decided_at).toBeGreaterThanOrEqual(lines.find((l) => l.kind === 'response')?.t ?? Infinity);
    expect(ran?.approval?.decided_at).toBeLessThanOrEqual(ran?.t ?? -1);
    await transport.dispatch({ kind: 'approve', call: 't/2', scope: 'decline' });
    await settle();
    transport.close();
    const refused = calls(lines).at(-1);
    expect(refused).toMatchObject({ id: 't/2', name: 'edit', outcome: 'refused', reason: 'declined' });
    for (const key of ['argv', 'isolation', 'approval']) expect(refused).not.toHaveProperty(key);
    expect(lines.at(-1)).toMatchObject({ kind: 'turn.settled', reason: 'final' });
    expect(lines.every((l, i) => l.seq === i)).toBe(true);
  });

  it('asks nothing more after a yes to everything: each call after it has that one yes', async () => {
    const { transport, lines, prompts } = await asked();
    await expect(transport.dispatch({ kind: 'approve', call: 't/1', scope: 'session' })).resolves.toEqual({ ok: true });
    await settle();
    transport.close();
    expect(prompts.map((prompt) => prompt?.id)).toEqual([undefined, 't/1', undefined]);
    const [first, second] = calls(lines);
    expect(first).toMatchObject({ outcome: 'ran', approval: { scope: 'session' } });
    expect(second).toMatchObject({ id: 't/2', outcome: 'ran', approval: first!.approval! });
    expect(lines.at(-1)).toMatchObject({ kind: 'turn.settled', reason: 'final' });
  });

  it('refuses the call when declined, and plays the script’s way on instead', async () => {
    const { transport, lines, prompts } = await asked();
    await expect(transport.dispatch({ kind: 'approve', call: 't/1', scope: 'decline' })).resolves.toEqual({ ok: true });
    expect(prompts.at(-1)).toBeUndefined();
    await settle();
    transport.close();
    expect(calls(lines)).toEqual([expect.objectContaining({ id: 't/1', outcome: 'refused', reason: 'declined', argv: ['sh', '-c', 'npm install'], cwd: T1_CWD })]);
    expect(calls(lines)[0]).not.toHaveProperty('approval');
    expect(lines.filter((l) => l.kind === 'response').at(-1)).toMatchObject({ text: expect.stringContaining('will not install') });
    expect(lines.at(-1)).toMatchObject({ kind: 'turn.settled', reason: 'final' });
  });

  it('turns away an answer when nothing waits, or one naming another call', async () => {
    const { transport } = await asked();
    await expect(transport.dispatch({ kind: 'approve', call: 't/9', scope: 'once' })).resolves.toEqual({ ok: false, refused: 'stale' });
    await transport.dispatch({ kind: 'approve', call: 't/1', scope: 'once' });
    await expect(transport.dispatch({ kind: 'approve', call: 't/1', scope: 'once' })).resolves.toEqual({ ok: false, refused: 'nothing-waiting' });
    transport.close();
  });

  it('cuts the waiting call off on a cancel: cancelled, with no decision, and the prompt gone', async () => {
    const { transport, lines, prompts } = await asked();
    await expect(transport.dispatch({ kind: 'cancel' })).resolves.toEqual({ ok: true });
    expect(prompts.at(-1)).toBeUndefined();
    await settle();
    transport.close();
    expect(calls(lines)).toEqual([expect.objectContaining({ id: 't/1', outcome: 'cancelled' })]);
    expect(calls(lines)[0]).not.toHaveProperty('approval');
    expect(lines.at(-1)).toMatchObject({ kind: 'turn.settled', reason: 'cancelled' });
  });

  it('replays the decision from the log alone: the scope, where it ran, the time to decide, and what the call took after it', async () => {
    const { transport, lines } = await asked();
    await new Promise((resolve) => setTimeout(resolve, 5));
    await transport.dispatch({ kind: 'approve', call: 't/1', scope: 'session' });
    await settle();
    transport.close();
    const [ran, changed] = tools(lines);
    expect(ran).toMatchObject({ outcome: 'ran', cwd: T1_CWD, approval: { scope: 'session' } });
    expect((ran?.approval?.decided_at ?? 0) - (ran?.startedAt ?? 0)).toBeGreaterThan(0);
    expect(ran?.ms).toBe((ran?.endedAt ?? 0) - (ran?.approval?.decided_at ?? 0));
    expect(changed?.ms).toBe((changed?.endedAt ?? 0) - (changed?.startedAt ?? 0));
    expect(changed).toMatchObject({ tool: 'edit', outcome: 'ran', approval: { scope: 'session' } });
  });
});
