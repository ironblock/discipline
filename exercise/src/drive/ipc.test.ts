import { describe, expect, it } from 'vitest';

import { shellCredential } from './credential.ts';
import { asking } from './ipc.ts';
import { shellNotify } from './notices.ts';
import { nativeShell } from './shell.ts';

describe('asking: a command of the shell’s, from the page that it shows', () => {
  it('carries the token in the page’s own address with every command, whichever part of the page asks', async () => {
    const asked: unknown[][] = [];
    const scope = { __TAURI_INTERNALS__: { invoke: async (...ask: unknown[]) => (asked.push(ask), null) }, location: { search: '?drive=http%3A%2F%2F127.0.0.1%3A7801%2F&token=a1b2' } };
    await asking(scope)!('old_log');
    await nativeShell(scope).read('one');
    await shellCredential(scope);
    await shellNotify({ title: 't', body: 'b' }, scope);
    expect(asked.map(([command]) => command)).toEqual(['old_log', 'read_session', 'drive_authorization', 'notify']);
    expect(asked.map(([, , options]) => options)).toEqual(Array.from({ length: 4 }, () => ({ headers: { 'Exercise-Page': 'a1b2' } })));
  });

  it('is none in a browser, and gives an empty token from an address that has none', async () => {
    expect(asking({ location: { search: '?token=a1b2' } })).toBeUndefined();
    const asked: unknown[][] = [];
    await asking({ __TAURI_INTERNALS__: { invoke: async (...ask: unknown[]) => asked.push(ask) } })!('old_log', { a: 1 });
    expect(asked).toEqual([['old_log', { a: 1 }, { headers: { 'Exercise-Page': '' } }]]);
  });
});
