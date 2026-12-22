import { Fragment, useId, useRef, useState, type FormEvent, type KeyboardEvent } from 'react';

import type { Ack, Command } from '../drive/transport.ts';
import type { Folded, MemoryEntry } from '../session/fold.ts';
import { authorityOf, opOf, refusalOf } from './sets.ts';
import { useHotEntries, useTarget } from './surface.tsx';
import './panel.css';
import './memory.css';

export interface MemoryProps {
  readonly entries: readonly Folded<MemoryEntry>[];
  /** Log position through which the person has acknowledged what landed. */
  readonly seenThrough?: number;
  /** Acknowledge everything that has landed so far. */
  readonly onSeen?: () => void;
  /** Where the operator's edits and flags go (#150): absent where the drive takes none (the canned script, a replay). */
  readonly act?: (command: Command) => Promise<Ack>;
  /** The operator can pin a fact here now: the session keeps working memory, and has not ended. */
  readonly pinnable?: boolean;
  /** The entries a mounted block or side call is wired to: kept mounted past a category's cap, so its lines reach them. */
  readonly linked?: ReadonlySet<string>;
}

/** Landed since the last ask, and not yet acknowledged. */
export function isUnseen(entry: MemoryEntry, seenThrough = -1): boolean {
  return entry.fresh && entry.state === 'live' && entry.landedAt > seenThrough;
}

/**
 * Working memory: the curated object that replaces "summarize this session".
 * Entries by category, what landed since the last ask marked fresh, and
 * what was superseded or retired kept visible, struck -- evicted from the
 * next render, never deleted.
 */
export function Memory({ entries, seenThrough = -1, onSeen, act, pinnable = false, linked }: MemoryProps) {
  const target = useTarget();
  const hot = useHotEntries();
  // A long session's categories hold hundreds of entries (a three-hour drive: 163 mechanical `files:` lines), and every
  // entry mounted is input latency. Each category shows its newest MEMORY_SHOWN, and any entry lit, linked to, wired or
  // pinned, until the person asks for the rest.
  const [whole, setWhole] = useState<ReadonlySet<string>>(new Set());
  const kept = (e: MemoryEntry) => hot.has(e.id) || target === `memory/${e.id}` || linked?.has(e.id) === true || (e.pinned === true && e.state === 'live');
  const live = entries.filter((e) => e.state === 'live').length;
  const fresh = entries.filter((e) => isUnseen(e, seenThrough)).length;
  const categories = [...new Set(entries.map((e) => e.category))];
  return (
    <section className="ex-panel ex-memory" aria-label="working memory">
      <header className="ex-memory__head">
        <span className="ex-memory__title">working memory</span>
        <span>{live} live</span>
        {fresh > 0 ? <span className="ex-memory__fresh">+{fresh} new</span> : null}
        {fresh > 0 && onSeen ? (
          <button type="button" className="ex-memory__seen" onClick={onSeen} title="mark what landed as seen">
            seen
          </button>
        ) : null}
      </header>
      {entries.length === 0 ? <p className="ex-memory__empty">The facts here stay with the model when its context is rebuilt.</p> : null}
      {act && pinnable ? <PinField act={act} /> : null}
      {categories.map((category) => {
        const listed = entries.filter((e) => e.category === category);
        const shown = shownOf(listed, whole.has(category ?? ''), kept);
        return (
          <div className="ex-memory__category" key={category ?? ''}>
            {/* The predecessor kept one flat list: an entry with no category is listed without a heading. */}
            {category !== undefined ? <h3>{category}</h3> : null}
            <ul>
              {shown
                .map((e) => (
                  <li
                    key={e.id}
                    id={`memory/${e.id}`}
                    data-target={target === `memory/${e.id}` ? '' : undefined}
                    data-hot={hot.has(e.id) ? '' : undefined}
                    className="ex-memory__entry"
                    data-state={e.state}
                    data-fresh={isUnseen(e, seenThrough) ? '' : undefined}
                    data-from={e.from.join(' ')}
                    data-needs={e.needs.join(' ')}
                    data-lane={e.lane}
                    data-pinned={e.pinned}
                    title={`${e.state}${e.authority ? ` · ${e.authority}` : ''} · last changed at log line ${e.by}`}
                  >
                    <span className="ex-memory__id">#{e.id}</span>
                    <span className="ex-memory__text">
                      {e.text}
                      {e.op !== undefined ? <span className="ex-memory__op">{opOf(e.op).label}</span> : null}
                      {/* Who vouches for it (the app audit, finding 7): observed, the model's own words, yours. */}
                      {e.pinned ? (
                        <span className="ex-memory__authority">pinned by you</span>
                      ) : e.authority !== undefined ? (
                        <span className="ex-memory__authority">{authorityOf(e.authority).label}</span>
                      ) : null}
                      {/* Where it came from, for every entry (the app audit's page walk, F8): the trunk's lane, or a fork's. An entry
                          whose authority is the operator's already says "kept by you", so its source word would say it twice; so
                          does a pin's. */}
                      {e.source !== undefined && e.authority !== 'operator' && !e.pinned ? (
                        <span className="ex-memory__source" title={sourceTitle(e.source)}>
                          {e.source}
                        </span>
                      ) : null}
                    </span>
                    {/* The operator's flag (#150), kept until a meditation addresses it; and the model's writes refused over their entry. */}
                    {e.flag !== undefined ? <span className="ex-memory__flag">flag · {e.flag}</span> : null}
                    {e.refusedWrites && e.refusedWrites.length > 0 ? (
                      <span className="ex-memory__refused" title="the model tried to change your entry, and was refused">
                        refused: {e.refusedWrites.map((w) => `${w.op} by ${w.by}`).join(', ')}
                      </span>
                    ) : null}
                    {/* The corrections of it waiting beside their turns (#1050), counted, each linked to its chip (F9). */}
                    {e.waiting && e.waiting.length > 0 ? (
                      <span className="ex-memory__waiting" title="the model's changes to your entry wait on you beside their turns">
                        {e.waiting.length === 1 ? 'a correction is waiting' : `${e.waiting.length} corrections waiting`}
                        {e.waiting.map((seq, i) => (
                          <a key={seq} href={`#correction-${seq}`} aria-label={`correction ${i + 1} of ${e.waiting!.length}`}>
                            {e.waiting!.length === 1 ? '' : ` ${i + 1}`}
                          </a>
                        ))}
                      </span>
                    ) : null}
                    {act && e.state === 'live' ? <EntryActions id={e.id} text={e.text} act={act} yours={e.lane === 'operator' || e.authority === 'operator'} /> : null}
                  </li>
                ))}
            </ul>
            {shown.length < listed.length ? (
              <button type="button" className="ex-memory__more" onClick={() => setWhole((prev) => new Set([...prev, category ?? '']))}>
                show {listed.length - shown.length} earlier {category !== undefined ? `in ${category}` : 'entries'}
              </button>
            ) : null}
          </div>
        );
      })}
    </section>
  );
}

/** How many of a category's entries are mounted until the person asks for the rest. */
export const MEMORY_SHOWN = 40;

/** A category's entries as mounted: all of them when `whole`, else its newest MEMORY_SHOWN and every one `kept` keeps. */
function shownOf<T>(listed: readonly T[], whole: boolean, kept: (entry: T) => boolean): readonly T[] {
  if (whole || listed.length <= MEMORY_SHOWN) return listed;
  const from = listed.length - MEMORY_SHOWN;
  return listed.filter((entry, i) => i >= from || kept(entry));
}

/** What an entry's source word means, on hover. */
function sourceTitle(source: string): string {
  switch (source) {
    case 'operator':
      return 'kept by you';
    case 'self-capture':
      return "the model's own note, written as it went";
    case 'mechanical':
      return 'written by the harness, from the commands that ran';
    default:
      return `written by ${/^[aeiou]/.test(source) ? 'an' : 'a'} ${source} fork`;
  }
}

/** Enter submits a form of the operator's words, and Shift+Enter is a new line. Not while an input method composes. */
function onEnter(submit: () => void) {
  return (e: KeyboardEvent<HTMLTextAreaElement>) => {
    if (e.key !== 'Enter' || e.shiftKey || e.nativeEvent.isComposing) return;
    e.preventDefault();
    submit();
  };
}

/**
 * Pin a fact: the operator writes it here in their own words, over as many lines as they like, and it is an entry of
 * theirs. The model is told of it with their next ask. What the drive refuses is said in place, and the words stay.
 */
function PinField({ act }: { readonly act: (command: Command) => Promise<Ack> }) {
  const field = useId();
  const [text, setText] = useState('');
  const [refused, setRefused] = useState<string>();
  // One out and not yet answered: a second Enter pins nothing until it is.
  const sending = useRef(false);
  const pin = async () => {
    if (text.trim() === '' || sending.current) return;
    sending.current = true;
    try {
      const ack = await act({ kind: 'pin', text: text.trimEnd() });
      if (ack.ok) {
        setText('');
        setRefused(undefined);
      } else setRefused(refusalOf(ack.refused).label);
    } finally {
      sending.current = false;
    }
  };
  const submit = (e: FormEvent) => {
    e.preventDefault();
    void pin();
  };
  return (
    <form className="ex-memory__pin" onSubmit={submit}>
      <label htmlFor={field}>Pin a fact</label>
      <textarea id={field} rows={2} value={text} placeholder="The model learns it with your next message, and keeps it until you retire it." onChange={(e) => setText(e.target.value)} onKeyDown={onEnter(() => void pin())} />
      <button type="submit" disabled={text.trim() === ''} title="Enter pins it, and Shift+Enter starts a new line">
        pin
      </button>
      {refused ? <span className="ex-memory__refusal" role="alert">{refused}</span> : null}
    </form>
  );
}

/** How long "retire it?" shows before a press answers it. */
const RETIRE_CONFIRM_AFTER_MS = 500;

/**
 * The operator's hand on one live entry (#150): rewrite it -- it supersedes, and the model may not overwrite it -- or
 * flag it with a note a meditation will address. Each answer the drive refuses is said in place.
 */
function EntryActions({ id, text, act, yours }: { readonly id: string; readonly text: string; readonly act: (command: Command) => Promise<Ack>; readonly yours: boolean }) {
  const [mode, setMode] = useState<'none' | 'edit' | 'flag'>('none');
  const [retiring, setRetiring] = useState(false);
  const retireArmedAt = useRef(0);
  const [draft, setDraft] = useState(text);
  const [note, setNote] = useState('');
  const [refused, setRefused] = useState<string>();
  const send = async (command: Command) => {
    const ack = await act(command);
    if (ack.ok) {
      setMode('none');
      setRefused(undefined);
    } else setRefused(refusalOf(ack.refused).label);
  };
  // A form, so Return submits whichever mode is open; each control is named with its entry, so one query finds one.
  const save = () => void send({ kind: 'edit-entry', id, content: draft.trim() });
  const submit = (e: FormEvent) => {
    e.preventDefault();
    if (mode === 'edit') save();
    else if (mode === 'flag') void send({ kind: 'flag-entry', id, note: note.trim() });
  };
  return (
    <form className="ex-memory__actions" onSubmit={submit}>
      {/* Each mode's controls keyed apart: unkeyed, React reused the `flag` button as the flag mode's submit button at
          the same position, and the click that opened the mode submitted an empty flag. */}
      {mode === 'edit' ? (
        <Fragment key="edit">
          {/* As many lines as the entry has: a one-line field would drop its line breaks. */}
          <textarea
            aria-label={`Edit ${id}`}
            rows={Math.min(8, draft.split('\n').length)}
            value={draft}
            autoFocus
            onFocus={(e) => e.currentTarget.select()}
            onChange={(e) => setDraft(e.target.value)}
            onKeyDown={onEnter(save)}
          />
          <button type="submit" data-action="save" aria-label={`Save edit ${id}`}>
            save
          </button>
          <button type="button" aria-label={`Cancel edit ${id}`} onClick={() => setMode('none')}>
            cancel
          </button>
        </Fragment>
      ) : mode === 'flag' ? (
        <Fragment key="flag">
          <input type="text" aria-label={`Flag ${id}`} value={note} placeholder="what is wrong with it?" autoFocus onChange={(e) => setNote(e.target.value)} />
          <button type="submit" data-action="send-flag" aria-label={`Send flag ${id}`}>
            flag
          </button>
          <button type="button" aria-label={`Cancel flag ${id}`} onClick={() => setMode('none')}>
            cancel
          </button>
        </Fragment>
      ) : (
        <Fragment key="none">
          <button type="button" data-action="edit" aria-label={`Edit ${id}`} title="rewrite this entry: yours supersedes it, and the model may not overwrite it" onClick={() => (setDraft(text), setMode('edit'))}>
            edit
          </button>
          <button type="button" data-action="flag" aria-label={`Flag ${id}`} title="flag this entry with a note: the next meditation addresses it" onClick={() => setMode('flag')}>
            flag
          </button>
          {/* The operator's retire of their own entry (#1050): it stops mattering, and is kept. The first press asks, a
              second one -- after the question could be read -- retires (the app audit's page walk, F11), as end does. */}
          {yours ? (
            <button
              type="button"
              data-action="retire"
              data-armed={retiring || undefined}
              aria-label={`Retire ${id}`}
              title="retire this entry of yours: it stops mattering, and is kept"
              onClick={() => {
                if (!retiring) {
                  retireArmedAt.current = performance.now();
                  return setRetiring(true);
                }
                if (performance.now() - retireArmedAt.current < RETIRE_CONFIRM_AFTER_MS) return;
                setRetiring(false);
                void send({ kind: 'retire-entry', id });
              }}
              onBlur={() => setRetiring(false)}
            >
              {retiring ? 'retire it?' : 'retire'}
            </button>
          ) : null}
        </Fragment>
      )}
      {refused ? <span className="ex-memory__refusal">{refused}</span> : null}
    </form>
  );
}
