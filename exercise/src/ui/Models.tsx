import { useEffect, useState } from 'react';

import type { Model } from '../drive/shell.ts';
import type { Ack } from '../drive/transport.ts';
import type { Session } from '../session/fold.ts';
import { count } from './format.ts';
import { narrowed } from './narrowed.ts';
import { Picker } from './Picker.tsx';

/** How the page asks the drive for the server's models, for another of them, and for another level of effort: none is the server's own default. */
export interface Picking {
  readonly list: () => Promise<readonly Model[]>;
  readonly change: (model: string) => Promise<Ack>;
  /** Absent: the level is only a name. */
  readonly effort?: (level: string | undefined) => Promise<Ack>;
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
  if (!picking || !others || session.state === 'ended') return <span className="ex-header__item ex-header__model" title={session.model}>{session.model}</span>;
  return (
    <span className="ex-header__item ex-header__model">
      <Picker
        inUse={session.model}
        choices={(typed) =>
          narrowed(models, typed).map(({ id, context }) => ({ id, ...(context !== null ? { note: { text: count(context), title: 'how many tokens it can take' } } : {}) }))
        }
        idle={session.state === 'awaiting'}
        take={picking.change}
        onOpen={setOpen}
        words={{
          button: `${session.model}: change the model`,
          title: 'Change the model',
          find: 'Find a model',
          type: 'Type to find a model',
          list: 'The server’s models',
          again: 'take it again to read again how much it can take',
          // Taken again, the model in use has its window read again.
          asking: (model) => (model === session.model ? `Asking the server about ${model}…` : `Changing to ${model}…`),
          running: 'You can change the model when it is your turn again.',
          none: 'The server lists no model with that in its name.',
        }}
      >
        {session.model}
      </Picker>
    </span>
  );
}
