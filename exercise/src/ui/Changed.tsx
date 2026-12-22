import type { Session } from '../session/fold.ts';
import { count } from './format.ts';
import { changesOf } from './work.ts';

/**
 * The files this session changed through `edit` and `write`, opened from the header: each path with how many calls
 * changed it and the lines they put in and took out, and a link to the last call that changed it. A change made through
 * `bash` is not here, and the list says so. A session that never called either shows nothing.
 */
export function ChangedFiles({ session }: { readonly session: Pick<Session, 'eras'> }) {
  const changes = changesOf(session);
  if (changes.length === 0) return null;
  return (
    <details className="ex-header__item ex-changed">
      <summary title="the files the model changed with edit and write">
        {count(changes.length)} {changes.length === 1 ? 'file' : 'files'} changed
      </summary>
      <div className="ex-changed__panel">
        <ul className="ex-changed__list" aria-label="files changed through edit and write">
          {changes.map((change) => (
            <li key={change.path} className="ex-changed__row">
              <a className="ex-changed__path" href={`#${change.last}`} title="go to the last call that changed it" onClick={(e) => e.currentTarget.closest('details')?.removeAttribute('open')}>
                {change.path}
              </a>
              <span className="ex-changed__edits">
                {count(change.edits)} {change.edits === 1 ? 'edit' : 'edits'}
              </span>
              <span className="ex-changed__lines">
                <span aria-hidden="true">
                  <span className="ex-tool__added">+{count(change.added)}</span> <span className="ex-tool__removed">−{count(change.removed)}</span>
                </span>
                <span className="ex-diff__said">{`${change.added} lines added, ${change.removed} lines taken out${change.overwritten ? ', not counting the lines an overwrite replaced' : ''}`}</span>
                {change.overwritten ? <span title="a write replaced the whole file and does not say how many lines it took out"> or more</span> : null}
                {change.replaceAll ? <span title="an edit replaced every occurrence: its lines are counted once, as the call wrote them"> per occurrence</span> : null}
              </span>
            </li>
          ))}
        </ul>
        <p className="ex-changed__note">Only calls to edit and write are listed. A change made through bash is not.</p>
      </div>
    </details>
  );
}
