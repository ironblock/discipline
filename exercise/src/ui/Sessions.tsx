import { useEffect, useRef, useState } from 'react';
import type { FormEvent, KeyboardEvent } from 'react';

import { sentenceOf } from '../drive/shell.ts';
import type { KeptSession, Shell } from '../drive/shell.ts';
import { GO_ON, useGoOn } from './goOn.ts';
import { factsOf, holds } from './sessions.ts';
import './sessions.css';

/** Where the page keeps the words in its field, for the way back from a session that was opened with them. */
const FIND_KEY = 'exercise.sessions.find';

/**
 * The kept sessions, newest first. A person finds one by typing words that stand in it, opens it to read, or goes on with
 * it in a new session. The one that runs now is marked, and opening it goes back to it, as Cancel does. Back FROM a
 * session, the person is where they were in the list.
 */
export function Sessions({ from, shell }: { readonly from: string | null; readonly shell: Shell }) {
  const [listed, setListed] = useState<readonly KeptSession[]>();
  const [why, setWhy] = useState<string>();
  const [find, setFind] = useState(() => (from === null ? '' : keptWords()));
  // The day it is, for the whole of the page's life: the words that say when a session began do not change under a reader.
  const [now] = useState(() => Date.now());
  const list = useRef<HTMLUListElement>(null);
  const said = (asked: Promise<void>) => void asked.catch((why: unknown) => setWhy(sentenceOf(why)));
  const { starting, goOn } = useGoOn(shell, setWhy);

  useEffect(() => {
    let gone = false;
    shell.sessions().then(
      (sessions) => (gone ? undefined : setListed(sessions)),
      (why: unknown) => (gone ? undefined : setWhy(sentenceOf(why))),
    );
    return () => {
      gone = true;
    };
  }, [shell]);
  useEffect(() => {
    if (listed && from !== null) list.current?.querySelector<HTMLElement>(`[data-session="${CSS.escape(from)}"]`)?.focus();
  }, [listed, from]);

  // One in which nothing was asked has nothing to read. The one that runs is there all the same.
  const kept = listed?.filter((session) => session.ask !== null || session.running) ?? [];
  const shown = kept.filter((session) => holds(session, find, now));
  const open = (session: KeptSession) => {
    if (session.running) return said(shell.goBack());
    keepWords(find);
    said(shell.read(session.id));
  };
  const openFirst = (e: FormEvent) => {
    e.preventDefault();
    if (shown[0]) open(shown[0]);
  };
  /** The arrows go from the field down through the sessions, and back up to it. */
  const step = (e: KeyboardEvent<HTMLElement>) => {
    const by = e.key === 'ArrowDown' ? 1 : e.key === 'ArrowUp' ? -1 : 0;
    if (by === 0) return;
    const stops = [...e.currentTarget.querySelectorAll<HTMLElement>('input, .ex-sessions__open')];
    const at = stops.findIndex((stop) => stop === e.target || stop.closest('li')?.contains(e.target as Node));
    e.preventDefault();
    stops[at + by]?.focus();
  };

  return (
    <form className="ex-sessions" aria-labelledby="ex-sessions-title" onSubmit={openFirst} onKeyDown={step}>
      <h1 className="ex-shell__title" id="ex-sessions-title">
        Sessions
      </h1>
      <input
        type="search"
        autoFocus
        aria-label="Find a session"
        placeholder="Find a session by its first words, its project, its model or its day"
        autoComplete="off"
        autoCorrect="off"
        spellCheck={false}
        value={find}
        onChange={(e) => setFind(e.target.value)}
      />
      <p className="ex-sessions__count" role="status">
        {listed === undefined ? (why === undefined ? 'Reading the sessions…' : '') : count(shown.length, kept.length)}
      </p>
      {why !== undefined ? (
        <p className="ex-shell__why" role="alert">
          {why}
        </p>
      ) : null}
      {shown.length > 0 ? (
        <ul className="ex-sessions__list" ref={list}>
          {shown.map((session) => (
            <Entry
              key={session.id}
              session={session}
              earlier={session.from === null ? undefined : listed?.find((kept) => kept.began === session.from)}
              now={now}
              starting={starting}
              onOpen={() => open(session)}
              onGoOn={() => goOn(session.id)}
              onShowFolder={() => said(shell.showFolder(session.id))}
            />
          ))}
        </ul>
      ) : null}
      {listed !== undefined && kept.length > 0 ? (
        <p className="ex-sessions__count">
          <strong>Go on</strong> {GO_ON}
          {kept.length < listed.length ? ' Sessions in which nothing was asked are not listed.' : null}
        </p>
      ) : null}
      <div className="ex-shell__actions">
        <button type="button" onClick={() => said(shell.goBack())}>
          Cancel
        </button>
      </div>
    </form>
  );
}

/**
 * One session: its first words, which open it, with what else is known of it under them. One that goes on from an EARLIER
 * one names it, since the two are one piece of work.
 */
function Entry({
  session,
  earlier,
  now,
  starting,
  onOpen,
  onGoOn,
  onShowFolder,
}: {
  readonly session: KeptSession;
  readonly earlier: KeptSession | undefined;
  readonly now: number;
  readonly starting: boolean;
  readonly onOpen: () => void;
  readonly onGoOn: () => void;
  readonly onShowFolder: () => void;
}) {
  const words = `ex-session-${session.id}`;
  return (
    <li className="ex-sessions__entry" data-running={session.running ? '' : undefined}>
      <button type="button" className="ex-sessions__open" data-session={session.id} onClick={onOpen}>
        <span className="ex-sessions__ask" id={words}>
          {session.ask ?? 'Nothing has been asked yet.'}
        </span>
        <span className="ex-sessions__facts" title={session.folder ?? undefined}>
          {session.running ? <strong>running now · </strong> : null}
          {session.waits ? <strong className="ex-sessions__waits">a command waits for your approval · </strong> : null}
          {factsOf(session, now).join(' · ')}
        </span>
        {earlier?.ask != null ? <span className="ex-sessions__facts">It goes on from “{earlier.ask}”.</span> : null}
        {session.whyNot !== null && !session.running ? <span className="ex-sessions__facts">It cannot go on. {session.whyNot}</span> : null}
      </button>
      {session.whyNot === null && !session.running ? (
        <button type="button" aria-describedby={words} aria-disabled={starting} onClick={onGoOn}>
          Go on
        </button>
      ) : null}
      <button type="button" aria-describedby={words} onClick={onShowFolder}>
        Show in Finder
      </button>
    </li>
  );
}

/** How many sessions the list shows, of how many. */
function count(shown: number, kept: number): string {
  if (kept === 0) return 'No session is kept yet. The app keeps each session that you start.';
  if (shown === 0) return 'No session holds all of these words.';
  if (shown < kept) return `${shown} of ${kept} sessions`;
  return kept === 1 ? '1 session' : `${kept} sessions`;
}

/** The words that were in the field when a session was opened from the list. */
function keptWords(): string {
  try {
    return sessionStorage.getItem(FIND_KEY) ?? '';
  } catch {
    return '';
  }
}

function keepWords(find: string): void {
  try {
    sessionStorage.setItem(FIND_KEY, find);
  } catch {
    // No session storage here: the way back leads to the whole list.
  }
}
