import { describe, expect, it, vi } from 'vitest';

import type { EventSourceLike, Web } from './http.ts';
import { HttpTransport } from './http.ts';
import type { LogLine } from './log.ts';
import { png } from './png.ts';

/**
 * `HttpTransport` against a stand-in for `serve.rs`: an EventSource the test
 * drives by hand, and a fetch that answers what the test says. The contract
 * is serve.rs's (#128); finding 17 (#117) is what a closed stream does.
 */
const OPENED = 1_790_000_000_000;

class FakeSource implements EventSourceLike {
  readyState = 0;
  onopen: ((event: Event) => void) | null = null;
  onmessage: ((event: MessageEvent<string>) => void) | null = null;
  onerror: ((event: Event) => void) | null = null;
  readonly named = new Map<string, ((event: MessageEvent<string>) => void)[]>();
  closed = false;
  constructor(readonly url: string) {}
  addEventListener(type: string, listener: (event: MessageEvent<string>) => void): void {
    this.named.set(type, [...(this.named.get(type) ?? []), listener]);
  }
  /** A named event (`waiting`, `answered`): no `id:`, as serve sends them (#389). */
  emit(type: string, data: Record<string, unknown>): void {
    for (const listener of this.named.get(type) ?? []) listener(new MessageEvent(type, { data: JSON.stringify(data) }));
  }
  /** A line serve leaves out of the stream, declared (a shadow while the shadows are hidden): `skipped`, with its `id:`. */
  skip(seq: number, opened = OPENED): void {
    for (const listener of this.named.get('skipped') ?? []) listener(new MessageEvent('skipped', { data: JSON.stringify({ seq }), lastEventId: `${opened}-${String(seq)}` }));
  }
  open(): void {
    this.readyState = 1;
    this.onopen?.(new Event('open'));
  }
  send(line: Record<string, unknown>, opened = OPENED): void {
    this.onmessage?.(new MessageEvent('message', { data: JSON.stringify(line), lastEventId: `${opened}-${String(line['seq'])}` }));
  }
  /** The browser still retrying (0) or given up (2). */
  fail(state: 0 | 2): void {
    this.readyState = state;
    this.onerror?.(new Event('error'));
  }
  close(): void {
    this.closed = true;
    this.readyState = 2;
  }
}

/** What a probe of `/events` is answered with: a status, or no answer at all -- a refused connection, a network asleep. */
type EventsAnswer = number | 'unreachable';

function stand(answers: { readonly events?: EventsAnswer | (() => EventsAnswer); readonly commands?: (body: Record<string, unknown>) => Response } = {}) {
  const sources: FakeSource[] = [];
  const fetched: { url: string; init?: RequestInit }[] = [];
  const web: Web = {
    EventSource: class extends FakeSource {
      constructor(url: string) {
        super(url);
        sources.push(this);
      }
    },
    fetch: async (url, init) => {
      fetched.push({ url, ...(init ? { init } : {}) });
      if (url.startsWith('events')) {
        const answer = typeof answers.events === 'function' ? answers.events() : (answers.events ?? 200);
        if (answer === 'unreachable') throw new TypeError('Failed to fetch');
        return new Response(null, { status: answer });
      }
      const body = JSON.parse(String(init?.body ?? '{}')) as Record<string, unknown>;
      return answers.commands ? answers.commands(body) : new Response('{}', { status: 200 });
    },
  };
  const transport = new HttpTransport('', web);
  const lines: LogLine[] = [];
  const links: string[] = [];
  transport.watchLink((link, why) => links.push(why ? `${link}: ${why}` : link));
  transport.subscribe((line) => lines.push(line));
  return { transport, sources, fetched, lines, links, last: () => sources.at(-1)! };
}

const start = { seq: 0, t: 0, kind: 'session.start', version: 0, opened: OPENED, model: 'm', head: [{ role: 'system', content: 's' }] };
const ask = (seq: number, turn = 1) => ({ seq, t: seq, kind: 'ask', turn, text: 'hi' });
const settle = async () => new Promise((resolve) => setTimeout(resolve, 0));

describe('HttpTransport: the log, served', () => {
  it('reads the log from 0, in order, and is live once the stream opens', () => {
    const { sources, lines, links, last } = stand();
    expect(sources.map((s) => s.url)).toEqual(['events?from=0']);
    expect(links).toEqual(['reconnecting']);
    last().open();
    last().send(start);
    last().send(ask(1));
    expect(lines.map((l) => l.seq)).toEqual([0, 1]);
    expect(links.at(-1)).toBe('live');
  });

  it('keeps the log gapless: an overlap is dropped, and so is a line past a gap', () => {
    const { lines, last } = stand();
    last().send(start);
    last().send(start);
    last().send(ask(3));
    last().send(ask(1));
    expect(lines.map((l) => l.seq)).toEqual([0, 1]);
  });

  it('reads past a line serve declares it left out, and still drops a line past a gap nothing declared', () => {
    const { lines, last } = stand();
    last().send(start);
    last().send(ask(1));
    last().skip(2);
    last().send(ask(3));
    last().send(ask(5));
    expect(lines.map((l) => l.seq)).toEqual([0, 1, 3]);
  });

  it('lets an ended session’s stream go: serve exits after `end`, and that close is the end, not a dropped link', async () => {
    for (const state of [0, 2] as const) {
      const { sources, fetched, links, last } = stand();
      last().open();
      last().send(start);
      last().send({ seq: 1, t: 1, kind: 'settlement', from: 'awaiting', to: 'ended' });
      last().fail(state);
      await settle();
      expect(links.at(-1)).toBe('live');
      expect(last().closed).toBe(true);
      expect(sources).toHaveLength(1);
      expect(fetched).toEqual([]);
    }
  });

  it('says it is reconnecting while the browser retries a dropped stream, and makes no new one', () => {
    const { sources, links, last } = stand();
    last().open();
    last().fail(0);
    expect(links.at(-1)).toBe('reconnecting');
    expect(sources).toHaveLength(1);
  });
});

describe('HttpTransport: a closed stream (finding 17)', () => {
  it('asks, once, what the resume is answered with -- and shows a refusal to the author, why and all', async () => {
    const { sources, fetched, links, last } = stand({ events: 403 });
    last().open();
    last().send(start);
    last().fail(2);
    await settle();
    expect(fetched).toHaveLength(1);
    expect(fetched[0]?.url).toBe('events?from=1');
    expect(fetched[0]?.init?.headers).toEqual({ 'Last-Event-ID': `${OPENED}-0` });
    expect(links.at(-1)).toMatch(/^lost: .*--allow-origin.*\(403\)$/);
    // Not retried blind.
    expect(sources).toHaveLength(1);
  });

  it('keeps one stream when subscribed again while a probe is out, and does not hear the one it let go', async () => {
    const { transport, sources, lines, last } = stand({ events: 200 });
    last().open();
    last().send(start);
    last().fail(2);
    // The probe is out: a remount subscribes, and connects.
    transport.subscribe(() => undefined);
    await settle();
    expect(sources).toHaveLength(2);
    sources[0]?.send(ask(1));
    expect(lines).toHaveLength(1);
    last().send(ask(1));
    expect(lines).toHaveLength(2);
  });

  it('rebuilds on 410 -- another process, a new session -- from its first line', async () => {
    const { sources, lines, last } = stand({ events: 410 });
    last().send(start);
    last().send(ask(1));
    last().fail(2);
    await settle();
    expect(sources.map((s) => s.url)).toEqual(['events?from=0', 'events?from=0']);
    last().send({ ...start, opened: OPENED + 5 }, OPENED + 5);
    expect(lines.map((l) => l.seq)).toEqual([0, 1, 0]);
  });

  it('shows an unreachable drive, and each other status, as lost', async () => {
    const { links, last } = stand({ events: 503 });
    last().fail(2);
    await settle();
    expect(links.at(-1)).toMatch(/^lost: .*\(503\)$/);
  });

  it('resumes when the resume is answered 200, and calls it lost after three that will not stay open', async () => {
    const { sources, links } = stand({ events: 200 });
    for (let i = 0; i < 4; i += 1) {
      sources.at(-1)!.fail(2);
      await settle();
    }
    expect(sources).toHaveLength(4);
    expect(links.at(-1)).toBe('lost: the drive answers, but its stream keeps closing');
  });

  // The app audit, finding 4: a lost link is never lost for good.
  it('asks again after a probe found the drive unreachable, and is live once it answers', async () => {
    vi.useFakeTimers();
    try {
      const answers: EventsAnswer[] = ['unreachable'];
      const { sources, links, last } = stand({ events: () => answers.shift() ?? 200 });
      last().open();
      last().send(start);
      last().fail(2);
      await vi.advanceTimersByTimeAsync(0);
      expect(links.at(-1)).toMatch(/^lost: /);
      await vi.advanceTimersByTimeAsync(30_000);
      expect(sources).toHaveLength(2);
      last().open();
      expect(links.at(-1)).toBe('live');
    } finally {
      vi.useRealTimers();
    }
  });

  it('reconnects at once when asked to, after a lost link', async () => {
    const answers: EventsAnswer[] = ['unreachable'];
    const { transport, sources, links, last } = stand({ events: () => answers.shift() ?? 200 });
    last().open();
    last().send(start);
    last().fail(2);
    await settle();
    expect(links.at(-1)).toMatch(/^lost: /);
    transport.reconnect();
    await settle();
    expect(sources).toHaveLength(2);
    last().open();
    expect(links.at(-1)).toBe('live');
  });

  it('says why, while the browser keeps retrying a stream the drive does not answer', async () => {
    vi.useFakeTimers();
    try {
      const { sources, links, last } = stand({ events: 'unreachable' });
      last().open();
      last().send(start);
      last().fail(0);
      expect(links.at(-1)).toBe('reconnecting');
      await vi.advanceTimersByTimeAsync(30_000);
      expect(links.at(-1)).toMatch(/^reconnecting: /);
      // The browser's own retry is let be: no stream of the transport's own.
      expect(sources).toHaveLength(1);
    } finally {
      vi.useRealTimers();
    }
  });

  it('starts over when an id names another session: a restart a fresh resume could not name', () => {
    const { sources, lines, last } = stand();
    last().send(start);
    last().send(ask(1));
    last().send(ask(2), OPENED + 5);
    expect(sources.map((s) => s.url)).toEqual(['events?from=0', 'events?from=0']);
    expect(lines.map((l) => l.seq)).toEqual([0, 1]);
  });
});

describe('HttpTransport: commands', () => {
  it('posts an ask as serve.rs takes it', async () => {
    const posted: Record<string, unknown>[] = [];
    const { transport } = stand({ commands: (body) => (posted.push(body), new Response('{"seq":1,"turn":1}', { status: 200 })) });
    await expect(transport.dispatch({ kind: 'ask', text: 'hi' })).resolves.toEqual({ ok: true, answer: { seq: 1, turn: 1 } });
    expect(posted).toEqual([{ kind: 'ask', text: 'hi' }]);
  });

  it('carries a refusal by its tag', async () => {
    const { transport } = stand({ commands: () => new Response('{"refused":"in-flight"}', { status: 409 }) });
    await expect(transport.dispatch({ kind: 'ask', text: 'hi' })).resolves.toEqual({ ok: false, refused: 'in-flight' });
  });

  it('stops the latest turn asked; with none, refuses without posting', async () => {
    const posted: Record<string, unknown>[] = [];
    const { transport, last } = stand({ commands: (body) => (posted.push(body), new Response('{}', { status: 200 })) });
    await expect(transport.dispatch({ kind: 'cancel' })).resolves.toEqual({ ok: false, refused: 'nothing-in-flight' });
    last().send(start);
    last().send(ask(1, 1));
    last().send(ask(2, 2));
    await transport.dispatch({ kind: 'cancel' });
    expect(posted).toEqual([{ kind: 'cancel', turn: 2 }]);
  });

  it('declares a meditation with the phase picked, and without one when none was (log v7, #563)', async () => {
    const posted: Record<string, unknown>[] = [];
    const { transport } = stand({ commands: (body) => (posted.push(body), new Response('{}', { status: 200 })) });
    await transport.dispatch({ kind: 'meditation', to: 'build' });
    await transport.dispatch({ kind: 'meditation' });
    expect(posted).toEqual([{ kind: 'declare-meditation', phase: 'build' }, { kind: 'declare-meditation' }]);
  });

  it('posts a move to the background as serve takes it (#614), and reads its refusal', async () => {
    const posted: Record<string, unknown>[] = [];
    const { transport } = stand({ commands: (body) => (posted.push(body), new Response('{"refused":"nothing-running"}', { status: 409 })) });
    await expect(transport.dispatch({ kind: 'background' })).resolves.toEqual({ ok: false, refused: 'nothing-running' });
    expect(posted).toEqual([{ kind: 'background' }]);
  });

  it('names its routes relative to the page by default, and under a named drive’s base -- a subpath or another origin (#716)', async () => {
    const urls = async (base: string) => {
      const seen: string[] = [];
      const web: Web = {
        EventSource: class extends FakeSource {
          constructor(url: string) {
            super(url);
            seen.push(url);
          }
        },
        fetch: async (url) => (seen.push(url), new Response('{}', { status: 200 })),
      };
      const transport = new HttpTransport(base, web);
      transport.subscribe(() => {});
      await transport.dispatch({ kind: 'background' });
      return seen;
    };
    await expect(urls('')).resolves.toEqual(['events?from=0', 'commands']);
    await expect(urls('https://box.example/app/')).resolves.toEqual(['https://box.example/app/events?from=0', 'https://box.example/app/commands']);
    await expect(urls('http://127.0.0.1:7801/')).resolves.toEqual(['http://127.0.0.1:7801/events?from=0', 'http://127.0.0.1:7801/commands']);
  });

  it('posts a held meditation’s refill-anyway as serve takes it (#150’s gate), and reads its refusal', async () => {
    const posted: Record<string, unknown>[] = [];
    const { transport } = stand({ commands: (body) => (posted.push(body), new Response('{"refused":"nothing-held"}', { status: 409 })) });
    await expect(transport.dispatch({ kind: 'refill-anyway' })).resolves.toEqual({ ok: false, refused: 'nothing-held' });
    expect(posted).toEqual([{ kind: 'refill-anyway' }]);
  });

  it('posts the operator’s ruling on a phase proposal as serve takes it (#651), and reads its refusal', async () => {
    const posted: Record<string, unknown>[] = [];
    const { transport } = stand({ commands: (body) => (posted.push(body), new Response('{"refused":"no-proposal"}', { status: 409 })) });
    await expect(transport.dispatch({ kind: 'ratify-phase', call: 'p1', choice: 'meditation' })).resolves.toEqual({ ok: false, refused: 'no-proposal' });
    expect(posted).toEqual([{ kind: 'ratify-phase', call: 'p1', choice: 'meditation' }]);
  });

  it('posts the operator’s edit and flag as serve takes them (#150), and reads a refusal', async () => {
    const posted: Record<string, unknown>[] = [];
    const { transport } = stand({ commands: (body) => (posted.push(body), body['kind'] === 'flag-entry' ? new Response('{"refused":"not-live"}', { status: 409 }) : new Response('{}', { status: 200 })) });
    await expect(transport.dispatch({ kind: 'edit-entry', id: 'd2', content: 'a tracker for two teams' })).resolves.toEqual({ ok: true });
    await expect(transport.dispatch({ kind: 'flag-entry', id: 'd1', note: 'still true?' })).resolves.toEqual({ ok: false, refused: 'not-live' });
    expect(posted).toEqual([
      { kind: 'edit-entry', id: 'd2', content: 'a tracker for two teams' },
      { kind: 'flag-entry', id: 'd1', note: 'still true?' },
    ]);
  });

  it('posts what the operator says while a turn runs, and takes it back by the line serve answered', async () => {
    const posted: Record<string, unknown>[] = [];
    const { transport } = stand({ commands: (body) => (posted.push(body), new Response(body['kind'] === 'steer' ? '{"steer":6,"turn":1}' : '{}', { status: 200 })) });
    await expect(transport.dispatch({ kind: 'steer', text: 'Use pnpm.' })).resolves.toEqual({ ok: true, answer: { steer: 6, turn: 1 } });
    await expect(transport.dispatch({ kind: 'steer', text: 'As here.', files: ['abc'] })).resolves.toMatchObject({ ok: true });
    await expect(transport.dispatch({ kind: 'take-back', steer: 6 })).resolves.toEqual({ ok: true });
    expect(posted).toEqual([
      { kind: 'steer', text: 'Use pnpm.' },
      { kind: 'steer', text: 'As here.', files: ['abc'] },
      { kind: 'take-back', steer: 6 },
    ]);
  });

  it('takes back a turn by its number, and says why serve did not, and what it asks first (#1180)', async () => {
    const posted: Record<string, unknown>[] = [];
    const refusals = ['{"refused":"stale"}', '{"refused":"asks-first","by_command":["a.ts"],"more":2}', '{"refused":"asks-first","left":[{"path":".env","why":"ignored"}]}', '{"refused":"asks-first","all_stay":"It is late.","left":[]}'];
    const { transport } = stand({ commands: (body) => (posted.push(body), body['files'] !== undefined ? new Response('{"undone":40}', { status: 200 }) : new Response(refusals.shift(), { status: 409 })) });
    const undoes = (files?: 'back' | 'leave') => transport.dispatch({ kind: 'undo', turn: 2, ...(files ? { files } : {}) });
    await expect(undoes()).resolves.toEqual({ ok: false, refused: 'stale' });
    await expect(undoes()).resolves.toEqual({ ok: false, refused: 'asks-first', asks: { byCommand: ['a.ts'], more: 2 } });
    await expect(undoes()).resolves.toEqual({ ok: false, refused: 'asks-first', asks: { left: [{ path: '.env', why: 'ignored' }], more: 0 } });
    await expect(undoes()).resolves.toEqual({ ok: false, refused: 'asks-first', asks: { left: [], more: 0, allStay: 'It is late.' } });
    await expect(undoes('leave')).resolves.toEqual({ ok: true });
    await expect(undoes('back')).resolves.toEqual({ ok: true });
    expect(posted.slice(3)).toEqual([{ kind: 'undo', turn: 2 }, { kind: 'undo', turn: 2, files: 'leave' }, { kind: 'undo', turn: 2, files: 'back' }]);
  });

  it('asks serve for its server’s models, each once, and has none where serve has no list (#1182)', async () => {
    const listed = [{ id: 'my-model', context: 65_536 }, { id: 'other', context: null }];
    const answered = (body: unknown, status = 200) => stand({ commands: () => new Response(JSON.stringify(body), { status }) });
    const { transport, fetched } = answered({ ok: true, models: [...listed, listed[0]] });
    await expect(transport.models()).resolves.toEqual(listed);
    expect(fetched.at(-1)).toEqual({ url: 'models' });
    await expect(answered({}, 404).transport.models()).resolves.toEqual([]);
    await expect(answered({ ok: false, error: 'It did not answer.', kind: 'unreachable' }).transport.models()).resolves.toEqual([]);
  });

  it('posts a change of model as serve takes it, and reads its refusal (#1182)', async () => {
    const bodies: unknown[] = [];
    const { transport } = stand({ commands: (body) => (bodies.push(body), new Response('{"refused":"no-such-model","why":"The server lists no model named other."}', { status: 409 })) });
    await expect(transport.dispatch({ kind: 'change-model', model: 'other' })).resolves.toEqual({ ok: false, refused: 'no-such-model' });
    expect(bodies).toEqual([{ kind: 'change-model', model: 'other' }]);
  });

  it('posts a change of effort as serve takes it, with none for the server’s own default (#1182)', async () => {
    const bodies: unknown[] = [];
    const { transport } = stand({ commands: (body) => (bodies.push(body), new Response('{}', { status: 200 })) });
    await expect(transport.dispatch({ kind: 'change-effort', effort: 'low' })).resolves.toMatchObject({ ok: true });
    await expect(transport.dispatch({ kind: 'change-effort' })).resolves.toMatchObject({ ok: true });
    expect(bodies).toEqual([{ kind: 'change-effort', effort: 'low' }, { kind: 'change-effort' }]);
  });

  it('posts the operator’s pin as they wrote it, and reads the entry serve answered', async () => {
    const posted: Record<string, unknown>[] = [];
    const { transport } = stand({ commands: (body) => (posted.push(body), new Response('{"entry":"user-pin-3"}', { status: 200 })) });
    await expect(transport.dispatch({ kind: 'pin', text: 'Use pnpm.\nNever npm.' })).resolves.toEqual({ ok: true, answer: { entry: 'user-pin-3' } });
    expect(posted).toEqual([{ kind: 'pin', text: 'Use pnpm.\nNever npm.' }]);
  });

  it('posts the operator\u2019s fork and keep as serve takes them (#1021), and reads what serve answered', async () => {
    const posted: Record<string, unknown>[] = [];
    const { transport } = stand({
      commands: (body) => {
        posted.push(body);
        if (body['kind'] === 'fork') return new Response('{"fork":16}', { status: 200 });
        return body['span'] === 'a note'
          ? new Response('{"refused":"restates","entry":"operator-14"}', { status: 409 })
          : new Response('{"entry":"operator-30"}', { status: 200 });
      },
    });
    await expect(transport.dispatch({ kind: 'fork', at: 6, ask: 'GOTCHAS' })).resolves.toEqual({ ok: true, answer: { fork: 16 } });
    await expect(transport.dispatch({ kind: 'fork', text: 'Why?' })).resolves.toEqual({ ok: true, answer: { fork: 16 } });
    await expect(transport.dispatch({ kind: 'keep', from: 6, span: 'a fresh note', tag: 'notes' })).resolves.toEqual({ ok: true, answer: { entry: 'operator-30' } });
    await expect(transport.dispatch({ kind: 'keep', from: 6, span: 'a note' })).resolves.toEqual({ ok: false, refused: 'restates', entry: 'operator-14' });
    expect(posted).toEqual([
      { kind: 'fork', at: 6, ask: 'GOTCHAS' },
      { kind: 'fork', text: 'Why?' },
      { kind: 'keep', from: 6, span: 'a fresh note', tag: 'notes' },
      { kind: 'keep', from: 6, span: 'a note' },
    ]);
  });

  it('posts an answer to a suggestion as serve takes it (#1031), and reads the fork an accept fired', async () => {
    const posted: Record<string, unknown>[] = [];
    const { transport } = stand({
      commands: (body) => {
        posted.push(body);
        if (body['answer'] === 'accept') return new Response('{"fork":18}', { status: 200 });
        return body['shadow'] === 13 ? new Response('{}', { status: 200 }) : new Response('{"refused":"answered-already"}', { status: 409 });
      },
    });
    await expect(transport.dispatch({ kind: 'suggestion', shadow: 12, answer: 'accept' })).resolves.toEqual({ ok: true, answer: { fork: 18 } });
    await expect(transport.dispatch({ kind: 'suggestion', shadow: 13, answer: 'reject' })).resolves.toEqual({ ok: true });
    await expect(transport.dispatch({ kind: 'suggestion', shadow: 14, answer: 'reject' })).resolves.toEqual({ ok: false, refused: 'answered-already' });
    expect(posted).toEqual([
      { kind: 'suggestion', shadow: 12, answer: 'accept' },
      { kind: 'suggestion', shadow: 13, answer: 'reject' },
      { kind: 'suggestion', shadow: 14, answer: 'reject' },
    ]);
  });

  it('posts a wrap as serve takes it (#1030), and reads the entry serve answered', async () => {
    const posted: Record<string, unknown>[] = [];
    const { transport } = stand({
      commands: (body) => {
        posted.push(body);
        return body['from'] === 6 ? new Response('{"entry":"operator-22"}', { status: 200 }) : new Response('{"refused":"wrapped-already"}', { status: 409 });
      },
    });
    await expect(transport.dispatch({ kind: 'wrap', call: 6, from: 6, span: 'a note' })).resolves.toEqual({ ok: true, answer: { entry: 'operator-22' } });
    await expect(transport.dispatch({ kind: 'wrap', call: 6, from: 19, span: 'It holds a note.' })).resolves.toEqual({ ok: false, refused: 'wrapped-already' });
    expect(posted).toEqual([
      { kind: 'wrap', call: 6, from: 6, span: 'a note' },
      { kind: 'wrap', call: 6, from: 19, span: 'It holds a note.' },
    ]);
  });

  it('posts an end as serve.rs takes it (#289)', async () => {
    const posted: Record<string, unknown>[] = [];
    const { transport } = stand({ commands: (body) => (posted.push(body), new Response('{}', { status: 200 })) });
    await expect(transport.dispatch({ kind: 'end' })).resolves.toEqual({ ok: true });
    expect(posted).toEqual([{ kind: 'end' }]);
  });
});

describe('HttpTransport: closed and reopened', () => {
  it('resumes from the log it holds when subscribed again after close (a remount)', () => {
    const { transport, sources, last } = stand();
    last().send(start);
    last().send(ask(1));
    transport.close();
    expect(last().closed).toBe(true);
    const again: LogLine[] = [];
    transport.subscribe((line) => again.push(line));
    expect(again.map((l) => l.seq)).toEqual([0, 1]);
    expect(sources.map((s) => s.url)).toEqual(['events?from=0', 'events?from=2']);
  });
});

describe('HttpTransport: the idle gap a command ends (Q4, #146)', () => {
  const gap = { opened_by: 7, notice: 100, read: 2000, compose: 900, away: 0, blocked: 0, ended_by: 'ask' as const };

  it('sends it on the command, as serve.rs takes it', async () => {
    const posted: Record<string, unknown>[] = [];
    const { transport } = stand({ commands: (body) => (posted.push(body), new Response('{}', { status: 200 })) });
    await expect(transport.dispatch({ kind: 'ask', text: 'hi' }, { idle_gap: gap })).resolves.toEqual({ ok: true });
    expect(posted).toEqual([{ kind: 'ask', text: 'hi', idle_gap: gap }]);
  });

  it('sends the command again without it when diet will not log it (400): a measurement never costs the ask', async () => {
    const posted: Record<string, unknown>[] = [];
    const { transport } = stand({ commands: (body) => (posted.push(body), new Response('{}', { status: 'idle_gap' in body ? 400 : 200 })) });
    await expect(transport.dispatch({ kind: 'ask', text: 'hi' }, { idle_gap: gap })).resolves.toEqual({ ok: true });
    expect(posted).toEqual([{ kind: 'ask', text: 'hi', idle_gap: gap }, { kind: 'ask', text: 'hi' }]);
  });

  it('keeps the operator’s scope mark on the ask it sends again without the gap (#453)', async () => {
    const posted: Record<string, unknown>[] = [];
    const { transport } = stand({ commands: (body) => (posted.push(body), new Response('{}', { status: 'idle_gap' in body ? 400 : 200 })) });
    await expect(transport.dispatch({ kind: 'ask', text: 'a web app', scoping: true }, { idle_gap: gap })).resolves.toEqual({ ok: true });
    expect(posted).toEqual([{ kind: 'ask', text: 'a web app', scoping: true, idle_gap: gap }, { kind: 'ask', text: 'a web app', scoping: true }]);
  });

  it('does not resend a refusal: a refused command drops its gap, and diet logs none', async () => {
    const posted: Record<string, unknown>[] = [];
    const { transport } = stand({ commands: (body) => (posted.push(body), new Response('{"refused":"in-flight"}', { status: 409 })) });
    await expect(transport.dispatch({ kind: 'ask', text: 'hi' }, { idle_gap: gap })).resolves.toEqual({ ok: false, refused: 'in-flight' });
    expect(posted).toHaveLength(1);
  });
});

describe('HttpTransport: a tool call’s file, by digest (#372)', () => {
  const sha = 'ab'.repeat(32);
  const serving = (status: number, body: BodyInit | null = null) => {
    const asked: string[] = [];
    const web: Web = {
      EventSource: class extends FakeSource {},
      fetch: (url) => (asked.push(url), Promise.resolve(new Response(body, { status }))),
    };
    return { transport: new HttpTransport('', web), asked };
  };

  it('asks serve for GET /files/<sha256> and answers its bytes, unchecked', async () => {
    const { transport, asked } = serving(200, new Uint8Array([1, 2, 3]));
    await expect(transport.file(sha)).resolves.toEqual({ kind: 'bytes', bytes: new Uint8Array([1, 2, 3]) });
    expect(asked).toEqual([`files/${sha}`]);
  });

  it('answers not found on 404, and why on anything else', async () => {
    await expect(serving(404).transport.file(sha)).resolves.toEqual({ kind: 'not-found' });
    await expect(serving(503).transport.file(sha)).resolves.toEqual({ kind: 'unreachable', why: 'the drive is at its connection limit, or down (503)' });
  });

  it('ends a read that nobody waits for any more, by its signal', async () => {
    const stop = new AbortController();
    const web: Web = {
      EventSource: class extends FakeSource {},
      fetch: (_, init) => new Promise((_, fail) => init?.signal?.addEventListener('abort', () => fail(new Error('aborted')))),
    };
    const read = new HttpTransport('', web).file(sha, stop.signal);
    stop.abort();
    await expect(read).resolves.toMatchObject({ kind: 'unreachable' });
  });

  it('never asks for what is not a digest', async () => {
    const { transport, asked } = serving(200, 'x');
    await expect(transport.file('../../etc/passwd')).resolves.toEqual({ kind: 'not-found' });
    // As a digest is written: lowercase, as the replay's source reads it too.
    await expect(transport.file(sha.toUpperCase())).resolves.toEqual({ kind: 'not-found' });
    expect(asked).toEqual([]);
  });
});

describe('HttpTransport: the project’s files like what was typed', () => {
  const answered = (reply: () => Response) => {
    const asked: string[] = [];
    const transport = new HttpTransport('', { EventSource: FakeSource, fetch: async (url) => (asked.push(url), reply()) });
    return { transport, asked };
  };

  it('asks serve for them as typed, and answers them in its order', async () => {
    const { transport, asked } = answered(() => Response.json({ paths: ['src/a b.md', 'src/'] }));
    expect(await transport.paths('src/a b')).toEqual({ paths: ['src/a b.md', 'src/'] });
    expect(asked).toEqual(['paths?like=src%2Fa%20b']);
  });

  it('seeks an accent as one letter and as two, whichever way it was typed', async () => {
    for (const typed of ['caf\u00e9', 'cafe\u0301']) {
      const { transport, asked } = answered(() => Response.json({ paths: [] }));
      await transport.paths(typed);
      expect(asked).toEqual(['paths?like=caf%C3%A9&like=cafe%CC%81']);
    }
  });

  it('answers why files may be missing, and gives up when nobody waits', async () => {
    expect(await answered(() => Response.json({ paths: [], missing: 'reading' })).transport.paths('')).toEqual({ paths: [], missing: 'reading' });
    expect(await answered(() => Response.json({ paths: ['a.rs'], missing: 'cut' })).transport.paths('')).toEqual({ paths: ['a.rs'], missing: 'cut' });
    const stop = new AbortController();
    const fetch = async (_: string, init?: RequestInit) => new Promise<Response>((_, reject) => init?.signal?.addEventListener('abort', () => reject(new DOMException('gone', 'AbortError'))));
    const waiting = new HttpTransport('', { EventSource: FakeSource, fetch }).paths('', stop.signal);
    stop.abort();
    expect(await waiting).toBeUndefined();
  });

  it('answers why they could not be listed, and nothing where there is no project or no drive', async () => {
    expect(await answered(() => Response.json({ reason: 'the folder is gone' }, { status: 500 })).transport.paths('')).toEqual({ why: 'the folder is gone' });
    expect(await answered(() => new Response('{}', { status: 404 })).transport.paths('')).toBeUndefined();
    const down = () => {
      throw new TypeError('Failed to fetch');
    };
    expect(await answered(down).transport.paths('')).toBeUndefined();
  });
});

describe('HttpTransport: a person’s own slash commands', () => {
  it('reads them from serve each time, and answers nothing where there is no such route or no drive', async () => {
    const held = { commands: [{ name: 'ship', text: 'Ship $1.', from: 'project' }], left_out: [{ file: '.opencode/commands/x.md', reason: 'it is not text' }] };
    const asked: string[] = [];
    let reply = () => Response.json(held);
    const transport = new HttpTransport('', { EventSource: FakeSource, fetch: async (url) => (asked.push(url), reply()) });
    expect(await transport.slashCommands()).toEqual(held);
    reply = () => new Response('{}', { status: 404 });
    expect(await transport.slashCommands()).toBeUndefined();
    reply = () => {
      throw new TypeError('Failed to fetch');
    };
    expect(await transport.slashCommands()).toBeUndefined();
    expect(asked).toEqual(['slash-commands', 'slash-commands', 'slash-commands']);
  });
});

describe('HttpTransport: what a wrap has the server read again (#1035)', () => {
  it('reads it from serve for the call’s line, and answers nothing where no wrap would be taken or there is no drive', async () => {
    const asked: string[] = [];
    let reply = () => Response.json({ tokens: 1234 });
    const transport = new HttpTransport('', { EventSource: FakeSource, fetch: async (url) => (asked.push(url), reply()) });
    expect(await transport.wrapPreview(6)).toBe(1234);
    reply = () => new Response('{}', { status: 404 });
    expect(await transport.wrapPreview(7)).toBeUndefined();
    reply = () => {
      throw new TypeError('Failed to fetch');
    };
    expect(await transport.wrapPreview(6)).toBeUndefined();
    expect(asked).toEqual(['wrap-preview/6', 'wrap-preview/7', 'wrap-preview/6']);
  });
});

describe('HttpTransport: a call waiting on the operator (#389, ruled 5982826097)', () => {
  const waiting = { request: 3, id: 'call_1', name: 'bash', arguments: '{"command":"npm install"}', cwd: '~/git/experiments/t1' };
  const watched = (transport: HttpTransport) => {
    const seen: unknown[] = [];
    transport.watchPrompt((prompt) => seen.push(prompt?.id));
    return seen;
  };

  it('shows the waiting event, and clears it on answered', () => {
    const { transport, last } = stand();
    const seen = watched(transport);
    last().emit('waiting', waiting);
    last().emit('answered', { request: 3, id: 'call_1' });
    expect(seen).toEqual([undefined, 'call_1', undefined]);
  });

  it('has all that the event says of the call, and nothing that does not read', () => {
    const { transport, last } = stand();
    const seen: unknown[] = [];
    transport.watchPrompt((prompt) => seen.push(prompt));
    const write = { request: 4, id: 'call_2', name: 'write', arguments: '{"path":"a.ts","content":"x"}', cwd: '~/wt', replaces: { text: 'y' } };
    const tool = { request: 5, id: 'call_3', name: 'mcp__notes__add', arguments: '{}', server: 'notes', title: 'Write a note' };
    const prompts = [waiting, write, { ...write, replaces: { text: 'z' }, again: 1 }, { ...write, id: 'call_4', replaces: {} }, tool];
    for (const prompt of prompts) last().emit('waiting', prompt);
    expect(seen).toEqual([undefined, ...prompts]);
    last().emit('waiting', { ...tool, cwd: 1, server: null, replaces: 'y', again: true });
    expect(seen.at(-1)).toEqual({ request: 5, id: 'call_3', name: 'mcp__notes__add', arguments: '{}', title: 'Write a note' });
  });

  it('clears it on the call’s tool_call line, found by request and id', () => {
    const { transport, last } = stand();
    const seen = watched(transport);
    last().send(start);
    last().emit('waiting', waiting);
    last().send({ seq: 1, t: 9, kind: 'tool_call', request: 2, turn: 1, id: 'call_1', name: 'bash', arguments: '{}', outcome: 'refused', reason: 'declined', argv: ['npm', 'install'] });
    expect(seen).toEqual([undefined, 'call_1']);
    last().send({ seq: 2, t: 9, kind: 'tool_call', request: 3, turn: 1, id: 'call_1', name: 'bash', arguments: '{}', outcome: 'refused', reason: 'declined', argv: ['npm', 'install'] });
    expect(seen).toEqual([undefined, 'call_1', undefined]);
  });

  it('posts an answer to /approve as {call, scope}, and clears the prompt on its ack', async () => {
    const posted: { url: string; body: Record<string, unknown> }[] = [];
    const { transport, last, fetched } = stand({ commands: (body) => (posted.push({ url: fetched.at(-1)!.url, body }), new Response(null, { status: 204 })) });
    const seen = watched(transport);
    last().emit('waiting', waiting);
    await expect(transport.dispatch({ kind: 'approve', call: 'call_1', scope: 'session' })).resolves.toEqual({ ok: true });
    expect(posted).toEqual([{ url: 'approve', body: { call: 'call_1', scope: 'session' } }]);
    expect(seen).toEqual([undefined, 'call_1', undefined]);
  });

  it('keeps the question that comes again, also where the stream has it before the reply to the yes', async () => {
    const { transport, last } = stand({
      commands: () => {
        last().emit('answered', { request: 3, id: 'call_1' });
        last().emit('waiting', { ...waiting, again: 1 });
        return new Response(null, { status: 204 });
      },
    });
    const seen: unknown[] = [];
    transport.watchPrompt((prompt) => seen.push(prompt?.again ?? prompt?.id));
    last().emit('waiting', waiting);
    await expect(transport.dispatch({ kind: 'approve', call: 'call_1', scope: 'once' })).resolves.toEqual({ ok: true });
    expect(seen).toEqual([undefined, 'call_1', undefined, 1]);
  });

  it('keeps the prompt when the answer is refused, and carries the refusal by its tag', async () => {
    const { transport, last } = stand({ commands: () => new Response('{"refused":"stale"}', { status: 409 }) });
    const seen = watched(transport);
    last().emit('waiting', waiting);
    await expect(transport.dispatch({ kind: 'approve', call: 'call_1', scope: 'decline' })).resolves.toEqual({ ok: false, refused: 'stale' });
    expect(seen).toEqual([undefined, 'call_1']);
  });

  it('does not show a waiting event that does not read as a prompt', () => {
    const { transport, last } = stand();
    const seen = watched(transport);
    last().emit('waiting', { id: 'call_1' });
    last().emit('waiting', { ...waiting, arguments: {} });
    expect(seen).toEqual([undefined]);
  });
});

describe('HttpTransport: the operator’s scope mark (#453)', () => {
  it('posts `scoping: true` on the ask the operator marked, as serve takes it', async () => {
    const posted: Record<string, unknown>[] = [];
    const { transport } = stand({ commands: (body) => (posted.push(body), new Response('{}', { status: 200 })) });
    await expect(transport.dispatch({ kind: 'ask', text: 'a web app', scoping: true })).resolves.toEqual({ ok: true });
    expect(posted).toEqual([{ kind: 'ask', text: 'a web app', scoping: true }]);
  });

  it('posts no `scoping` at all on an unmarked ask', async () => {
    const posted: Record<string, unknown>[] = [];
    const { transport } = stand({ commands: (body) => (posted.push(body), new Response('{}', { status: 200 })) });
    await transport.dispatch({ kind: 'ask', text: 'hi' });
    expect(posted).toEqual([{ kind: 'ask', text: 'hi' }]);
    expect('scoping' in posted[0]!).toBe(false);
  });
});

describe('HttpTransport: the operator’s attachment (#372)', () => {
  const sha = 'cd'.repeat(32);
  const answering = (status: number, body: BodyInit | null = null) => {
    const sent: { url: string; init: RequestInit | undefined }[] = [];
    const web: Web = {
      EventSource: class extends FakeSource {},
      fetch: (url, init) => (sent.push({ url, init }), Promise.resolve(new Response(body, { status }))),
    };
    return { transport: new HttpTransport('', web), sent };
  };
  const bytes = png(2, 2, () => [0, 0, 0]);

  it('posts the raw bytes to POST /files as image/png, and answers the digest serve keeps them by', async () => {
    const { transport, sent } = answering(200, JSON.stringify({ sha256: sha, bytes: bytes.length }));
    await expect(transport.upload(bytes)).resolves.toEqual({ ok: true, sha256: sha, bytes: bytes.length });
    expect(sent).toHaveLength(1);
    expect(sent[0]!.url).toBe('files');
    expect(sent[0]!.init?.method).toBe('POST');
    expect(new Headers(sent[0]!.init?.headers).get('Content-Type')).toBe('image/png');
    expect(sent[0]!.init?.body).toBe(bytes);
    const { signal } = new AbortController();
    await transport.upload(bytes, signal);
    expect(sent.map(({ init }) => init?.signal)).toEqual([undefined, signal]);
  });

  it('answers serve’s 400 as not a PNG, its 413 as over the cap, and no answer as unreachable', async () => {
    await expect(answering(400).transport.upload(bytes)).resolves.toEqual({ ok: false, refused: 'not-a-png' });
    await expect(answering(413).transport.upload(bytes)).resolves.toEqual({ ok: false, refused: 'too-large' });
    // One that the drive could not keep, by its check; and one that says no more than its status.
    await expect(answering(500, JSON.stringify({ check: 'copy-failed', reason: 'no space left on device' })).transport.upload(bytes)).resolves.toEqual({ ok: false, refused: 'copy-failed' });
    await expect(answering(500).transport.upload(bytes)).resolves.toEqual({ ok: false, refused: 'http-500' });
    const down = new HttpTransport('', { EventSource: class extends FakeSource {}, fetch: () => Promise.reject(new TypeError('down')) });
    await expect(down.upload(bytes)).resolves.toEqual({ ok: false, refused: 'unreachable' });
  });

  it('names the uploads on the ask by digest, and an ask with none carries no `files`', async () => {
    const posted: Record<string, unknown>[] = [];
    const { transport } = stand({ commands: (body) => (posted.push(body), new Response('{}', { status: 200 })) });
    await transport.dispatch({ kind: 'ask', text: 'this is wrong', files: [sha] });
    await transport.dispatch({ kind: 'ask', text: 'hi', files: [] });
    expect(posted).toEqual([{ kind: 'ask', text: 'this is wrong', files: [sha] }, { kind: 'ask', text: 'hi' }]);
  });

  it('answers which words of an ask name no file, also when the ask had to go again without its gap', async () => {
    const answer = { seq: 1, turn: 1, no_such_file: ['icon.png'] };
    const { transport } = stand({ commands: (body) => ('idle_gap' in body ? new Response('{}', { status: 400 }) : new Response(JSON.stringify(answer), { status: 200 })) });
    const ask = { kind: 'ask', text: 'save it as icon.png' } as const;
    await expect(transport.dispatch(ask)).resolves.toEqual({ ok: true, answer });
    await expect(transport.dispatch(ask, { idle_gap: { opened_by: 7, notice: 100, read: 2000, compose: 900, away: 0, blocked: 0, ended_by: 'ask' } })).resolves.toEqual({ ok: true, answer });
  });
});

describe('HttpTransport: an attachment serve would not take (#372, #514)', () => {
  const sha = 'ef'.repeat(32);
  const unattachable = JSON.stringify({ unattachable: { path: sha, check: 'not-uploaded', reason: 'no upload has that digest' } });
  const gap = { opened_by: 7, notice: 100, read: 2000, compose: 900, away: 0, blocked: 0, ended_by: 'ask' as const };

  it('answers serve’s 415 for another type as not a PNG', async () => {
    const web: Web = { EventSource: class extends FakeSource {}, fetch: () => Promise.resolve(new Response(null, { status: 415 })) };
    await expect(new HttpTransport('', web).upload(png(1, 1, () => [0, 0, 0]))).resolves.toEqual({ ok: false, refused: 'not-a-png' });
  });

  it('refuses an ask by the unattachable check, and does not send it again without its gap', async () => {
    const posted: Record<string, unknown>[] = [];
    const { transport } = stand({ commands: (body) => (posted.push(body), new Response(unattachable, { status: 400 })) });
    await expect(transport.dispatch({ kind: 'ask', text: 'this', files: [sha] }, { idle_gap: gap })).resolves.toEqual({ ok: false, refused: 'not-uploaded' });
    expect(posted).toHaveLength(1);
  });
});
