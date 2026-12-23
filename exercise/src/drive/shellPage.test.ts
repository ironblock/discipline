import { describe, expect, it } from 'vitest';

import { shellPage } from './shellPage.ts';

/**
 * The native shell's own pages before and after its drive (the app audit, finding 6): the window opens at once on the
 * setup page or the start, and a start that fails -- or a sidecar that exits -- is said there, not on a stderr nobody
 * sees.
 */
describe('shellPage: what the shell shows while it has no drive', () => {
  it('is nothing on a page with a drive, or in a browser', () => {
    expect(shellPage('?drive=http%3A%2F%2F127.0.0.1%3A7801%2F')).toBeUndefined();
    expect(shellPage('')).toBeUndefined();
  });

  it('is the setup, the start, then a failure with its reason', () => {
    expect(shellPage('?shell=setup')).toEqual({ kind: 'setup' });
    expect(shellPage('?shell=starting')).toEqual({ kind: 'starting' });
    expect(shellPage('?shell=failed&why=serve+exited+%28code+1%29')).toEqual({ kind: 'failed', why: 'serve exited (code 1)', again: true });
    // A profile's session has run, and another start would empty its log.
    expect(shellPage('?shell=failed&why=it+stopped&again=no')).toEqual({ kind: 'failed', why: 'it stopped', again: false });
    expect(shellPage('?shell=failed')).toEqual({ kind: 'failed', why: 'the shell could not start its drive', again: true });
  });

  it('is the list of the kept sessions, then the one that a person opens from it', () => {
    expect(shellPage('?shell=sessions')).toEqual({ kind: 'sessions', from: null });
    expect(shellPage('?shell=old&began=1790998444960&folder=%2Fprojects%2Fmy-app&titlebar=78')).toEqual({ kind: 'old', folder: '/projects/my-app', began: 1790998444960 });
    expect(shellPage('?shell=old&began=1790998444960')).toEqual({ kind: 'old', folder: null, began: 1790998444960 });
    expect(shellPage('?shell=sessions&from=one')).toEqual({ kind: 'sessions', from: 'one' });
  });
});
