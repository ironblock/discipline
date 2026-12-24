import { useMemo, useState } from 'react';

import type { AssistantNode, Folded, ToolNode } from '../session/fold.ts';
import { Block } from './Block.tsx';
import { bytes, count, lines, size, took } from './format.ts';
import { Copy } from './Copy.tsx';
import { ForkAction, KeepAction, WrapAction } from './Gestures.tsx';
import { alarmOf, approvalOf, callOf, callOutcomeOf, callRefusalOf, heldOf } from './sets.ts';
import { diffLines, newlineOnly, tally, withContext } from './diff.ts';
import { AROUND, Diff, FILE_PEEK, Written } from './FileWork.tsx';
import { editOf, landing, overwrote, writeOf } from './work.ts';
import { OUTPUT_LIMIT, hadBegun, servedBadly } from './plain.ts';
import { usePromptOf } from './Approval.tsx';
import { JudgedSegments } from './GateSegments.tsx';
import { writingOf, writtenApart } from './flow.ts';
import { Flowing } from './Flowing.tsx';
import { FileResults } from './Files.tsx';
import { elapsed, useNow } from './surface.tsx';
import './tool.css';

/** How much of a script, and of what it printed, shows before the block is opened. */
const PEEK = 3;

/**
 * A tool call, one block of the trunk, set as a message is: its header what
 * went in, its footer what came out. What went in is what the model wrote
 * -- an in-turn step, so its tokens written are the call's input: where the
 * drive said where the calls began (`callsFrom`), the calls' share, on the
 * first call of a step; where it did not, the message and its calls were
 * written as one and only the whole is known, so the first call carries the
 * whole, marked as both. Its body reads like a REPL: the command, and what
 * it printed under it, their first lines until opened. What came out is the
 * tool's stats rather than tokens -- lines and bytes and how long, its exit.
 * And what became of it, as the log's `tool_call` says (v3, #297): a call
 * the drive refused says so and why, and printed nothing; one that failed
 * under its policy says that, never a plain failure; what confined it, where
 * the log says. A call the gate held for the operator (#389) waits on them,
 * answered in the dock under the composer; one that ran under a decision says
 * which, why it prompted and how long the operator took (log v4's `approval`,
 * #388), all from its line, so a replay draws it as the session did.
 */
export function ToolBlock({ node, caller, first = false }: { readonly node: Folded<ToolNode>; readonly caller?: Folded<AssistantNode> | undefined; readonly first?: boolean }) {
  const [open, setOpen] = useState(false);
  const since = elapsed(useNow(), node.startedAt);
  const prompt = usePromptOf(node);
  // Arguments that do not read as the object a tool takes are shown as the model wrote them.
  const call = node.arguments === '' || Object.keys(node.args).length > 0 ? callOf(node.tool, node.args) : { label: node.tool, prompt: '', text: `${node.tool}(${node.arguments})`, known: false };
  const outcome = node.outcome !== undefined ? callOutcomeOf(node.outcome) : undefined;
  const refused = node.outcome === 'refused';
  const policyFailed = node.outcome === 'command_failed';
  const capped = node.outcome === 'capped';
  const script = call.text.split('\n');
  const output = node.output ?? '';
  // An `edit` is drawn as the lines it changed and a `write` as the file it made (FileWork.tsx); both read their arguments, not their result.
  const edit = node.tool === 'edit' ? editOf(node.args) : undefined;
  const write = node.tool === 'write' ? writeOf(node.args) : undefined;
  const filework = edit ?? write;
  const landed = filework ? landing(node) : undefined;
  // A call that failed, or that the drive refused or cut off, changed nothing: what it tried is drawn as not done.
  const undone = landed === 'failed' || landed === 'stopped';
  // Taken apart once per call, not per render, as the output is: a diff of a long edit is not cheap.
  const diff = useMemo(() => (edit ? diffLines(edit.before, edit.after) : undefined), [edit?.before, edit?.after]);
  const diffRows = useMemo(() => (diff ? withContext(diff, AROUND) : []), [diff]);
  const changed = diff ? tally(diff) : undefined;
  const written = useMemo(() => (write ? write.content.replace(/\n$/, '').split('\n') : []), [write?.content]);
  const wrote = write ? overwrote(node.output) : undefined;
  // What it printed, taken apart once per output, not once per render: every block re-renders on every event
  // of a session, and splitting and encoding a long output each time was most of a replay's script (scripts/perf.mjs).
  const printed = useMemo(() => (output === '' ? [] : output.replace(/\n$/, '').split('\n')), [output]);
  const said = useMemo(() => (output === '' ? 'no output' : `${count(lines(output))} ${lines(output) === 1 ? 'line' : 'lines'} · ${bytes(output)}`), [output]);
  const hidden = filework ? Math.max(0, (edit ? diffRows.length : written.length) - FILE_PEEK) : Math.max(0, script.length - PEEK) + Math.max(0, printed.length - PEEK);
  const apart = first && caller ? writtenApart(caller) : undefined;
  const whole = first && caller && !apart ? writingOf(caller, 0) : undefined;
  // The file's path, first in the header, and what the call did to it.
  const where = filework ? (
    <span className="ex-tool__where">
      <span className="ex-tool__path" title={filework.path}>
        {filework.path}
      </span>
      {changed && !undone ? (
        <span className="ex-tool__delta">
          {' · '}
          <span aria-hidden="true">
            <span className="ex-tool__added">+{count(changed.added)}</span> <span className="ex-tool__removed">−{count(changed.removed)}</span>
          </span>
          <span className="ex-diff__said">{`${changed.added} lines added, ${changed.removed} lines taken out`}</span>
          {edit?.replaceAll ? ' · every occurrence' : ''}
        </span>
      ) : null}
      {write ? (
        <span className="ex-tool__delta">
          {` · ${count(lines(write.content))} ${lines(write.content) === 1 ? 'line' : 'lines'} · ${bytes(write.content)}`}
          {wrote === undefined ? '' : wrote ? ' · replaced the file' : ' · new file'}
        </span>
      ) : null}
    </span>
  ) : undefined;
  const begun = hadBegun(node);
  const exit = node.exit !== undefined && {
    value: <span className={node.exit === 0 && !policyFailed ? 'ex-exit ex-exit--ok' : 'ex-exit ex-exit--bad'}>exit {node.exit}</span>,
    title: 'the exit status',
  };
  // What the call came to, where it is more than ran: refused and why, failed under a policy, cancelled.
  const became = outcome &&
    node.outcome !== 'ran' && {
      value: (
        <span className="ex-call-outcome" data-outcome={node.outcome} data-level={outcome.level}>
          {outcome.label}
          {refused && node.refusal !== undefined ? ` · ${callRefusalOf(node.refusal).label}` : ''}
        </span>
      ),
      title: refused
        ? 'the drive refused the call: it did not run'
        : policyFailed
          ? `it ran, and failed under its policy: ${node.policy ?? 'the log names none'}`
          : capped
            ? 'the answer reached the most tokens that it may write, so the drive ran no call of it'
            : 'what became of the call',
    };
  // An `edit` or `write` whose result is an error: the tool changed nothing, and its error is under the call.
  const failedChip = landed === 'failed' && {
    value: (
      <span className="ex-call-outcome" data-outcome="failed" data-level="bad">
        failed
      </span>
    ),
    title: `the tool changed nothing: ${edit ? 'the file is as it was' : 'the file was not written'}; its error is under the call`,
  };
  // A tool of an MCP server that failed: only what it gave says so (#1184).
  const wrong = servedBadly(node);
  const wrongChip = wrong !== undefined && {
    value: (
      <span className="ex-call-outcome" data-outcome="failed" data-level="bad">
        {wrong}
      </span>
    ),
    title: 'the tool of an MCP server; what it said is under the call',
  };
  // What it ran under: the operator's decision and why the gate held it, or the pre-seeded set.
  const approval = node.approval && approvalOf(node.approval.scope);
  const approved = node.approval &&
    approval && {
      value: (
        <span className="ex-approval-chip" data-scope={node.approval.scope} data-level={approval.level}>
          {approval.label}
          {node.approval.decided_at !== undefined ? ` · ${took(Math.max(0, node.approval.decided_at - node.startedAt))} to decide` : ''}
        </span>
      ),
      title: node.approval.why !== undefined ? `the gate held it: ${node.approval.why}` : 'what it ran under',
    };
  const confined = node.confinement && {
    value: (
      <span className="ex-confinement">
        {[node.confinement.isolation !== undefined ? `isolation ${node.confinement.isolation}` : undefined, node.confinement.network !== undefined ? `network ${node.confinement.network}` : undefined].filter(Boolean).join(' · ')}
      </span>
    ),
    title: node.confinement.confined ? `what ran: ${node.confinement.confined.join(' ')}` : 'what confined it',
  };
  return (
    <Block
      tone="tool"
      label={call.label}
      {...(where && !apart && !whole ? { input: where } : {})}
      {...(apart ? { input: <>{where}<Flowing flow={apart.calls} title="tokens written for the tool calls" /></> } : {})}
      {...(whole
        ? {
            input: (
              <>
                {where}
                <Flowing flow={whole} title="tokens written, the message above and its calls together: the drive did not say where the calls began" />
                <span className="ex-tool__both" title="written as one: the drive did not say where the calls began">
                  {' · message and call'}
                </span>
              </>
            ),
          }
        : {})}
      live={node.running}
      alarm={prompt ? 'warn' : refused || policyFailed || capped ? alarmOf(outcome!.level) : landed === 'failed' || wrong !== undefined || (node.exit !== undefined && node.exit !== 0) ? 'bad' : undefined}
      output={
        prompt ? (
          <span className="ex-elapsed" data-level="slow">
            waiting on you · {took(since.ms)}
          </span>
        ) : node.running ? (
          <span className="ex-elapsed" data-level={since.level}>
            running · {took(since.ms)}
          </span>
        ) : node.writing ? (
          'being written'
        ) : node.waiting ? (
          'waiting for the call before it'
        ) : capped && (node.tool === 'write' || node.tool === 'edit') ? (
          'nothing was written'
        ) : refused || capped ? (
          'did not run'
        ) : node.outcome === 'cancelled' || node.outcome === 'cut' ? (
          // In the words of the plain page: what had not begun was not cut off, and the log may leave it open.
          begun ? 'cut off before it finished' : begun === false ? 'did not run' : 'did not finish'
        ) : landed === 'failed' ? (
          `no change made in ${took(node.ms ?? 0)}`
        ) : landed === 'landed' && write ? (
          `${wrote ? 'replaced' : 'created'} in ${took(node.ms ?? 0)}`
        ) : landed === 'landed' && changed ? (
          `${count(changed.added)} added, ${count(changed.removed)} taken out in ${took(node.ms ?? 0)}`
        ) : (
          `${said} in ${took(node.ms ?? 0)}`
        )
      }
      stats={[became, failedChip, wrongChip, approved, confined, exit]}
      provenance={node}
      id={node.id}
      actions={
        <>
          <Copy text={diff ? diff.map((l) => `${l.sign}${l.text}`).join('\n') : write ? write.content : call.text} label={call.prompt === '$' ? 'copy command' : diff ? 'copy diff' : write ? 'copy text' : 'copy call'} />
          {output !== '' && !filework ? <Copy text={output} label="copy output" /> : null}
          {/* The operator's gestures (#1021): fork at this result, or keep a span of it as the model was shown it. */}
          {node.logged ? <ForkAction at={node.logged} label={`call ${node.call?.id ?? node.id}`} /> : null}
          {node.logged && node.logged.text !== '' ? <KeepAction logged={node.logged} label={`call ${node.call?.id ?? node.id}`} /> : null}
          {/* The operator's wrap (#1030): a span of it in its place on the trunk, from the next request. */}
          {node.logged && node.logged.text !== '' && !node.wrapped && !node.wrapWaiting ? <WrapAction call={node.logged.seq} from={node.logged} label={`call ${node.call?.id ?? node.id}`} /> : null}
        </>
      }
    >
      {node.cwd !== undefined || prompt ? <div className="ex-tool__cwd">in {node.cwd ?? prompt?.cwd}</div> : null}
      {node.approval?.why !== undefined ? <div className="ex-tool__held" title={`held: ${node.approval.why}`}>held: {heldOf(node.approval.why).label}</div> : null}
      {/* What the gate read, re-derived from the logged argv: the live prompt's rows, in a replay (#389). */}
      {node.argv && !prompt && (node.approval?.why !== undefined || node.refusal === 'denylist' || node.refusal === 'declined') ? <JudgedSegments argv={node.argv} /> : null}
      {edit ? (
        <Diff rows={diffRows} shown={open ? Infinity : FILE_PEEK} path={edit.path} {...(undone ? { notApplied: true } : {})} />
      ) : write ? (
        <Written lines={written} shown={open ? Infinity : FILE_PEEK} path={write.path} {...(undone ? { notApplied: true } : {})} />
      ) : (
        <pre className="ex-tool__call">
          {call.prompt ? <span className="ex-tool__prompt">{call.prompt} </span> : null}
          {open ? call.text : script.slice(0, PEEK).join('\n')}
          {!open && script.length > PEEK ? <span className="ex-tool__clip">{'\n'}…</span> : null}
        </pre>
      )}
      {edit && newlineOnly(edit.before, edit.after) ? <p className="ex-diff__note">{newlineOnly(edit.before, edit.after)}</p> : null}
      {landed === 'failed' ? <p className="ex-tool__why">{output}</p> : null}
      {printed.length > 0 && !filework ? <pre className="ex-tool__output">{open ? output : printed.slice(0, PEEK).join('\n')}</pre> : null}
      {node.stderr ? <pre className="ex-tool__output ex-tool__stderr">{node.stderr}</pre> : null}
      {node.files ? <FileResults files={node.files} unseen={node.leftOut ? undefined : node.unseen} /> : null}
      {node.keptInPart ? <p className="ex-pruned">{`it printed ${size(node.keptInPart.printed)} · the file holds the beginning of that, ${size(node.keptInPart.kept)}`}</p> : null}
      {/* What a self-capture call did to working memory (#619): its outcome, and the entries it wrote or why not. */}
      {/* A phase proposal the operator ruled on (#651): how. */}
      {node.ruled ? <p className="ex-ruled">{`ruled · ${node.ruled.choice} → ${node.ruled.to}`}</p> : null}
      {/* The operator's wrap (#1030): what the trunk carries in its place, and from which turn's request. */}
      {node.wrapped ? (
        // The span the model sees in its place now (the app audit's page walk, F17), and what the wrap cost.
        <p className="ex-tool__wrapped">
          in its place now: <q className="ex-tool__wrapped-span">{node.wrapped.text}</q>
        </p>
      ) : null}
      {node.wrapped ? (
        <p className="ex-pruned" title={node.wrapped.text}>
          {`wrapped by you (${size(node.wrapped.bytesBefore)} → ${size(node.wrapped.bytesAfter)}) · from turn ${node.wrapped.turn}'s request · about ${node.wrapped.tailTokens} tokens prefilled again`}
        </p>
      ) : null}
      {node.wrapWaiting ? <p className="ex-pruned">wrapped by you · in its place from the next request</p> : null}
      {node.leftOut ? <p className="ex-pruned">not in the model's context · the server refused the request that held this output</p> : null}
      {/* A call run in the background (#614): its job, and how the job ended once it has. */}
      {node.background ? (
        <p className="ex-background" data-status={node.background.status} title="run in the background: the turn went on while it ran">
          {[`background ${node.background.job}`, node.background.status !== undefined ? callOutcomeOf(node.background.status).label : 'running', ...(node.background.exit !== undefined ? [`exit ${node.background.exit}`] : []), ...(node.background.outgrown ? [`stopped, since it had printed more than ${OUTPUT_LIMIT}`] : [])].join(' · ')}
        </p>
      ) : null}
      {node.capture ? (
        <p className="ex-capture" data-outcome={node.capture.outcome} title="self-capture: what this call did to working memory">
          {['self-capture', '·', node.capture.outcome, ...node.capture.entries, ...(node.capture.why !== undefined ? [`· ${node.capture.why}`] : [])].join(' ')}
        </p>
      ) : null}
      {hidden > 0 ? (
        <button type="button" className="ex-more" aria-expanded={open} onClick={() => setOpen(!open)}>
          {open ? 'less' : `${count(hidden)} more ${hidden === 1 ? 'line' : 'lines'}`}
        </button>
      ) : null}
    </Block>
  );
}
