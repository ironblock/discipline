import { useState } from 'react';

import { sentenceOf } from '../drive/shell.ts';
import type { Session } from '../session/fold.ts';
import { goesOnFrom } from './sessions.ts';

/**
 * Where a session begins that goes on from an earlier one: the model has what was said there, and this page does not
 * show it. Where the page can open the earlier one (ONREAD, the desktop app), it is a click away.
 */
export function GoesOn({ from, onRead }: { readonly from: NonNullable<Session['goesOnFrom']>; readonly onRead?: () => Promise<void> }) {
  const [refused, setRefused] = useState<string>();
  return (
    <div className="ex-goes-on" role="note">
      <p>{goesOnFrom(from, Date.now())}</p>
      {onRead ? (
        <button type="button" onClick={() => void onRead().catch((why: unknown) => setRefused(sentenceOf(why)))}>
          Read the earlier session
        </button>
      ) : null}
      {refused !== undefined ? <p role="alert">{refused}</p> : null}
    </div>
  );
}

/** The way from a page on which nothing is said yet to the sessions that the desktop app has kept. */
export function EarlierSessions({ onOpen }: { readonly onOpen: () => Promise<void> }) {
  const [refused, setRefused] = useState<string>();
  return (
    <div className="ex-earlier-sessions">
      <button type="button" className="ex-push" onClick={() => void onOpen().catch((why: unknown) => setRefused(sentenceOf(why)))}>
        Earlier sessions
      </button>
      {refused !== undefined ? <p role="alert">{refused}</p> : null}
    </div>
  );
}
