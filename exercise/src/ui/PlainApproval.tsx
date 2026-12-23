import type { Decision, Prompt } from '../drive/transport.ts';
import { asSentence } from './plain.ts';
import { Question } from './PlainBox.tsx';
import { refusalOf } from './sets.ts';

/** A command that waits for the person, on the plain page (`Approval.tsx`). A yes that holds for longer is offered where the gate can say what it would cover. */
export function PlainPrompt({ prompt, answer, sent, refused }: { readonly prompt: Prompt; readonly answer: (scope: Decision) => void; readonly sent: boolean; readonly refused: string | undefined }) {
  const asking = prompt.segments.filter((segment) => segment.verdict === 'prompt');
  const covers = asking.flatMap((segment) => (segment.shape === undefined ? [] : [segment.shape]));
  const standing = prompt.reason === 'not_approved' && covers.length === asking.length;
  return (
    <Question
      title="Run this command?"
      label="a command waits for you"
      answers={[
        { says: 'Run it once', disabled: sent, onPick: () => answer('once') },
        ...(standing
          ? [
              { says: 'Always in this session', title: 'Runs this and any command like it until the session ends', disabled: sent, onPick: () => answer('session') },
              { says: 'Always in this project', title: 'Runs this and any command like it in this folder from now on', disabled: sent, onPick: () => answer('workspace') },
            ]
          : []),
        { says: 'Do not run it', title: 'The model is told that you said no', apart: true, disabled: sent, onPick: () => answer('decline') },
      ]}
      why={refused === undefined ? undefined : refused === 'not-standing' ? 'This one can be allowed only once.' : asSentence(refusalOf(refused).label)}
    >
      <pre>{prompt.command}</pre>
      <p>
        It runs in <code>{prompt.cwd || 'a folder that the drive did not say'}</code>.{standing ? null : ' What it does cannot be told before it runs, so a yes holds for this once.'}
      </p>
      {standing && covers.join() !== prompt.command ? (
        <p>
          A yes for longer covers{' '}
          {covers.map((shape, i) => (
            <span key={shape}>
              {i > 0 ? ', ' : null}
              <code>{shape}</code>
            </span>
          ))}
          .
        </p>
      ) : null}
    </Question>
  );
}
