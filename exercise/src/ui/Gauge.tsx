import { useId } from 'react';

import type { Session } from '../session/fold.ts';
import { count, tokens } from './format.ts';
import { gaugeOf, gaugeSaid } from './gauge.ts';

/** How near the window's limit the bar turns amber: a share of where the context is rebuilt, or of the window where it is not. */
const NEAR = 0.85;

/**
 * How full the context is, in the header: the tokens the last request held, out of the window, with a tick where the
 * log says the context is rebuilt. Hovering it or focusing it says in one sentence what it counts. With no window
 * named, it shows the count alone. The words carry the number; the bar and its colour only back them.
 */
export function ContextGauge({ session }: { readonly session: Pick<Session, 'eras' | 'levers' | 'window' | 'windowBy'> }) {
  const why = useId();
  const gauge = gaugeOf(session);
  if (!gauge) return null;
  const said = gaugeSaid(gauge);
  const limit = gauge.rebuildAt ?? gauge.window;
  const level = limit === undefined ? undefined : gauge.used > limit ? 'bad' : gauge.used >= limit * NEAR ? 'warn' : 'ok';
  const share = (n: number) => `${Math.min(100, (n / gauge.window!) * 100)}%`;
  const text = (
    <>
      <span className="ex-header__k">context</span> {tokens(gauge.used)}
      {gauge.window !== undefined ? ` / ${tokens(gauge.window)}` : ''}
    </>
  );
  return (
    <span
      className="ex-header__item ex-gauge"
      data-level={level}
      tabIndex={0}
      aria-describedby={why}
      {...(gauge.window !== undefined
        ? { role: 'meter', 'aria-label': 'context size', 'aria-valuemin': 0, 'aria-valuemax': gauge.window, 'aria-valuenow': Math.min(gauge.used, gauge.window), 'aria-valuetext': `${count(gauge.used)} of ${count(gauge.window)} tokens` }
        : { role: 'group', 'aria-label': `context size, ${count(gauge.used)} tokens` })}
    >
      {text}
      {gauge.window !== undefined ? (
        <span className="ex-gauge__bar" aria-hidden="true">
          <span className="ex-gauge__fill" style={{ width: share(gauge.used) }} />
          {gauge.rebuildAt !== undefined ? <span className="ex-gauge__tick" style={{ left: share(gauge.rebuildAt) }} /> : null}
        </span>
      ) : null}
      <span className="ex-gauge__why" id={why} role="tooltip">
        {said}
      </span>
    </span>
  );
}
