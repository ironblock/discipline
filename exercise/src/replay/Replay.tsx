import { useEffect, useMemo, useState } from 'react';

import type { FileSource } from '../drive/files.ts';
import { ReplayTransport, placed } from '../drive/recorded.ts';
import type { Recording } from '../drive/recorded.ts';
import { useSession } from '../session/useSession.ts';
import { PHASES } from '../ui/phases.ts';
import { Pinned } from '../ui/Pinned.tsx';
import { SessionView } from '../ui/SessionView.tsx';
import type { Surface } from '../ui/surface.tsx';
import { ABOUT, EXAMPLE_LABEL, EXAMPLES, NOT_PUBLISHED, PUBLISHED, isPublished } from './published.ts';
import './replay.css';

/** What the page does not do yet (#32, rulings 5-7). */
const GAPS = ['Opening a log of your own. This page plays only the recordings that it was built with.'];

/** The page's frame, on every page: where it is, what it does not do yet, the licence. */
function Frame({ children }: { readonly children?: React.ReactNode }) {
  return (
    <div className="ex-replay">
      <header className="ex-replay__head">
        <a href="../">discipline</a> · replay
      </header>
      {children}
      <section className="ex-replay__gaps" aria-label="not here yet">
        <h2>Not here yet</h2>
        <ul className="ex-replay__list">
          {GAPS.map((gap) => (
            <li key={gap}>{gap}</li>
          ))}
        </ul>
      </section>
      <footer className="ex-replay__foot">
        <a href="https://github.com/ironblock/discipline">github.com/ironblock/discipline</a> · Apache-2.0
      </footer>
    </div>
  );
}

/**
 * The maintainer's sentence, over an authored example (#272): beside its name
 * in the index, and held at the top of its replay from the first event to the
 * last, so no moment of it reads as a session.
 */
function ExampleLabel() {
  return (
    <p className="ex-replay__label" role="note">
      {EXAMPLE_LABEL}
    </p>
  );
}

/** A length of time, as a person would say it. */
function about(ms: number): string {
  const minutes = Math.round(ms / 60_000);
  return minutes < 1 ? 'less than a minute' : minutes === 1 ? 'about a minute' : `about ${minutes} minutes`;
}

/** What the page says of a recording that it has words for, and how fast it plays: a visitor may want to read along. */
function About({ name, recording, speed }: { readonly name: string; readonly recording: Recording; readonly speed: number }) {
  const words = isPublished(name) ? ABOUT[name] : undefined;
  if (words === undefined) return null;
  const long = placed(recording).at(-1)?.t ?? 0;
  return (
    <>
      <p>{words}</p>
      {speed === 1 ? (
        <p>It plays as fast as it happened, which takes {about(long)}.</p>
      ) : (
        <p>
          It plays {speed} times as fast as it happened, which takes {about(long / speed)}. <a href={`?session=${name}&speed=1`}>Play it as fast as it happened</a>, which takes {about(long)}.
        </p>
      )}
    </>
  );
}

/** Why a recording is not published, if this page says. An own key only: `?session=constructor` is not a reason. */
const whyNot = (name: string) => (Object.hasOwn(NOT_PUBLISHED, name) ? NOT_PUBLISHED[name] : undefined);

/**
 * No recording named, one the page does not publish, or `?drive`: what it does publish, and what it does not
 * and why. The authored examples are a section of their own, under their label, never among the recordings
 * (#272). Driving is local (`diet serve`); this page replays, and says so, naming the landing page.
 */
export function ReplayIndex({ asked, drive = false }: { readonly asked?: string | undefined; readonly drive?: boolean }) {
  const why = asked !== undefined ? whyNot(asked) : undefined;
  return (
    <Frame>
      {drive ? (
        <p className="ex-replay__note">
          This page replays; it does not drive. Driving is local, against <code>diet serve</code>. The project's landing page is <a href="../">discipline</a>.
        </p>
      ) : null}
      {asked !== undefined ? <p className="ex-replay__note">Not published here: {asked}.{why ? ` It is not published because ${why}.` : ''}</p> : null}
      <section className="ex-replay__recordings" aria-label="recorded sessions">
        <h1>Recorded sessions</h1>
        <ul className="ex-replay__list">
          {PUBLISHED.map((name) => (
            <li key={name}>
              <a href={`?session=${name}`}>{name}</a>
              {ABOUT[name] === undefined ? null : <p>{ABOUT[name]}</p>}
            </li>
          ))}
        </ul>
      </section>
      <section className="ex-replay__examples" aria-label="authored examples">
        <h2>Authored examples (not sessions)</h2>
        <ExampleLabel />
        <ul className="ex-replay__list">
          {EXAMPLES.map((name) => (
            <li key={name}>
              <a href={`?session=${name}`}>{name}</a>
            </li>
          ))}
        </ul>
      </section>
      <h2>Not published</h2>
      <ul className="ex-replay__list">
        {Object.entries(NOT_PUBLISHED).map(([name, why]) => (
          <li key={name}>
            {name}: {why}
          </li>
        ))}
      </ul>
    </Frame>
  );
}

/**
 * One recording, replayed: its source and scrub drawn above it (the migration's own header), then the session.
 * An authored example (#272) is replayed the same way under its label, which stays on the page throughout.
 */
export function Replay({
  name,
  recording,
  speed = 1,
  example = false,
  files,
}: {
  readonly name: string;
  readonly recording: Recording;
  readonly speed?: number;
  readonly example?: boolean;
  /** The recording's published files by digest (#372). */
  readonly files?: FileSource;
}) {
  const transport = useMemo(() => new ReplayTransport(recording, { speed, ...(files ? { files } : {}) }), [recording, speed, files]);
  useEffect(() => () => transport.close(), [transport]);
  const session = useSession(transport);
  const [surface, setSurface] = useState<Surface>({ curtain: true, gaps: false });
  return (
    <Frame>
      {example ? (
        <Pinned className="ex-replay__pinned">
          <ExampleLabel />
        </Pinned>
      ) : null}
      <section className="ex-replay__source" aria-label="where this recording came from">
        <h1>{recording.title}</h1>
        <About name={name} recording={recording} speed={speed} />
        <details>
          <summary>
            {name}: {example ? 'how it was authored' : 'log' in recording ? 'how it was recorded, and what was changed' : 'how it was recorded, migrated and scrubbed'} ({recording.migration.length} lines)
          </summary>
          <ul>
            {recording.migration.map((line) => (
              <li key={line}>{line}</li>
            ))}
          </ul>
        </details>
      </section>
      <SessionView
        session={session}
        surface={surface}
        onSurface={setSurface}
        playing
        follow
        {...(transport.file ? { files: transport.file } : {})}
        composer={{ phases: PHASES, dispatch: () => transport.dispatch(), hint: `replaying: ${recording.title}` }}
      />
    </Frame>
  );
}
