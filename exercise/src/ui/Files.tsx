import { createContext, useContext, useEffect, useState } from 'react';

import { read } from '../drive/files.ts';
import type { Checked, FileSource } from '../drive/files.ts';
import type { FileRef } from '../drive/log.ts';
import { picturesIn } from '../session/fold.ts';
import { rowsOf } from './diff.ts';
import type { Row } from './diff.ts';
import { size } from './format.ts';
import { picturesRefused } from './plain.ts';
import './files.css';

/** Where this session's files are read from, by digest (#372). Absent: none can be. */
export const FilesContext = createContext<FileSource | undefined>(undefined);

/**
 * The files a tool call's result is (#372): each by its reference -- path,
 * media type, size, digest -- and an image drawn from its bytes once they hash
 * to its digest (`files.ts`), never from its path. What cannot be drawn says
 * why, under the reference: withheld from the publication, not found, bytes
 * that are not the digest, bytes that do not open as an image, or a source
 * that cannot be asked. UNSEEN is what the server said as it refused the pictures,
 * where the model did not get them.
 */
export function FileResults({ files, label = 'the files it wrote', unseen }: { readonly files: readonly FileRef[]; readonly label?: string; readonly unseen?: string | undefined }) {
  return (
    <>
      <ul className="ex-files" aria-label={label}>
        {files.map((file) => (
          <li key={`${file.sha256}/${file.path}`} className="ex-file">
            {file.media_type.startsWith('image/') ? <CheckedImage file={file} /> : null}
            <span className="ex-file__ref" title={`sha256 ${file.sha256}`}>
              {file.path} · {file.media_type} · {size(file.bytes)} · {file.sha256.slice(0, 12)}
            </span>
          </li>
        ))}
      </ul>
      {unseen !== undefined ? <Unseen says={picturesRefused(picturesIn(files))} said={unseen} /> : null}
    </>
  );
}

/** Which pictures the model does not have, as the line SAYS it, and what the server SAID as it refused them. */
export function Unseen({ says, said }: { readonly says: string; readonly said: string }) {
  return <p className="ex-files__unseen">{said === '' ? says : `${says} The server said: ${said}`}</p>;
}

export type Reading = { readonly kind: 'reading' } | { readonly kind: 'unreadable' } | { readonly kind: 'unopened' } | Checked;

/** What the surface says of a file it does not draw: the word, and the digest where the digest is the point. */
export function said(reading: Exclude<Reading, { readonly kind: 'shown' }>, file: Pick<FileRef, 'sha256'>): string {
  switch (reading.kind) {
    case 'reading':
      return 'reading…';
    case 'unreadable':
      return 'not readable here: this session has no files';
    case 'withheld':
      return 'withheld: its recording does not declare it clean, so it is not published';
    case 'unopened':
      return 'there was a picture here, and its file does not open';
    case 'not-found':
      return `there was a picture here, and its file is missing: ${file.sha256}`;
    case 'mismatch':
      return `refused: the bytes are not ${file.sha256} (they are ${reading.got})`;
    case 'unreachable':
      return `not read: ${reading.why}`;
  }
}

/** An image's bytes, read from the session's files and checked against its digest: the address to draw it from once they are, and what is known until then. UNOPENED is for the picture to say that it is none. */
export function useImage(file: FileRef): { readonly reading: Reading; readonly url: string | undefined; readonly unopened: () => void } {
  const source = useContext(FilesContext);
  const [reading, setReading] = useState<Reading>(source ? { kind: 'reading' } : { kind: 'unreadable' });
  const [url, setUrl] = useState<string | undefined>(undefined);
  useEffect(() => {
    if (!source) return setReading({ kind: 'unreadable' });
    let live = true;
    let made: string | undefined;
    setReading({ kind: 'reading' });
    void read(file, source).then((checked) => {
      if (!live) return;
      if (checked.kind === 'shown') {
        made = URL.createObjectURL(new Blob([checked.bytes as Uint8Array<ArrayBuffer>], { type: file.media_type }));
        setUrl(made);
      }
      setReading(checked);
    });
    return () => {
      live = false;
      if (made) URL.revokeObjectURL(made);
      setUrl(undefined);
    };
  }, [file, source]);
  return { reading, url, unopened: () => setReading({ kind: 'unopened' }) };
}

/** The changed lines of the file PATH in BYTES, which name each file of a turn with its own (`files.changed`, log v59). */
function linesFor(path: string, bytes: Uint8Array): Row[] | undefined {
  try {
    const lines = (JSON.parse(new TextDecoder().decode(bytes)) as Readonly<Record<string, unknown>>)[path];
    return typeof lines === 'string' ? rowsOf(lines) : undefined;
  } catch {
    return undefined;
  }
}

/**
 * The changed lines of the file PATH, read from the session's files KEPT, each a turn's, and checked against its digest: the
 * rows of each turn. `reading` until they are here, and nothing where one of them cannot be had.
 */
export function useChangedLines(path: string, kept: readonly string[]): readonly (readonly Row[])[] | 'reading' | undefined {
  const source = useContext(FilesContext);
  const [turns, setTurns] = useState<readonly (readonly Row[])[] | 'reading' | undefined>('reading');
  const named = kept.join(' ');
  useEffect(() => {
    if (!source || named === '') return setTurns(undefined);
    let live = true;
    setTurns('reading');
    void Promise.all(named.split(' ').map((sha256) => read({ sha256 }, source))).then((all) => {
      if (!live) return;
      const rows = all.map((checked) => (checked.kind === 'shown' ? linesFor(path, checked.bytes) : undefined));
      setTurns(rows.every((turn) => turn !== undefined) ? rows : undefined);
    });
    return () => {
      live = false;
    };
  }, [source, named, path]);
  return turns;
}

function CheckedImage({ file }: { readonly file: FileRef }) {
  const { reading, url, unopened } = useImage(file);
  if (reading.kind === 'shown' && url) return <img className="ex-file__image" src={url} alt={file.path} data-sha256={file.sha256} onError={unopened} />;
  return (
    <span className="ex-file__unshown" data-reading={reading.kind} role={reading.kind === 'not-found' || reading.kind === 'mismatch' ? 'alert' : undefined}>
      {reading.kind === 'shown' ? 'reading…' : said(reading, file)}
    </span>
  );
}
