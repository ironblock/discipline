import { memo, useContext, useEffect, useMemo, useRef, useState } from 'react';
import type { CSSProperties } from 'react';

import type { FileRef } from '../drive/log.ts';
import type { Ack, Command, Link } from '../drive/transport.ts';
import { picturesIn } from '../session/fold.ts';
import type { AssistantNode, EffortNode, Folded, MeditationNode, ModelNode, ServerNode, Session, SettledNode, ShellNode, ToolNode, TrunkNode, UndoneNode, UserNode, Waiting } from '../session/fold.ts';
import { usePromptOf, useSince } from './Approval.tsx';
import { Copy } from './Copy.tsx';
import { diffLines, lastBreak, linesSaid, withContext } from './diff.ts';
import type { Row } from './diff.ts';
import { AROUND, Diff, FILE_PEEK, Written } from './FileWork.tsx';
import { said, useChangedLines, useImage } from './Files.tsx';
import { count, size } from './format.ts';
import { EarlierSessions } from './GoesOn.tsx';
import { holds } from './Message.tsx';
import { Recommends } from './Names.tsx';
import { press } from './PlainBox.tsx';
import { asSentence, changedByTurn, deedOf, doingOf, earlierGone, effortChanged, endedBecause, endedOf, failedBecause, failureOf, FROM_THE_NOTES, fullness, gaveOf, givenOf, hadBegun, heardOf, inTheBackground, keepsRefusing, lasted, leftAsAsked, leftAsItIs, leftOut, linesOf, linkSays, modelChanged, nextOf, NO_NOTES, NOT_LOOKED_AT, OLDER_REFUSED, picturesRefused, serverGone, STAYS_SHOWN, staysBecause, staysElsewhere, titleOf, toldOf, underAnswer, withoutNotice } from './plain.ts';
import type { Next, TurnChanges } from './plain.ts';
import { Prose } from './Prose.tsx';
import { projectOf } from './sessions.ts';
import { callOf, refusalOf } from './sets.ts';
import { useNow, useTarget } from './surface.tsx';
import { Titlebar } from './titlebar.ts';
import { CONFIRM_AFTER_MS } from './typing.ts';
import { Words } from './Words.tsx';
import { changesIn, changesOf, editOf, landing, leavesOut, unnamedIn, writeOf } from './work.ts';
import type { Change } from './work.ts';
import './plain.css';

/**
 * The parts of the plain page, which is a session's page until a person opens its details (`SessionView.tsx`): what they
 * asked, what the model said, one line for each thing that it did, and the box. A thing that they must know or answer has
 * its place here. How a thing was done stands behind the details.
 */

/** A small arrow that says that a line opens, and points down once it has. */
function Arrow() {
  return (
    <svg className="ex-arrow" viewBox="0 0 10 10" aria-hidden="true">
      <path d="M3.5 2l3 3-3 3" fill="none" stroke="currentColor" strokeWidth="1.4" strokeLinecap="round" strokeLinejoin="round" />
    </svg>
  );
}

// ------------------------------------------------------------------ the row on top

/** Which session this is, the files that it changed, how full the context is once that matters, and the way to the details. */
export function PlainHeader({ session, onDetails }: { readonly session: Session; readonly onDetails?: () => void }) {
  // A piece of an answer leaves working memory the very one that it was, and changes nothing that is read here (`folding`).
  const { title, project, changed, full } = useMemo(() => {
    const nodes = session.eras.flatMap((era) => era.nodes);
    const changed = { changes: changesOf(session), more: unnamedIn(nodes, session.filesChanged) > 0, partly: leavesOut(nodes, session.filesChanged) };
    return { title: titleOf(session), project: projectOf(session.folder ?? null), changed, full: fullness(session) };
  }, [session.memory]);
  // Under the macOS shell's overlay title bar the row moves the window, and stands clear of its three buttons.
  const titlebar = useContext(Titlebar);
  const drag = titlebar === undefined ? {} : { 'data-tauri-drag-region': '' };
  return (
    <header className="ex-top" {...drag} style={titlebar === undefined ? undefined : ({ '--ex-titlebar-inset': `${titlebar}px` } as CSSProperties)}>
      <h1 className="ex-top__title" title={title} {...drag}>
        {title ?? 'New session'}
      </h1>
      {project !== undefined ? (
        <span title={session.folder} {...drag}>
          {project}
        </span>
      ) : null}
      <span className="ex-top__space" {...drag} />
      {full ? (
        <span className="ex-gauge" tabIndex={0} role="meter" aria-label="context" aria-valuemin={0} aria-valuemax={100} aria-valuenow={full.percent} aria-valuetext={full.said}>
          Context {full.percent}% full
          <span className="ex-gauge__why" role="tooltip">
            {full.said}
          </span>
        </span>
      ) : null}
      {changed.changes.length > 0 ? <SessionChanged {...changed} /> : null}
      {onDetails ? (
        <button type="button" className="ex-push" data-bare="" data-details="" title="Shows what the plain page leaves out: tokens and times, side calls, working memory and the levers" onClick={onDetails}>
          Details
        </button>
      ) : null}
    </header>
  );
}

/**
 * The files that the session changed, opened from the row on top: under their button, and closed by Esc or a press elsewhere.
 * There may be MORE than have a name here; and where the log names them only PARTLY, a command may have changed others.
 */
function SessionChanged({ changes, more, partly }: { readonly changes: readonly Change[]; readonly more: boolean; readonly partly: boolean }) {
  const [open, setOpen] = useState(false);
  const box = useRef<HTMLDivElement>(null);
  const button = useRef<HTMLButtonElement>(null);
  useEffect(() => {
    if (!open) return;
    const away = (e: PointerEvent) => {
      if (!box.current?.contains(e.target as Node)) setOpen(false);
    };
    const escape = (e: KeyboardEvent) => {
      if (e.key !== 'Escape') return;
      // It closes the list, and is no answer to a running turn.
      e.preventDefault();
      setOpen(false);
      button.current?.focus();
    };
    document.addEventListener('pointerdown', away);
    document.addEventListener('keydown', escape, true);
    return () => {
      document.removeEventListener('pointerdown', away);
      document.removeEventListener('keydown', escape, true);
    };
  }, [open]);
  return (
    <div className="ex-top__changed" ref={box}>
      <button type="button" ref={button} className="ex-push" data-bare="" aria-expanded={open} onClick={() => setOpen(!open)}>
        {more ? 'More than ' : ''}
        {count(changes.length)} {changes.length === 1 ? 'file' : 'files'} changed
      </button>
      {open ? (
        <div className="ex-top__panel">
          <ChangedList changes={changes} />
          {more ? <p>A turn that changed more than 200 files has only 200 of them in this list.</p> : null}
          {partly ? <p>This list can leave out files that a command or a tool changed.</p> : null}
        </div>
      ) : null}
    </div>
  );
}

/** That the project recommends the MCP servers of these NAMES, and where the person sees what they are. This page starts none, and adds none. */
export function RecommendsLine({ names }: { readonly names: readonly string[] }) {
  return (
    <p className="ex-recommends">
      <Recommends names={names} /> To see more of {names.length === 1 ? 'it' : 'them'}, open Settings… from the menu.
    </p>
  );
}

/** Before anything is said: what to type, what the box knows beside words, the servers that the project has RECOMMENDED, and the way to what was said before (ONSESSIONS, the desktop app). */
export function First({ files, commands, shell, servers, recommended, onSessions }: { readonly files: boolean; readonly commands: boolean; readonly shell: boolean; readonly servers: readonly string[]; readonly recommended: readonly string[]; readonly onSessions?: () => Promise<void> }) {
  const signs = [files ? '@ names a file' : undefined, commands ? '/ lists commands' : undefined, shell ? '! runs a command in the project folder' : undefined].filter((sign) => sign !== undefined);
  return (
    <div className="ex-first">
      <p>What should we work on?</p>
      {signs.length > 0 ? <p>In the box, {new Intl.ListFormat('en').format(signs)}.</p> : null}
      {servers.length > 0 ? <p>The model can also use the tools of {new Intl.ListFormat('en').format(servers)}.</p> : null}
      {recommended.length > 0 ? <RecommendsLine names={recommended} /> : null}
      {onSessions ? <EarlierSessions onOpen={onSessions} /> : null}
    </div>
  );
}

// ------------------------------------------------------------------ what was said

/** Puts what the person had said back in the box, with its pictures. */
type PutBack = (said: Pick<UserNode, 'text' | 'files'>) => void;

/** One node of the trunk, plainly: drawn again only when something in it has changed. */
export const PlainBlock = memo(function PlainBlock({ node, above, over, act, onPutBack }: {
  readonly node: TrunkNode;
  /** The last answer before a turn's end: where its request failed, it says already why the turn ended. */
  readonly above?: AssistantNode | undefined;
  readonly over: boolean;
  readonly act?: (command: Command) => Promise<Ack>;
  readonly onPutBack?: PutBack;
}) {
  switch (node.kind) {
    case 'user':
      return <Said node={node} {...(onPutBack ? { onPutBack } : {})} />;
    case 'assistant':
      return <Answer node={node} />;
    case 'tool':
      return <Did node={node} {...(act ? { onBackground: () => void act({ kind: 'background' }) } : {})} />;
    case 'shell':
      return <YouRan node={node} over={over} {...(act ? { onStop: () => void act({ kind: 'stop-shell', shell: Number(node.id) }) } : {})} />;
    case 'settled':
      return <TurnEnded node={node} above={above} />;
    case 'model':
      return <Changed node={node} says={modelChanged(node, holds(node))} />;
    case 'effort':
      return <Changed node={node} says={effortChanged(node)} />;
    case 'server':
      return <ServerGone server={node} />;
    case 'undone':
      return <TakenBack node={node} {...(onPutBack ? { onPutBack } : {})} />;
    default: {
      const unhandled: never = node;
      return unhandled;
    }
  }
});

/** What the person said. One that the model does not have says so, with the way to say it again. */
function Said({ node, onPutBack }: { readonly node: Folded<UserNode>; readonly onPutBack?: PutBack }) {
  const target = useTarget();
  return (
    <div className="ex-said" role="group" aria-label="you said" id={node.id} data-id={node.id} data-target={target === node.id ? '' : undefined}>
      <div className="ex-said__bubble">
        <Prose text={node.text} kind="ask" />
        {node.files ? <Files files={node.files} /> : null}
      </div>
      {node.outOfContext ? (
        <p className="ex-mark" data-lost="">
          {leftOut(node.outOfContext)}
          {onPutBack && node.outOfContext !== 'rolled-back' ? (
            <button type="button" className="ex-push" {...press(() => onPutBack(node))}>
              Put it back in the box
            </button>
          ) : null}
        </p>
      ) : node.unseen !== undefined ? (
        <Unseen says={picturesRefused(picturesIn(node.files))} said={node.unseen} />
      ) : null}
      {node.olderUnseen !== undefined ? <Unseen says={OLDER_REFUSED} said={node.olderUnseen} /> : null}
    </div>
  );
}

/** Which pictures the model does not have, as the line SAYS it. It opens to what the server SAID as it refused them. */
function Unseen({ says, said }: { readonly says: string; readonly said: string }) {
  const [open, setOpen] = useState(false);
  if (said === '')
    return (
      <p className="ex-mark" data-lost="">
        {says}
      </p>
    );
  return (
    <>
      <button type="button" className="ex-line" data-lost="" aria-expanded={open} onClick={() => setOpen(!open)}>
        <Arrow />
        <span>{says}</span>
      </button>
      {open ? <p className="ex-under ex-output">The server said: {said}</p> : null}
    </>
  );
}

/** How much of a command stands in a sentence. */
const COMMAND_SHOWN = 80;

/** COMMAND in one line, as far as it fits in a sentence. */
function inOneLine(command: string): string {
  const [line = '', ...more] = command.trim().split('\n');
  return line.length > COMMAND_SHOWN || more.length > 0 ? `${line.slice(0, COMMAND_SHOWN)}…` : line;
}

/**
 * A turn that the person took back, in one line. It opens to what they had said, to the model's answer, and to what became of
 * the files. A file that is not as it was before the turn is named under the line, also while that is closed. So is a command
 * that the undo stopped, and the folder that has what the turn had written, where the person may have saved some of it. Where
 * a server's tool ran, it says there that what this did elsewhere stays: the drive may have asked nothing before.
 */
export function TakenBack({ node, onPutBack }: { readonly node: Folded<UndoneNode>; readonly onPutBack?: PutBack }) {
  const target = useTarget() === node.id;
  const [chosen, choose] = useState<boolean>();
  const open = chosen ?? target;
  const back = node.back.length + node.backMore;
  const asked = leftAsAsked(node);
  const elsewhere = staysElsewhere(node.servers);
  return (
    <div className="ex-undone" role="group" aria-label="you took this back" id={node.id} data-id={node.id} data-target={target ? '' : undefined}>
      <button type="button" className="ex-line" aria-expanded={open} onClick={() => choose(!open)}>
        <Arrow />
        <span>You took back</span>
        <span className="ex-line__what">{node.text.split('\n').find((line) => line.trim() !== '')}</span>
        {back > 0 ? <span>{`${count(back)} ${back === 1 ? 'file is' : 'files are'} as before`}</span> : null}
      </button>
      {open ? (
        <div className="ex-under">
          <Prose text={node.text} kind="ask" />
          {node.files ? <Files files={node.files} /> : null}
          {node.answer !== '' ? <Prose text={node.answer} kind="answer" /> : null}
          <p className="ex-mark">
            The model has nothing of this turn.
            {onPutBack ? (
              <button type="button" className="ex-push" {...press(() => onPutBack(node))}>
                Put it back in the box
              </button>
            ) : null}
          </p>
          <Paths says="As before the turn:" paths={node.back} more={node.backMore} />
          {node.keptIn !== undefined && !node.mayBeTheirs ? <Paths says={KEPT_IN} paths={[node.keptIn]} more={0} /> : null}
          {node.left.length > STAYS_SHOWN || asked !== undefined ? <Paths says="Not as before the turn:" paths={node.left.map(({ path, why }) => (why === undefined ? path : `${path}, because ${staysBecause(why)}`))} more={node.leftMore} /> : null}
          {node.ran ? <p className="ex-mark">{NOT_LOOKED_AT}</p> : null}
        </div>
      ) : null}
      {leftAsItIs(node).map((says) => (
        <p key={says} className="ex-mark" data-lost="">
          {says}
        </p>
      ))}
      {asked !== undefined ? <p className="ex-mark">{asked}</p> : null}
      {elsewhere !== undefined ? <p className="ex-mark">{elsewhere}</p> : null}
      {node.stopped.map((command, i) => (
        <p key={i} className="ex-mark">
          <span>
            The undo stopped a command that still ran in the background: <code>{inOneLine(command)}</code>
          </span>
        </p>
      ))}
      {node.keptIn !== undefined && node.mayBeTheirs ? (
        <p className="ex-mark">
          <span>
            {KEPT_IN} <code>{node.keptIn}</code>
          </span>
        </p>
      ) : null}
    </div>
  );
}

/** What is said of the folder that has what an undo changed and took away. */
const KEPT_IN = 'What the turn had written is in this folder:';

/** Files by their PATHS, and how many MORE there are, under what is said of them. Nothing where there are none. */
function Paths({ says, paths, more }: { readonly says: string; readonly paths: readonly string[]; readonly more: number }) {
  if (paths.length === 0) return null;
  return (
    <div className="ex-paths">
      <p>{says}</p>
      <ul>
        {paths.map((path) => (
          <li key={path}>{path}</li>
        ))}
        {more > 0 ? <li>{`${count(more)} more`}</li> : null}
      </ul>
    </div>
  );
}

/** What the person said while a turn runs, until the model reads it: with the way to take it back. */
export function PlainWaiting({ node, inTurn, over, onTakeBack }: { readonly node: Folded<Waiting>; readonly inTurn: boolean; readonly over: boolean; readonly onTakeBack?: () => void }) {
  return (
    <div className="ex-said" role="group" aria-label="you said" data-waiting="">
      <div className="ex-said__bubble">
        <Prose text={node.text} kind="ask" />
        {node.files ? <Files files={node.files} /> : null}
      </div>
      <p className="ex-mark">
        {over ? 'The model did not get this, because the session ended first.' : inTurn ? 'The model gets this after the step that it is on.' : 'The model gets this next.'}
        {onTakeBack ? (
          <button type="button" className="ex-push" aria-label={`Take back: ${node.text.slice(0, 60)}`} {...press(onTakeBack)}>
            Take it back
          </button>
        ) : null}
      </p>
    </div>
  );
}

/** What the model said, on the page itself. What it thought is one line, until it is opened. */
function Answer({ node }: { readonly node: Folded<AssistantNode> }) {
  const target = useTarget();
  const live = node.progress === 'prefill' || node.progress === 'streaming';
  const under = live ? undefined : underAnswer(node);
  const calls = node.stop === 'tool_calls';
  if (node.reasoning === '' && node.text === '' && !node.failure && under === undefined) return null;
  return (
    <div className="ex-answer" role="group" aria-label="the model" id={node.id} data-id={node.id} data-target={target === node.id ? '' : undefined} data-calls={calls ? '' : undefined}>
      {node.reasoning !== '' ? <Thought text={node.reasoning} live={live && node.text === ''} /> : null}
      {node.text !== '' ? <Prose text={node.text} kind="answer" caret={live} /> : null}
      {under !== undefined ? (
        <p className="ex-mark" data-lost={under.lost ? '' : undefined}>
          {under.says}
        </p>
      ) : null}
      {node.failure ? (
        <div className="ex-wrong" role="alert">
          {failedBecause(node.failure).map((says, i) => (
            <p key={i}>{says}</p>
          ))}
        </div>
      ) : null}
      {/* What closes a turn is what a person takes with them; what stands before a call seldom is. */}
      {!live && node.text !== '' && !calls ? (
        <span className="ex-answer__copy">
          <Copy text={node.text} label="Copy" />
        </span>
      ) : null}
    </div>
  );
}

/** How much of a thought its line holds: more than fits in it. */
const THOUGHT_SHOWN = 240;

/** What the model thought: its first words in one line, and all of it once that is opened. */
function Thought({ text, live }: { readonly text: string; readonly live: boolean }) {
  const [open, setOpen] = useState(false);
  return (
    <>
      <button type="button" className="ex-line" aria-expanded={open} title={open ? 'Hide what the model thought' : 'Show what the model thought'} onClick={() => setOpen(!open)}>
        <Arrow />
        <span className="ex-line__what">{text.slice(0, THOUGHT_SHOWN).replace(/\s+/g, ' ')}</span>
      </button>
      {open ? (
        <div className="ex-under">
          <Prose text={text} kind="reasoning" caret={live} />
        </div>
      ) : null}
    </>
  );
}

/**
 * A turn that did not end by itself, where what stands above does not say why. And what of an earlier session the model lost
 * with it, or that the server may refuse something further back there: with the notes that would be left.
 */
function TurnEnded({ node, above }: { readonly node: Folded<SettledNode>; readonly above: AssistantNode | undefined }) {
  const said = node.capped || above?.failure !== undefined;
  const { earlierOutputs, refusesEarlier } = node;
  if (said && earlierOutputs === undefined && refusesEarlier === undefined) return null;
  return (
    <div id={node.id} data-id={node.id}>
      {said ? null : (
        <p className="ex-wrong" role="note">
          {endedBecause(node)}
        </p>
      )}
      {earlierOutputs === undefined ? null : (
        <p className="ex-mark" data-lost="" role="note">
          {earlierGone(earlierOutputs)}
        </p>
      )}
      {refusesEarlier === undefined ? null : (
        <>
          <p className="ex-mark" role="note">
            {keepsRefusing(refusesEarlier, `“${FROM_THE_NOTES.label}”`)}
          </p>
          {refusesEarlier.notes?.length ? <Notes notes={refusesEarlier.notes} alone={refusesEarlier.alone} /> : null}
        </>
      )}
    </div>
  );
}

/** The NOTES that the model would go on from, or that it has ALONE by now, in one line that opens. */
function Notes({ notes, alone }: { readonly notes: readonly string[]; readonly alone: true | undefined }) {
  const [open, setOpen] = useState(false);
  return (
    <>
      <button type="button" className="ex-line" aria-expanded={open} onClick={() => setOpen(!open)}>
        <Arrow />
        <span>
          {notes.length === 1 ? 'The note' : `The ${notes.length} notes`} that the model {alone ? 'has' : 'would go on from'}
        </span>
      </button>
      {open ? (
        <div className="ex-under">
          {notes.map((note, i) => (
            <pre key={i}>{note}</pre>
          ))}
        </div>
      ) : null}
    </>
  );
}

/** Another model, or another level of effort, from here on: which SAYS it, and what the next message costs. */
function Changed({ node, says: [what, costs] }: { readonly node: Folded<ModelNode> | Folded<EffortNode>; readonly says: readonly [string, string?] }) {
  return (
    <div className="ex-changed-to" role="note" id={node.id} data-id={node.id}>
      <p className="ex-between">
        <span>{what}</span>
      </p>
      {costs !== undefined ? <p>{costs}</p> : null}
    </div>
  );
}

/** How many of the last lines that a server wrote stand under the word that it is gone, before all of them are asked for. */
const WROTE_SHOWN = 3;

/** An MCP server that did not start, or that stopped: its tools are not there. What it wrote last often says why. HELPS is what a person can do about it. */
export function ServerGone({ server, helps }: { readonly server: Folded<ServerNode> | (Session['servers'][number] & { readonly failed: string }); readonly helps?: string }) {
  const [all, setAll] = useState(false);
  const [what, more] = serverGone(server);
  const place = 'id' in server ? { id: server.id, 'data-id': server.id } : {};
  const wrote = server.said?.split('\n') ?? [];
  return (
    <div className="ex-changed-to" role="note" data-server={server.name} {...place}>
      <p className="ex-between">
        <span>{what}</span>
      </p>
      <p>
        <Words text={more} />
      </p>
      {wrote.length > 0 ? (
        <div className="ex-under">
          <pre className="ex-output">{(all ? wrote : wrote.slice(-WROTE_SHOWN)).join('\n')}</pre>
          {wrote.length > WROTE_SHOWN ? <All lines={wrote.length} open={all} onAll={setAll} /> : null}
        </div>
      ) : null}
      {helps !== undefined ? <p>{helps}</p> : null}
    </div>
  );
}

/** Where the context was rebuilt, and SAYS what that left the model (`roomMade`). */
export function PlainRefill({ node, says }: { readonly node: Folded<MeditationNode>; readonly says: string }) {
  return (
    <p className="ex-between" role="note" id={node.id} data-id={node.id}>
      <span>{says}</span>
    </p>
  );
}

// ------------------------------------------------------------------ what was done

/** How many lines a thing shows once it is opened, before all of it is asked for. */
const SHOWN = 12;

/** One thing that the model did, as one line. Opened, it shows the command and what came of it, or the lines that it changed. */
function Did({ node, onBackground }: { readonly node: Folded<ToolNode>; readonly onBackground?: () => void }) {
  const target = useTarget() === node.id;
  const [chosen, choose] = useState<boolean>();
  const now = useNow();
  const asks = usePromptOf(node) !== undefined;
  const since = useSince(node, asks);
  // What is not begun is not here yet, so that each line comes in at the end and stays where it is.
  if (node.writing || node.waiting) return null;
  const deed = deedOf(node, asks);
  const open = chosen ?? target;
  const lines = linesOf(changesIn([node]));
  // One that never ran took no time: what passed was the person's, over the question.
  const time = node.running ? Math.max(0, now - since) : node.outcome === 'refused' || hadBegun(node) === false ? 0 : (node.ms ?? 0);
  const wrong = deed.failed ? failureOf(node) : '';
  return (
    <div className="ex-did" id={node.id} data-id={node.id} data-target={target ? '' : undefined} data-state={asks ? 'asks' : node.running ? 'runs' : deed.failed ? 'failed' : 'done'}>
      <button type="button" className="ex-line" aria-expanded={open} onClick={() => choose(!open)}>
        <Arrow />
        <span>{deed.did}</span>
        {deed.tool ? (
          <>
            <code className="ex-line__what">{deed.tool.title}</code>
            <span className="ex-line__what">in {deed.tool.server}</span>
          </>
        ) : null}
        {deed.what !== '' ? <code className="ex-line__what">{deed.what.split('\n')[0]}</code> : null}
        {lines && lines.added + lines.removed > 0 ? <Counted {...lines} /> : null}
        {deed.ended !== undefined ? <span data-bad={deed.failed ? '' : undefined}>{deed.ended}</span> : null}
        {time >= 1000 && !asks ? <span className="ex-line__time">{lasted(time)}</span> : null}
      </button>
      {node.running && node.nearTimeout && onBackground ? (
        <p className="ex-mark">
          It is close to {lasted(node.nearTimeout.timeoutMs)}, the longest it may run.
          <button type="button" className="ex-push" {...press(onBackground)}>
            Let it run on in the background
          </button>
        </p>
      ) : null}
      {open ? (
        <div className="ex-under">
          <Work node={node} />
          {node.running && !asks && node.tool === 'bash' && onBackground && !node.nearTimeout ? (
            <p className="ex-mark">
              <button type="button" className="ex-push" {...press(onBackground)}>
                Let it run on in the background
              </button>
            </p>
          ) : null}
        </div>
      ) : wrong !== '' ? (
        <pre className="ex-under ex-output">{wrong}</pre>
      ) : null}
      {/* A picture is what the call gave. That a long text is kept whole is asked for with the text. */}
      {node.files ? <Files files={open ? node.files : node.files.filter(isPicture)} /> : null}
      {node.keptInPart ? (
        <p className="ex-mark">
          It printed {size(node.keptInPart.printed)}. The session keeps the beginning of that, {size(node.keptInPart.kept)}.
        </p>
      ) : null}
      {node.leftOut ? (
        <p className="ex-mark" data-lost="">
          The model does not have what this gave, because the server refused it.
        </p>
      ) : node.unseen !== undefined ? (
        <Unseen says={picturesRefused(picturesIn(node.files))} said={node.unseen} />
      ) : null}
    </div>
  );
}

/** How many lines went in, and how many went out. */
function Counted({ added, removed }: { readonly added: number; readonly removed: number }) {
  return (
    <span className="ex-counted">
      <span aria-hidden="true">
        {added > 0 ? <ins>+{count(added)}</ins> : null} {removed > 0 ? <del>−{count(removed)}</del> : null}
      </span>
      <span className="ex-diff__said">{linesSaid(added, removed)}</span>
    </span>
  );
}

/** What a call was and what came of it: an edit as the lines it changed, a write as the file, any other as the call and its output. */
function Work({ node }: { readonly node: Folded<ToolNode> }) {
  const [all, setAll] = useState(false);
  const edit = node.tool === 'edit' ? editOf(node.args) : undefined;
  const write = node.tool === 'write' ? writeOf(node.args) : undefined;
  const rows = useMemo(() => (edit ? withContext(diffLines(edit.before, edit.after), AROUND) : []), [edit?.before, edit?.after]);
  const written = useMemo(() => (write ? write.content.replace(/\n$/, '').split('\n') : []), [write?.content]);
  const became = landing(node);
  const undone = became === 'failed' || became === 'stopped' ? { notApplied: true } : {};
  const said = gaveOf(node);
  if (edit || write) {
    const total = edit ? rows.length : written.length;
    return (
      <>
        {edit ? <Diff rows={rows} shown={all ? Infinity : FILE_PEEK} path={edit.path} {...undone} /> : <Written lines={written} shown={all ? Infinity : FILE_PEEK} path={write!.path} {...undone} />}
        {total > FILE_PEEK ? <All lines={total} open={all} onAll={setAll} /> : null}
        {edit && lastBreak(edit.before, edit.after) ? <p className="ex-mark">{lastBreak(edit.before, edit.after)}</p> : null}
        {became === 'failed' ? <pre className="ex-output">{node.output}</pre> : null}
      </>
    );
  }
  const call = callOf(node.tool, node.args);
  const text = node.served ? givenOf(node) : node.arguments === '' || Object.keys(node.args).length > 0 ? call.text : `${node.tool}(${node.arguments})`;
  return (
    <>
      {text !== '' && (!call.known || text.includes('\n')) ? <pre>{text}</pre> : null}
      {said !== '' ? <Output text={said} /> : node.outcome === 'ran' ? <p className="ex-mark">{node.served ? 'It gave nothing back.' : 'It printed nothing.'}</p> : null}
      <p className="ex-mark">
        {call.prompt === '$' ? <Copy text={call.text} label="Copy the command" /> : null}
        {said !== '' ? <Copy text={said} label="Copy the output" /> : null}
      </p>
    </>
  );
}

/** What a command printed: its first lines, and all of them on asking. */
function Output({ text }: { readonly text: string }) {
  const [all, setAll] = useState(false);
  const lines = useMemo(() => text.replace(/\n$/, '').split('\n'), [text]);
  return (
    <>
      <pre className="ex-output" tabIndex={all ? 0 : undefined}>
        {(all ? lines : lines.slice(0, SHOWN)).join('\n')}
      </pre>
      {lines.length > SHOWN ? <All lines={lines.length} open={all} onAll={setAll} /> : null}
    </>
  );
}

function All({ lines, open, onAll }: { readonly lines: number; readonly open: boolean; readonly onAll: (open: boolean) => void }) {
  return (
    <button type="button" className="ex-push" aria-expanded={open} onClick={() => onAll(!open)}>
      {open ? 'Show less' : `Show all ${count(lines)} lines`}
    </button>
  );
}

/** A command that the person ran in the project folder: with what it printed, since that is why they ran it. */
function YouRan({ node, over, onStop }: { readonly node: Folded<ShellNode>; readonly over: boolean; readonly onStop?: () => void }) {
  const target = useTarget();
  const now = useNow();
  const ended = endedOf(node);
  const told = toldOf(node, over);
  const time = node.running ? Math.max(0, now - node.startedAt) : (node.ms ?? 0);
  return (
    <div className="ex-did" role="group" aria-label="you ran" id={node.id} data-id={node.id} data-target={target === node.id ? '' : undefined} data-state={node.running ? 'runs' : ended !== undefined ? 'failed' : 'done'}>
      <div className="ex-line">
        <span>You ran</span>
        <code className="ex-line__what">{node.command}</code>
        {ended !== undefined ? <span data-bad="">{ended}</span> : null}
        {time >= 1000 ? <span className="ex-line__time">{lasted(time)}</span> : null}
        {node.running && onStop ? (
          <button type="button" className="ex-push" {...press(onStop)}>
            Stop it
          </button>
        ) : null}
      </div>
      {node.output ? (
        <div className="ex-under">
          <Output text={withoutNotice(node.output)} />
        </div>
      ) : null}
      {node.files ? <Files files={node.files} /> : null}
      {told && !node.running ? (
        <p className="ex-mark" data-lost={told.lost ? '' : undefined}>
          {told.says}
        </p>
      ) : null}
    </div>
  );
}

const isPicture = (file: FileRef): boolean => file.media_type.startsWith('image/');

/** The files that came with a message or out of a call: the pictures drawn, and a word for any other. */
function Files({ files }: { readonly files: readonly FileRef[] }) {
  if (files.length === 0) return null;
  return (
    <ul className="ex-kept">
      {files.map((file) => (
        <li key={`${file.sha256}/${file.path}`}>
          {isPicture(file) ? (
            <Picture file={file} />
          ) : (
            <p className="ex-mark" title={file.path}>
              The whole of it, {size(file.bytes)}, is kept with the session.
            </p>
          )}
        </li>
      ))}
    </ul>
  );
}

/** A picture, small until it is pressed. It has its place before its bytes are here, so that nothing moves when they come. */
function Picture({ file }: { readonly file: FileRef }) {
  const { reading, url, unopened } = useImage(file);
  const [large, setLarge] = useState(false);
  if (reading.kind !== 'shown' && reading.kind !== 'reading')
    return (
      <p className="ex-mark" title={said(reading, file)}>
        A picture that cannot be shown here.
      </p>
    );
  return (
    <button type="button" className="ex-picture" aria-pressed={large} title={large ? 'Make it small again' : 'Show it at its own size'} disabled={url === undefined} onClick={() => setLarge(!large)}>
      {url === undefined ? null : <img src={url} alt={file.path} data-sha256={file.sha256} onError={unopened} />}
    </button>
  );
}

// ------------------------------------------------------------------ what came of it

/** The files that were changed, a line each, and how many MORE there are. Pressed, a line shows what went in and what went out. */
function ChangedList({ changes, more = 0 }: { readonly changes: readonly Change[]; readonly more?: number }) {
  return (
    <ul className="ex-changed-files" aria-label="files that were changed">
      {changes.map((change) => (
        <ChangedFile key={change.path} change={change} />
      ))}
      {more > 0 ? <li className="ex-mark">{`and ${count(more)} more`}</li> : null}
    </ul>
  );
}

function ChangedFile({ change }: { readonly change: Change }) {
  const [open, setOpen] = useState(false);
  const lines = linesOf([change]);
  return (
    <li>
      <button type="button" className="ex-line" aria-expanded={open} onClick={() => setOpen(!open)}>
        <Arrow />
        <code className="ex-line__what">{change.path}</code>
        {change.became ? <span>{change.became === 'new' ? 'new' : 'deleted'}</span> : null}
        {lines ? <Counted {...lines} /> : change.overwritten ? <span>written anew</span> : change.replaceAll ? <span>changed in every place</span> : null}
      </button>
      {open ? (
        <div className="ex-under">
          <WhatChanged change={change} />
        </div>
      ) : null}
    </li>
  );
}

/** What went in and what went out of a file: as the session keeps it, or as the calls that changed it say. */
function WhatChanged({ change }: { readonly change: Change }) {
  const turns = useChangedLines(change.path, change.kept ?? []);
  // It is here in a moment.
  if (turns === 'reading' && change.kept) return null;
  if (turns !== undefined && turns !== 'reading') return turns.map((rows, turn) => <Kept key={turn} rows={rows} path={change.path} />);
  if (change.calls.length === 0) return <p className="ex-mark">What changed in it cannot be shown here.</p>;
  return change.calls.map((call) => <Work key={call.id} node={call} />);
}

/** What one turn changed in a file. */
function Kept({ rows, path }: { readonly rows: readonly Row[]; readonly path: string }) {
  const [all, setAll] = useState(false);
  return (
    <>
      <Diff rows={rows} shown={all ? Infinity : FILE_PEEK} path={path} />
      {rows.length > FILE_PEEK ? <All lines={rows.length} open={all} onAll={setAll} /> : null}
    </>
  );
}

/** Whether two drawings show the same of a turn's files. */
function sameChanges(was: TurnChanges | undefined, is: TurnChanges | undefined): boolean {
  if (was === undefined || is === undefined) return was === is;
  const same = (a: Change, b: Change) =>
    a.path === b.path && a.added === b.added && a.removed === b.removed && a.became === b.became && a.kept?.join() === b.kept?.join() && a.calls.length === b.calls.length && a.calls.every((call, i) => call === b.calls[i]);
  return was.more === is.more && was.changes.length === is.changes.length && was.changes.every((change, i) => same(change, is.changes[i]!));
}

/** Under a turn that is over: the files that it CHANGED, and under the last one the way to take it back; AGAIN, where the person has just taken back the one after it. */
export const TurnCame = memo(
  function TurnCame({ changed, onUndo, again = false }: { readonly changed: TurnChanges | undefined; readonly onUndo: (() => Promise<void>) | undefined; readonly again?: boolean | undefined }) {
    const [open, setOpen] = useState(false);
    const lines = changed?.more === 0 ? linesOf(changed.changes) : undefined;
    const files = changed ? changed.changes.length + changed.more : 0;
    return (
      <div className="ex-came" data-alone={changed ? undefined : ''}>
        <div className="ex-came__row">
          {changed ? (
            <button type="button" className="ex-line" aria-expanded={open} onClick={() => setOpen(!open)}>
              <Arrow />
              <span>
                Changed {count(files)} {files === 1 ? 'file' : 'files'}
              </span>
              {lines ? <Counted {...lines} /> : null}
            </button>
          ) : null}
          {onUndo ? <Undo onUndo={onUndo} again={again} /> : null}
        </div>
        {changed && open ? (
          <div className="ex-under">
            <ChangedList {...changed} />
          </div>
        ) : null}
      </div>
    );
  },
  (was, is) => was.onUndo === is.onUndo && was.again === is.again && sameChanges(was.changed, is.changed),
);

/** What takes the last turn back; AGAIN, where the person has just taken back the one after it. */
interface TakesBack {
  readonly onUndo: () => Promise<void>;
  readonly again: boolean;
}

/**
 * Takes the last turn back. Once that is done, this button stands under the turn before it, and often in the same place on the
 * screen. So a press before a person could have seen that is a second press of the one before, and takes nothing back.
 */
function Undo({ onUndo, again }: TakesBack) {
  const [out, setOut] = useState(false);
  const since = useRef(performance.now());
  const takes = async () => {
    if (performance.now() - since.current < CONFIRM_AFTER_MS) return;
    setOut(true);
    await onUndo();
    setOut(false);
  };
  return (
    <button type="button" className="ex-push" data-bare="" disabled={out} title="Takes back your last message, and what the model did after it. The files that it changed go back too." {...press(() => void takes())}>
      {out ? 'Undoing…' : again ? 'Undo this turn too' : 'Undo'}
    </button>
  );
}

/** After a turn that ended short: what a person is likely to do next, as buttons; and UNDO, where the turn has no other place for it. */
export function WhatNext({ next, act, onPutBack, undo }: { readonly next: Next; readonly act: (command: Command) => Promise<Ack>; readonly onPutBack: PutBack; readonly undo?: TakesBack | undefined }) {
  const { ask, also } = next;
  const [why, setWhy] = useState<string>();
  const takes = async (command: Command) => {
    setWhy(undefined);
    const ack = await act(command);
    if (ack.ok) return;
    setWhy(ack.refused === 'nothing-to-meditate' ? NO_NOTES : asSentence(refusalOf(ack.refused).label));
  };
  return (
    <p className="ex-next">
      <button type="button" className="ex-push" title={next.title} {...press(() => void takes(next.command))}>
        {next.label}
      </button>
      {ask ? (
        <button type="button" className="ex-push" title="Puts your message back in the box" {...press(() => onPutBack(ask))}>
          Change it first
        </button>
      ) : null}
      {also ? (
        <button type="button" className="ex-push" title={also.title} {...press(() => void takes(also.command))}>
          {also.label}
        </button>
      ) : null}
      {undo ? <Undo {...undo} /> : null}
      {why !== undefined ? <span role="alert">{why}</span> : null}
    </p>
  );
}

// ------------------------------------------------------------------ the row over the box

/**
 * What goes on now, in the row between the page and the box. The row keeps its height when it has nothing to say, so that
 * nothing above it moves as a turn begins and ends.
 */
export function Status({ session, link, why, asks, now, playing, onReconnect }: {
  readonly session: Session;
  readonly link: Link;
  /** Why the connection is not live, when the transport says. */
  readonly why?: string;
  /** Something waits for the person's answer. */
  readonly asks: boolean;
  readonly now: number;
  /** A recording plays: nobody waits for it, and nobody's turn comes. */
  readonly playing: boolean;
  readonly onReconnect?: () => void;
}) {
  const live = link === 'live';
  const doing = !live ? undefined : asks ? { says: 'Waiting for you' } : doingOf(session, now);
  const left = !live || doing ? [] : inTheBackground(session);
  const broken = live ? undefined : linkSays(link, why, session.state !== 'connecting');
  return (
    <>
      <p className="ex-status" data-bad={link === 'lost' ? '' : undefined} data-works={doing && !asks ? '' : undefined}>
        <span>{broken ?? doing?.says}</span>
        {doing?.since !== undefined ? <span>{lasted(now - doing.since)}</span> : null}
        {link === 'lost' && onReconnect ? (
          <button type="button" className="ex-push" {...press(onReconnect)}>
            Connect again
          </button>
        ) : null}
        {left.length > 0 ? <a href={`#${left.at(-1)!.id}`}>{left.length === 1 ? 'A command runs in the background' : `${left.length} commands run in the background`}</a> : null}
      </p>
      {/* The row's words change with every line that the model writes, and a screen reader would read each of them out. */}
      <p className="ex-heard" role="status">
        {playing ? null : (broken ?? heardOf(session, asks))}
      </p>
    </>
  );
}

/** Beside the nodes, with the details open: nothing of this. */
const NOTHING_BESIDE: { readonly changed: ReadonlyMap<string, TurnChanges>; readonly next: Next | undefined } = { changed: new Map(), next: undefined };

/** What stands on the plain page beside the nodes of the trunk: the files that each turn changed, by its last node, and the next step after a turn that ended short. The other page does not wait for it. */
export function useBeside(session: Session, plain: boolean): typeof NOTHING_BESIDE {
  return useMemo(() => (plain ? { changed: changedByTurn(session), next: nextOf(session) } : NOTHING_BESIDE), [session.memory, session.state, plain]);
}
