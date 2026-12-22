import { useMemo, useState } from 'react';

import type { Folded, ShellNode } from '../session/fold.ts';
import { Block } from './Block.tsx';
import { Copy } from './Copy.tsx';
import { FileResults } from './Files.tsx';
import { bytes, count, lines, took } from './format.ts';
import { elapsed, useNow } from './surface.tsx';
import './tool.css';

/** How much of a command, and of what it printed, shows before the block is opened: as a call of the model's (`ToolCall.tsx`). */
const PEEK = 3;

/** How a command ended, where it did not exit of itself. */
function endedBy(node: ShellNode): string | undefined {
  switch (node.outcome) {
    case 'stopped':
      return 'stopped';
    case 'killed':
      return 'ended by a signal';
    case 'timed-out':
      return `stopped after ${took(node.timeoutMs ?? 0)}, the longest a command may run`;
    case 'not-run':
      return 'could not be run';
    default:
      return undefined;
  }
}

/**
 * A command the person ran in the project folder, typed after `!` in the ask box (the log's `shell` line). It is drawn as a
 * call is, the command and what it printed, in the person's own colour and under their own name, so it is never taken for
 * a call of the model's. It says whether the model has been told of it, and by which message.
 */
export function OwnCommand({ node, onStop }: { readonly node: Folded<ShellNode>; readonly onStop?: () => void }) {
  const [open, setOpen] = useState(false);
  const since = elapsed(useNow(), node.startedAt);
  const script = node.command.split('\n');
  const output = node.output ?? '';
  const printed = useMemo(() => (output === '' ? [] : output.replace(/\n$/, '').split('\n')), [output]);
  const hidden = Math.max(0, script.length - PEEK) + Math.max(0, printed.length - PEEK);
  const ended = endedBy(node);
  const failed = ended !== undefined || (node.exit !== undefined && node.exit !== 0);
  return (
    <Block
      tone="user"
      label="you ran"
      live={node.running}
      alarm={failed ? 'bad' : undefined}
      output={
        node.running ? (
          <span className="ex-elapsed" data-level={since.level}>
            running · {took(since.ms)}
          </span>
        ) : (
          `${printed.length === 0 ? 'no output' : `${count(lines(output))} ${lines(output) === 1 ? 'line' : 'lines'} · ${bytes(output)}`} in ${took(node.ms ?? 0)}`
        )
      }
      stats={[
        node.running &&
          onStop && {
            value: (
              <button type="button" className="ex-more" aria-label={`Stop command ${node.id}`} onClick={onStop}>
                stop
              </button>
            ),
            title: 'end this command now; what it printed is kept',
          },
        ended !== undefined && { value: <span className="ex-exit ex-exit--bad">{ended}</span>, title: 'how it ended' },
        node.exit !== undefined && { value: <span className={failed ? 'ex-exit ex-exit--bad' : 'ex-exit ex-exit--ok'}>exit {node.exit}</span>, title: 'the exit status' },
        { value: <span className="ex-confinement">{`isolation ${node.isolation} · network ${node.network}`}</span>, title: 'it runs under what the model’s own commands run under' },
        {
          value: node.told !== undefined ? <a href={`#${node.told}`}>sent with your message</a> : 'sent with your next message',
          title: node.told !== undefined ? 'the message whose turn told the model of this command and its output' : 'the model knows nothing of this command until you say something',
        },
      ]}
      provenance={node}
      id={node.id}
      actions={
        <>
          <Copy text={node.command} label="copy command" />
          {output !== '' ? <Copy text={output} label="copy output" /> : null}
        </>
      }
    >
      <div className="ex-tool__cwd">in {node.cwd}</div>
      <pre className="ex-tool__call">
        <span className="ex-tool__prompt">$ </span>
        {open ? node.command : script.slice(0, PEEK).join('\n')}
        {!open && script.length > PEEK ? <span className="ex-tool__clip">{'\n'}…</span> : null}
      </pre>
      {printed.length > 0 ? <pre className="ex-tool__output">{open ? output : printed.slice(0, PEEK).join('\n')}</pre> : null}
      {node.files ? <FileResults files={node.files} label="the whole of what it printed" /> : null}
      {hidden > 0 ? (
        <button type="button" className="ex-more" aria-expanded={open} onClick={() => setOpen(!open)}>
          {open ? 'less' : `${count(hidden)} more ${hidden === 1 ? 'line' : 'lines'}`}
        </button>
      ) : null}
    </Block>
  );
}
