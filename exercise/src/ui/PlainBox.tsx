import type { ReactNode } from 'react';

import type { Disposition } from '../drive/transport.ts';
import { Segments } from './Segments.tsx';

/**
 * What the box of the plain page draws of its own (`Composer.tsx`, which holds what the box does): the questions over it,
 * the tangent that is open, and the row of buttons.
 */

/** A question to the person, over the box: what it is about, and an answer on each button. */
export function Question({ title, label, children, answers, why }: {
  readonly title: string;
  /** What a screen reader says of it. */
  readonly label: string;
  readonly children?: ReactNode;
  readonly answers: readonly { readonly says: string; readonly title?: string; readonly apart?: true; readonly disabled?: boolean; readonly onPick: () => void }[];
  /** Why the last answer was not taken. */
  readonly why?: string | undefined;
}) {
  return (
    <section className="ex-question" role="alertdialog" aria-label={label}>
      <h2>{title}</h2>
      {children}
      <div className="ex-question__answers">
        {answers.map((answer) => (
          <button key={answer.says} type="button" className="ex-push" title={answer.title} disabled={answer.disabled} data-apart={answer.apart ? '' : undefined} onClick={answer.onPick}>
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
        <button type="button" className="ex-push" disabled={!idle} onClick={() => onClosing(true)}>
          End it…
        </button>
      </p>
    );
  return (
    <Question
      title="End the tangent?"
      label={`end tangent ${id}`}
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
export function Round({ shape, label, title = label, ...button }: { readonly shape: keyof typeof SHAPES; readonly label: string; readonly title?: string; readonly type: 'button' | 'submit'; readonly hidden?: boolean; readonly disabled?: boolean; readonly onClick?: () => void }): ReactNode {
  return (
    <button className="ex-round" data-shape={shape} aria-label={label} title={title} {...button}>
      <svg viewBox="0 0 16 16" aria-hidden="true">
        {SHAPES[shape]}
      </svg>
    </button>
  );
}
