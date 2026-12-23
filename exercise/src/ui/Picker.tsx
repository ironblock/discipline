import { useEffect, useId, useRef, useState } from 'react';
import type { KeyboardEvent, ReactNode } from 'react';

import type { Ack } from '../drive/transport.ts';
import { refusalOf } from './sets.ts';
import { composes } from './typing.ts';
import './models.css';

/** One line of the list: a model, or a level of effort. */
export interface Choice {
  readonly id: string;
  /** How it is drawn, where that is not its id. */
  readonly name?: string;
  /** What stands at its end, and what that means. */
  readonly note?: { readonly text: string; readonly title: string };
  /** What the person typed, offered as it is: Enter takes it only where nothing else is left, or once they move to it. */
  readonly typed?: true;
}

export interface PickerProps {
  /** The choice in use, by its id. */
  readonly inUse: string;
  /** The choices left by what is typed. */
  readonly choices: (typed: string) => readonly Choice[];
  /** Whether one can be taken now: while something runs the list only reads. */
  readonly idle: boolean;
  readonly take: (id: string) => Promise<Ack>;
  readonly onOpen?: (open: boolean) => void;
  readonly words: {
    /** The button's name, and what it does on hover. */
    readonly button: string;
    readonly title: string;
    /** The field's name, what stands in it while it is empty, and the list's name. */
    readonly find: string;
    readonly type: string;
    readonly list: string;
    /** What taking the one in use again does, when it does anything. */
    readonly again?: string;
    readonly asking: (id: string) => string;
    readonly running: string;
    readonly none?: string;
    /** What helps to choose, said while there is nothing else to say. */
    readonly advice?: string;
  };
  /** What the button shows. */
  readonly children: ReactNode;
}

/** A button in the header that says what is in use, and opens the list of what can be taken for it (#1182). */
export function Picker({ onOpen, words, children, ...list }: PickerProps) {
  const [open, setOpen] = useState(false);
  // What is asked for and not answered yet. The list stays until then, to say how it went: a message sent meanwhile goes
  // first, as things were before, and the change is refused.
  const [asked, setAsked] = useState<string>();
  const box = useRef<HTMLSpanElement>(null);
  const button = useRef<HTMLButtonElement>(null);
  useEffect(() => onOpen?.(open), [open, onOpen]);
  useEffect(() => {
    if (!open || asked !== undefined) return;
    const away = (e: PointerEvent) => {
      if (!box.current?.contains(e.target as Node)) setOpen(false);
    };
    document.addEventListener('pointerdown', away);
    return () => document.removeEventListener('pointerdown', away);
  }, [open, asked]);
  return (
    <span
      ref={box}
      onBlur={(e) => {
        if (asked === undefined && e.relatedTarget && !e.currentTarget.contains(e.relatedTarget)) setOpen(false);
      }}
    >
      <button type="button" ref={button} className="ex-models__button" aria-haspopup="listbox" aria-expanded={open} aria-label={words.button} title={words.title} onClick={() => setOpen(!open || asked !== undefined)}>
        {children}
      </button>
      {open ? (
        <List
          {...list}
          words={words}
          take={async (id) => {
            setAsked(id);
            const ack = await list.take(id);
            setAsked(undefined);
            return ack;
          }}
          asked={asked}
          onDone={() => {
            // The focus stays with a person who has gone elsewhere.
            if (box.current?.contains(document.activeElement)) button.current?.focus();
            setOpen(false);
          }}
        />
      ) : null}
    </span>
  );
}

const named = (choice: Choice) => choice.name ?? choice.id;

/**
 * The choices, narrowed by typing: a text field that keeps the focus, and the list under it. The arrows move in the list,
 * Enter or a press takes a line, and Escape closes it. The one in use can be taken again.
 */
function List({ inUse, choices, idle, take, words, asked, onDone }: Omit<PickerProps, 'onOpen' | 'children'> & { readonly asked: string | undefined; readonly onDone: () => void }) {
  const id = useId();
  const [typed, setTyped] = useState('');
  // The line that a person moved to, and whether they have since they last typed. Until they move it is the one in use.
  const [at, setAt] = useState({ id: inUse, moved: false });
  const [refused, setRefused] = useState<string>();
  const list = useRef<HTMLUListElement>(null);
  const shown = choices(typed);
  // The line that Enter takes: a name that is typed in full, else the line they are at, else the first that is left. Until
  // they type or move it is none where the list has not got the one in use.
  const whole = at.moved ? undefined : shown.find((choice) => choice.typed === undefined && named(choice).toLowerCase() === typed.trim().toLowerCase());
  const active = whole ?? shown.find((choice) => choice.id === at.id) ?? (typed === '' ? undefined : shown[0]);
  const move = (choice: Choice) => setAt({ id: choice.id, moved: true });
  const option = (choice: Choice) => `${id}-${choice.id.replace(/\s+/g, '_')}`;
  useEffect(() => {
    list.current?.querySelector('[data-active]')?.scrollIntoView({ block: 'nearest' });
  }, [active?.id]);
  const press = async (choice: Choice | undefined) => {
    if (!choice || !idle || asked !== undefined) return;
    setRefused(undefined);
    const ack = await take(choice.id);
    if (ack.ok) return onDone();
    setRefused(refusalOf(ack.refused).label);
  };
  const keys = (e: KeyboardEvent<HTMLInputElement>) => {
    if (composes(e.nativeEvent)) return;
    const step = e.key === 'ArrowDown' ? 1 : e.key === 'ArrowUp' ? -1 : 0;
    if (step !== 0) {
      const next = active ? shown[(shown.indexOf(active) + step + shown.length) % shown.length] : shown[0];
      if (next) move(next);
    } else if (e.key === 'Enter') void press(active);
    else if (e.key !== 'Escape') return;
    else if (asked === undefined) onDone();
    // Escape here closes the list, and is no answer to a running turn.
    e.preventDefault();
  };
  const said = asked !== undefined ? words.asking(asked) : (refused ?? (!idle ? words.running : shown.length === 0 ? words.none : words.advice));
  return (
    <div className="ex-models">
      <input
        type="text"
        role="combobox"
        aria-label={words.find}
        aria-expanded="true"
        aria-autocomplete="list"
        aria-controls={`${id}-list`}
        aria-activedescendant={active ? option(active) : undefined}
        aria-describedby={`${id}-said`}
        placeholder={words.type}
        autoComplete="off"
        spellCheck={false}
        autoFocus
        readOnly={asked !== undefined}
        value={typed}
        onChange={(e) => {
          setTyped(e.target.value);
          setAt({ ...at, moved: false });
        }}
        onKeyDown={keys}
      />
      <p className="ex-models__said" id={`${id}-said`} role="status">
        {said}
      </p>
      {/* A list that scrolls is a stop for Tab in some browsers; the field is the one stop here. */}
      <ul ref={list} role="listbox" id={`${id}-list`} aria-label={words.list} aria-disabled={!idle} tabIndex={-1}>
        {shown.map((choice) => (
          <li
            key={choice.id}
            role="option"
            id={option(choice)}
            aria-selected={choice === active}
            aria-current={choice.id === inUse ? 'true' : undefined}
            data-active={choice === active ? '' : undefined}
            // The field keeps the focus, so the keys go on working after a press.
            onPointerDown={(e) => e.preventDefault()}
            onPointerMove={() => move(choice)}
            onClick={() => void press(choice)}
          >
            <span className="ex-models__name">{named(choice)}</span>
            {choice.id === inUse ? (
              <span className="ex-models__mark" title={words.again}>
                in use
              </span>
            ) : null}
            {choice.note ? (
              <span className="ex-models__note" title={choice.note.title}>
                {choice.note.text}
              </span>
            ) : null}
          </li>
        ))}
      </ul>
    </div>
  );
}
