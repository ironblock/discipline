import { describe, expect, it } from 'vitest';

import { nativeShell, sentenceOf } from './shell.ts';

/** What the shell's own pages ask of it: each a command by its name, with what it takes and nothing else. */
describe('nativeShell: the commands of the shell’s own pages', () => {
  it('asks each by the name the shell grants it under, and answers what the shell answers', async () => {
    const asked: unknown[][] = [];
    const shell = nativeShell({ __TAURI_INTERNALS__: { invoke: async (...ask) => (asked.push(ask.filter((part) => part !== undefined)), 'answer') } });
    expect(await shell.kept()).toBe('answer');
    await shell.chooseFolder();
    await shell.listModels('http://localhost:8000/v1', null);
    await shell.start({ endpoint: 'http://localhost:8000/v1', key: '', model: 'my-model', contextWindow: '131072' });
    await shell.openSettings();
    await shell.closeSettings();
    await shell.tryAgain();
    expect(asked).toEqual([
      ['kept_setup'],
      ['choose_folder'],
      ['list_models', { endpoint: 'http://localhost:8000/v1', key: null }],
      ['start_session', { endpoint: 'http://localhost:8000/v1', key: '', model: 'my-model', contextWindow: '131072' }],
      ['open_settings'],
      ['close_settings'],
      ['try_again'],
    ]);
  });

  it('says in a sentence that a browser has no shell, and passes the shell’s own sentence on', async () => {
    await expect(nativeShell({}).kept()).rejects.toThrow('This page works in the desktop app alone.');
    const refusing = nativeShell({ __TAURI_INTERNALS__: { invoke: async () => Promise.reject('Choose a project folder.') } });
    const why = await refusing.start({ endpoint: '', key: '', model: '', contextWindow: '' }).catch(sentenceOf);
    expect(why).toBe('Choose a project folder.');
  });
});
