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
  /** The window, when the session names one, and who gave it, in the log's own word. */
  readonly window?: number;
  readonly by?: string;
  /** What the server offers, where the window is the default and the log says it. */
  readonly offers?: number;
  /** The size past which the context is rebuilt, when a meditation's line has said what it keeps free. */
  readonly rebuildAt?: number;
}

/**
 * The window `session.start` says is in force, and who gave it: `step_and_output_limits` names it whenever the session
 * knows one; `context_window` when the regimen declares one, and beside the default, what the server offers.
 */
function startedWith(table: Readonly<Record<string, string>> | undefined): Pick<Gauge, 'window' | 'by' | 'offers'> | undefined {
  const declared = table?.['context_window'] ?? '';
  const found = /:clamped:(\d+):(\w+)/.exec(table?.['step_and_output_limits'] ?? '') ?? /^\d+:in_force:(\d+):(\w+)/.exec(declared);
  if (!found) return undefined;
  const offers = found[2] === 'default' ? /;reported:(\d+)$/.exec(declared) : null;
  return { window: Number(found[1]), by: found[2]!, ...(offers ? { offers: Number(offers[1]) } : {}) };
}

export function gaugeOf(session: Pick<Session, 'eras' | 'levers' | 'window' | 'windowBy'>): Gauge | undefined {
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
  const changed = session.window !== undefined ? { window: session.window, ...(session.windowBy !== undefined ? { by: session.windowBy } : {}) } : undefined;
  const given: Pick<Gauge, 'window' | 'by' | 'offers'> = changed ?? startedWith(session.levers.table) ?? (sized ? { window: sized.window } : {});
  const { window } = given;
  const reserved = meditations.findLast((size) => size.reserve !== undefined && (session.window === undefined || size.window === session.window));
  return {
    used,
    from,
    ...given,
    ...(window !== undefined && reserved?.reserve !== undefined ? { rebuildAt: Math.max(0, window - reserved.reserve) } : {}),
  };
}

/** The window in words that are true of who gave it, and what is to be said beside it. */
function windowSaid({ window, by, offers }: Gauge): readonly [string, string] {
  if (window === undefined) return ['', ' This session does not name the model’s window.'];
  const tokens = count(window);
  if (by === 'default') return [` of ${tokens}, the default`, ` The server offers ${offers !== undefined ? count(offers) : 'more'}.`];
  if (by === 'flag' || by === 'regimen') return [` of the ${tokens} that this session was given`, ''];
  if (by === 'resumed') return [` of the ${tokens} that the earlier session had`, ''];
  if (by === 'assumed' || by === 'kept') return [` of an assumed ${tokens}`, ' The server does not say how much the model can take.'];
  return [` of the ${tokens} the model can take`, ''];
}

/** The gauge in plain sentences: what it counts, out of what, who gave that number, and where the context is rebuilt. */
export function gaugeSaid(gauge: Gauge): string {
  const [of, beside] = windowSaid(gauge);
  const held = gauge.from === 'rebuilt' ? 'The context was just rebuilt to' : 'The last request held';
  const rebuild = gauge.rebuildAt !== undefined ? ` The context is rebuilt before a request would hold more than ${count(gauge.rebuildAt)}.` : '';
  return `${held} ${count(gauge.used)} tokens${of}.${beside}${rebuild}`;
}
