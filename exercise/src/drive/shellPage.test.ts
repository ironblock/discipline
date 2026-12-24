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
    expect(shellPage('?shell=starting')).toEqual({ kind: 'starting', servers: false });
    expect(shellPage('?shell=starting&servers=yes')).toEqual({ kind: 'starting', servers: true });
    expect(shellPage('?shell=failed&why=serve+exited+%28code+1%29')).toEqual({ kind: 'failed', why: 'serve exited (code 1)', again: true, earlier: false });
    // A profile's session has run, and another start would empty its log.
    expect(shellPage('?shell=failed&why=it+stopped&again=no')).toEqual({ kind: 'failed', why: 'it stopped', again: false, earlier: false });
    expect(shellPage('?shell=failed')).toEqual({ kind: 'failed', why: 'the shell could not start its drive', again: true, earlier: false });
    // It was to go on from an old session, which is still there to read.
    expect(shellPage('?shell=failed&why=no&earlier=yes')).toEqual({ kind: 'failed', why: 'no', again: true, earlier: true });
  });

  it('is the list of the kept sessions, then the one that a person opens from it', () => {
    expect(shellPage('?shell=sessions')).toEqual({ kind: 'sessions', from: null });
    expect(shellPage('?shell=old&began=1790998444960&folder=%2Fprojects%2Fmy-app&back=list&titlebar=78')).toEqual({ kind: 'old', folder: '/projects/my-app', began: 1790998444960, whyNot: null, back: 'list' });
    expect(shellPage('?shell=old&began=1790998444960&why=It+is+gone.')).toEqual({ kind: 'old', folder: null, began: 1790998444960, whyNot: 'It is gone.', back: 'page' });
    expect(shellPage('?shell=sessions&from=one')).toEqual({ kind: 'sessions', from: 'one' });
  });
});
