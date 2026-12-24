import { useState } from 'react';

import logoDark from '../../../logo/logo-dark.svg?url';
import logoLight from '../../../logo/logo-light.svg?url';
import { sentenceOf } from '../drive/shell.ts';
import type { Shell } from '../drive/shell.ts';
import type { ShellPage } from '../drive/shellPage.ts';
import { OldSession } from './OldSession.tsx';
import { Sessions } from './Sessions.tsx';
import { Setup } from './Setup.tsx';
import './header.css';
import './panel.css';
import './shell.css';

/**
 * The native shell's own pages, while the window has no session on it: the setup page, a start under way, why there is
 * no session, with two ways on, and the list of the kept sessions. One panel in the middle of the window, whose top
 * edge moves the window, as the session's header does (`data-tauri-drag-region`). An old session has the whole window.
 */
export function ShellPages({ page, shell }: { readonly page: ShellPage; readonly shell: Shell }) {
  if (page.kind === 'old') return <OldSession old={page} shell={shell} />;
  return (
    <main className="ex-shell">
      <div className="ex-shell__bar" data-tauri-drag-region="" />
      <section className="ex-panel ex-shell__panel" data-page={page.kind}>
        <span className="ex-shell__logo">
          <img className="ex-header__logo-img" data-for="dark" src={logoDark} alt="Discipline" />
          <img className="ex-header__logo-img" data-for="light" src={logoLight} alt="Discipline" />
        </span>
        {page.kind === 'setup' ? (
          <Setup shell={shell} />
        ) : page.kind === 'sessions' ? (
          <Sessions from={page.from} shell={shell} />
        ) : page.kind === 'starting' ? (
          <div role="status">
            <p>Starting the session…</p>
            {page.servers ? <p className="ex-setup__hint">It waits for the MCP servers, which can take 30 seconds.</p> : null}
          </div>
        ) : (
          <Failed why={page.why} again={page.again} earlier={page.earlier} shell={shell} />
        )}
      </section>
    </main>
  );
}

/** Why there is no session, in the sentence that the shell was given, and what to do about it. */
function Failed({ why, again, earlier, shell }: { readonly why: string; readonly again: boolean; readonly earlier: boolean; readonly shell: Shell }) {
  const [refused, setRefused] = useState<string>();
  const said = (asked: Promise<void>) => void asked.catch((why: unknown) => setRefused(sentenceOf(why)));
  return (
    <>
      <h1 className="ex-shell__title">No session is running</h1>
      <p className="ex-shell__why" role="alert">
        {why}
      </p>
      <div className="ex-shell__actions">
        {again ? (
          <button type="button" className="ex-shell__go" autoFocus onClick={() => said(shell.tryAgain())}>
            Try again
          </button>
        ) : null}
        <button type="button" autoFocus={!again} onClick={() => said(shell.openSettings())}>
          Settings…
        </button>
        {/* It was to go on from an old session, which is there to read all the same. */}
        {earlier ? (
          <button type="button" onClick={() => said(shell.readEarlier())}>
            Read the old session
          </button>
        ) : null}
        {refused !== undefined ? (
          <p className="ex-shell__why" role="alert">
            {refused}
          </p>
        ) : null}
      </div>
    </>
  );
}
