import type { Session } from '../session/fold.ts';
import { ADVICE, DEFAULT_EFFORT, levels } from './levels.ts';
import type { Picking } from './Models.tsx';
import { usePlain } from './Prefs.tsx';
import { Picker } from './Picker.tsx';

/**
 * The level of effort, in the header beside the model (#1182), in a session on a server that nobody registered: a button
 * that opens the levels where the page can ask for another, and a name everywhere else.
 */
export function EffortLevel({ session, picking }: { readonly session: Pick<Session, 'effort' | 'state'>; readonly picking?: Picking }) {
  const { plain } = usePlain();
  if (!session.effort) return null;
  const { level } = session.effort;
  const shown = (
    <>
      <span className="ex-header__k">effort</span> {level ?? (plain ? 'default' : DEFAULT_EFFORT)}
    </>
  );
  const change = picking?.effort;
  return (
    <span className="ex-header__item ex-header__effort" title={change ? undefined : 'how much the model was asked to think'}>
      {change && session.state !== 'ended' ? (
        <Picker
          inUse={level ?? ''}
          choices={(typed) => levels(typed, level)}
          idle={session.state === 'awaiting'}
          take={(id) => change(id === '' ? undefined : id)}
          words={{
            button: `effort ${level ?? DEFAULT_EFFORT}: change how much the model is asked to think`,
            title: 'Change how much the model is asked to think',
            find: 'Find a level of effort',
            type: 'Choose a level, or type another',
            list: 'Levels of effort',
            asking: (id) => `Changing to ${id === '' ? DEFAULT_EFFORT : id}…`,
            running: 'You can change the effort when it is your turn again.',
            advice: ADVICE,
          }}
        >
          {shown}
        </Picker>
      ) : (
        shown
      )}
    </span>
  );
}
