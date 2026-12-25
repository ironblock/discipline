import { useContext } from 'react';
import type { CSSProperties } from 'react';

import logoDark from '../../../logo/logo-dark.svg?url';
import logoLight from '../../../logo/logo-light.svg?url';
import type { Link } from '../drive/transport.ts';
import type { Levers, Session } from '../session/fold.ts';
import { ChangedFiles } from './Changed.tsx';
import { EffortLevel } from './Effort.tsx';
import { ContextGauge } from './Gauge.tsx';
import { ModelName } from './Models.tsx';
import type { Picking } from './Models.tsx';
import { serverOffers } from './plain.ts';
import { Settings } from './Prefs.tsx';
import { Segments } from './Segments.tsx';
import { laneStyle } from './sets.ts';
import { Words } from './Words.tsx';
import { capturingOf, stateWord } from './stateWords.ts';
import { Titlebar } from './titlebar.ts';
import type { Room, Surface } from './surface.tsx';
import './header.css';

export interface SessionHeaderProps {
  readonly session: Session;
  readonly link?: Link;
  /** Why the link is not live, when the transport says. */
  readonly linkWhy?: string;
  /** The operator's own retry of a lost link (the app audit, finding 4). Absent: none is offered. */
  readonly onReconnect?: () => void;
  readonly surface: Surface;
  /** What the row has room for beside the trunk (SessionView): the curtain can draw no more than that. */
  readonly room?: Room;
  readonly onSurface?: (next: Surface) => void;
  /** How the operator changes to another of the server's models, and to another level of effort (#1182). Absent: each is only a name. */
  readonly picking?: Picking;
  /** Back to the plain page, where there is one. */
  readonly onPlain?: () => void;
}

/** How far behind the curtain to look: not at all, each side call as a bar, or every side call whole. */
const CURTAIN = ['closed', 'condensed', 'open'] as const;

/** The levers the header names, in order, and what each state means on hover. */
const LEVERS: readonly { readonly lever: Exclude<keyof Levers, 'table'>; readonly label: string; readonly title: (state: string | undefined) => string }[] = [
  {
    lever: 'approvals',
    label: 'approvals',
    title: (s) =>
      s === 'off'
        ? 'approvals off: the session asks before nothing; the sandbox still confines each command'
        : s === 'ask'
          ? 'the session asks you before each command, each change to a file and each call to a tool of an MCP server, until you say yes to everything'
          : s === 'gate'
            ? 'the gate decided each command: pre-seeded, approved by the operator, or refused'
            : s === 'no commands'
              ? 'this session runs no commands: its regimen declares none, so there is nothing to approve'
              : 'this log does not declare the approval lever',
  },
  { lever: 'forkDelivery', label: 'fork delivery', title: (s) => (s === undefined ? 'this log does not declare how a fork’s result reaches the trunk' : 'how a fork’s result reaches the trunk') },
  { lever: 'reasoning', label: 'reasoning', title: (s) => (s === undefined ? 'this log does not declare the reasoning state it sent' : 'the reasoning state sent on every request') },
];

/** One quiet line: what is running this session, where it is, and the switches for seeing more. */
export function SessionHeader({ session, link = 'live', linkWhy, onReconnect, surface, room = 'whole', onSurface, picking, onPlain }: SessionHeaderProps) {
  const unavailable = CURTAIN.filter((c) => (room === 'bars' && c === 'open') || (room === 'none' && c !== 'closed'));
  const drawn = !surface.curtain || room === 'none' ? 'closed' : surface.condensed === true || room === 'bars' ? 'condensed' : 'open';
  // Under the macOS shell's overlay title bar the header is the window's drag region, clear of the traffic lights.
  const titlebar = useContext(Titlebar);
  const overlay = titlebar === undefined ? {} : { 'data-tauri-drag-region': '', 'data-titlebar': '', style: { '--ex-titlebar-inset': `${titlebar}px` } as CSSProperties };
  return (
    <header className="ex-header" {...overlay}>
      {/* The repository's logo (logo/), as it ships: one file per mode, the one the surface's own mode asks for shown. */}
      <span className="ex-header__logo">
        <img className="ex-header__logo-img" data-for="dark" src={logoDark} alt="Discipline" />
        <img className="ex-header__logo-img" data-for="light" src={logoLight} alt="Discipline" />
      </span>
      {/* What the log has not said is left out: `diet`'s v0 names no arm and no phase. */}
      {session.arm ? (
        <span className="ex-header__item">
          <span className="ex-header__k">arm</span> {session.arm}
        </span>
      ) : null}
      <ModelName session={session} {...(picking ? { picking } : {})} />
      <EffortLevel session={session} {...(picking ? { picking } : {})} />
      {/* Every lever's state, as the session's first line declares the table (#623): the whole of it, on asking. */}
      {session.levers.table ? (
        <details className="ex-header__item ex-header__levers">
          <summary title="every lever's state this session ran at, as its first line declares them">levers</summary>
          <dl>
            {Object.entries(session.levers.table).map(([lever, state]) => (
              <div key={lever} data-lever-row={lever} data-undeclared={state === 'undeclared' ? '' : undefined}>
                {/* As the start row spells it, which is what an operator checks against (the app audit's page walk, F7). */}
                <dt>{lever}</dt>
                <dd>{state}</dd>
              </div>
            ))}
          </dl>
        </details>
      ) : null}
      {/* Each MCP server (#1184), and what its tools take of every request. */}
      {session.servers.length > 0 ? (
        <details className="ex-header__item ex-header__levers">
          <summary title="the MCP servers that this session was started with, and what their tools take of every request">servers</summary>
          <dl>
            {session.servers.map((server) => (
              <div key={server.name} data-server={server.name}>
                <dt>{server.name}</dt>
                <dd>
                  {server.titles && server.titles.length > 0 ? (
                    <details>
                      <summary>{serverOffers(server)}</summary>
                      <ul>
                        {server.titles.map((title, at) => (
                          <li key={at}>{title}</li>
                        ))}
                      </ul>
                    </details>
                  ) : (
                    <Words text={serverOffers(server)} />
                  )}
                </dd>
              </div>
            ))}
          </dl>
        </details>
      ) : null}
      {/* The lever states the session ran under, as its first line declares them (#573); what it does not declare says so.
          Where the level of effort has its own place, there is reasoning to name only when thinking was turned on or off. */}
      {LEVERS.filter(({ lever }) => lever !== 'reasoning' || !session.effort || session.levers.reasoning !== undefined).map(({ lever, label, title }) => (
        <span key={lever} className="ex-header__item ex-header__lever" data-lever={lever} data-undeclared={session.levers[lever] === undefined ? '' : undefined} title={title(session.levers[lever])}>
          <span className="ex-header__k">{label}</span> {session.levers[lever] ?? 'undeclared'}
        </span>
      ))}
      {session.phase ? (
        <span className="ex-header__item">
          <span className="ex-header__k">phase</span> {session.phase}
        </span>
      ) : null}
      <span className="ex-header__slots" title="the server's slots, and what each is serving now">
        {session.occupancy.map((holder, slot) => (
          <span
            key={slot}
            className="ex-header__slot"
            data-busy={holder === undefined ? undefined : ''}
            data-lane={holder?.lane}
            style={laneStyle(holder?.lane)}
            title={holder !== undefined ? `slot ${slot}: ${holder.lane} ${holder.id}` : `slot ${slot}: idle`}
          >
            <span className="ex-header__dot" aria-hidden="true" />
            {slot}
            {slot === session.trunkSlot ? '·trunk' : ''}
            {holder !== undefined && slot !== session.trunkSlot ? <span className="ex-header__holder"> {holder.lane}</span> : null}
          </span>
        ))}
      </span>
      <span className="ex-header__spacer" />
      {/* How full the context is, and the files the model changed with edit and write: nothing for a session that has neither. */}
      <ContextGauge session={session} />
      <ChangedFiles session={session} />
      {surface.curtain && session.unknown.size > 0 ? (
        <span
          className="ex-header__unknown"
          title={`events of a kind this surface does not draw yet, kept in the log: ${[...session.unknown].map(([kind, n]) => `${kind} ×${n}`).join(', ')}`}
        >
          {[...session.unknown.values()].reduce((a, b) => a + b, 0)} unknown
        </span>
      ) : null}
      {link !== 'live' ? (
        <span className="ex-header__link" data-link={link} role="status" title={linkWhy}>
          {link === 'reconnecting' ? 'reconnecting…' : 'connection lost'}
          {linkWhy ? `: ${linkWhy}` : ''}
        </span>
      ) : null}
      {link === 'lost' && onReconnect ? (
        <button type="button" className="ex-header__reconnect" onClick={onReconnect}>
          reconnect
        </button>
      ) : null}
      <span className="ex-header__state" data-state={session.state}>
        {stateWord(session.state, capturingOf(session))}
      </span>
      {onSurface ? (
        <span className="ex-header__toggle">
          curtain
          <Segments
            name="curtain"
            options={CURTAIN}
            value={drawn}
            onPick={(next) => onSurface({ ...surface, curtain: next !== 'closed', condensed: next === 'condensed' })}
            unavailable={unavailable}
            why="no room beside the trunk at this width: a side call opens under its message"
          />
        </span>
      ) : null}
      <Settings />
      {onPlain ? (
        <button type="button" className="ex-settings__button" data-details="" title="back to the plain page" onClick={onPlain}>
          close details
        </button>
      ) : null}
    </header>
  );
}
