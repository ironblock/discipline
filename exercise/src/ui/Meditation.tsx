import type { Folded, MeditationNode } from '../session/fold.ts';
import { ms, tokens } from './format.ts';
import { meditationReasonOf } from './sets.ts';
import './meditation.css';

/**
 * The one deliberate prefill event, drawn across the trunk: the phase it
 * moved between, what the prefix was and what it became, and the pre-warm
 * that made the next ask cheap.
 */
export function Meditation({ node }: { readonly node: Folded<MeditationNode> }) {
  return (
    <div className="ex-meditation" role="separator" data-reason={node.reason} data-from={node.from.join(' ')} data-needs={node.needs.join(' ')} id={node.id} data-id={node.id}>
      <span className="ex-meditation__rule" aria-hidden="true" />
      <div className="ex-meditation__label">
        <span className="ex-meditation__kind">refill</span>
        {/* An automatic meditation (#633): fired by the window, at the size that fired it -- not declared by anyone. */}
        {/* The operator's changes the refill carried, and the flags it left unaddressed (#150). */}
        {node.operatorChanges || node.unaddressed ? (
          <span className="ex-meditation__operator" title="what you changed in working memory since the last meditation, and the flags this meditation did not address">
            {[
              ...(node.operatorChanges ? [`operator: ${node.operatorChanges.map((c) => `${c.kind} ${c.entry}`).join(', ')}`] : []),
              ...(node.unaddressed ? [`unaddressed: ${node.unaddressed.join(', ')}`] : []),
            ].join(' · ')}
          </span>
        ) : null}
        {/* A tail that kept no turn (#693), in the maintainer's words: the newest turn outgrew the tail's budget. */}
        {node.zeroTurns ? (
          <span className="ex-meditation__zero" title="the compaction tail keeps whole turns, newest first; the newest was larger than its budget, so none was kept">
            {`Zero turns retained: last turn was ${node.zeroTurns.newest} against budget ${node.zeroTurns.budget}`}
          </span>
        ) : null}
        {/* Refilled over the operator's unaddressed changes (#150's gate): their call, not the reconcile's. */}
        {node.refilledAnyway ? (
          <span className="ex-meditation__anyway" title="the reconcile left your changes unaddressed, and you refilled anyway">
            refilled anyway
          </span>
        ) : null}
        {/* What came from the earlier session was left out, but for the notes (#1223). */}
        {node.notesAlone ? (
          <span className="ex-meditation__alone" title="the server kept refusing something from the earlier session, so none of its messages and outputs went along. You can still read that session, and go on with it again">
            the notes alone
          </span>
        ) : null}
        {node.size ? (
          <span className="ex-meditation__size" title="an automatic meditation: the prompt neared the window, so the trunk was refilled before the next request">
            automatic · {tokens(node.size.promptTokens)} of a {tokens(node.size.window)} window
          </span>
        ) : null}
        {node.phase ? (
          <span>
            {node.phase.from} → <strong>{node.phase.to}</strong>
          </span>
        ) : (
          <span title="the record does not say which phases this meditation moved between">phase not recorded</span>
        )}
        {node.prefixAfter !== undefined ? (
          <span title="the trunk's prefix before and after">
            {node.prefixBefore !== undefined ? `${tokens(node.prefixBefore)} → ` : ''}
            <strong>{tokens(node.prefixAfter)}</strong> tok
          </span>
        ) : null}
        <span title={`prefix hash before and after: ${node.hashBefore} → ${node.hashAfter}`}>
          {node.hashBefore.slice(0, 8)} → {node.hashAfter.slice(0, 8)}
        </span>
        {node.carried ? (
          <span title="what the refill carried: working-memory entries, and turns of the old trunk">
            carried {node.carried.entries} {node.carried.entries === 1 ? 'entry' : 'entries'}, {node.carried.turns}{' '}
            {node.carried.turns === 1 ? 'turn' : 'turns'}
          </span>
        ) : null}
        {/* Under a running turn: the steps it goes on from. */}
        {node.steps ? (
          <span className="ex-meditation__steps" title="the steps of the running turn that the model still has: each with its thinking, its calls and their results">
            kept {node.steps.kept} {node.steps.kept === 1 ? 'step' : 'steps'} of this turn
            {node.steps.collapsed > 0 ? `, the oldest ${node.steps.collapsed === 1 ? '' : `${node.steps.collapsed} `}with long outputs cut to a line` : ''}
          </span>
        ) : null}
        {node.warm ? (
          // Its time when the timings carry one (the app audit's page walk, F13); else what it read.
          <span title="the pre-warm: the new prefix sent once so the next ask finds it cached">
            {node.warm.prompt_ms !== undefined ? `warm ${ms(node.warm.prompt_ms)}` : node.warm.prompt_n !== undefined ? `warm · ${tokens(node.warm.prompt_n)} tok` : 'warm, time not recorded'}
          </span>
        ) : (
          <span title="the record has no pre-warm for this meditation">no pre-warm recorded</span>
        )}
        <span className="ex-meditation__reason" data-level={meditationReasonOf(node.reason).level}>
          {meditationReasonOf(node.reason).label}
        </span>
      </div>
      <span className="ex-meditation__rule" aria-hidden="true" />
      {/* The background commands still running, as the refill listed them after its summary (#614). */}
      {node.background && node.background.length > 0 ? (
        <ul className="ex-meditation__background" aria-label="background commands still running at this meditation">
          {node.background.map((job) => (
            <li key={job.id} className="ex-meditation__job" data-job={job.id}>
              <span className="ex-meditation__job-id">{job.id}</span>
              <code className="ex-meditation__job-command">{job.command}</code>
              <span className="ex-meditation__job-since">{job.since}</span>
              <span className="ex-meditation__job-output" title="the job's output file">{job.output}</span>
            </li>
          ))}
        </ul>
      ) : null}
      {/* Its reconcile, the interstitial (#150, DoD 4): working memory before, what the operator changed, the answer, after. */}
      {node.reconcile ? (
        <section className="ex-meditation__reconcile" aria-label="the meditation's reconcile">
          <div className="ex-meditation__part" data-part="before">
            <span className="ex-meditation__part-label">before</span>
            <ul>
              {node.reconcile.before.map((entry) => (
                <li key={entry.id}>{`${entry.id} · ${entry.text}`}</li>
              ))}
            </ul>
          </div>
          <div className="ex-meditation__part" data-part="changes">
            <span className="ex-meditation__part-label">your changes</span>
            {node.reconcile.changes.length > 0 ? (
              <ul>
                {node.reconcile.changes.map((change) => (
                  <li key={`${change.kind}/${change.entry}`}>{`${change.kind} ${change.entry}${change.detail !== undefined ? ` · ${change.detail}` : ''}`}</li>
                ))}
              </ul>
            ) : (
              <span className="ex-meditation__part-none">none</span>
            )}
          </div>
          <div className="ex-meditation__part" data-part="answer">
            <span className="ex-meditation__part-label">the answer</span>
            {node.reconcile.answer !== undefined ? <pre>{node.reconcile.answer}</pre> : <span className="ex-meditation__part-none">not recorded</span>}
          </div>
          <div className="ex-meditation__part" data-part="after">
            <span className="ex-meditation__part-label">after</span>
            <ul>
              {node.reconcile.after.map((entry) => (
                <li key={entry.id}>{`${entry.id} · ${entry.text}`}</li>
              ))}
            </ul>
          </div>
        </section>
      ) : null}
    </div>
  );
}
