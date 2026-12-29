import { describe, expect, it } from 'vitest';

import { nativeShell, sentenceOf, toSessions } from './shell.ts';

/** What the shell's own pages ask of it: each a command by its name, with what it takes and nothing else. */
describe('nativeShell: the commands of the shell’s own pages', () => {
  it('asks each by the name the shell grants it under, and answers what the shell answers', async () => {
    const asked: unknown[][] = [];
    const shell = nativeShell({ __TAURI_INTERNALS__: { invoke: async (command, args) => (asked.push(args === undefined ? [command] : [command, args]), 'answer') } });
    expect(await shell.kept()).toBe('answer');
    await shell.chooseFolder();
    await shell.listModels('http://localhost:8000/v1', null);
    await shell.recommended();
    await shell.recommendedNames();
    await shell.declineServers(['a-digest']);
    await shell.tryServers('{}', ['notes'], { jira: 'a-digest' }, '131072');
    await shell.stopTrying();
    await shell.start({ endpoint: 'http://localhost:8000/v1', key: '', model: 'my-model', contextWindow: '131072', effort: 'low', askFirst: false, servers: '{}', removed: ['notes'] });
    await shell.openSettings();
    await shell.tryAgain();
    await shell.goBack();
    await shell.sessions();
    await shell.read('2026-01-31_09-15-00_my-app');
    await shell.showFolder('2026-01-31_09-15-00_my-app');
    await shell.goOn('2026-01-31_09-15-00_my-app');
    await shell.goOn(null);
    await shell.readEarlier();
    await shell.openSessions();
    await shell.oldLog();
    await shell.oldFile('a-digest');
    expect(asked).toEqual([
      ['kept_setup'],
      ['choose_folder'],
      ['list_models', { endpoint: 'http://localhost:8000/v1', key: null }],
      ['recommended_servers'],
      ['recommended_names'],
      ['decline_servers', { digests: ['a-digest'] }],
      ['try_servers', { servers: '{}', removed: ['notes'], added: { jira: 'a-digest' }, contextWindow: '131072' }],
      ['stop_trying'],
      ['start_session', { endpoint: 'http://localhost:8000/v1', key: '', model: 'my-model', contextWindow: '131072', effort: 'low', askFirst: false, servers: '{}', removed: ['notes'] }],
      ['open_settings'],
      ['try_again'],
      ['go_back'],
      ['list_sessions'],
      ['read_session', { id: '2026-01-31_09-15-00_my-app' }],
      ['show_session', { id: '2026-01-31_09-15-00_my-app' }],
      ['go_on', { id: '2026-01-31_09-15-00_my-app' }],
      ['go_on', { id: null }],
      ['read_earlier'],
      ['open_sessions'],
      ['old_log'],
      ['old_file', { sha256: 'a-digest' }],
    ]);
  });

  it('leads from a session’s page to the kept ones where the shell says that there are some, and nowhere in a browser', async () => {
    const asked: string[] = [];
    const app = { __TAURI_INTERNALS__: { invoke: async (command: string) => void asked.push(command) } };
    const page = '?drive=http%3A%2F%2F127.0.0.1%3A7801%2F';
    await toSessions(`${page}&sessions=yes`, app)?.();
    expect(asked).toEqual(['open_sessions']);
    expect(toSessions(page, app)).toBeUndefined();
    expect(toSessions(`${page}&sessions=yes`, {})).toBeUndefined();
  });

  it('says in a sentence that a browser has no shell, and passes the shell’s own sentence on', async () => {
    await expect(nativeShell({}).kept()).rejects.toThrow('This page works in the desktop app alone.');
    const refusing = nativeShell({ __TAURI_INTERNALS__: { invoke: async () => Promise.reject('Choose a project folder.') } });
    const why = await refusing.start({ endpoint: '', key: '', model: '', contextWindow: '', effort: '', askFirst: false, servers: '', removed: [] }).catch(sentenceOf);
    expect(why).toBe('Choose a project folder.');
  });
});
