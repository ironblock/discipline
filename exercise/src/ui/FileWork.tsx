import type { DiffLine, Row } from './diff.ts';
import './filework.css';

/** The lines of an `edit` or a `write` that show before the block is opened, and the unchanged lines kept around a change. */
export const FILE_PEEK = 12;
export const AROUND = 3;

/** What the sign says to a screen reader: the sign itself is a picture of it. */
const SAID = { '+': 'added: ', '-': 'removed: ', ' ': '' } as const;

/**
 * An `edit` call as a diff: the lines it took out and put in, each with a sign as well as a colour, and a few
 * unchanged lines around them where the call's own strings hold them. Rows past `shown` are not drawn.
 */
export function Diff({ rows, shown, path, notApplied = false }: { readonly rows: readonly Row[]; readonly shown: number; readonly path: string; readonly notApplied?: boolean }) {
  return (
    <div className="ex-diff" role="group" aria-label={notApplied ? `changes to ${path} that were not made` : `changes to ${path}`} data-applied={notApplied ? 'no' : undefined}>
      {rows.slice(0, shown).map((row, i) =>
        row.sign === '…' ? (
          <div key={i} className="ex-diff__skip">
            … {row.skipped} unchanged {row.skipped === 1 ? 'line' : 'lines'}
          </div>
        ) : (
          <Line key={i} line={row} />
        ),
      )}
    </div>
  );
}

function Line({ line }: { readonly line: DiffLine }) {
  const Mark = line.sign === '+' ? 'ins' : line.sign === '-' ? 'del' : 'span';
  return (
    <Mark className="ex-diff__line" data-sign={line.sign === ' ' ? 'same' : line.sign === '+' ? 'add' : 'del'}>
      <span className="ex-diff__sign" aria-hidden="true">
        {line.sign}
      </span>
      <span className="ex-diff__said">{SAID[line.sign]}</span>
      {line.text}
    </Mark>
  );
}

/** A file that a `write` call made, or WAITS to make, as its text: the first lines until opened. `lines` is split once by the caller, not per render. */
export function Written({ lines, shown, path, notApplied = false, waits = false }: { readonly lines: readonly string[]; readonly shown: number; readonly path: string; readonly notApplied?: boolean; readonly waits?: boolean }) {
  return (
    <pre className="ex-written" role="group" aria-label={`the text ${waits ? 'for' : notApplied ? 'that was not written to' : 'written to'} ${path}`} data-applied={notApplied ? 'no' : undefined}>
      {lines.slice(0, shown).join('\n')}
      {lines.length > shown ? <span className="ex-tool__clip">{'\n'}…</span> : null}
    </pre>
  );
}
