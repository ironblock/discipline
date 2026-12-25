import { createContext, useContext, useLayoutEffect, useMemo, useRef, useState } from 'react';
import type { ReactNode, RefObject } from 'react';

import { askedOf } from '../drive/question.ts';
import type { Asked } from '../drive/question.ts';
import type { Ack, Decision, Prompt } from '../drive/transport.ts';
import type { ToolNode } from '../session/fold.ts';
import { diffLines, newlineOnly, withContext } from './diff.ts';
import { AROUND, Diff, Written } from './FileWork.tsx';
import { count } from './format.ts';
import { asSentence, givenOf } from './plain.ts';
import { Question } from './PlainBox.tsx';
import { refusalOf } from './sets.ts';
import { edited, editOf, writeOf } from './work.ts';

/**
 * The call waiting on the operator, and how to answer it: what the trunk's
 * tool block and the dock under the composer both read. Absent `decide`:
 * nothing can answer (a replay), and nothing waits.
 */
export interface Approving {
  readonly waiting: Prompt | undefined;
  readonly decide?: (call: string, scope: Decision) => Promise<Ack>;
}

/** SEEN is the last moment at which the page saw a question, on the session's clock. `SessionView` keeps it, since a call's block goes when the page does. */
export const ApprovalContext = createContext<Approving & { readonly seen?: RefObject<number> }>({ waiting: undefined });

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
  const { seen } = useContext(ApprovalContext);
  return asks ? node.startedAt : Math.max(node.startedAt, seen?.current ?? 0);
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

/** What a question is about. A long one scrolls, and then the page says so, and the keyboard reaches it. */
function Whole({ label, lines, children }: { readonly label: string; readonly lines: number; readonly children: ReactNode }) {
  const part = useRef<HTMLDivElement>(null);
  const [cut, setCut] = useState(false);
  useLayoutEffect(() => {
    const look = () => setCut(part.current!.scrollHeight > part.current!.clientHeight + 1);
    const watch = new ResizeObserver(look);
    watch.observe(part.current!);
    look();
    return () => watch.disconnect();
  }, [children]);
  return (
    <>
      <div ref={part} className="ex-question__whole" {...(cut ? { role: 'group', 'aria-label': label, tabIndex: 0 } : {})}>
        {children}
      </div>
      {cut ? <p>{lines > 1 ? `Only a part of these ${count(lines)} lines is in view.` : 'Only a part of it is in view.'} Scroll to see the rest.</p> : null}
    </>
  );
}

interface Says {
  readonly prompt: Prompt;
  readonly asked: Asked;
}

function ToRun({ prompt, asked }: Says) {
  return (
    <>
      <Whole label="the command" lines={asked.about.split('\n').length}>
        <pre>{asked.about}</pre>
      </Whole>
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
  const there = prompt.replaces?.text;
  const before = there ?? edit?.before;
  const after = edit ? (there === undefined ? edit.after : edited(there, edit)) : (writeOf(asked.args)?.content ?? '');
  const lines = after.replace(/\n$/, '').split('\n');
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
      <Whole label={`the change to ${path}`} lines={before === undefined ? lines.length : rows.length}>
        {before === undefined ? <Written lines={lines} shown={Infinity} path={path} waits /> : <Diff rows={rows} shown={Infinity} path={path} />}
      </Whole>
      {before !== undefined && newlineOnly(before, after) ? <p>{newlineOnly(before, after)}</p> : null}
      {edit?.replaceAll ? <p>Each place in the file with that text changes.</p> : null}
      {!edit && after === '' ? <p>The file will be empty.</p> : null}
      {there !== undefined || !prompt.replaces ? null : edit ? <p>The file’s own lines cannot be shown here. A line may begin before this text, or go on after it.</p> : <p>It takes the place of all that the file holds now, which cannot be shown here.</p>}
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
      {given !== '' ? (
        <Whole label="what the tool is given" lines={given.split('\n').length}>
          <pre>{given}</pre>
        </Whole>
      ) : null}
    </>
  );
}
