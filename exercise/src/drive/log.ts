/**
 * The session's log, as the surface reads it: `diet/formats/log`, whose
 * types are GENERATED from `diet/src/formats/log.rs` (#144) and imported
 * here -- and, on top of them, what the surface draws that `diet` does not
 * write yet, each marked AHEAD and named in `NEEDS` by what it is. The hand
 * mirror this file was is gone (ruled on #117, 2026-09-28): a line's shape
 * is `diet`'s, checked in its CI.
 *
 * References are the `seq` of the line they name, as v0 has them: an
 * identifier the log issues, never one anybody invents. A session run
 * against `diet` today carries nothing AHEAD -- the surface draws what it can
 * without it.
 */

import type * as V0 from '../../../diet/formats/log/log.ts';

/**
 * What the surface draws that `diet` does not write yet, by what it is: the "what diet can't emit yet" overlay
 * outlines a line carrying any of it (`needsOf`). Every kind is `diet`'s now (#503); what is left is fields. One source.
 *
 * Each need names the open ticket that closes it, and that ticket's Done-when says to remove the need from here
 * (`exercise/AGENTS.md`). The lines that carry these are the surface's own placed sessions: `diet` writes none.
 */
export const NEEDS = {
  record: { what: 'the arm a session runs, and its system prompt’s size in tokens, on its start', ticket: 678 },
  slots: { what: 'the server’s slots, the one the trunk is pinned to, and the one that served each call', ticket: 677 },
  forks: { what: 'a side call’s slot and the prefix it shared, in the surface’s pre-v5 fork shape', ticket: 427 },
  lanes: { what: 'the ratify and extraction side lanes of the surface’s recorded and authored sessions', ticket: 427 },
} as const satisfies Readonly<Record<string, { readonly what: string; readonly ticket: number }>>;

export type Need = keyof typeof NEEDS;

/**
 * An OPEN set: its members come from `diet`, the regimen or the person and
 * grow without a surface release. The known members are named (for the
 * registries in `src/ui/sets.ts`, and for autocomplete); any other string is
 * carried through the fold and drawn neutrally under its own name. A CLOSED
 * set -- the surface's own, like a node's kind -- stays a plain union, so
 * adding a member breaks the build everywhere that must handle it.
 */
export type Open<Known extends string> = Known | (string & {});

// ------------------------------------------------------------------ v0's sets, from `diet`

export type { FileStays, GapEnd, HeadMessage, Role, State } from '../../../diet/formats/log/log.ts';

/**
 * The most bytes of one of a command's two output streams that a file of the recording holds, and the most that the file
 * of a command in the background may have before the drive stops it: diet's own numbers (`drift.test.ts`).
 */
export const OUTPUT_FILE_MOST = 256 * 1024 ** 2;
export const BACKGROUND_OUTPUT_MOST = 1024 ** 3;
export type CommandKind = V0.Command;
export type RefusalReason = V0.Refusal;
/** How a turn ended: v0's, open to a newer drive's for the registries that draw them. */
export type SettleReason = Open<V0.SettleReason>;
/** Why a call ended without an answer: `diet`'s (`context_overflow` among them, #192), open to a newer drive's. */
export type FailReason = Open<V0.FailReason>;

/** The side lanes a fork runs in: `diet`'s `interview`, and AHEAD `ratify` and `extraction` (the predecessor's mechanical read of the trunk). */
export type ForkLane = Open<'interview' | 'ratify' | 'extraction' | 'audit'>;
/** Which lane a request was made on: `diet`'s, or an AHEAD side lane. */
export type Lane = V0.Lane | ForkLane;

/** llama.cpp's per-request `timings`, the fields the surface reads: `diet`'s `response` carries them (#192, #198). */
export interface Timings {
  /** Prompt tokens evaluated for this request: the new part of the prefix. */
  readonly prompt_n: number;
  /** Prompt tokens reused from the slot's cache. */
  readonly cache_n: number;
  readonly prompt_ms: number;
  /** Tokens generated, reasoning included. */
  readonly predicted_n: number;
  readonly predicted_ms: number;
}

/** A call's token counts as a hosted server reports them: `prompt_tokens` is the whole prompt, cached or not. */
export type Usage = V0.Usage;

/** The tools a model may call: the function name as the server spelled it. `bash` and the standard six are drawn by name; any other as `name(args)`. */
export type Tool = Open<'bash' | 'read' | 'write' | 'edit' | 'grep' | 'glob'>;

/**
 * What became of a call (v3, #297, ruled 5973541934): it ran; the drive
 * refused it before running it; it ran and failed under its policy (a
 * refused syscall on macOS, #29 I5: never `denied`); or the turn or session
 * ended before its outcome arrived.
 */
export type ToolOutcome = Open<V0.ToolOutcome>;

/**
 * Why the drive refused a call (v3, #297 Q2, ruled 5973541934; v4, #388): among them `declined`, the operator said no,
 * and, up to v60, `denylist`, the command matched the destructive denylist.
 */
export type ToolRefusal = Open<V0.ToolRefusal>;

/**
 * Under what a call ran (log v4, #388): the operator's decision on its prompt. `once` is a yes to that call, and
 * `session` to everything from then on. Up to v60 that was a yes to the commands of one shape, as `workspace` was, and
 * `preseeded` was the set of commands that the session began with.
 */
export type ApprovalScope = Open<V0.ApprovalScope>;

/**
 * A call's approval, on its `tool_call` line (log v4, #388): present when it ran under a decision, and on a command of a
 * session that does not ask. `decided_at` is session time (the line's clock), absent where nobody decided it. `why`, up
 * to v60, is why the call was held (an open set of words). The format's, with its scope open.
 */
export type Approval = Omit<V0.Approval, 'scope'> & { readonly scope: ApprovalScope };

/**
 * The mechanism a command ran under (`Isolation::tag`, diet/src/isolation/policy.rs), or `unrecorded`: a replayed
 * session that never said, allowed only where `session.start` carries no substrate claim (ruled on #300).
 */
export type IsolationWord = Open<V0.Isolation>;
/** The network a command had (`Network::tag`), or `unrecorded`, as for isolation. */
export type NetworkWord = Open<V0.Network>;

/** How a fork ended: the one enum, ruled on #117 (2026-09-26, naming 6) for the record. */
export type ForkOutcome = Open<'value' | 'decline' | 'mimicry' | 'unparseable' | 'thinking_exhausted' | 'rejected' | 'timeout' | 'truncated' | 'output_too_large'>;

/** A change to working memory: `diet`'s ops, ruled on #117 (naming 4). */
export type PatchOp = Open<'add' | 'supersede' | 'resolve' | 'retire' | 'park' | 'edit'>;

/**
 * How an entry was known: diet's `entry.authority` (log v31, v39; `V0.AUTHORITIES`), or, in a recording placed in the
 * surface's older shape (#374, `projection.ts`'s `shapes`), the patch's own `authority`, ruled on #117 (naming 5).
 */
export type Authority = Open<V0.Authority | 'stated' | 'extracted' | 'arm'>;

/** Why a meditation fired: the format's words (log v6, #493), open. A served session writes only `operator`. */
export type MeditationReason = Open<V0.MeditationReason>;

// ------------------------------------------------------------------ `diet`'s lines, with what is AHEAD on them

interface At {
  /** Its position in the log: gapless, from 0. The primary key, and what references name. */
  readonly seq: number;
  /** Milliseconds since the session opened. */
  readonly t: number;
}

/** The session opened. The first line, and only the first. */
export type SessionStart = V0.SessionStartLine & {
  /** AHEAD (`record`): the arm this session runs. */
  readonly arm?: string;
  /** AHEAD (`slots`): the server's `-np`, how many requests it serves at once. */
  readonly slots?: number;
  /** AHEAD (`slots`): the slot the trunk is pinned to. */
  readonly trunk_slot?: number;
  /**
   * The phase the session opens in, as a placed log spells it. `diet` writes it as `opening_phase` (v7, #563), which a
   * placed log, declaring v3 or v4, may not carry; the fold reads either. Not a need: `diet` writes the phase.
   */
  readonly phase?: string;
  /** AHEAD (`record`): the system prompt's size in tokens. */
  readonly system_tokens?: number;
};

export type Ask = V0.AskLine;
export type Settlement = V0.SettlementLine;

/** A call was made to the model. Its `seq` is its identity: what its deltas, answer or failure name. */
export type Request = Omit<V0.RequestLine, 'lane'> & {
  /** `trunk` or `diet`'s `interview`, or an AHEAD side lane (`lanes`). */
  readonly lane: Lane;
  /** AHEAD (`slots`): the server slot it went to. */
  readonly slot?: number;
  /** The `seq` of the `fork` this call serves, for a side lane. */
  readonly fork?: number;
};

export type Refused = V0.RefusedLine;

/**
 * One fragment of a tool call as the server streamed it (v3, #297 item 3):
 * `id` and `name` on the call's first fragment only, `arguments` a piece of
 * the arguments text, `index` which of the response's calls it belongs to.
 */
export type ToolCallPiece = V0.ToolCallPiece;

/** A piece of a call's answer: exactly one of `text`, `reasoning` and, from v3, `tool_call`. */
export type Delta = V0.DeltaLine;
export type StopAsked = V0.StopAskedLine;

/** A call answered. */
export type Response = V0.ResponseLine & {
  /** llama.cpp's timings for the call. */
  readonly timings?: Timings;
  /**
   * The surface's ask, refused in R3 on #117 -- a client-derived split, not
   * a number the server reports
   * (https://github.com/ironblock/discipline/issues/117#issuecomment-5883589448):
   * where its tool calls began in what it wrote -- tokens and ms generated
   * before the first tool-call chunk. Only recordings carry it; `predicted_n`
   * alone absent when only the time was kept (a harness's transcript that
   * recorded when a call part began).
   */
  readonly calls_from?: { readonly predicted_n?: number; readonly predicted_ms: number };
  /** The whole reasoning, as the deltas streamed it. */
  readonly reasoning?: string;
};

export type Cancelled = V0.CancelledLine;
/** A call ended without an answer, and why. */
export type RequestFailed = Omit<V0.RequestFailedLine, 'reason'> & { readonly reason: FailReason };
/** A turn is over. */
export type TurnSettled = Omit<V0.TurnSettledLine, 'reason'> & { readonly reason: SettleReason };
/** A person's idle gap after a settled turn, as the surface measured it (Q4). */
export type IdleGap = V0.IdleGapLine;

/**
 * Where a request's prefill is, right now: the format's own `progress` line
 * (diet/formats/log, v1 D2), one per frame the server streams before the
 * call's first delta. Its keys are llama.cpp's: `total` prompt tokens, the
 * `cache` reused, `processed` so far COUNTING THE CACHE IN (a warm turn's
 * first frame reads `processed == cache`, its last `processed == total`;
 * measured on #288), and `time_ms` of prefill by the server's clock. It says
 * nothing of generation. The surface read an older, nested shape of its own
 * until #288, and went blank on the first live frame.
 */
export type ProgressFrame = V0.ProgressLine;

// ------------------------------------------------------------------ v3's tool call

/**
 * A call the model made, and what became of it: one line per call, written
 * when its outcome is known (v3, #297). The format's own line, generated;
 * which keys fit which outcome is its reader's rule.
 */
export type ToolCall = Omit<V0.ToolCallLine, 'reason' | 'approval'> & {
  readonly reason?: ToolRefusal;
  /** The decision it ran under (log v4, #388), its scope open as the surface's sets are. */
  readonly approval?: Approval;
};

/**
 * A file a tool call's result is (log v4, #372 5983588781): where the call
 * left it, its sha256, its media type and its size. The page never follows
 * `path`: it asks for the bytes by digest and checks them (`files.ts`).
 */
export type FileRef = V0.RecordedFile;
/** An MCP server that the session was started with (log v60, #1184): its tools and what they take, or why it did not start. */
export type McpServer = V0.McpServer;

// ------------------------------------------------------------------ forks, patches, the meditation

/** A side call off the trunk's warm tail (`diet`'s from log v5), with what is AHEAD on it. */
export interface Fork extends At {
  readonly kind: 'fork';
  readonly lane: ForkLane;
  /** AHEAD (`forks`): `diet`'s fork line names no slot; the surface puts such a fork beside the trunk. */
  readonly slot?: number;
  readonly of_turn: number;
  /** The `seq` of the trunk line it branches from: a `request` (its answer), or a tool call's first fragment. */
  readonly at: number;
  /** What `diet` noticed that made it ask. */
  readonly why: string;
  readonly question: string;
  /** AHEAD (`forks`): prefix tokens shared with the trunk, the warm tail it forked from. `diet`'s fork line does not say. */
  readonly prefix_tokens?: number;
  /** What triggered it (log v7, #620): `turn_end`, or `call:<class>:<id>` for a call that warranted it mid-turn. */
  readonly trigger?: string;
  /** A hazard it was sent knowing (log v7, #637): `may-displace-trunk-cache` when its slot may evict the trunk's cache. */
  readonly hazard?: string;
  /** Which chunk of a meditation's audit it is (#854), when the audit runs in several at once; absent when it is whole. */
  readonly chunk?: number;
  /** The `tool_call` line it was cut at (log v32, #1021), when the operator forked at a tool result. */
  readonly cut?: number;
  /** When the operator posted it, on the session's clock (log v46, N4): a fork queued while a turn ran. */
  readonly queued_at?: number;
  /** The line sent before its question (log v49, audit 9): an operator's fork under v6. */
  readonly imperative?: string;
  /** The model it asked (#1182), when that is not the session's: the one that read the conversation before a change. */
  readonly model?: string;
}

/** How a fork ended. */
export interface ForkSettled extends At {
  readonly kind: 'fork.settled';
  /** The `seq` of the `fork`. */
  readonly fork: number;
  readonly outcome: ForkOutcome;
  /** Why it was never sent, when its outcome is `refused` (log v7, #637): `pool` when the slots had no room for it. */
  readonly refused?: string;
  /** What its answer wrote after its last field, past a blank line (log v7): read as no entry. */
  readonly trailer?: string;
  /** Each region of its fields-route answer that wrote no entry, as written (log v33, #1022). */
  readonly passed_over?: readonly V0.PassedOverRegion[];
}

/** A union's members each without `K`: `Omit` over a union keeps only the keys every member has. */
type OmitEach<T, K extends PropertyKey> = T extends unknown ? Omit<T, K> : never;

/** A working-memory entry, as a `patch` carries it: diet's (generated, so a rename fails `tsc`), its sets open. */
export type Entry = Readonly<Omit<V0.PatchEntry, 'authority' | 'kept_from'>> & {
  /** Who vouches for it (log v31, v39): `observed`, `self-stated` or `user-stated` for a note; `operator` for a keep. */
  readonly authority?: Open<V0.Authority>;
  /** What an operator's keep kept from (log v39, #1050). */
  readonly kept_from?: Open<V0.KeptFrom>;
};

/** A change to working memory: diet's line (generated, so a rename fails `tsc`), from the fork or the trunk's lane that made it. */
export type Patch = Readonly<OmitEach<V0.PatchLine, 'op' | 'entry'>> & {
  readonly op: PatchOp;
  readonly entry: Entry;
  /** How the entry was known, in a recording placed in the surface's older shape (#374): diet writes it on the entry. */
  readonly authority?: Authority;
};

/** The operator opened a tangent (log v7, #608): the trunk as it stood is the point a close rolls back to. */
export type TangentOpen = V0.TangentOpenLine;
/** The operator closed it: its entries kept, dropped or parked, and the trunk rolled back to where it opened. */
export type TangentClose = V0.TangentCloseLine;

/**
 * The one deliberate prefill event -- the trunk refilled from working memory (log v6, #493): the head, the render
 * after it, and no turn of the old trunk. The format's line, with what is AHEAD on it. A meditation placed in the surface's
 * own older shape (`render_version`, drawn before v6; its re-recording is #427) carries none of `frame`,
 * `carried_entries` and `carried_turns`.
 */
export type Meditation = Omit<V0.MeditationLine, 'reason' | 'frame' | 'carried_entries' | 'carried_turns'> &
  Partial<Pick<V0.MeditationLine, 'frame' | 'carried_entries' | 'carried_turns'>> & {
    readonly reason: MeditationReason;
    /** The phases it moved between (v7, #563). */
    readonly phase?: { readonly from: string; readonly to: string };
    /** The pre-warm (log v7, #504): the new prefix sent once so the next ask finds it cached. */
    readonly warm?: Timings;
    /** The surface's own older shape: the render's number, in a recording placed before v6. */
    readonly render_version?: number;
  };

/** Forks' patches delivered after an ask (v7, the fork delivery lever). */
export type Delivered = V0.DeliveredLine;
/** Self-capture's reminder, a note after an ask (v7, #619): the harness's words, not the operator's. */
export type Reminded = V0.RemindedLine;
/** What a self-capture call did (v7, #619), logged beside its `tool_call` line: its outcome and the entries it wrote. */
export type Capture = V0.CaptureLine;
/** Archived items recalled after an ask (v7, the archive recall lever, #566). */
export type Recalled = V0.RecalledLine;
/** The operator flagged a working-memory entry (v7, #150): a note on it, the entry unchanged. */
export type Flag = V0.FlagLine;
/** A model's patch refused over an entry the operator wrote (v7, #150): the fold went on. */
export type PatchRefused = V0.PatchRefusedLine;
/** A meditation held for the operator under `reconcile_gate = "refuse"` (v7, #150): no refill; `refill-anyway` refills. Folded, not yet drawn. */
export type MeditationHeld = V0.MeditationHeldLine;
/** A background command's end (v7, #614). Folded, not yet drawn. */
export type BackgroundEnded = V0.BackgroundEndedLine;
/** A phase's ground rules, a note on an ask (v8, #787): the phase entered with no meditation. */
export type PhaseNoted = V0.PhaseNotedLine;
/** A phase move proposed, by the model or the operator, with its evidence (v8, #788). */
export type PhaseProposed = V0.PhaseProposedLine;
/** The model's answer to the operator's proposal (v8, #788). */
export type PhaseAnswered = V0.PhaseAnsweredLine;
/** The starting phase the operator chose before the first ask (v8, #788). */
export type PhaseStarted = V0.PhaseStartedLine;
/** Ended background commands' notifications delivered after an ask (v7, #614). */
export type Notice = V0.NoticeLine;
/** A running call near its timeout (v7, #613): for the surface's warning, never the model's. */
export type TimeoutNear = V0.TimeoutNearLine;
/** A fork the turn's own self-capture already recorded, screened out of its gap (v7, #611). Folded, not yet drawn. */
export type ForkSkipped = V0.ForkSkippedLine;
/** A fork a shadow warrant would have cut, never sent (v32, #1021). Folded, not yet drawn. */
export type ForkShadowed = V0.ForkShadowedLine;
/** The operator's answer to a shadow offered as a suggestion (v34, #1031): accepted, rejected, or let go. */
export type Suggestion = V0.SuggestionLine;
/** A tool result the operator wrapped, replaced on the trunk from the next trunk request (v35, #1030). */
export type Wrapped = V0.WrappedLine;
/** The operator's wrap, accepted (v35, #1030): applied at the next trunk request, or never if the session ends first. */
export type WrapAccepted = V0.WrapAcceptedLine;
/** The operator's note on a gesture, before its outcome (v36, #1037). Folded, not yet drawn. */
export type OperatorNote = V0.OperatorNoteLine;
/** The operator's fork posted while a turn runs, queued for its next step (v48, audit 7): until its `fork` names it. */
export type ForkQueued = V0.ForkQueuedLine;
/** What the operator said while a turn ran, held until a later line says what became of it (v53). */
export type Steer = V0.SteerLine;
/** It joined the turn, and the next trunk request carries it (v53). */
export type Steered = V0.SteeredLine;
/** It came back unsent: taken back, or its turn was cancelled or failed (v53). */
export type SteerReturned = V0.SteerReturnedLine;
/** The operator changed the model (#1182): every later request asks `to`, in the window it names. */
export type ModelChanged = V0.ModelChangedLine;
/** The level of effort changed (#1182): the operator asked for another, or the server refused the one that `request` asked for. */
export type EffortChanged = V0.EffortChangedLine;
/** It was said in the session this one goes on from, whose conversation does not hold it (v55). */
export type AskReturned = V0.AskReturnedLine;
/** What stood at the end of the earlier session's conversation, and is left out of it here from this turn on (v58, #1214). */
export type EarlierLeftOut = V0.EarlierLeftOutLine;
/** A command the person ran in the project folder, as it starts. */
export type Shell = V0.ShellLine;
/** How that command ended, and what it printed as the model is told of it. */
export type ShellEnded = V0.ShellEndedLine;
/** A call that waits for the first copy of the project's files, and the same one with `wait_ms`, once it waits no more (log v59, #1180). */
export type FilesAwaited = V0.FilesAwaitedLine;
/** The files that a turn changed, whoever wrote them (v59, #1180). A turn with no such line says nothing of its files. */
export type FilesChanged = V0.FilesChangedLine;
/** The last turn, taken back (v59, #1180): from its ask on no line holds, but for the ones that it says stay ({@link holding}). */
export type TurnUndone = V0.TurnUndoneLine;
/** An MCP server stopped while the session ran (#1184): no call reaches it from here on. */
export type McpEnded = V0.McpEndedLine;
/** The operator's answer to a model's refused change to their entry, offered as a chip (v41, #1050). Folded, not yet
 * drawn: the page draws the chips next. */
export type Correction = V0.CorrectionLine;
/** A server's 429 or 529, retried before its next attempt (v13, #555). */
export type RequestRetried = V0.RequestRetriedLine;
/** A trunk request held until the forks in flight settled, its prompt and the clamp's floor not fitting beside them
 * (v8, #782). Folded, not yet drawn: the kitchen sink writes one. */
export type TrunkWaited = V0.TrunkWaitedLine;
/** A trunk request's output cap clamped to fit beside the forks in flight (v8, #782). Folded, not yet drawn: the
 * kitchen sink writes one. */
export type TrunkClamped = V0.TrunkClampedLine;
/** A scenario runner's grade of an attempt, at the operator's word and never sent to the model (v18, #942). Folded,
 * not yet drawn. */
export type Grade = V0.GradeLine;
/** A meditation a session under compaction depth `none` was asked for and did not make (v21, #932). Folded, not yet
 * drawn. */
export type MeditationSkipped = V0.MeditationSkippedLine;

export type LogLine =
  | SessionStart
  | Ask
  | Settlement
  | Request
  | Refused
  | Delta
  | StopAsked
  | Response
  | Cancelled
  | RequestFailed
  | TurnSettled
  | IdleGap
  | ProgressFrame
  | ToolCall
  | Fork
  | ForkSettled
  | Patch
  | Meditation
  | Delivered
  | Recalled
  | Reminded
  | Capture
  | TangentOpen
  | TangentClose
  | BackgroundEnded
  | Notice
  | TimeoutNear
  | ForkSkipped
  | ForkShadowed
  | Suggestion
  | Wrapped
  | WrapAccepted
  | OperatorNote
  | ForkQueued
  | ModelChanged
  | EffortChanged
  | Steer
  | Steered
  | SteerReturned
  | AskReturned
  | EarlierLeftOut
  | Shell
  | ShellEnded
  | FilesAwaited
  | FilesChanged
  | TurnUndone
  | McpEnded
  | Correction
  | RequestRetried
  | Grade
  | MeditationSkipped
  | TrunkWaited
  | TrunkClamped
  | Flag
  | PatchRefused
  | MeditationHeld
  | PhaseRuled
  | PhaseNoted
  | PhaseProposed
  | PhaseAnswered
  | PhaseStarted;

/** The operator's ruling on the model's phase proposal (log v7, #651): `meditation` (a meditation follows), `continue`, or `stay`. */
export type PhaseRuled = V0.PhaseRuledLine;

export type Kind = LogLine['kind'];

/** A kind diet's bindings name that is no line here (the app audit, finding 8): `tsc` fails while there is one. */
type Unread = Exclude<V0.Kind, Kind>;
export const EVERY_KIND_READ: [Unread] extends [never] ? true : Unread = true;

/** The line of one kind. */
export type LineOf<K extends Kind> = Extract<LogLine, { readonly kind: K }>;

/** A turn that the operator took back: the line that says so, and what they had said in it, the ask first. */
export interface TakenBack {
  readonly undone: TurnUndone;
  readonly said: readonly (Ask | Steer)[];
  /** The last thing that the model said in it, as far as it came. */
  readonly answer: string;
  /** The tool of each command of the model's that ran in it, and of each call to a server's tool, by its name. */
  readonly ran: readonly string[];
  /** Whether a file went back that changed while a command or a server's tool ran. The person may have saved it then, and was asked first. */
  readonly mayBeTheirs: boolean;
}

/** What the model said last on the trunk in TURN, the lines of one. */
function answerIn(turn: readonly LogLine[]): string {
  const last = turn.findLast((line) => line.kind === 'request' && line.lane === 'trunk')?.seq;
  for (const line of turn) {
    if (line.kind === 'response' && line.to_request === last) return line.text;
    if ((line.kind === 'cancelled' || line.kind === 'request.failed') && line.request === last) return line.partial ?? '';
  }
  return '';
}

/**
 * Whether a call to TOOL can change files that it does not name: a command, or a tool of an MCP server (`is_a_servers` in
 * `diet/src/drive/mcp_servers.rs`).
 */
export const changesAnyFile = (tool: string): boolean => tool === 'bash' || tool.startsWith('mcp__');

/**
 * The lines of LINES that hold (log v59, #1180): each one but those that an undo took back, as `holding` in
 * `diet/src/formats/log.rs` gives them. A turn that was taken back is, to whoever reads these, as if it had never been.
 * And each such turn, in the order in which they were asked, also one that a later undo went back past.
 */
export function heldAndTakenBack(lines: readonly LogLine[]): { readonly held: readonly LogLine[]; readonly takenBack: readonly TakenBack[] } {
  if (!lines.some((line) => line.kind === 'turn.undone')) return { held: lines, takenBack: [] };
  const held: LogLine[] = [];
  const takenBack: TakenBack[] = [];
  for (const line of lines) {
    if (line.kind === 'turn.undone') {
      // From the end back, since the turn is the last one: a log may be long, and many turns of it taken back.
      let at = held.length;
      while (at > 0 && held[at - 1]!.seq >= line.from) at -= 1;
      const since = held.splice(at);
      const stays = new Set(line.stays);
      const turn = since.filter(({ seq }) => !stays.has(seq));
      const ask = turn.find((own): own is Ask => own.kind === 'ask');
      // Said while a turn ran: in this one, or in the one before it, which may have ended first. That goes with this turn too,
      // and so does what was said while the turn before ran and began this one.
      const joined = new Set(turn.flatMap((own) => (own.kind === 'steered' ? [own.steer] : [])));
      const steers = since.filter((own): own is Steer => own.kind === 'steer' && joined.has(own.seq));
      const before = new Set([...joined].filter((seq) => seq < line.from));
      if (ask?.steer !== undefined) before.add(ask.steer);
      for (let i = held.length - 1; i >= 0 && before.size > 0; i -= 1) {
        const own = held[i]!;
        if (!before.delete(own.seq)) continue;
        held.splice(i, 1);
        if (own.kind === 'steer' && joined.has(own.seq)) steers.unshift(own);
      }
      const ran = turn.flatMap((own) => (own.kind === 'tool_call' && changesAnyFile(own.name) && own.outcome !== 'refused' ? [own.name] : []));
      const byCommand = new Set(turn.flatMap((own) => (own.kind === 'files.changed' ? own.changes.filter((file) => file.by_command).map(({ path }) => path) : [])));
      const mayBeTheirs = line.back?.some((path) => byCommand.has(path)) === true;
      takenBack.push({ undone: line, said: [...(ask ? [ask] : []), ...steers], answer: answerIn(turn), ran, mayBeTheirs });
      held.push(...since.filter(({ seq }) => stays.has(seq) && !joined.has(seq)));
    }
    held.push(line);
  }
  return { held, takenBack: takenBack.sort((a, b) => a.undone.from - b.undone.from) };
}

/** The lines of LINES that hold ({@link heldAndTakenBack}). */
export const holding = (lines: readonly LogLine[]): readonly LogLine[] => heldAndTakenBack(lines).held;

/** The side lanes `diet` does not run yet. */
const AHEAD_LANES: ReadonlySet<string> = new Set(['ratify', 'extraction']);

/**
 * What LINE carries that `diet` does not write yet: what the gaps overlay outlines. A line as `diet` writes it
 * carries none (`log.test.ts` holds every line of `diet`'s own valid logs to that).
 */
export function needsOf(line: LogLine): Need[] {
  const out: Need[] = [];
  const has = (need: Need, ...fields: readonly unknown[]) => fields.some((f) => f !== undefined) && out.push(need);
  switch (line.kind) {
    case 'session.start':
      has('record', line.arm, line.system_tokens);
      has('slots', line.slots, line.trunk_slot);
      break;
    case 'request':
      has('slots', line.slot);
      if (AHEAD_LANES.has(line.lane)) out.push('lanes');
      break;
    case 'fork':
      has('forks', line.slot, line.prefix_tokens);
      if (AHEAD_LANES.has(line.lane)) out.push('lanes');
      break;
    case 'meditation':
      // `phase` is the format's own since v7 (#563); `render_tokens`, the render's estimated size, since v7's render
      // budget (#565), written beside the budget that produced it; `warm`, the pre-warm's timings, since #504.
      break;
  }
  return out;
}
