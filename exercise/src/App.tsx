import { useCallback, useEffect, useMemo, useRef, useState } from 'react';

import { CannedTransport } from './drive/canned.ts';
import { HttpTransport } from './drive/http.ts';
import { notices, shellNotify } from './drive/notices.ts';
import type { Waits } from './drive/notices.ts';
import type { Web } from './drive/http.ts';
import { ReplayTransport } from './drive/recorded.ts';
import type { Recording } from './drive/recorded.ts';
import { SPECIMEN } from './drive/specimen.ts';
import type { Beat } from './drive/specimen.ts';
import type { Command, Decision, DriveTransport, Link, Prompt } from './drive/transport.ts';
import { useIdleGap } from './session/useIdleGap.ts';
import { useSession } from './session/useSession.ts';
import { SessionView } from './ui/SessionView.tsx';
import type { Surface } from './ui/surface.tsx';

export { PHASES } from './ui/phases.ts';
import { PHASES } from './ui/phases.ts';

const EXPECTS: Readonly<Record<string, string>> = {
  send: 'canned: the script expects an ask next (type anything; the model side is scripted)',
  meditation: 'canned: the script expects a refill next (move to build)',
};

/**
 * The harness: driving `diet`'s session over HTTP (`drive`, #117 I5), or on
 * the canned transport, or replaying a recorded session, which plays and
 * takes no commands. `web` stands in for the browser's own `EventSource` and
 * `fetch` while driving, so a story can serve the page a log (#288); `script`
 * is what the canned transport plays, the specimen unless a story says.
 */
export function App({
  speed = 1,
  recording,
  drive = false,
  base = '',
  web,
  script = SPECIMEN,
  onReadEarlier,
  onSessions,
  recommended = [],
}: {
  readonly speed?: number;
  readonly recording?: Recording;
  readonly drive?: boolean;
  /** Where the drive's routes join (#716): '' for relative to the page, or a named drive's base URL (`drive/base.ts`). */
  readonly base?: string;
  readonly web?: Web;
  readonly script?: readonly Beat[];
  /** Opens the session that this one goes on from, to read: the desktop app's. */
  readonly onReadEarlier?: () => Promise<void>;
  /** Shows the list of the kept sessions: the desktop app's, where it has kept some. */
  readonly onSessions?: () => Promise<void>;
  /** The names of the MCP servers that the project recommends and that the person has not added: the desktop app's. */
  readonly recommended?: readonly string[];
}) {
  const transport = useMemo(
    () => (drive ? new HttpTransport(base, web) : recording ? new ReplayTransport(recording, { speed }) : new CannedTransport(script, { speed })),
    [speed, recording, drive, base, web, script],
  );
  useEffect(() => () => transport.close(), [transport]);
  const session = useSession(transport);
  // The idle gap a settled turn opens, carried by the command that ends it (Q4). `diet` logs it only if that
  // command is admitted and drops it if refused (#146): the gap ends when the command is admitted, and a send
  // refused because work was in flight blocks the person from there.
  const gap = useIdleGap(session);
  const dispatch = async (command: Command) => {
    // An answer to a prompt and a move to the background (#614) come mid-turn, and a tangent's open or close (#608) is no
    // `GapEnd`: none of them ends a gap. The gap that an undo (#1180) comes in leaves with its turn.
    if (command.kind === 'approve' || command.kind === 'background' || command.kind === 'ratify-phase' || command.kind === 'start-phase' || command.kind === 'propose-phase' || command.kind === 'move-phase' || command.kind === 'edit-entry' || command.kind === 'flag-entry' || command.kind === 'open-tangent' || command.kind === 'close-tangent' || command.kind === 'refill-anyway' || command.kind === 'fork' || command.kind === 'keep' || command.kind === 'pin' || command.kind === 'steer' || command.kind === 'take-back' || command.kind === 'undo' || command.kind === 'shell' || command.kind === 'stop-shell' || command.kind === 'suggestion' || command.kind === 'wrap' || command.kind === 'correction' || command.kind === 'retire-entry' || command.kind === 'change-model' || command.kind === 'change-effort') return transport.dispatch(command);
    // A command's kind is the word for what it ends the gap with (the format's `GapEnd`): ask, meditation, cancel, end.
    const idleGap = gap.carry(command.kind);
    const ack = await transport.dispatch(command, idleGap ? { idle_gap: idleGap } : undefined);
    if (ack.ok) gap.admitted();
    else if (ack.refused === 'in-flight' || ack.refused === 'busy') gap.refused();
    return ack;
  };
  // One function for as long as the page lives. Every block that offers a gesture reads it, and is drawn again when it changes.
  const latest = useRef(dispatch);
  latest.current = dispatch;
  const steady = useCallback((command: Command) => latest.current(command), []);
  const [waiting, setWaiting] = useState<Prompt | undefined>(undefined);
  useEffect(() => (transport as DriveTransport).watchPrompt?.(setWaiting), [transport]);
  // What waits on the operator, told by the native shell as it begins (#1049); in a browser nothing is sent.
  const waits = useRef<Waits>({});
  useEffect(() => {
    if (!drive) return;
    const now: Waits = { waiting, held: session.held, proposal: session.proposal };
    for (const notice of notices(waits.current, now)) void shellNotify(notice).catch(() => undefined);
    waits.current = now;
  }, [drive, waiting, session.held, session.proposal]);
  const approving = useMemo(() => ({ waiting, decide: (call: string, scope: Decision) => transport.dispatch({ kind: 'approve', call, scope }) }), [waiting, transport]);
  const [link, setLink] = useState<{ readonly link: Link; readonly why?: string }>({ link: 'live' });
  useEffect(() => (transport as DriveTransport).watchLink?.((next, why) => setLink(why === undefined ? { link: next } : { link: next, why })), [transport]);
  const [surface, setSurface] = useState<Surface>({ curtain: true, gaps: false });
  const expects = transport instanceof CannedTransport ? transport.expects : undefined;
  // Another of the server's models, and another level of effort (#1182), where the drive can say which models there are.
  const picking = useMemo(() => {
    const served: DriveTransport = transport;
    return served.models
      ? {
          list: () => served.models!(),
          change: (model: string) => served.dispatch({ kind: 'change-model', model }),
          effort: (level: string | undefined) => served.dispatch({ kind: 'change-effort', ...(level !== undefined ? { effort: level } : {}) }),
        }
      : undefined;
  }, [transport]);
  // The operator's PNGs go here ahead of the ask (#372); a replay takes none.
  const uploader = (transport as DriveTransport).upload;
  return (
    <SessionView
      session={session}
      link={link.link}
      {...(link.why !== undefined ? { linkWhy: link.why } : {})}
      {...((transport as DriveTransport).reconnect ? { onReconnect: () => (transport as DriveTransport).reconnect?.() } : {})}
      {...(onReadEarlier ? { onReadEarlier } : {})}
      {...(onSessions ? { onSessions } : {})}
      recommended={recommended}
      surface={surface}
      onSurface={setSurface}
      playing={recording !== undefined}
      follow
      {...(transport.file ? { files: transport.file } : {})}
      {...((transport as DriveTransport).wrapPreview ? { wrapPreview: (transport as DriveTransport).wrapPreview } : {})}
      {...(picking ? { picking } : {})}
      approving={approving}
      composer={{
        // The canned script's phases; under `?drive`, the moves the logged phase graph allows from where the session is (#563).
        phases: drive ? session.phaseMoves : PHASES,
        dispatch: steady,
        // Tangents are the served drive's (#608): the canned script plays none.
        tangents: drive === true,
        ...(uploader ? { upload: (bytes: Uint8Array, signal?: AbortSignal) => uploader.call(transport, bytes, signal) } : {}),
        ...((transport as DriveTransport).paths ? { paths: (transport as DriveTransport).paths } : {}),
        ...((transport as DriveTransport).slashCommands ? { slashCommands: (transport as DriveTransport).slashCommands } : {}),
        hint: drive
          ? // A drive that a person pointed the page at -- `?drive=<url>`, or a meta -- is named, so that they see where it
            // talks (#733). The desktop app, whose page reads the earlier session too, points it at a drive of its own.
            base !== '' && !onReadEarlier
            ? `driving: diet's session at ${base}, over HTTP`
            : undefined
          : recording
          ? `replaying: ${recording.title}`
          : session.state === 'awaiting'
            ? expects
              ? EXPECTS[expects]
              : 'canned: the script has ended'
            : undefined,
      }}
    />
  );
}
