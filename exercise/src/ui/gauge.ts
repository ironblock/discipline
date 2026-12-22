/**
 * How full the model's context is, from what the log already carries:
 * the prompt of the last trunk request that was answered (its `timings`, or its
 * `usage` on a server that reports no timings), the window the session ran
 * under, and where the log says the context is rebuilt. Pure, so it is tested
 * without a layout engine.
 */

import type { Session } from '../session/fold.ts';
import { count } from './format.ts';

export interface Gauge {
  /** Tokens the last request held. */
  readonly used: number;
  /** Where the number came from: a request that was answered, or the context a meditation has just rebuilt (no request has used it yet). */
  readonly from: 'request' | 'rebuilt';
  /** The window, when the session names one. */
  readonly window?: number;
  /** The size past which the context is rebuilt, when a meditation's line has said what it keeps free. */
  readonly rebuildAt?: number;
}

/** The window `session.start` says is in force: `step_and_output_limits` names it whenever the session knows one; `context_window` when the regimen declares one. */
function startedWith(table: Readonly<Record<string, string>> | undefined): number | undefined {
  const found = /:clamped:(\d+):/.exec(table?.['step_and_output_limits'] ?? '') ?? /^\d+:in_force:(\d+):/.exec(table?.['context_window'] ?? '');
  return found ? Number(found[1]) : undefined;
}

export function gaugeOf(session: Pick<Session, 'eras' | 'levers' | 'window'>): Gauge | undefined {
  let used: number | undefined;
  let from: Gauge['from'] = 'request';
  // The newest answered trunk request; a meditation after it has rebuilt the context since, to a size its line names.
  for (let e = session.eras.length - 1; e >= 0 && used === undefined; e--) {
    const era = session.eras[e]!;
    for (let n = era.nodes.length - 1; n >= 0; n--) {
      const node = era.nodes[n]!;
      if (node.kind !== 'assistant' || node.outOfContext) continue;
      const held = node.timings ? node.timings.prompt_n + node.timings.cache_n : node.usage?.prompt_tokens;
      if (held === undefined) continue;
      used = held;
      break;
    }
    if (used === undefined && era.meditation?.prefixAfter !== undefined) {
      used = era.meditation.prefixAfter;
      from = 'rebuilt';
    }
  }
  if (used === undefined) return undefined;
  const meditations = session.eras.flatMap((era) => (era.meditation?.size ? [era.meditation.size] : []));
  const sized = meditations.at(-1);
  // Since a change of model, the window its line names; what is kept free of the one before it says nothing of this one.
  const window = session.window ?? startedWith(session.levers.table) ?? sized?.window;
  const reserved = meditations.findLast((size) => size.reserve !== undefined && (session.window === undefined || size.window === session.window));
  return {
    used,
    from,
    ...(window !== undefined ? { window } : {}),
    ...(window !== undefined && reserved?.reserve !== undefined ? { rebuildAt: Math.max(0, window - reserved.reserve) } : {}),
  };
}

/** The gauge in one plain sentence: what it counts, out of what, and where the context is rebuilt. */
export function gaugeSaid(gauge: Gauge): string {
  const held = gauge.from === 'rebuilt' ? `The context was just rebuilt to ${count(gauge.used)} tokens.` : `The last request held ${count(gauge.used)} tokens${gauge.window !== undefined ? ` of the ${count(gauge.window)} the model can take` : ''}.`;
  const window = gauge.window === undefined ? ' This session does not name the model’s window.' : gauge.from === 'rebuilt' ? ` The model can take ${count(gauge.window)}.` : '';
  const rebuild = gauge.rebuildAt !== undefined ? ` The context is rebuilt before a request would hold more than ${count(gauge.rebuildAt)}.` : '';
  return `${held}${window}${rebuild}`;
}
