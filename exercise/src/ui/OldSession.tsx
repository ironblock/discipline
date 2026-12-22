import { useContext, useEffect, useMemo, useState } from 'react';
import type { CSSProperties } from 'react';

import type { FileSource } from '../drive/files.ts';
import { sentenceOf } from '../drive/shell.ts';
import type { Shell } from '../drive/shell.ts';
import { oldSession } from '../session/old.ts';
import type { OldSession as Opened } from '../session/old.ts';
import { Pinned } from './Pinned.tsx';
import { SessionView } from './SessionView.tsx';
import { projectOf, when } from './sessions.ts';
import type { Surface } from './surface.tsx';
import { Titlebar } from './titlebar.ts';
import './sessions.css';

/**
 * An old session, to read: drawn from its log by the parts that draw a live one, with no drive behind it and no box to
 * ask in. The bar over it says that it is an old one, whose it was and when, and leads back to the list. The page asks
 * the shell for the session that the person opened, and names none.
 */
export function OldSession({ folder, began, shell }: { readonly folder: string | null; readonly began: number; readonly shell: Shell }) {
  const [opened, setOpened] = useState<Opened>();
  const [why, setWhy] = useState<string>();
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
  const project = projectOf(folder);
  return (
    <div className="ex-old">
      <Pinned className="ex-old__bar" data-tauri-drag-region="" style={{ '--ex-titlebar-inset': `${titlebar ?? 0}px` } as CSSProperties}>
        <button type="button" onClick={() => void shell.goBack()}>
          Back to the list
        </button>
        <p title={folder ?? undefined}>
          This is an old session{project !== undefined ? <> of <strong>{project}</strong></> : null}. It began {when(began, Date.now())}.
          {opened?.cut === true ? ' It stopped while the model was at work.' : null}
        </p>
      </Pinned>
      {opened ? (
        <Titlebar.Provider value={undefined}>
          <SessionView session={opened.session} surface={surface} onSurface={setSurface} follow files={files} />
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
