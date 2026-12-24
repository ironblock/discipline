import { useState } from 'react';

import type { AssistantNode, EffortNode, Folded, ModelNode, OffTrunk, ServerNode, Session, SettledNode, SystemNode, ToolNode, UserNode, Waiting } from '../session/fold.ts';
import { Block } from './Block.tsx';
import { count, tokens, took } from './format.ts';
import { Copy } from './Copy.tsx';
import { CorrectionChips, ForkAction, KeepAction, ShadowMarks } from './Gestures.tsx';
import { edgeOf, readingOf, warmOf, writingOf, writtenApart } from './flow.ts';
import { Flowing } from './Flowing.tsx';
import { DEFAULT_EFFORT } from './levels.ts';
import { FileResults, Unseen } from './Files.tsx';
import { earlierGone, keepsRefusing, OLDER_REFUSED, serverGone } from './plain.ts';
import { Prose } from './Prose.tsx';
import { alarmOf, failOf, settleOf, stopOf } from './sets.ts';
import { elapsed, useNow } from './surface.tsx';
import { Words } from './Words.tsx';
import './message.css';

/**
 * The first lines of a text, cut where Markdown allows: never inside a code
 * block the preview opened, which would render as an empty box.
 */
export function preview(text: string, lines: number): { readonly shown: string; readonly hidden: number } {
  const all = text.split('\n');
  let cut = Math.min(lines, all.length);
  const fences = all.slice(0, cut).filter((line) => /^\s*(```|~~~)/.test(line)).length;
  if (fences % 2 === 1) {
    const opened = all.slice(0, cut).findLastIndex((line) => /^\s*(```|~~~)/.test(line));
    // Cut before the block; or, when the text opens with it, after it: the block whole, or the text whole if it never closes.
    if (opened > 0) cut = opened;
    else {
      const closed = all.findIndex((line, i) => i > cut - 1 && /^\s*(```|~~~)/.test(line));
      cut = closed === -1 ? all.length : closed + 1;
    }
  }
  return { shown: all.slice(0, cut).join('\n'), hidden: all.length - cut };
}

/** The trunk's system prompt: the phase's priming, or working memory rendered. */
export function SystemMessage({ node }: { readonly node: Folded<SystemNode> }) {
  const [open, setOpen] = useState(false);
  const clipped = preview(node.text, 3);
  const shown = open ? node.text : clipped.shown;
  return (
    <Block
      tone="system"
      // The refill as a user message (#604) is the harness's summary, sent in the user's role -- never the operator's words.
      label={node.render === undefined ? 'system' : `${node.placement === 'message' ? 'harness summary' : 'system'} · render ${node.render}`}
      {...(node.tokens !== undefined ? { input: <span title="tokens in the prefix">{tokens(node.tokens)} tok</span> } : {})}
      provenance={node}
      id={node.id}
    >
      <Prose text={shown} kind="system" />
      {clipped.hidden > 0 ? (
        <button type="button" className="ex-more" aria-expanded={open} onClick={() => setOpen(!open)}>
          {open ? 'less' : `${clipped.hidden} more lines`}
        </button>
      ) : null}
    </Block>
  );
}

/**
 * The mark of a turn that ended without an answer, however it ended, on its ask and on what answered it (#289): the words
 * are the surface's, the fact the log's -- `diet` sends the model only finished turns, so such a turn is gone from what it
 * reads next.
 */
const outOfContext = (why: OffTrunk) => ({
  value: <span className="ex-context-out">not in the model's context</span>,
  title:
    why === 'rolled-back'
      ? 'this turn was inside a tangent the operator closed: the trunk was rolled back to before it, and the model will not read it again (#608)'
      : why === 'refused'
      ? 'the server refused the request that held this, so it left the conversation: say it again if the refusal had another cause (#1200)'
      : why === 'cancelled'
      ? 'this turn was cancelled before it said anything: the drive keeps nothing of it, and the model will not read this ask or its answer (#575)'
      : 'this turn ended without an answer, and the model will not read this: the drive keeps only the steps that finished, with the ask before them (#541)',
});

/**
 * What the operator said while a turn ran, before the model has read it (log v53): under the step that runs, marked, with
 * the way to take it back. Once a request carries it, it is the message at its place in the turn, or the next turn's ask.
 */
export function WaitingMessage({ node, inTurn, over = false, onTakeBack }: { readonly node: Folded<Waiting>; readonly inTurn: boolean; /** The session is over, and it was never sent. */ readonly over?: boolean; readonly onTakeBack?: () => void }) {
  return (
    <Block
      tone="user"
      label="user"
      stats={[
        { value: <span className="ex-waiting-said">{over ? 'never sent' : inTurn ? 'waiting · sent after this step' : 'waiting · starts the next turn'}</span>, title: over ? 'the session ended before the model read this' : 'the model has not read this yet' },
        onTakeBack && {
          value: (
            <button type="button" className="ex-more" aria-label={`Take back message ${node.steer}`} onClick={onTakeBack}>
              take back
            </button>
          ),
          title: 'put it back in the box, unsent',
        },
      ]}
      provenance={node}
      id={`waiting/${node.steer}`}
    >
      <Prose text={node.text} kind="ask" />
      {node.files ? <FileResults files={node.files} label="what the operator attached" /> : null}
    </Block>
  );
}

/** A person's ask. Its header says what it will cost to read: the new tokens it put in front of the model. */
export function UserMessage({ node }: { readonly node: Folded<UserNode> }) {
  return (
    <Block
      tone="user"
      label="user"
      {...(node.prefill
        ? {
            input: (
              <span title={`new tokens this ask put in front of the model; ${tokens(node.prefill.cached)} before it were warm, reused from the slot`}>
                +{tokens(node.prefill.fresh)} tok
              </span>
            ),
          }
        : {})}
      stats={[
        node.scoping && { value: <span className="ex-scope-answer">scope answer</span>, title: 'the operator marked this the scope answer: a session that asks side questions asks one after its turn (#374)' },
        node.steered && { value: 'sent while it worked', title: 'it joined the turn after what stands above it' },
        node.outOfContext && outOfContext(node.outOfContext),
      ]}
      provenance={node}
      id={node.id}
      actions={
        <>
          <Copy text={node.text} />
          <KeepAction logged={node.logged} label={node.steered ? `message ${node.id}` : `ask ${node.turn}`} />
        </>
      }
    >
      <Prose text={node.text} kind="ask" />
      {/* What the operator attached (#372): the screenshot, from its checked bytes, under the words. */}
      {node.files ? <FileResults files={node.files} label="what the operator attached" unseen={node.outOfContext === undefined ? node.unseen : undefined} /> : null}
      {node.olderUnseen !== undefined ? <Unseen says={OLDER_REFUSED} said={node.olderUnseen} /> : null}
      {/* What the harness sent after the ask (#574), in the order it did (#619): never the operator's words. */}
      {node.phaseNoted ? <HarnessNote note="phase" label="harness · phase ground rules" text={node.phaseNoted} /> : null}
      {node.delivered ? <HarnessNote note="delivered" label={`harness · fork delivery · ${node.delivered.framing}`} text={node.delivered.text} /> : null}
      {node.recalled ? <HarnessNote note="recalled" label={`harness · recall · ${node.recalled.recall}`} text={node.recalled.text} /> : null}
      {node.reminded ? <HarnessNote note="reminded" label="harness · self-capture reminder" text={node.reminded} /> : null}
      {node.noticed ? <HarnessNote note="notice" label="harness · notice" text={node.noticed} /> : null}
      {/* The person's own commands that this message told the model of: each is drawn whole where it ran (OwnCommand.tsx). */}
      {node.ran ? (
        <section className="ex-harness-note" data-note="ran" aria-label="your commands sent with this message" title="the model was sent each of these commands, its exit code and its output, ahead of your words">
          <span className="ex-harness-note__label">sent with it: the output of</span>
          <ul className="ex-harness-note__ran">
            {node.ran.map(({ id, command }) => (
              <li key={id}>
                <a href={`#${id}`}>{command}</a>
              </li>
            ))}
          </ul>
        </section>
      ) : null}
    </Block>
  );
}

/**
 * A note the harness put after the operator's ask, as the model was sent it (#574): a fork's patches delivered, an
 * archived item recalled, self-capture's reminder. Drawn under the ask and named as the harness's, so nobody reads
 * it as what the operator wrote.
 */
function HarnessNote({ note, label, text }: { readonly note: string; readonly label: string; readonly text: string }) {
  return (
    <section className="ex-harness-note" data-note={note} aria-label={label} title="the harness sent this after the ask: these are not the operator's words">
      <span className="ex-harness-note__label">{label}</span>
      <Prose text={text} kind="ask" />
    </section>
  );
}

/**
 * The model on the trunk: what it read, apart from what it wrote. The
 * reading is its header, along its top edge -- right under the ask or tool
 * output it mostly is; the writing is its body, reasoning in italic then the
 * answer streamed from line 1, and its footer. Both count up while they run.
 * The tool calls it ended in (`calls`) are the nodes after it (ToolBlock):
 * then its footer is its text's share, where the drive said where the calls
 * began, and nothing where it did not -- the whole closes the first call.
 * Having written no text, it is one row: what it read.
 */
export function AssistantMessage({ node, calls = [] }: { readonly node: Folded<AssistantNode>; readonly calls?: readonly Folded<ToolNode>[] }) {
  const [thinking, setThinking] = useState(false);
  const live = node.progress === 'prefill' || node.progress === 'streaming';
  const long = node.reasoning.length > 280;
  const showReasoning = node.reasoning !== '' && (thinking || !long || (live && node.text === ''));
  const now = useNow();
  // Prefill is silent by nature, and a long one is the cost worth flagging: it
  // escalates on its total. A generation escalates only on silence -- time
  // since its last token -- never while tokens are arriving.
  const worry = node.progress === 'prefill' ? elapsed(now, node.startedAt).level : elapsed(now, node.lastActivityAt).level;
  const streamingInto = node.progress === 'streaming' ? (node.text === '' ? 'reasoning' : 'answer') : undefined;
  // It wrote no text: a step, not a message.
  const bare = node.progress === 'done' && node.text === '' && node.reasoning === '';
  // The log's `capped` is the record that it hit the cap, whatever the server spelled its finish (#290).
  const stopped = stopOf(node.capped ? 'length' : (node.stop ?? 'stop'));
  const reading = readingOf(node, now);
  const apart = calls.length > 0 ? writtenApart(node) : undefined;
  // What it wrote, in its footer: all of it, or its text's share, or -- ending in calls it wrote as one with them -- nothing here.
  const writing = calls.length === 0 ? writingOf(node, now) : apart?.text;
  const warm = warmOf(node);
  const readLine = reading ? <Flowing flow={reading} level={worry} {...(warm !== undefined ? { title: `new tokens read; ${tokens(warm)} more were warm, reused from the slot` } : {})} /> : undefined;
  return (
    <Block
      tone="assistant"
      label="assistant"
      thin={bare}
      live={live}
      intake={{ reading: node.progress === 'prefill', edge: edgeOf(node) }}
      {...(readLine && !bare ? { input: readLine } : {})}
      {...(writing && !node.failure && !bare ? { output: <Flowing flow={writing} level={worry} title={apart ? 'tokens written before the tool calls began' : 'tokens written, reasoning included'} /> } : {})}
      alarm={node.failure ? 'bad' : alarmOf(stopped.level)}
      stats={[
        node.failure && {
          value: (
            <span className="ex-failure" data-level={failOf(node.failure.reason).level}>
              failed · {failOf(node.failure.reason).label}
              {node.wallMs !== undefined ? ` · ${took(node.wallMs)}` : ''}
            </span>
          ),
          title: node.failure.message,
        },
        !node.failure &&
          stopped.level !== 'ok' && {
            value: (
              <span className="ex-stop" data-level={stopped.level}>
                {stopped.label}
              </span>
            ),
            title: 'why generation stopped',
          },
        node.outOfContext && outOfContext(node.outOfContext),
      ]}
      provenance={node}
      id={node.id}
      {...(!live && (node.text !== '' || node.logged)
        ? {
            actions: (
              <>
                {node.text !== '' ? <Copy text={node.text} /> : null}
                {/* The operator's gestures (#1021): fork at this step, or keep a span of what it said. */}
                {node.logged ? <ForkAction at={node.logged} label={`step ${node.id}`} /> : null}
                {node.logged && (node.logged.text !== '' || (node.logged.reasoning ?? '') !== '') ? <KeepAction logged={node.logged} label={`step ${node.id}`} /> : null}
              </>
            ),
          }
        : {})}
    >
      {bare ? readLine : <AssistantBody node={node} live={live} long={long} showReasoning={showReasoning} thinking={thinking} setThinking={setThinking} streamingInto={streamingInto} now={now} />}
      <ShadowMarks shadowed={node.shadowed} />
      {/* The model's refused changes to the operator's entries at this step (#1050), each a chip. */}
      <CorrectionChips corrections={node.corrections} />
    </Block>
  );
}

function AssistantBody({
  node,
  live,
  long,
  showReasoning,
  thinking,
  setThinking,
  streamingInto,
  now,
}: {
  readonly node: Folded<AssistantNode>;
  readonly live: boolean;
  readonly long: boolean;
  readonly showReasoning: boolean;
  readonly thinking: boolean;
  readonly setThinking: (next: boolean) => void;
  readonly streamingInto: 'reasoning' | 'answer' | undefined;
  readonly now: number;
}) {
  return (
    <>
      {node.reasoning !== '' ? (
        <div className="ex-reasoning">
          {showReasoning ? (
            <Prose text={node.reasoning} kind="reasoning" caret={streamingInto === 'reasoning'} />
          ) : (
            <div className="ex-reasoning__clip">
              <Prose text={node.reasoning.slice(0, 200) + '…'} kind="reasoning" />
            </div>
          )}
          {long && !(live && node.text === '') ? (
            <button type="button" className="ex-more" aria-expanded={thinking} onClick={() => setThinking(!thinking)}>
              {thinking ? 'less' : 'all reasoning'}
            </button>
          ) : null}
        </div>
      ) : null}
      {node.progress === 'prefill' ? (
        // What it reads is the header's; here is only where its first token will land.
        <p className="ex-waiting">
          <span className="ex-caret" aria-hidden="true" />
        </p>
      ) : null}
      {/* Once the wait is over the retry is on its way, and nothing waits. */}
      {node.heldBack && now < node.heldBack.until ? (
        <p className="ex-heldback">
          {`The model server limits how fast it is asked (HTTP ${node.heldBack.status}). Retry ${node.heldBack.attempt} goes out in ${Math.ceil((node.heldBack.until - now) / 1000)} s.`}
        </p>
      ) : null}
      {node.text !== '' ? <Prose text={node.text} kind="answer" caret={streamingInto === 'answer'} /> : null}
      {node.failure ? (
        // What failed is the footer's to name; here, what the server said.
        <p className="ex-failed" role="alert" title={failOf(node.failure.reason).label}>
          {node.failure.message}
        </p>
      ) : null}
      {/* An overflow's sizes (#628), and who told it: the engine, or serve from the prompt's size. */}
      {node.failure?.overflow ? (
        <p className="ex-overflow">
          {`${tokens(node.failure.overflow.promptTokens)} tok against a ${tokens(node.failure.overflow.window)} window · ${node.failure.overflow.inferred ? 'serve inferred it from the prompt’s size' : 'the engine reported it'}`}
        </p>
      ) : null}
    </>
  );
}

/** What a change of model says of its window: what the server gives, this session's own bound or the default one, or that nobody gives one. */
export function holds({ window, windowBy }: Pick<ModelNode, 'window' | 'windowBy'>): string {
  if (windowBy === 'reported') return `it can take ${count(window)} tokens`;
  if (windowBy === 'kept') return `the server does not say how much it can take, so the session goes on with ${count(window)} tokens`;
  if (windowBy === 'default') return `this session sends it ${count(window)} tokens at most, which is the default, and the server offers more`;
  return `this session sends it ${count(window)} tokens at most`;
}

/**
 * Where the operator changed the model (#1182), drawn across the trunk. Until a message has gone to it, what the change
 * costs is said under it, once.
 */
export function ModelChange({ node }: { readonly node: Folded<ModelNode> }) {
  return (
    <div className="ex-model-change" role="note" id={node.id} data-id={node.id} data-from={node.from.join(' ')} data-needs={node.needs.join(' ')}>
      <div className="ex-turnend" data-known="">
        <span className="ex-turnend__rule" aria-hidden="true" />
        <span>
          {node.again ? 'the model is still ' : 'the model is '}
          <strong>{node.to}</strong>
          {node.again ? '' : ' from here on'} · {holds(node)}
        </span>
        <span className="ex-turnend__rule" aria-hidden="true" />
      </div>
      {node.unread ? (
        <p className="ex-model-change__cost">The next message is read from the start by {node.to}, because the server has nothing of the conversation ready for it.</p>
      ) : null}
    </div>
  );
}

/**
 * Where the level of effort changed (#1182), drawn across the trunk. What the operator's own change can cost is said under
 * it until a message has gone. Under a refusal is what became of the request, and the server's own words.
 */
export function EffortChange({ node }: { readonly node: Folded<EffortNode> }) {
  const { was, to, refused } = node;
  const after = to ?? DEFAULT_EFFORT;
  return (
    <div className="ex-model-change" role="note" id={node.id} data-id={node.id} data-from={node.from.join(' ')} data-needs={node.needs.join(' ')}>
      <div className="ex-turnend" data-known="">
        <span className="ex-turnend__rule" aria-hidden="true" />
        {refused ? (
          <span>
            {refused.by ?? 'the server'} refused the effort <strong>{was}</strong>
          </span>
        ) : (
          <span>
            the effort is <strong>{after}</strong> from here on
          </span>
        )}
        <span className="ex-turnend__rule" aria-hidden="true" />
      </div>
      {refused ? (
        <p className="ex-model-change__cost">
          {refused.by === undefined ? `The session goes on at ${after}.` : `It was asked again at ${after}.`}
          {refused.said !== undefined ? ` The server said: ${refused.said}` : ''}
        </p>
      ) : null}
      {node.unread ? (
        <p className="ex-model-change__cost">For the next message, the server may read the whole conversation again, because some models are told the effort at its start.</p>
      ) : null}
    </div>
  );
}

/** An MCP server that did not start, or that stopped (#1184): its last lines are there to open. */
export function ServerEnd({ server }: { readonly server: Folded<ServerNode> | (Session['servers'][number] & { readonly failed: string }) }) {
  const [what, more] = serverGone(server);
  const exit = 'exit' in server && server.exit !== undefined ? `It ended with the exit status ${server.exit}. ` : '';
  const place = 'id' in server ? { id: server.id, 'data-id': server.id, 'data-from': server.from.join(' '), 'data-needs': server.needs.join(' ') } : {};
  return (
    <div className="ex-model-change" role="note" data-server={server.name} {...place}>
      <div className="ex-turnend" data-known="">
        <span className="ex-turnend__rule" aria-hidden="true" />
        <span>{what}</span>
        <span className="ex-turnend__rule" aria-hidden="true" />
      </div>
      <p className="ex-model-change__cost">
        {exit}
        <Words text={more} />
      </p>
      {server.said !== undefined ? (
        <details className="ex-model-change__cost">
          <summary>what it wrote last</summary>
          <pre>{server.said}</pre>
        </details>
      ) : null}
    </div>
  );
}

/**
 * The end of a turn that did not end on its own -- the step limit, a timeout,
 * a reason from a newer drive -- drawn across the trunk where the turn stopped.
 */
export function TurnEnd({ node }: { readonly node: Folded<SettledNode> }) {
  // `failed` with `capped` is a capped turn (#290, ruled 5969297103), drawn under the settle word #297 proposes for it.
  const settled = settleOf(node.capped ? 'capped' : node.reason);
  const end = (
    <div
      className="ex-turnend"
      role="note"
      data-level={settled.level}
      data-alarm={alarmOf(settled.level)}
      data-known={settled.known ? '' : undefined}
      id={node.id}
      data-id={node.id}
      data-from={node.from.join(' ')}
      data-needs={node.needs.join(' ')}
    >
      <span className="ex-turnend__rule" aria-hidden="true" />
      <span>
        turn {node.turn} ended · <strong>{settled.label}</strong>
      </span>
      <span className="ex-turnend__rule" aria-hidden="true" />
    </div>
  );
  const says = node.earlierOutputs !== undefined ? earlierGone(node.earlierOutputs) : node.refusesEarlier && keepsRefusing(node.refusesEarlier);
  if (says === undefined) return end;
  return (
    <>
      {end}
      <p className="ex-turnend__earlier">{says}</p>
    </>
  );
}
