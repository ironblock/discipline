import { useEffect, useId, useRef, useState } from 'react';
import type { KeyboardEvent } from 'react';

import type { Model } from '../drive/shell.ts';
import type { Ack } from '../drive/transport.ts';
import type { Session } from '../session/fold.ts';
import { count } from './format.ts';
import { narrowed } from './narrowed.ts';
import { refusalOf } from './sets.ts';
import { composes } from './typing.ts';
import './models.css';

/** How the page asks the drive for the server's models, and for another of them. */
export interface Picking {
  readonly list: () => Promise<readonly Model[]>;
  readonly change: (model: string) => Promise<Ack>;
}

/** Whether MODELS holds one that is not IN USE. */
const another = (models: readonly Model[], inUse: string) => models.some(({ id }) => id !== inUse);

/**
 * The model's name, in the header (#1182). Where another of the server's models can be taken it is a button that opens the
 * list. Everywhere else -- a server of one model, a registered one, a script, a replay -- it is a name.
 */
export function ModelName({ session, picking }: { readonly session: Pick<Session, 'model' | 'state' | 'opened' | 'lastSettled'>; readonly picking?: Picking }) {
  const [models, setModels] = useState<readonly Model[]>([]);
  const [open, setOpen] = useState(false);
  // The model asked for and not answered yet. The list stays until then, to say how it went: a message sent meanwhile
  // goes first, to the model before, and the change is refused.
  const [asked, setAsked] = useState<string>();
  const box = useRef<HTMLSpanElement>(null);
  const button = useRef<HTMLButtonElement>(null);
  const id = useId();
  const others = another(models, session.model);
  // Asked for as the page opens. Where that leaves nothing to choose from, it is asked for again as each turn begins and
  // ends: a list that failed can be had by then, and a server that was started again can hold another model.
  useEffect(() => {
    if (!picking || session.opened === 0 || session.state === 'ended' || others) return;
    let over = false;
    // A page that opens reads every turn of the log at once: only the state it comes to rest in asks.
    const soon = setTimeout(() => {
      void picking.list().then((listed) => {
        if (!over) setModels(listed);
      });
    }, 100);
    return () => {
      over = true;
      clearTimeout(soon);
    };
  }, [picking, session.opened, session.state, session.lastSettled, others]);
  // And each time the list is opened, since a server loads and lets go of models. An answer that leaves nothing to choose
  // from is not taken: it would close the list under the person's hands.
  useEffect(() => {
    if (!picking || !open) return;
    let over = false;
    void picking.list().then((listed) => {
      if (!over && another(listed, session.model)) setModels(listed);
    });
    return () => {
      over = true;
    };
  }, [picking, open, session.model]);
  useEffect(() => {
    if (!open || asked !== undefined) return;
    const away = (e: PointerEvent) => {
      if (!box.current?.contains(e.target as Node)) setOpen(false);
    };
    document.addEventListener('pointerdown', away);
    return () => document.removeEventListener('pointerdown', away);
  }, [open, asked]);
  if (!picking || !others || session.state === 'ended') return <span className="ex-header__item ex-header__model">{session.model}</span>;
  return (
    <span
      className="ex-header__item ex-header__model"
      ref={box}
      onBlur={(e) => {
        if (asked === undefined && e.relatedTarget && !e.currentTarget.contains(e.relatedTarget)) setOpen(false);
      }}
    >
      <button type="button" ref={button} className="ex-models__button" aria-haspopup="listbox" aria-expanded={open} aria-label={`${session.model}: change the model`} title="Change the model" onClick={() => setOpen(!open || asked !== undefined)}>
        {session.model}
      </button>
      {open ? (
        <Picker
          id={id}
          models={models}
          session={session}
          change={async (model) => {
            setAsked(model);
            const ack = await picking.change(model);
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

/**
 * The server's models, narrowed by typing: a text field that keeps the focus, and the list under it. The arrows move in
 * the list, Enter or a press takes a model, and Escape closes it. The one in use can be taken again: the drive then reads
 * its window again. While something runs the list only reads.
 */
function Picker({
  id,
  models,
  session,
  change,
  asked,
  onDone,
}: {
  readonly id: string;
  readonly models: readonly Model[];
  readonly session: Pick<Session, 'model' | 'state'>;
  readonly change: Picking['change'];
  readonly asked: string | undefined;
  readonly onDone: () => void;
}) {
  const [typed, setTyped] = useState('');
  const [at, setAt] = useState(session.model);
  const [refused, setRefused] = useState<string>();
  const list = useRef<HTMLUListElement>(null);
  const shown = narrowed(models, typed);
  // The model that Enter takes. Until a person types or moves it is the one in use, or none where the list has not got it.
  const active = shown.find((model) => model.id === at) ?? (typed === '' ? undefined : shown[0]);
  const idle = session.state === 'awaiting';
  const option = (model: Model) => `${id}-${models.indexOf(model)}`;
  useEffect(() => {
    list.current?.querySelector('[data-active]')?.scrollIntoView({ block: 'nearest' });
  }, [active]);
  const take = async (model: Model | undefined) => {
    if (!model || !idle || asked !== undefined) return;
    setRefused(undefined);
    const ack = await change(model.id);
    if (ack.ok) return onDone();
    setRefused(refusalOf(ack.refused).label);
  };
  const keys = (e: KeyboardEvent<HTMLInputElement>) => {
    if (composes(e.nativeEvent)) return;
    const step = e.key === 'ArrowDown' ? 1 : e.key === 'ArrowUp' ? -1 : 0;
    if (step !== 0) {
      const next = active ? shown[(shown.indexOf(active) + step + shown.length) % shown.length] : shown[0];
      if (next) setAt(next.id);
    } else if (e.key === 'Enter') void take(active);
    else if (e.key !== 'Escape') return;
    else if (asked === undefined) onDone();
    // Escape here closes the list, and is no answer to a running turn.
    e.preventDefault();
  };
  const said =
    asked !== undefined
      ? asked === session.model
        ? `Asking the server about ${asked}…`
        : `Changing to ${asked}…`
      : (refused ?? (!idle ? 'You can change the model when it is your turn again.' : shown.length === 0 ? 'The server lists no model with that in its name.' : undefined));
  return (
    <div className="ex-models">
      <input
        type="text"
        role="combobox"
        aria-label="Find a model"
        aria-expanded="true"
        aria-autocomplete="list"
        aria-controls={`${id}-list`}
        aria-activedescendant={active ? option(active) : undefined}
        aria-describedby={`${id}-said`}
        placeholder="Type to find a model"
        autoComplete="off"
        spellCheck={false}
        autoFocus
        readOnly={asked !== undefined}
        value={typed}
        onChange={(e) => setTyped(e.target.value)}
        onKeyDown={keys}
      />
      <p className="ex-models__said" id={`${id}-said`} role="status">
        {said}
      </p>
      {/* A list that scrolls is a stop for Tab in some browsers; the field is the one stop here. */}
      <ul ref={list} role="listbox" id={`${id}-list`} aria-label="The server’s models" aria-disabled={!idle} tabIndex={-1}>
        {shown.map((model) => (
          <li
            key={model.id}
            role="option"
            id={option(model)}
            aria-selected={model === active}
            aria-current={model.id === session.model ? 'true' : undefined}
            data-active={model === active ? '' : undefined}
            // The field keeps the focus, so the keys go on working after a press.
            onPointerDown={(e) => e.preventDefault()}
            onPointerMove={() => setAt(model.id)}
            onClick={() => void take(model)}
          >
            <span className="ex-models__name">{model.id}</span>
            {model.id === session.model ? <span className="ex-models__mark" title="take it again to read again how much it can take">in use</span> : null}
            {model.context !== null ? <span className="ex-models__window" title="how many tokens it can take">{count(model.context)}</span> : null}
          </li>
        ))}
      </ul>
    </div>
  );
}
