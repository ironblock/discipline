import type { Session } from '../session/fold.ts';
import { linesSaid } from './diff.ts';
import { count } from './format.ts';
import { changesOf, leavesOut } from './work.ts';

/**
 * The files this session changed, opened from the header: each path with how many calls of `edit` and `write` changed it,
 * the lines that went in and out, and a link to the last call that changed it, or to the last one of the turn that did. Where
 * the log does not name what `bash` changed, the list says so. A session that changed nothing shows nothing.
 */
export function ChangedFiles({ session }: { readonly session: Pick<Session, 'eras' | 'filesChanged'> }) {
  const changes = changesOf(session);
  const partly = leavesOut(session.eras.flatMap((era) => era.nodes), session.filesChanged);
  if (changes.length === 0) return null;
  return (
    <details className="ex-header__item ex-changed">
      <summary title="the files the model changed">
        {count(changes.length)} {changes.length === 1 ? 'file' : 'files'} changed
      </summary>
      <div className="ex-changed__panel">
        <ul className="ex-changed__list" aria-label="files changed">
          {changes.map((change) => (
            <li key={change.path} className="ex-changed__row">
              <a className="ex-changed__path" href={`#${change.last}`} title="go to the last call that changed it" onClick={(e) => e.currentTarget.closest('details')?.removeAttribute('open')}>
                {change.path}
              </a>
              <span className="ex-changed__edits">
                {change.became === 'gone' ? 'deleted' : change.edits === 0 ? 'by a command' : `${count(change.edits)} ${change.edits === 1 ? 'edit' : 'edits'}`}
              </span>
              <span className="ex-changed__lines">
                <span aria-hidden="true">
                  <span className="ex-tool__added">+{count(change.added)}</span> <span className="ex-tool__removed">−{count(change.removed)}</span>
                </span>
                <span className="ex-diff__said">{`${linesSaid(change.added, change.removed)}${change.overwritten ? ', not counting the lines an overwrite replaced' : ''}`}</span>
                {change.overwritten ? <span title="a write replaced the whole file and does not say how many lines it took out"> or more</span> : null}
                {change.replaceAll ? <span title="an edit replaced every occurrence: its lines are counted once, as the call wrote them"> per occurrence</span> : null}
              </span>
            </li>
          ))}
        </ul>
        {partly ? <p className="ex-changed__note">Some changes made through bash are not listed.</p> : null}
      </div>
    </details>
  );
}
