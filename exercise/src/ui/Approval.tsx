import { createContext, useContext, useMemo, useRef, useState } from 'react';

import { askedOf } from '../drive/question.ts';
import type { Asked } from '../drive/question.ts';
import type { Ack, Decision, Prompt } from '../drive/transport.ts';
import type { ToolNode } from '../session/fold.ts';
import { diffLines, newlineOnly, withContext } from './diff.ts';
import { AROUND, Diff, Written } from './FileWork.tsx';
import { asSentence, givenOf } from './plain.ts';
import { Question } from './PlainBox.tsx';
import { refusalOf } from './sets.ts';
import { useNow } from './surface.tsx';
import { editOf, writeOf } from './work.ts';

/**
 * The call waiting on the operator, and how to answer it: what the trunk's
 * tool block and the dock under the composer both read. Absent `decide`:
 * nothing can answer (a replay), and nothing waits.
 */
export interface Approving {
  readonly waiting: Prompt | undefined;
  readonly decide?: (call: string, scope: Decision) => Promise<Ack>;
}

export const ApprovalContext = createContext<Approving>({ waiting: undefined });

/**
 * The prompt NODE waits on, if one does. An answer's calls run one at a time, so a prompt is about the one that runs, by
 * whatever id the drive names it (#431).
 */
export function usePromptOf(node: ToolNode): Prompt | undefined {
  const { waiting } = useContext(ApprovalContext);
  return waiting && node.running && node.after === String(waiting.request) ? waiting : undefined;
}

/**
 * Since when NODE runs, or waits for a yes while it ASKS for one. The log says when the yes came only once the call has
 * ended. Until then it is the last moment at which this page saw the question.
 */
export function useSince(node: ToolNode, asks: boolean): number {
  const now = useNow();
  const asked = useRef(0);
  if (!asks) return Math.max(node.startedAt, asked.current);
  asked.current = now;
  return node.startedAt;
}

/**
 * A call that waits for the operator's yes (#389, #1251): what it would do, and three answers. Docked over the composer of
 * either page until it is answered: the session does nothing else until then.
 */
export function ApprovalPrompt({ prompt, decide }: { readonly prompt: Prompt; readonly decide: (call: string, scope: Decision) => Promise<Ack> }) {
  const [sent, setSent] = useState(false);
  const [refused, setRefused] = useState<string>();
  const asked = useMemo(() => askedOf(prompt), [prompt]);
  const answer = (scope: Decision) => async () => {
    setSent(true);
    setRefused(undefined);
    const ack = await decide(prompt.id, scope);
    if (ack.ok) return;
    setSent(false);
    setRefused(ack.refused);
  };
  return (
    <Question
      title={asked.title}
      label={asked.label}
      answers={[
        { says: 'Yes', disabled: sent, onPick: answer('once') },
        { says: 'Yes to everything in this session', title: 'Nothing else asks you until this session ends: no command, no change to a file, no tool', disabled: sent, onPick: answer('session') },
        { says: 'No', title: 'The model is told that you said no', apart: true, disabled: sent, onPick: answer('decline') },
      ]}
      why={refused === undefined ? undefined : asSentence(refusalOf(refused).label)}
    >
      {prompt.again ? <p>The file has changed since you were asked. This is the change now.</p> : null}
      {prompt.server !== undefined ? <ToUse prompt={prompt} asked={asked} /> : prompt.name === 'bash' ? <ToRun prompt={prompt} asked={asked} /> : <ToChange prompt={prompt} asked={asked} />}
    </Question>
  );
}

interface Says {
  readonly prompt: Prompt;
  readonly asked: Asked;
}

function ToRun({ prompt, asked }: Says) {
  return (
    <>
      <pre>{asked.about}</pre>
      <p>
        It runs in <code>{prompt.cwd}</code>
        {asked.args['is_background'] === true ? ', and goes on in the background' : ''}.
      </p>
    </>
  );
}

/** The file, and the lines that go and come: of a new file, and of one whose text cannot be shown, the lines that come. */
function ToChange({ prompt, asked }: Says) {
  const edit = editOf(asked.args);
  const write = edit ? undefined : writeOf(asked.args);
  const before = edit ? edit.before : prompt.replaces?.text;
  const after = edit?.after ?? write?.content ?? '';
  const rows = useMemo(() => (before === undefined ? [] : withContext(diffLines(before, after), AROUND)), [before, after]);
  const path = asked.about;
  return (
    <>
      <p>
        <code>{path}</code>
        {path.startsWith('/') ? null : (
          <>
            {' '}
            in <code>{prompt.cwd}</code>
          </>
        )}
      </p>
      {before === undefined ? <Written lines={after.replace(/\n$/, '').split('\n')} shown={Infinity} path={path} /> : <Diff rows={rows} shown={Infinity} path={path} />}
      {before !== undefined && newlineOnly(before, after) ? <p>{newlineOnly(before, after)}</p> : null}
      {edit?.replaceAll ? <p>Each place in the file with that text changes.</p> : null}
      {before === undefined && prompt.replaces ? <p>It takes the place of all that the file holds now, which cannot be shown here.</p> : null}
    </>
  );
}

function ToUse({ prompt, asked }: Says) {
  const given = givenOf({ args: asked.args, arguments: prompt.arguments });
  return (
    <>
      <p>
        <code>{asked.about}</code>
      </p>
      {given !== '' ? <pre>{given}</pre> : null}
    </>
  );
}
