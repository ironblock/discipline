import { describe, expect, it } from 'vitest';

import { gaugeOf, gaugeSaid } from './gauge.ts';

type Era = { nodes: unknown[]; meditation?: unknown };
const session = (table: Record<string, string> | undefined, ...eras: Era[]) => ({ levers: table ? { table } : {}, eras: eras.map((era, index) => ({ index, system: {}, ...era })) }) as never;
const answered = (prompt: number, cached = 0) => ({ kind: 'assistant', timings: { prompt_n: prompt, cache_n: cached, prompt_ms: 1, predicted_n: 5, predicted_ms: 1 } });
const LIMITS = { step_and_output_limits: 'max_steps:4:regimen:output_cap:512:regimen:clamped:37615:declared' };

describe('how full the context is', () => {
  it('is what the last answered trunk request held: its fresh and its cached prompt, or a hosted server’s prompt_tokens', () => {
    expect(gaugeOf(session(LIMITS, { nodes: [answered(100, 50), answered(200, 1000), { kind: 'assistant' }] }))?.used).toBe(1200);
    expect(gaugeOf(session(LIMITS, { nodes: [{ kind: 'assistant', usage: { prompt_tokens: 777, completion_tokens: 3 } }] }))?.used).toBe(777);
    expect(gaugeOf(session(LIMITS, { nodes: [{ kind: 'user' }] }))).toBeUndefined();
  });

  it('leaves out a request the model no longer has in its context', () => {
    const gone = { ...answered(9000), outOfContext: 'failed' };
    expect(gaugeOf(session(LIMITS, { nodes: [answered(100), gone] }))?.used).toBe(100);
  });

  it('reads the window the start line says is in force, else the one a meditation fired against', () => {
    expect(gaugeOf(session(LIMITS, { nodes: [answered(10)] }))?.window).toBe(37615);
    expect(gaugeOf(session({ context_window: '50000:in_force:37615:registry;registry:37615:clamped' }, { nodes: [answered(10)] }))?.window).toBe(37615);
    const fired = { size: { promptTokens: 30000, window: 32768 } };
    expect(gaugeOf(session({}, { nodes: [answered(10)], meditation: fired }))?.window).toBe(32768);
    expect(gaugeOf(session(undefined, { nodes: [answered(10)] }))?.window).toBeUndefined();
  });

  it('puts the rebuild where the log says what a meditation keeps free, and nowhere else', () => {
    const fired = { size: { promptTokens: 30000, window: 37615, reserve: 33615 } };
    expect(gaugeOf(session(LIMITS, { nodes: [answered(10)], meditation: fired }))?.rebuildAt).toBe(4000);
    expect(gaugeOf(session(LIMITS, { nodes: [answered(10)] }))?.rebuildAt).toBeUndefined();
  });

  it('reads the window of the model the operator changed to, and what is kept free of that one alone (#1182)', () => {
    const changed = (...eras: Era[]) => ({ ...(session(LIMITS, ...eras) as object), window: 16_384 }) as never;
    const fired = (window: number) => ({ size: { promptTokens: 9000, window, reserve: 4000 } });
    expect(gaugeOf(changed({ nodes: [answered(10)], meditation: fired(37_615) }))).toEqual({ used: 10, from: 'request', window: 16_384 });
    expect(gaugeOf(changed({ nodes: [answered(10)], meditation: fired(16_384) }))?.rebuildAt).toBe(12_384);
  });

  it('shows the size a meditation rebuilt the context to, until a request has used it', () => {
    const rebuilt = { prefixAfter: 900 };
    expect(gaugeOf(session(LIMITS, { nodes: [answered(30000)] }, { nodes: [], meditation: rebuilt }))).toMatchObject({ used: 900, from: 'rebuilt' });
    expect(gaugeOf(session(LIMITS, { nodes: [answered(30000)] }, { nodes: [answered(950)], meditation: rebuilt }))).toMatchObject({ used: 950, from: 'request' });
  });

  it('says what it counts in one sentence, with the window and the rebuild only when it has them', () => {
    expect(gaugeSaid({ used: 31204, from: 'request', window: 37615, rebuildAt: 4000 })).toBe('The last request held 31,204 tokens of the 37,615 the model can take. The context is rebuilt before a request would hold more than 4,000.');
    expect(gaugeSaid({ used: 900, from: 'request' })).toBe('The last request held 900 tokens. This session does not name the model’s window.');
    expect(gaugeSaid({ used: 900, from: 'rebuilt', window: 37615 })).toBe('The context was just rebuilt to 900 tokens of the 37,615 the model can take.');
  });

  it('says who gave the window, and what the server offers beside the default', () => {
    const table = (by: string, context_window?: string) => ({ step_and_output_limits: `max_steps:4:regimen:clamped:131072:${by}`, ...(context_window !== undefined ? { context_window } : {}) });
    const said = (levers: Record<string, string>) => gaugeSaid(gaugeOf(session(levers, { nodes: [answered(10)] }))!).replace('The last request held 10 tokens', '');
    expect(said(table('reported'))).toBe(' of the 131,072 the model can take.');
    expect(said(table('default', 'none:in_force:131072:default;reported:262144'))).toBe(' of 131,072, the default. The server offers 262,144.');
    expect(said(table('assumed', 'none:in_force:131072:assumed;served:none'))).toBe(' of an assumed 131,072. The server does not say how much the model can take.');
    expect(said(table('resumed', 'none:in_force:131072:resumed;reported:262144'))).toBe(' of the 131,072 that the earlier session had.');
    for (const by of ['flag', 'regimen']) expect(said(table(by, `131072:in_force:131072:${by};reported:262144`))).toBe(' of the 131,072 that this session was given.');
    // After a change of model the log says who gave the window, and not what the server offers.
    const changed = { ...(session(LIMITS, { nodes: [answered(10)] }) as object), window: 131_072, windowBy: 'default' } as never;
    expect(gaugeSaid(gaugeOf(changed)!)).toBe('The last request held 10 tokens of 131,072, the default. The server offers more.');
  });
});
