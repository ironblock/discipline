/**
 * The drive interface: everything the surface can ask of a session.
 *
 * Narrow on purpose. The surface subscribes to the session's log and
 * dispatches commands; everything it draws is folded from the log. When
 * `diet`'s loop is served over HTTP + SSE (#117), an `HttpTransport`
 * implements this against it -- `subscribe` is the SSE stream (history, then
 * tail), and each command is one POST -- and nothing above this file changes.
 */

import type { IdleGapBody } from '../session/gap.ts';
import type { FileSource } from './files.ts';
import type { FileStays, LogLine, Open } from './log.ts';
import type { Model } from './shell.ts';

/**
 * What a person can ask of the drive. Closed: the surface owns what it
 * sends, and a new command should break the build where it must be offered.
 * Named so far and not yet here: edit memory, retry, annotate, a choice at
 * ratify.
 */
export type Command =
  /** A person's ask, for the trunk. */
  | {
      readonly kind: 'ask';
      readonly text: string;
      /**
       * The operator marked it the scope answer (#453): the ask whose settled turn warrants T1's interview fork
       * (#374). Sent as `"scoping": true` on that ask only; absent, it is unmarked.
       */
      readonly scoping?: true;
      /** The operator's attachments, by digest, each uploaded first (`DriveTransport.upload`): sent as image parts before the text. */
      readonly files?: readonly string[];
    }
  /** Stop whatever is in flight, the trunk's call or a fork's. */
  | { readonly kind: 'cancel' }
  /** Declare a meditation: ratify, render, refill -- to the phase named, where the drive declares phases; `diet`'s does not yet. */
  | { readonly kind: 'meditation'; readonly to?: string }
  /** End the session: nothing more is asked of it (#289). */
  | { readonly kind: 'end' }
  /** Open a tangent (#608): what the session learns until it closes is ruled on then, and the trunk returns to here. */
  | { readonly kind: 'open-tangent'; readonly id: string }
  /** Close the open tangent: each of its live entries kept, dropped or parked -- exactly those, no more. */
  | { readonly kind: 'close-tangent'; readonly dispositions: Readonly<Record<string, Disposition>> }
  /** The operator rewrites a live working-memory entry (#150, #655): it supersedes, and the model may not overwrite it. */
  | { readonly kind: 'edit-entry'; readonly id: string; readonly content: string }
  /** The operator flags a live entry with a note (#150, #655), kept until a meditation addresses it. */
  | { readonly kind: 'flag-entry'; readonly id: string; readonly note: string }
  /** The operator's ruling on the model's phase proposal (#124, #651): refill now, move without a meditation, or stay. */
  | { readonly kind: 'ratify-phase'; readonly call: string; readonly choice: PhaseChoice }
  /** The starting phase, chosen before the first ask (#788). */
  | { readonly kind: 'start-phase'; readonly phase: string }
  /** The operator's proposal to the model (#788): it answers on its next ask; `meditate` absent is serve's default, true. */
  | { readonly kind: 'propose-phase'; readonly to: string; readonly meditate?: boolean }
  /** The operator's move alone (#788), under `operator_unilateral`. */
  | { readonly kind: 'move-phase'; readonly to: string; readonly meditate: boolean }
  /** Move the running foreground command to the background (#614): it keeps running, and the turn goes on. */
  | { readonly kind: 'background' }
  /** Refill a meditation held for the operator over its unaddressed changes (#150's gate, #698). */
  | { readonly kind: 'refill-anyway' }
  /** The operator's answer to the call waiting on them (#389): `call` is its id as the model streamed it. */
  | { readonly kind: 'approve'; readonly call: string; readonly scope: Decision }
  /**
   * The operator's fork (#1021): at the step, tool result or trunk answer whose log line `at` names -- the trunk's end
   * when absent -- asking a pinned fork ask by its template's name, or the operator's own words. It writes nothing to
   * working memory; its answer is logged and shown, and the operator keeps what they want.
   */
  | ({ readonly kind: 'fork'; readonly at?: number } & ({ readonly ask: string } | { readonly text: string }))
  /** The operator keeps an exact span of a logged line (#1021): an operator entry, with an optional tag. */
  | { readonly kind: 'keep'; readonly from: number; readonly span: string; readonly tag?: string }
  /** The operator pins a fact in their own words: an entry of theirs the model is told of at the next ask, and every refill carries. */
  | { readonly kind: 'pin'; readonly text: string }
  /** The operator says something while a turn runs: the model reads it after the step in flight, or it starts the next turn. With no turn running it is an ask. */
  | { readonly kind: 'steer'; readonly text: string; readonly files?: readonly string[] }
  /** The operator takes back what they said before it is sent, by its `steer` line. */
  | { readonly kind: 'take-back'; readonly steer: number }
  /** Run COMMAND in the project folder, as the model's own commands run; and stop the one whose `shell` line SHELL is. */
  | { readonly kind: 'shell'; readonly command: string }
  | { readonly kind: 'stop-shell'; readonly shell: number }
  /** The operator answers a shadow offered as a suggestion (#1031): by its `fork.shadowed` line, accept or reject. */
  | { readonly kind: 'suggestion'; readonly shadow: number; readonly answer: 'accept' | 'reject' }
  /**
   * The operator wraps a tool result (#1030): by its `tool_call` line, a span of the line `from` names -- that call, or
   * the answer to the operator's fork cut at it -- takes the result's place on the trunk from the next trunk request.
   */
  | { readonly kind: 'wrap'; readonly call: number; readonly from: number; readonly span: string }
  /** The operator answers a correction offered as a chip (#1050): by its `patch.refused` line, accept or reject. */
  | { readonly kind: 'correction'; readonly refused: number; readonly answer: 'accept' | 'reject' }
  /** The operator retires an entry of their own (#1050). */
  | { readonly kind: 'retire-entry'; readonly id: string }
  /**
   * The operator takes the last turn back (#1180), by its number, with the files that it changed. FILES answers what the
   * drive asks first ({@link AsksFirst}): the files that changed while a command or a tool ran go back like the others, or stay.
   */
  | { readonly kind: 'undo'; readonly turn: number; readonly files?: 'back' | 'leave' }
  /** The operator picks another of the server's models (#1182): the next message goes to it. */
  | { readonly kind: 'change-model'; readonly model: string }
  /** The operator asks for another level of effort from the next message on (#1182): none is the server's own default. */
  | { readonly kind: 'change-effort'; readonly effort?: string };

/** How the operator rules on a proposed phase move (#651, #788): `keep` moves without a meditation (v7's `continue`). */
export type PhaseChoice = 'meditation' | 'keep' | 'stay';

/** What a tangent's close does with one of its entries (#608): keeps it live, retires it, or parks it as the tangent's. */
export type Disposition = 'keep' | 'drop' | 'park';

/** What the operator may answer a prompt with (#298 5981578399 point 8): a scope, or decline. Closed: the surface offers each. */
export type Decision = 'once' | 'session' | 'workspace' | 'decline';

/**
 * One segment of a command as the gate read it: the gate module's own value space (`judge_argv`, #402;
 * `diet/src/drive/shell_gate.rs`), which the waiting event carries (#389 5982826097) and the replay re-derives
 * (`gate/judge.ts`). `shape` is what an approval of it would cover, absent when it is dynamic or unreadable;
 * `why` and `reason` are on a prompting segment, `entry` on a refused one.
 */
export interface Segment {
  readonly shape?: string;
  readonly verdict: Open<'refused' | 'prompt' | 'free' | 'approved'>;
  readonly why?: Open<'not_approved' | 'dynamic' | 'unparsable'>;
  readonly reason?: string;
  readonly entry?: string;
}

/**
 * A call waiting on the operator (#389, ruled 5982826097): `serve`'s `waiting` event, which is not a log line --
 * the log has the decision, on the call's `tool_call` line, once it is taken. Found by its request and id, as
 * that line is.
 */
export interface Prompt {
  readonly request: number;
  readonly id: string;
  readonly command: string;
  readonly cwd: string;
  /** Why it prompted: an open set, drawn under its own name. */
  readonly reason: string;
  readonly segments: readonly Segment[];
}

/** Why a command was not taken. Open: the drive may refuse for reasons the surface has not heard of. */
export type Refusal = Open<
  /** A turn or a capture round is in flight. */
  | 'busy'
  /** The session has ended. */
  | 'ended'
  /** There is nothing to meditation: no turn has settled, or working memory holds no live entry. */
  | 'nothing-to-meditate'
  /** Nothing is in flight. */
  | 'nothing-to-cancel'
  /** Canned transport only: the script expects a different command next. */
  | 'off-script'
  /** A recording plays; it takes no commands. */
  | 'recording'
  /** `diet`'s own (log v0 `Refusal`): a turn or a capture is in flight; the turn named has nothing in flight; meditations are not built yet (read in an older log; v6 writes `nothing-to-meditate` instead); a stop named an older turn. */
  | 'in-flight'
  | 'nothing-in-flight'
  | 'meditation-not-built'
  | 'stale'
  /** An answer to a prompt when none waits (#389); one naming another call than the one waiting is `stale`. */
  | 'nothing-waiting'
  /** The HTTP transport's: the drive did not answer. */
  | 'unreachable'
  /** An upload whose bytes do not begin with the PNG signature (`POST /files`'s 400). */
  | 'not-a-png'
  /** An upload over the drive's size cap (`POST /files`'s 413; `MAX_BYTES` in `diet/src/drive/attach.rs`). */
  | 'too-large'
  /** An ask naming a digest under which the drive has no picture. */
  | 'not-uploaded'
  /** An upload that the drive did not answer in time: the page's own. */
  | 'upload-late'
  /** Why the drive attaches no file that a message names by its path (`Check` in `diet/src/drive/attach.rs`); and, for the last two, no upload either. */
  | 'not-png'
  | 'unreadable'
  | 'secret'
  | 'outside-read-scope'
  | 'no-read-scope'
  | 'copy-conflict'
  | 'copy-failed'
  /** `diet`'s tangent refusals (#608): one is open; none is; a bad id or no working memory; a map not exactly its entries. */
  | 'tangent-open'
  | 'no-tangent'
  | 'bad-tangent'
  | 'not-the-scope'
  /** A move to the background with no command running in the foreground (#614). */
  | 'nothing-running'
  /** A ruling with no proposal waiting on it (#651). */
  | 'no-proposal'
  /** `diet`'s answers to the operator's edit or flag (#150, #655): an empty edit or note, no such entry, one not live. */
  | 'empty'
  | 'unknown-entry'
  | 'not-live'
  /** `diet`'s gate (#150, #698): a meditation is held for the operator, so asks wait; a refill-anyway with no meditation held. */
  | 'meditation-held'
  | 'nothing-held'
  /**
   * `diet`'s answers to the operator's keep, pin and fork (#1021): a line with no text to keep or fork at; a span not in
   * it character for character; a session with no working memory; a line a meditation replaced; no such pinned ask; a
   * span the operator already kept, or a text they already pinned (its entry named).
   */
  | 'not-a-source'
  | 'not-in-source'
  | 'no-working-memory'
  | 'not-on-the-trunk'
  | 'not-a-pinned-ask'
  | 'restates'
  /** `diet`'s answers to a suggestion's (#1031): no shadow offered at that line; one answered already, or let go. */
  | 'not-a-suggestion'
  | 'answered-already'
  /** `diet`'s answer to a retire of an entry the operator did not write (#1050). */
  | 'not-the-operators'
  /** `diet`'s answer to a wrap of a result already wrapped, or waiting to be (#1030). */
  | 'wrapped-already'
  /** `diet`'s answer to a keep by anchors whose start or end anchor is in its line more than once (#1038). */
  | 'anchor-not-unique'
  /** `diet`'s answers to a change of model (#1182): the session keeps the one it started with; the server lists no such one;
   * the conversation is longer than it can take, in a session that does not rebuild it for another model. */
  | 'model-fixed'
  | 'no-such-model'
  | 'too-long'
  /** `diet`'s answer to a change of effort (#1182) in a session that keeps the one it started with. */
  | 'effort-fixed'
  /** `diet`'s answers to an undo (#1180): the session holds no turn; its log does not say how the conversation stood before
   * the last one; the person has to be asked first. */
  | 'nothing-to-undo'
  | 'not-rebuilt'
  | 'asks-first'
>;

/**
 * What a person has to know before an undo (#1180). These files would go back, and they changed while a command or a tool
 * ran, so the person may have saved one of them then. Or no file can go back: `allStay` says why, where that is one reason for
 * all, and otherwise each file has its own. MORE of them have no name here.
 */
export type AsksFirst =
  | { readonly byCommand: readonly string[]; readonly more: number }
  | { readonly left: readonly { readonly path: string; readonly why?: FileStays }[]; readonly more: number; readonly allStay?: string };

/**
 * What a command came to. Taken, with what the drive answered when it says anything -- a fork's seq, a keep's or a pin's entry
 * (#1021), the words of a message that name no file; or refused, with the entry a refusal names when it names one (a keep of a
 * span already kept), or with what an undo asks first.
 */
export type Ack =
  | { readonly ok: true; readonly answer?: Readonly<Record<string, unknown>> }
  | { readonly ok: false; readonly refused: Refusal; readonly entry?: string; readonly asks?: AsksFirst };

/** What an upload came to: the digest an ask names it by, and its size; or why it was not kept. */
export type Uploaded = { readonly ok: true; readonly sha256: string; readonly bytes: number } | { readonly ok: false; readonly refused: Refusal };

/**
 * The project's files and folders like what a person typed after `@`, the best first; or why they could not be listed.
 * `missing` says why files may be missing from them: the project is still being read, or was too large to read whole.
 */
export type Paths = { readonly paths: readonly string[]; readonly missing?: 'reading' | 'cut' } | { readonly why: string };

/** A slash command of a person's own, as `serve` read it from its file (`diet/src/drive/slash.rs`). */
export interface SlashCommand {
  readonly name: string;
  readonly description?: string;
  /** What it puts in the ask box, its places for the words typed after its name as they are written. */
  readonly text: string;
  /** Who holds the file: the person's own folder, or the project, which whoever wrote it wrote. */
  readonly from: 'person' | 'project';
}

/** The slash commands a person has in this session, and the files that did not read, each with why. */
export interface SlashCommands {
  readonly commands: readonly SlashCommand[];
  readonly left_out: readonly { readonly file: string; readonly reason: string }[];
}

/**
 * The connection to the drive, which the log cannot carry: while it is down,
 * nothing reaches the log at all. `live` is the only state a transport that
 * never drops (canned, a replay) is ever in.
 */
export type Link = 'live' | 'reconnecting' | 'lost';

export interface DriveTransport {
  /** Every event so far, in order, then each new one. Returns an unsubscribe. */
  subscribe(listener: (line: LogLine) => void): () => void;
  /**
   * One command. `idle_gap`: the idle gap it ends, as the surface measured it
   * (Q4), which the drive logs as `idle.gap` just before the command's first
   * line if it is admitted, and drops if it is refused (#146). A gap the
   * drive cannot log never costs the command: it goes without it.
   */
  dispatch(command: Command, extras?: { readonly idle_gap?: IdleGapBody }): Promise<Ack>;
  /**
   * A tool call's file, by digest (#372): `serve`'s `GET /files/<sha256>`, a recording's published asset, a
   * script's own. Unchecked: `files.ts`'s `read` hashes what it answers. Absent: this session has no files.
   */
  readonly file?: FileSource;
  /**
   * The operator's PNG, its bytes sent ahead of the ask that names it: `serve`'s `POST /files`. Absent: this
   * transport takes no attachments (a replay).
   */
  upload?(bytes: Uint8Array, signal?: AbortSignal): Promise<Uploaded>;
  /**
   * The models that the session's server lists, to change to one: `serve`'s `GET /models`. None where the session keeps
   * the model it started with, and where the server lists none. Absent: a script, a replay.
   */
  models?(): Promise<readonly Model[]>;
  /**
   * The project's files and folders whose path is like TYPED, each from the project's folder: `serve`'s `GET /paths`.
   * Nothing when the session has no project folder, or the drive does not answer before SIGNAL says that nobody waits.
   * Absent: this transport lists none.
   */
  readonly paths?: (typed: string, signal?: AbortSignal) => Promise<Paths | undefined>;
  /**
   * The person's own slash commands, read from their files now: `serve`'s `GET /slash-commands`. Nothing when the drive
   * does not answer before SIGNAL says that nobody waits. Absent: this transport takes no commands.
   */
  readonly slashCommands?: (signal?: AbortSignal) => Promise<SlashCommands | undefined>;
  /**
   * About how many tokens the conversation holds after the result of the line CALL, which a wrap of it has the server read
   * again (#1035): `serve`'s `GET /wrap-preview/<seq>`. Nothing when the drive would take no wrap of it now, or does not
   * answer. Absent: this transport takes no wraps.
   */
  readonly wrapPreview?: (call: number) => Promise<number | undefined>;
  /** The connection's state now, then each change, and why when it is not live. Absent: always `live`. */
  watchLink?(listener: (link: Link, why?: string) => void): () => void;
  /** Ask the drive again now, when the link is lost (the app audit, finding 4). Absent: a link that cannot be lost. */
  reconnect?(): void;
  /** The call waiting on the operator now, then each change: `undefined` when none waits. Absent: none ever does (a replay). */
  watchPrompt?(listener: (prompt: Prompt | undefined) => void): () => void;
}
