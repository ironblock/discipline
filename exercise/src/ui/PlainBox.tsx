import { useEffect, useId, useRef } from 'react';
import type { MouseEvent, ReactNode, RefObject } from 'react';

import type { AsksFirst, Disposition } from '../drive/transport.ts';
import { count } from './format.ts';
import { NOT_LOOKED_AT, staysBecause, staysElsewhere } from './plain.ts';
import { Segments } from './Segments.tsx';
import { composes, CONFIRM_AFTER_MS } from './typing.ts';

/**
 * What the box of the plain page draws of its own (`Composer.tsx`, which holds what the box does): the questions over it,
 * the tangent that is open, and the row of buttons.
 */

/**
 * What a press of a button DOES. The second half of a double click does nothing: by then the page may have put something
 * else under the pointer. And the mouse takes the keyboard from nobody, so whoever writes in the box goes on there: WebKit
 * would leave the focus nowhere. The box's own buttons put it into their FIELD.
 */
export const press = (does?: () => void, field?: RefObject<HTMLElement | null>) => ({
  onMouseDown: (e: MouseEvent) => {
    e.preventDefault();
    field?.current?.focus({ preventScroll: true });
  },
  onClick: (e: MouseEvent) => {
    if (e.detail < 2) does?.();
  },
});

/** A question to the person, over the box: what it is about, and an answer on each button. */
export function Question({ title, label, children, answers, why, opened = false }: {
  readonly title: string;
  /** What a screen reader says of it. */
  readonly label: string;
  readonly children?: ReactNode;
  readonly answers: readonly { readonly says: string; readonly title?: string; readonly apart?: true; readonly disabled?: boolean; readonly onPick: () => void }[];
  /** Why the last answer was not taken. */
  readonly why?: string | undefined;
  /** The person opened it themselves, so the keyboard goes to it. One that comes by itself takes nobody away from the box. */
  readonly opened?: boolean;
}) {
  const asked = useRef<HTMLElement>(null);
  const about = useId();
  // Before it could be read, a press was meant for what stood there: another button, or the question before this one. Right
  // after an answer, it is the second half of a double click. The time says both. The browser counts the clicks of someone
  // who presses on and on as one long double click, so its count (`press`) would never let them answer.
  const since = useRef(performance.now());
  const answered = (onPick: () => void) => () => {
    if (performance.now() - since.current < CONFIRM_AFTER_MS) return;
    since.current = performance.now();
    onPick();
  };
  useEffect(() => {
    // To a choice, or to the question itself, and never to an answer: whoever begins to type would press that with a space.
    if (opened) (asked.current?.querySelector<HTMLElement>('input:checked') ?? asked.current)?.focus({ preventScroll: true });
  }, []);
  return (
    <section ref={asked} className="ex-question" role="alertdialog" aria-label={label} aria-describedby={about} tabIndex={-1}>
      <h2>{title}</h2>
      <div id={about} className="ex-question__about">
        {children}
      </div>
      <div className="ex-question__answers">
        {answers.map((answer) => (
          <button key={answer.says} type="button" className="ex-push" title={answer.title} disabled={answer.disabled} data-apart={answer.apart ? '' : undefined} onMouseDown={(e) => e.preventDefault()} onClick={answered(answer.onPick)}>
            {answer.says}
          </button>
        ))}
      </div>
      {why !== undefined ? <p role="alert">{why}</p> : null}
    </section>
  );
}

/** The model asks to move on to another phase. A yes moves on, and says so to the model, which waits for a message. */
export function PhaseQuestion({ to, reason, idle, onYes, onNotYet }: { readonly to: string; readonly reason?: string | undefined; readonly idle: boolean; readonly onYes: () => void; readonly onNotYet: () => void }) {
  return (
    <Question
      title={`Move on to ${to}?`}
      label="the model asks to move on"
      answers={[
        { says: 'Yes, go on', title: `The session moves on to ${to}, and the model gets the message “Go on.”`, disabled: !idle, onPick: onYes },
        { says: 'Not yet', title: 'The model is told that you said no', apart: true, disabled: !idle, onPick: onNotYet },
      ]}
    >
      <p>{reason ?? 'The model asks for this.'}</p>
    </Question>
  );
}

/** A rebuild of the context that waits for the person, since it would leave out changes of theirs. */
export function HeldQuestion({ unaddressed, idle, onAnyway }: { readonly unaddressed: readonly { readonly id: string; readonly text: string }[]; readonly idle: boolean; readonly onAnyway: () => void }) {
  return (
    <Question title="Make room without your last changes?" label="a rebuild of the context waits for you" answers={[{ says: 'Make room anyway', disabled: !idle, onPick: onAnyway }]}>
      <p>The model still has the older messages, because it did not take up what you changed in working memory:</p>
      <ul>
        {unaddressed.map((entry) => (
          <li key={entry.id}>{entry.text}</li>
        ))}
      </ul>
      <p>You can also change them again behind Details, and then type /refill.</p>
    </Question>
  );
}

/** How many files a question names. */
const NAMED = 5;

/** The first of FILES, a line each, and how many MORE there are. One that has a WHY stays as it is because of that. */
function Named({ files, more }: { readonly files: readonly { readonly path: string; readonly why?: string }[]; readonly more: number }) {
  const others = Math.max(0, files.length - NAMED) + more;
  if (files.length + more === 0) return null;
  return (
    <ul>
      {files.slice(0, NAMED).map(({ path, why }) => (
        <li key={path}>
          <span>
            <code>{path}</code>
            {why !== undefined ? ` stays as it is, because ${why}.` : null}
          </span>
        </li>
      ))}
      {others > 0 ? <li>{`and ${count(others)} more`}</li> : null}
    </ul>
  );
}

/**
 * What the drive asks FIRST of a person who takes the last turn back, and what they answer: that the turn goes, with the
 * files that a command may not have changed alone or without them, or that nothing is done. The tools of SERVERS ran in the
 * turn. OUT: they said yes, and the drive is at it.
 */
export function UndoQuestion({ first, servers, opened, out, onUndo, onCancel }: {
  readonly first: AsksFirst;
  readonly servers: readonly string[];
  readonly opened: boolean;
  readonly out: boolean;
  readonly onUndo: (files: 'back' | 'leave') => void;
  readonly onCancel: () => void;
}) {
  useEffect(() => {
    const escape = (e: globalThis.KeyboardEvent) => {
      // An open dialog's Esc closes the dialog, and is no answer here.
      if (e.key !== 'Escape' || composes(e) || e.defaultPrevented || out || document.querySelector('dialog[open]')) return;
      e.preventDefault();
      onCancel();
    };
    document.addEventListener('keydown', escape);
    return () => document.removeEventListener('keydown', escape);
  });
  const cancel = { says: 'Cancel', apart: true, disabled: out, onPick: onCancel } as const;
  const elsewhere = staysElsewhere(servers);
  if ('left' in first) {
    const files = first.left.length + first.more;
    return (
      <Question
        title="Take back only the conversation?"
        label="take back only the conversation"
        opened={opened}
        answers={[{ says: out ? 'Taking back the conversation…' : 'Take back the conversation', disabled: out, onPick: () => onUndo('leave') }, cancel]}
      >
        <p>
          No file can go back.{first.allStay === undefined ? null : ` ${first.allStay}`}
          {first.allStay === undefined || files === 0 ? null : files === 1 ? ' This file stays as it is:' : ' These files stay as they are:'}
        </p>
        <Named files={first.left.map(({ path, why }) => ({ path, ...(why !== undefined ? { why: staysBecause(why) } : {}) }))} more={first.more} />
        {elsewhere !== undefined ? <p>{elsewhere}</p> : null}
      </Question>
    );
  }
  const [file, these, one] = first.byCommand.length + first.more === 1 ? ['This file', 'this file', 'it'] : ['These files', 'these files', 'one of them'];
  return (
    <Question
      title="Undo the last turn?"
      label="undo the last turn"
      opened={opened}
      answers={[{ says: out ? 'Undoing the turn…' : 'Undo the turn', disabled: out, onPick: () => onUndo('back') }, { says: `Undo, but leave ${these}`, disabled: out, onPick: () => onUndo('leave') }, cancel]}
    >
      <p>{file} changed while a command or a tool ran:</p>
      <Named files={first.byCommand.map((path) => ({ path }))} more={first.more} />
      <p>If you saved something in {one} then, that goes back too. The page names a folder afterwards that still has it.</p>
      <p>{NOT_LOOKED_AT}</p>
      {elsewhere !== undefined ? <p>{elsewhere}</p> : null}
    </Question>
  );
}

const DISPOSITIONS: readonly Disposition[] = ['keep', 'drop', 'park'];

/** A tangent is open, and how to end it: what the model learned in it is kept, dropped or set aside, an entry at a time. */
export function TangentOpen({ id, entries, rulings, onRule, closing, onClosing, idle, onEnd }: {
  readonly id: string;
  readonly entries: readonly { readonly id: string; readonly text: string }[];
  readonly rulings: Readonly<Record<string, Disposition>>;
  readonly onRule: (entry: string, to: Disposition) => void;
  readonly closing: boolean;
  readonly onClosing: (closing: boolean) => void;
  readonly idle: boolean;
  readonly onEnd: () => void;
}) {
  if (!closing)
    return (
      <p className="ex-mark ex-tangent">
        A tangent is open. When you end it, the conversation goes back to where it began.
        <button type="button" className="ex-push" disabled={!idle} {...press(() => onClosing(true))}>
          End it…
        </button>
      </p>
    );
  return (
    <Question
      title="End the tangent?"
      label={`end tangent ${id}`}
      opened
      answers={[
        { says: 'End it', disabled: !idle, onPick: onEnd },
        { says: 'Not yet', apart: true, onPick: () => onClosing(false) },
      ]}
    >
      <p>
        The conversation goes back to where it began. {entries.length === 0 ? 'The model learned nothing in it that would be lost.' : 'Say what becomes of what the model learned in it. What you park is set aside.'}
      </p>
      {entries.length > 0 ? (
        <ul>
          {entries.map((entry) => (
            <li key={entry.id} data-entry={entry.id}>
              <span>{entry.text}</span>
              <Segments name={`tangent-${entry.id}`} label={`what becomes of ${entry.text}`} options={DISPOSITIONS} value={rulings[entry.id] ?? 'keep'} onPick={(to) => onRule(entry.id, to)} />
            </li>
          ))}
        </ul>
      ) : null}
    </Question>
  );
}

const SHAPES = {
  attach: <path d="M8 3.2v9.6M3.2 8h9.6" stroke="currentColor" strokeWidth="1.5" strokeLinecap="round" />,
  send: <path d="M8 12.6V3.6M4 7.4l4-4 4 4" fill="none" stroke="currentColor" strokeWidth="1.6" strokeLinecap="round" strokeLinejoin="round" />,
  stop: <rect x="4.6" y="4.6" width="6.8" height="6.8" rx="1.2" fill="currentColor" />,
} as const;

/** A round button of the box, by its picture; its name is said to a screen reader, and stands in the hint. */
export function Round({ field, shape, label, title = label, onClick, ...button }: { readonly field: RefObject<HTMLElement | null>; readonly shape: keyof typeof SHAPES; readonly label: string; readonly title?: string; readonly type: 'button' | 'submit'; readonly disabled?: boolean; readonly onClick?: () => void }): ReactNode {
  return (
    <button className="ex-round" data-shape={shape} aria-label={label} title={title} {...press(onClick, field)} {...button}>
      <svg viewBox="0 0 16 16" aria-hidden="true">
        {SHAPES[shape]}
      </svg>
    </button>
  );
}
