import { useContext, useEffect, useMemo, useState } from 'react';
import type { CSSProperties } from 'react';

import type { FileSource } from '../drive/files.ts';
import { sentenceOf } from '../drive/shell.ts';
import type { Shell } from '../drive/shell.ts';
import type { ShellPage } from '../drive/shellPage.ts';
import { oldSession } from '../session/old.ts';
import type { OldSession as Opened } from '../session/old.ts';
import { GO_ON, useGoOn } from './goOn.ts';
import { Pinned } from './Pinned.tsx';
import { SessionView } from './SessionView.tsx';
import { projectOf, when } from './sessions.ts';
import type { Surface } from './surface.tsx';
import { Titlebar } from './titlebar.ts';
import './sessions.css';

/**
 * An old session, to read: drawn from its log by the parts that draw a live one, with no drive behind it and no box to
 * ask in. The bar over it says that it is an old one, whose it was and when, leads back to where it was opened from, and
 * goes on with it in a new session. The page asks the shell for the session that the person opened, and names none.
 */
export function OldSession({ old, shell }: { readonly old: Extract<ShellPage, { kind: 'old' }>; readonly shell: Shell }) {
  const [opened, setOpened] = useState<Opened>();
  const [why, setWhy] = useState<string>();
  const [refused, setRefused] = useState<string>();
  const { starting, goOn } = useGoOn(shell, setRefused);
  const [surface, setSurface] = useState<Surface>({ curtain: true, gaps: false });
  const files = useMemo<FileSource>(
    () => (sha256) =>
      shell.oldFile(sha256).then(
        (bytes) => ({ kind: 'bytes', bytes: new Uint8Array(bytes) }),
        () => ({ kind: 'not-found' }),
      ),
    [shell],
  );
  useEffect(() => {
    let gone = false;
    shell
      .oldLog()
      .then(oldSession)
      .then(
        (session) => (gone ? undefined : setOpened(session)),
        (why: unknown) => (gone ? undefined : setWhy(sentenceOf(why))),
      );
    return () => {
      gone = true;
    };
  }, [shell]);

  // The bar is this page's top edge, so it is what moves the window and what clears the traffic lights.
  const titlebar = useContext(Titlebar);
  const project = projectOf(old.folder);
  return (
    <div className="ex-old">
      <Pinned className="ex-old__bar" data-tauri-drag-region="" style={{ '--ex-titlebar-inset': `${titlebar ?? 0}px` } as CSSProperties}>
        <button type="button" onClick={() => void shell.goBack()}>
          {old.back === 'list' ? 'Back to the list' : 'Back'}
        </button>
        <p title={old.folder ?? undefined}>
          This is an old session{project !== undefined ? <> of <strong>{project}</strong></> : null}. It began {when(old.began, Date.now())}.
          {opened?.cut === true ? ' It stopped while the model was at work.' : null}
          {old.whyNot !== null ? ` It cannot go on. ${old.whyNot}` : null}
        </p>
        {old.whyNot === null ? (
          <button type="button" className="ex-old__go" title={`Go on ${GO_ON}`} aria-disabled={starting} onClick={() => goOn(null)}>
            {starting ? 'Starting…' : 'Go on'}
          </button>
        ) : null}
        {refused !== undefined ? (
          <p className="ex-shell__why" role="alert">
            {refused}
          </p>
        ) : null}
      </Pinned>
      {opened ? (
        <Titlebar.Provider value={undefined}>
          <SessionView session={opened.session} surface={surface} onSurface={setSurface} follow files={files} onReadEarlier={() => shell.readEarlier()} />
        </Titlebar.Provider>
      ) : why !== undefined ? (
        <p className="ex-old__said ex-shell__why" role="alert">
          {why}
        </p>
      ) : (
        <p className="ex-old__said" role="status">
          Opening the session…
        </p>
      )}
    </div>
  );
}
